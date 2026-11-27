//! Import the items/fields subset of an Enpass 6 plaintext JSON export.
//! A preview owns the parsed entries, so confirmation cannot read a different file.
use crate::{
    enpass_tags::Catalog,
    model::{CustomField, Entry, Kind, Records, Result, join_tags, totp},
};
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    fs::File,
    io::Read,
    path::Path,
};
use zeroize::Zeroizing;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Policy {
    Merge,
    Replace,
    Separate,
}
pub struct Import {
    entries: Vec<(Entry, Option<u64>)>,
    pub labels: Vec<String>,
    pub conflicts: usize,
    pub ambiguous: usize,
    pub trash: usize,
    pub duplicates: usize,
}
impl Import {
    pub fn len(&self) -> usize {
        self.entries.len()
    }
    pub fn conflicts_for(&self, doc: &Records) -> Vec<(u64, String, String, Vec<&'static str>)> {
        self.entries
            .iter()
            .filter_map(|(incoming, target)| {
                let id = (*target)?;
                let old = doc.get(id)?;
                let mut fields = vec![];
                for (name, diff) in [
                    ("条目名称", old.title != incoming.title),
                    ("条目类型", old.kind != incoming.kind),
                    ("账号或姓名", old.account != incoming.account),
                    ("密码", old.secret != incoming.secret),
                    ("网站", old.extra != incoming.extra),
                    ("动态验证码", old.otp != incoming.otp),
                    ("备注", old.notes != incoming.notes),
                    ("标签", old.tags != incoming.tags),
                    ("收藏", old.favorite != incoming.favorite),
                    ("自定义保密字段", old.custom != incoming.custom),
                ] {
                    if diff {
                        fields.push(name)
                    }
                }
                Some((
                    id,
                    old.title.clone(),
                    format!("{} → {}", old.account, incoming.account),
                    fields,
                ))
            })
            .collect()
    }
    /// Called inside Session::transact: no partial writes if a merged field exceeds vault limits.
    #[cfg(test)]
    pub fn apply(&self, doc: &mut Records, policy: Policy) -> Result<()> {
        self.apply_choices(doc, policy, &HashMap::new())
    }
    pub fn apply_choices(
        &self,
        doc: &mut Records,
        default: Policy,
        choices: &HashMap<u64, Policy>,
    ) -> Result<()> {
        if doc.labels.len() + self.labels.len() > 1024 {
            return Err("已达到 1024 个独立标签的上限。");
        }
        doc.labels.extend(self.labels.iter().cloned());
        for (e, target) in &self.entries {
            let policy = target
                .and_then(|id| choices.get(&id).copied())
                .unwrap_or(default);
            let mut next = e.clone();
            if let Some(id) = target
                && policy != Policy::Separate
            {
                let local = doc
                    .get(*id)
                    .filter(|x| x.active())
                    .ok_or("保管库已变化，请重新预览导入。");
                let local = local?;
                match policy {
                    Policy::Replace => {
                        next.id = *id;
                        next.attachments = local.attachments.clone();
                    }
                    Policy::Merge if local.kind == e.kind => next = merge(local, e),
                    _ => {}
                }
            }
            doc.put(next)?;
        }
        Ok(())
    }
}
fn merge(local: &Entry, incoming: &Entry) -> Entry {
    let mut e = local.clone();
    e.tags = join_tags(&format!("{}, {}", local.tags, incoming.tags));
    e.favorite |= incoming.favorite;
    let mut extras = incoming.custom.clone();
    for (dst, src, name) in [
        (&mut e.account, &incoming.account, e.kind.account()),
        (&mut e.secret, &incoming.secret, e.kind.secret()),
        (&mut e.extra, &incoming.extra, e.kind.extra()),
        (&mut e.otp, &incoming.otp, "TOTP"),
    ] {
        if dst.is_empty() {
            dst.clone_from(src)
        } else if !src.is_empty() && src != dst {
            extras.push(CustomField {
                name: format!("Enpass · {name}"),
                value: src.clone(),
            })
        }
    }
    for f in extras {
        if !e.custom.contains(&f) {
            e.custom.push(f)
        }
    }
    if e.notes.is_empty() {
        e.notes.clone_from(&incoming.notes)
    } else if !incoming.notes.is_empty()
        && e.notes != incoming.notes
        && !e
            .notes
            .split("\n\n── Enpass ──\n\n")
            .any(|n| n == incoming.notes)
    {
        e.notes.push_str("\n\n── Enpass ──\n\n");
        e.notes.push_str(&incoming.notes)
    }
    e
}
fn on(v: &Value) -> bool {
    v.as_bool() == Some(true) || v.as_i64() == Some(1) || matches!(v.as_str(), Some("1" | "true"))
}
fn str_at<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or("")
}
fn normalized(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_whitespace() && *c != '_' && *c != '-')
        .flat_map(char::to_lowercase)
        .collect()
}
fn extract(v: &Value, catalog: &Catalog) -> Result<Entry> {
    if !v.is_object() {
        return Err("导出文件中包含无法读取的条目，尚未导入。");
    }
    let cat = normalized(str_at(v, "category"));
    let template = normalized(str_at(v, "template_type"));
    let fields = v["fields"].as_array();
    let has_login = fields.is_some_and(|ff| {
        ff.iter().any(|f| {
            matches!(
                normalized(str_at(f, "type")).as_str(),
                "password" | "username" | "email"
            )
        })
    });
    let hints = [template.as_str(), cat.as_str()];
    let kind = hints
        .iter()
        .find_map(|h| {
            for (keys, k) in [
                (
                    &[
                        "passport",
                        "identity",
                        "driverlicense",
                        "drivinglicense",
                        "nationalid",
                    ][..],
                    Kind::Identity,
                ),
                (&["email", "mailaccount"], Kind::Email),
                (&["wifi", "wireless", "router"], Kind::Wireless),
                (&["license", "licence"], Kind::License),
                (
                    &["creditcard", "debitcard", "paymentcard", "credit", "card"],
                    Kind::Card,
                ),
                (&["bankaccount", "bank"], Kind::Bank),
                (&["server", "database", "ssh"], Kind::Server),
                (&["login", "password"], Kind::Login),
                (&["securenote", "note"], Kind::Note),
            ] {
                if keys.iter().any(|key| h.contains(key)) {
                    return Some(k);
                }
            }
            None
        })
        .unwrap_or(if has_login { Kind::Login } else { Kind::Note });
    let mut e = Entry::blank(kind);
    e.title = str_at(v, "title").trim().to_string();
    if e.title.is_empty() {
        return Err("有条目缺少名称，尚未导入。请检查导出文件。");
    }
    e.favorite = on(&v["favorite"]);
    e.notes = str_at(v, "note").to_owned();
    e.tags = catalog.tags(v)?;
    if let Some(fs) = fields {
        for f in fs {
            let Some(value) = f["value"].as_str() else {
                if !f["value"].is_null() {
                    return Err("存在非文本字段值；为避免数据丢失，尚未导入。");
                }
                continue;
            };
            if value.is_empty() {
                continue;
            }
            let typ = normalized(str_at(f, "type"));
            let key = str_at(f, "label");
            let label = normalized(key);
            let secret = on(&f["sensitive"]);
            let safe = !secret;
            match kind {
                k if (k.credentials() || k == Kind::Wireless)
                    && typ == "password"
                    && e.secret.is_empty() =>
                {
                    e.secret = value.into()
                }
                k if k.credentials()
                    && safe
                    && e.account.is_empty()
                    && (matches!(typ.as_str(), "username" | "email")
                        || matches!(label.as_str(), "username" | "email" | "用户名" | "邮箱")) =>
                {
                    e.account = value.into()
                }
                k if k.credentials() && safe && e.extra.is_empty() && typ == "url" => {
                    e.extra = value.into()
                }
                k if k.credentials()
                    && e.otp.is_empty()
                    && matches!(typ.as_str(), "totp" | "otp")
                    && totp(value, 0).is_ok() =>
                {
                    e.otp = value.into()
                }
                Kind::Card
                    if e.secret.is_empty()
                        && (typ == "ccnumber"
                            || matches!(label.as_str(), "cardnumber" | "卡号")) =>
                {
                    e.secret = value.into()
                }
                Kind::Card
                    if safe
                        && e.account.is_empty()
                        && matches!(label.as_str(), "cardholder" | "cardholdername" | "持卡人") =>
                {
                    e.account = value.into()
                }
                Kind::Card
                    if safe
                        && e.extra.is_empty()
                        && matches!(label.as_str(), "expirydate" | "expirationdate" | "有效期") =>
                {
                    e.extra = value.into()
                }
                Kind::Wireless
                    if safe
                        && e.account.is_empty()
                        && matches!(label.as_str(), "ssid" | "networkname" | "网络名称") =>
                {
                    e.account = value.into()
                }
                Kind::License | Kind::Bank | Kind::Identity
                    if e.secret.is_empty()
                        && matches!(
                            label.as_str(),
                            "licensekey"
                                | "registrationcode"
                                | "accountnumber"
                                | "passportnumber"
                                | "idnumber"
                                | "证件号码"
                                | "账户号码"
                                | "许可密钥"
                        ) =>
                {
                    e.secret = value.into()
                }
                _ => e.custom.push(CustomField {
                    name: if key.trim().is_empty() { "字段" } else { key }.into(),
                    value: value.into(),
                }),
            }
        }
    }
    e.validate()?;
    Ok(e)
}
// Borrow fields rather than retain another plaintext representation for deduplication.
fn signature(e: &Entry) -> (u8, bool, [&str; 7], &[CustomField]) {
    (
        e.kind as u8,
        e.favorite,
        [
            &e.title, &e.account, &e.secret, &e.extra, &e.otp, &e.tags, &e.notes,
        ],
        &e.custom,
    )
}
pub fn parse(bytes: &[u8], existing: &Records) -> Result<Import> {
    let v: Value = serde_json::from_slice(bytes)
        .map_err(|_| "无法读取 JSON。请选择 Enpass 导出的明文 JSON，而不是加密数据库。")?;
    let items = v
        .get("items")
        .and_then(Value::as_array)
        .ok_or("缺少 items 数组，这不是支持的 Enpass JSON 导出格式。")?;
    if items.len() > 10_000 {
        return Err("一次最多导入 10,000 个条目。");
    }
    let catalog = Catalog::read(&v)?;
    let mut trash = 0;
    let mut parsed = Vec::new();
    for item in items {
        if on(&item["trashed"]) || on(&item["deleted"]) {
            trash += 1;
            continue;
        }
        parsed.push(extract(item, &catalog)?);
    }
    let mut known: HashSet<_> = existing
        .entries
        .iter()
        .filter(|e| e.active())
        .map(signature)
        .collect();
    let mut duplicates = 0;
    let title_key = |e: &Entry| e.title.trim().to_lowercase();
    let mut counts = HashMap::new();
    let mut in_file = HashSet::new();
    for e in &parsed {
        if in_file.insert(signature(e)) {
            *counts.entry(title_key(e)).or_insert(0) += 1;
        }
    }
    let unique: Vec<_> = parsed
        .iter()
        .filter(|e| {
            if known.insert(signature(e)) {
                true
            } else {
                duplicates += 1;
                false
            }
        })
        .collect();
    let mut local = HashMap::<String, Vec<u64>>::new();
    for e in existing.entries.iter().filter(|e| e.active()) {
        local.entry(title_key(e)).or_default().push(e.id);
    }
    let mut conflicts = 0;
    let mut ambiguous = 0;
    let entries = unique
        .into_iter()
        .map(|e| {
            let key = title_key(e);
            let target = match local.get(&key).map(Vec::as_slice) {
                Some([id]) if counts[&key] == 1 => {
                    conflicts += 1;
                    Some(*id)
                }
                Some(_) => {
                    ambiguous += 1;
                    None
                }
                None => None,
            };
            (e.clone(), target)
        })
        .collect();
    let known_labels: HashSet<_> = existing.labels.iter().map(|n| n.to_lowercase()).collect();
    let labels = catalog
        .labels
        .into_iter()
        .filter(|n| !known_labels.contains(&n.to_lowercase()))
        .collect();
    Ok(Import {
        entries,
        labels,
        conflicts,
        ambiguous,
        trash,
        duplicates,
    })
}
pub fn load(path: &Path, existing: &Records) -> Result<Import> {
    const LIMIT: u64 = 16 * 1024 * 1024;
    let mut b = Zeroizing::new(Vec::new());
    let file = File::open(path).map_err(|_| "无法打开导出文件。")?;
    if !file.metadata().is_ok_and(|m| m.is_file()) {
        return Err("请选择普通 JSON 文件。");
    }
    file.take(LIMIT + 1)
        .read_to_end(&mut b)
        .map_err(|_| "读取失败，尚未导入。")?;
    if b.len() as u64 > LIMIT {
        return Err("导入文件超过 16 MiB 上限。");
    }
    parse(&b, existing)
}
