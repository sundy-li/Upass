//! Import the items/fields subset of an Enpass 6 plaintext JSON export.
//! A preview owns the parsed entries, so confirmation cannot read a different file.
use crate::model::{CustomField, Entry, Kind, Records, Result, totp};
use serde_json::Value;
use std::{collections::HashSet, fs::File, io::Read, path::Path};
use zeroize::Zeroizing;

pub struct Import {
    entries: Vec<Entry>,
    pub trash: usize,
    pub duplicates: usize,
}
impl Import {
    pub fn len(&self) -> usize {
        self.entries.len()
    }
    pub fn apply(&self, doc: &mut Records) -> Result<()> {
        for e in &self.entries {
            doc.put(e.clone())?;
        }
        Ok(())
    }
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
fn extract(v: &Value) -> Result<Entry> {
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
    let kind = if cat.contains("credit") || cat.contains("card") || template.contains("creditcard")
    {
        Kind::Card
    } else if cat.contains("login") || template.contains("login") || has_login {
        Kind::Login
    } else {
        Kind::Note
    };
    let mut e = Entry::blank(kind);
    e.title = str_at(v, "title").trim().to_string();
    if e.title.is_empty() {
        return Err("有条目缺少名称，尚未导入。请检查导出文件。");
    }
    e.favorite = on(&v["favorite"]);
    e.notes = str_at(v, "note").to_owned();
    if let Some(tags) = v["tags"].as_array() {
        e.tags = tags
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join(", ");
    }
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
                Kind::Login if typ == "password" && e.secret.is_empty() => e.secret = value.into(),
                Kind::Login
                    if safe
                        && e.account.is_empty()
                        && (matches!(typ.as_str(), "username" | "email")
                            || matches!(
                                label.as_str(),
                                "username" | "email" | "用户名" | "邮箱"
                            )) =>
                {
                    e.account = value.into()
                }
                Kind::Login if safe && e.extra.is_empty() && typ == "url" => e.extra = value.into(),
                Kind::Login
                    if e.otp.is_empty()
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
fn signature(e: &Entry) -> (u8, [&str; 7], &[CustomField]) {
    (
        e.kind as u8,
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
    let mut trash = 0;
    let mut parsed = Vec::new();
    for item in items {
        if on(&item["trashed"]) || on(&item["deleted"]) {
            trash += 1;
            continue;
        }
        parsed.push(extract(item)?);
    }
    let mut known: HashSet<_> = existing
        .entries
        .iter()
        .filter(|e| !e.trashed)
        .map(signature)
        .collect();
    let mut duplicates = 0;
    let entries = parsed
        .iter()
        .filter(|e| {
            if known.insert(signature(e)) {
                true
            } else {
                duplicates += 1;
                false
            }
        })
        .cloned()
        .collect();
    Ok(Import {
        entries,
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
