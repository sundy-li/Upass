//! Bounded in-memory 1PUX v3 reader. ZIP member names are never filesystem paths.
use crate::model::{
    Attachment, CustomField, Entry, Kind, OldPassword, Records, Result, join_tags, totp,
};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    fs::File,
    io::{Read, Seek},
    path::Path,
};
use zeroize::Zeroizing;
use zip::ZipArchive;
const INVALID: &str = "无法读取此 1PUX 文件（需要未加密的 v3 ZIP）。";
const LIMIT: &str = "1PUX 超出安全读取上限，请按库分批迁移。";
pub struct Batch {
    pub name: String,
    pub rows: Vec<Row>,
}
pub struct Row {
    pub title: String,
    pub issues: Vec<String>,
    entry: Option<Entry>,
}
impl Row {
    pub fn status(&self, r: &Records) -> usize {
        match &self.entry {
            None => 3,
            Some(e) if r.get(e.id).is_some() => 2,
            Some(_) if !self.issues.is_empty() => 1,
            _ => 0,
        }
    }
}
impl Batch {
    pub fn counts(&self, r: &Records) -> [usize; 4] {
        let mut n = [0; 4];
        for row in &self.rows {
            n[row.status(r)] += 1;
        }
        n
    }
    pub fn apply(&self, r: &mut Records) -> Result<()> {
        for row in &self.rows {
            if let Some(e) = &row.entry
                && r.get(e.id).is_none()
            {
                r.put(e.clone())?;
            }
        }
        Ok(())
    }
}
fn string<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or("")
}
fn arr(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or(&[])
}
fn member<R: Read + Seek>(
    z: &mut ZipArchive<R>,
    name: &str,
    limit: u64,
) -> Result<Zeroizing<Vec<u8>>> {
    let f = z.by_name(name).map_err(|_| INVALID)?;
    if f.size() > limit {
        return Err(LIMIT);
    }
    let mut v = Zeroizing::new(vec![]);
    f.take(limit + 1).read_to_end(&mut v).map_err(|_| INVALID)?;
    if v.len() as u64 > limit {
        return Err(LIMIT);
    }
    Ok(v)
}
pub fn load(path: &Path) -> Result<Vec<Batch>> {
    let f = File::open(path).map_err(|_| INVALID)?;
    if !f
        .metadata()
        .is_ok_and(|m| m.is_file() && m.len() <= 64 << 20)
    {
        return Err(LIMIT);
    }
    parse(f)
}
pub(crate) fn parse<R: Read + Seek>(input: R) -> Result<Vec<Batch>> {
    let mut zip = ZipArchive::new(input).map_err(|_| INVALID)?;
    if zip.len() > 20000 {
        return Err(LIMIT);
    }
    let attr: Value = serde_json::from_slice(&member(&mut zip, "export.attributes", 1 << 16)?)
        .map_err(|_| INVALID)?;
    if attr["version"].as_u64() != Some(3) {
        return Err(INVALID);
    }
    let doc: Value =
        serde_json::from_slice(&member(&mut zip, "export.data", 16 << 20)?).map_err(|_| INVALID)?;
    let mut files = HashMap::<String, Option<String>>::new();
    for path in zip.file_names() {
        let path = path.map_err(|_| INVALID)?;
        if let Some((id, _)) = path
            .strip_prefix("files/")
            .and_then(|s| s.split_once("___"))
        {
            files
                .entry(id.to_owned())
                .and_modify(|v| *v = None)
                .or_insert(Some(path.to_string()));
        }
    }
    let mut batches = vec![];
    let mut ids = HashSet::new();
    let mut total = 0;
    let mut budget = 32 << 20;
    for a in doc["accounts"].as_array().ok_or(INVALID)? {
        for v in a["vaults"].as_array().ok_or(INVALID)? {
            if batches.len() >= 256 {
                return Err(LIMIT);
            }
            let items = v["items"].as_array().ok_or(INVALID)?;
            total += items.len();
            if total > 10000 {
                return Err(LIMIT);
            }
            let mut rows = vec![];
            for i in items {
                let o = &i["overview"];
                let d = &i["details"];
                let title = string(o, "title");
                if !d["password"].is_null() && !d["password"].is_string()
                    || !o.is_object()
                    || !d.is_object()
                    || [
                        &d["loginFields"],
                        &d["sections"],
                        &d["passwordHistory"],
                        &o["tags"],
                        &o["urls"],
                    ]
                    .iter()
                    .any(|v| !v.is_null() && !v.is_array())
                {
                    rows.push(Row {
                        title: title.into(),
                        issues: vec!["不支持的条目结构".into()],
                        entry: None,
                    });
                    continue;
                }
                if arr(&d["loginFields"])
                    .iter()
                    .any(|f| !f["value"].is_string())
                    || arr(&o["urls"]).iter().any(|u| !u["url"].is_string())
                    || arr(&o["tags"]).iter().any(|t| !t.is_string())
                    || arr(&d["sections"]).iter().any(|s| !s["fields"].is_array())
                    || arr(&d["passwordHistory"])
                        .iter()
                        .any(|p| !p["value"].is_string())
                    || (!d["notesPlain"].is_null() && !d["notesPlain"].is_string())
                {
                    rows.push(Row {
                        title: title.into(),
                        issues: vec!["不支持的条目结构".into()],
                        entry: None,
                    });
                    continue;
                }
                let category = string(i, "categoryUuid");
                let mut issues = vec![];
                let kind = match category {
                    "001" | "005" => Kind::Login,
                    "002" => Kind::Card,
                    "003" | "006" => Kind::Note,
                    "004" => Kind::Identity,
                    _ => {
                        issues.push("未映射类别 → 安全笔记".into());
                        Kind::Note
                    }
                };
                if let Some(map) = o.as_object() {
                    for key in map.keys() {
                        if !matches!(
                            key.as_str(),
                            "title" | "subtitle" | "url" | "urls" | "tags" | "ps" | "pbe" | "pgrng"
                        ) && !o[key].is_null()
                        {
                            issues.push(format!("未迁移摘要字段：{key}"));
                        }
                    }
                }
                let mut e = Entry::blank(kind);
                let names = [
                    string(&a["attrs"], "uuid"),
                    string(&v["attrs"], "uuid"),
                    string(i, "uuid"),
                ];
                if names.contains(&"") {
                    rows.push(Row {
                        title: title.into(),
                        issues: vec!["缺少来源标识".into()],
                        entry: None,
                    });
                    continue;
                }
                let mut hash = Sha256::new();
                hash.update(b"upass/1pux/v1");
                for s in names {
                    hash.update((s.len() as u64).to_be_bytes());
                    hash.update(s.as_bytes());
                }
                e.id = u64::from_be_bytes(hash.finalize()[..8].try_into().unwrap());
                if !ids.insert(e.id) {
                    return Err("1PUX 内来源标识重复，请核对原库。");
                }
                e.title = title.into();
                e.archived = string(i, "state") == "archived";
                e.trashed = i["trashed"].as_bool() == Some(true)
                    || matches!(string(i, "state"), "trashed" | "deleted");
                e.favorite = i["favIndex"].as_u64().unwrap_or(0) > 0;
                e.notes = string(d, "notesPlain").into();
                let tags = arr(&o["tags"])
                    .iter()
                    .filter_map(Value::as_str)
                    .collect::<Vec<_>>();
                if tags.iter().any(|t| t.contains([',', '，'])) {
                    issues.push("含逗号的标签将拆分".into());
                }
                e.tags = join_tags(&tags.join(","));
                if !matches!(
                    string(i, "state"),
                    "" | "active" | "archived" | "trashed" | "deleted"
                ) {
                    rows.push(Row {
                        title: title.into(),
                        issues: vec!["未知条目状态".into()],
                        entry: None,
                    });
                    continue;
                }
                for f in arr(&d["loginFields"]) {
                    let value = string(f, "value");
                    if value.is_empty() {
                        continue;
                    }
                    match string(f, "designation") {
                        "username" if kind.credentials() && e.account.is_empty() => {
                            e.account = value.into()
                        }
                        "password" if kind.credentials() && e.secret.is_empty() => {
                            e.secret = value.into()
                        }
                        _ => add(&mut e, string(f, "name"), value),
                    }
                }
                if let Some(s) = d["password"].as_str().filter(|s| !s.is_empty()) {
                    if e.secret.is_empty() && kind.credentials() {
                        e.secret = s.into();
                    } else if e.secret != s {
                        add(&mut e, "Password", s);
                        issues.push("其他密码 → 保密字段".into());
                    }
                }
                let mut urls = HashSet::new();
                for url in std::iter::once(string(o, "url"))
                    .chain(arr(&o["urls"]).iter().map(|u| string(u, "url")))
                {
                    if url.is_empty() || !urls.insert(url) {
                        continue;
                    }
                    if kind.credentials() && e.extra.is_empty() {
                        e.extra = url.into()
                    } else {
                        add(&mut e, "URL", url);
                        issues.push("附加网址 → 保密字段".into());
                    }
                }
                let mut refs = vec![];
                if !d["documentAttributes"].is_null() {
                    refs.push(&d["documentAttributes"])
                }
                for sec in arr(&d["sections"]) {
                    for f in arr(&sec["fields"]) {
                        let name = [string(sec, "title"), string(f, "title")]
                            .into_iter()
                            .filter(|s| !s.is_empty())
                            .collect::<Vec<_>>()
                            .join(" / ");
                        if let Some(map) = f["value"].as_object() {
                            for (t, val) in map {
                                if val.is_null() {
                                    continue;
                                }
                                if t == "file" || t == "document" {
                                    refs.push(val);
                                    continue;
                                }
                                if t.to_lowercase().contains("passkey")
                                    || t.to_lowercase().contains("webauthn")
                                {
                                    issues.push("Passkey 不可迁移".into());
                                    continue;
                                }
                                if let Some(s) = val.as_str() {
                                    if e.secret.is_empty()
                                        && (kind == Kind::Card && t == "creditCardNumber"
                                            || category == "005"
                                                && t == "concealed"
                                                && string(f, "id") == "password")
                                    {
                                        e.secret = s.into();
                                    } else if t == "totp" && e.otp.is_empty() && totp(s, 0).is_ok()
                                    {
                                        e.otp = s.into()
                                    } else {
                                        add(&mut e, &name, s);
                                        if t == "totp" {
                                            issues.push("验证码仅保留原值".into())
                                        } else if !matches!(t.as_str(), "string" | "concealed") {
                                            issues.push(format!("{name} → 保密文本"));
                                        }
                                    }
                                } else {
                                    add(&mut e, &name, &val.to_string());
                                    issues.push(format!("{name} → JSON 文本"));
                                }
                            }
                        } else if !f["value"].is_null() {
                            issues.push(format!("未映射字段：{name}"));
                        }
                    }
                }
                if let Some(obj) = d.as_object() {
                    for key in obj.keys() {
                        if !matches!(
                            key.as_str(),
                            "documentAttributes"
                                | "password"
                                | "loginFields"
                                | "notesPlain"
                                | "sections"
                                | "passwordHistory"
                        ) && !d[key].is_null()
                        {
                            issues.push(format!("未迁移：{key}"));
                        }
                    }
                }
                if !i["file"].is_null() {
                    refs.push(i["file"].get("attrs").unwrap_or(&i["file"]));
                }
                for f in refs {
                    let name = string(f, "fileName");
                    let source = files.get(string(f, "documentId")).and_then(Option::as_ref);
                    if !crate::transfer::safe_name(name)
                        || source.is_none()
                        || e.attachments.len() >= 4
                    {
                        issues.push(format!("附件缺失、名称无效或超出数量限制：{name}"));
                        continue;
                    }
                    let Some(path) = source else {
                        continue;
                    };
                    match member(&mut zip, path, 1 << 20) {
                        Ok(bytes) => {
                            if f["decryptedSize"]
                                .as_u64()
                                .is_some_and(|n| n != bytes.len() as u64)
                            {
                                issues.push(format!("附件长度不符：{name}"));
                                continue;
                            }
                            if bytes.len() > budget {
                                return Err(LIMIT);
                            }
                            budget -= bytes.len();
                            e.attachments.push(Attachment {
                                name: name.into(),
                                encoded: data_encoding::BASE64.encode(&bytes),
                            })
                        }
                        Err(_) => issues.push(format!("附件超出 1 MiB 或不可读：{name}")),
                    }
                }
                let mut hist: Vec<_> = arr(&d["passwordHistory"])
                    .iter()
                    .map(|p| OldPassword {
                        value: string(p, "value").into(),
                        replaced: p["time"].as_i64().unwrap_or(0),
                    })
                    .collect();
                hist.sort_by_key(|p| std::cmp::Reverse(p.replaced));
                if hist.len() > 5 {
                    issues.push("旧密码仅保留最近 5 次".into());
                    hist.truncate(5)
                }
                e.history = hist;
                issues.sort();
                issues.dedup();
                let entry = match e.validate() {
                    Ok(()) => Some(e),
                    Err(m) => {
                        issues.push(m.into());
                        None
                    }
                };
                rows.push(Row {
                    title: title.into(),
                    issues,
                    entry,
                });
            }
            batches.push(Batch {
                name: format!(
                    "{} / {}",
                    string(&a["attrs"], "accountName"),
                    string(&v["attrs"], "name")
                ),
                rows,
            });
        }
    }
    if batches.is_empty() {
        return Err(INVALID);
    }
    Ok(batches)
}
fn add(e: &mut Entry, name: &str, value: &str) {
    if !value.is_empty() {
        e.custom.push(CustomField {
            name: if name.trim().is_empty() {
                "Field"
            } else {
                name
            }
            .into(),
            value: value.into(),
        });
    }
}
#[cfg(test)]
#[path = "onepux_tests.rs"]
mod tests;
