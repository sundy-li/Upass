//! Resolve inline labels and Enpass folder/tag UUID references before deduplication.
use crate::model::{Result, join_tags};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
const BAD: &str = "无法解析标签引用，尚未导入。";
#[derive(Default)]
pub struct Catalog {
    names: HashMap<String, String>,
    by_item: HashMap<String, Vec<String>>,
    pub labels: Vec<String>,
}
fn id(v: &Value) -> Option<&str> {
    v["uuid"].as_str().or_else(|| v["id"].as_str())
}
fn name(v: &Value) -> Option<&str> {
    v["title"]
        .as_str()
        .or_else(|| v["name"].as_str())
        .or_else(|| v["label"].as_str())
}
fn values(v: &Value) -> impl Iterator<Item = &Value> {
    let list = match v {
        Value::Array(a) => a.as_slice(),
        Value::Null => &[],
        _ => std::slice::from_ref(v),
    };
    list.iter()
}
impl Catalog {
    pub fn read(root: &Value) -> Result<Self> {
        let mut cat = Self::default();
        let mut labels = BTreeMap::new();
        // Enpass 6 encodes nesting via parent_uuid. A flat path keeps two identically
        // named leaves in different folders distinguishable in the Upass tag rail.
        let defs: HashMap<_, _> = values(&root["folders"])
            .filter_map(|v| id(v).map(|k| (k, v)))
            .collect();
        for key in ["folders", "tags"] {
            for def in values(&root[key]) {
                let mut parts = vec![def.as_str().or_else(|| name(def)).ok_or(BAD)?.trim()];
                if key == "folders" {
                    let mut node = def;
                    let mut seen = std::collections::HashSet::new();
                    while let Some(parent) = node["parent_uuid"]
                        .as_str()
                        .filter(|s| !s.is_empty())
                        .and_then(|k| defs.get(k))
                    {
                        let k = id(parent).ok_or(BAD)?;
                        if !seen.insert(k) || seen.len() > 64 {
                            return Err(BAD);
                        }
                        parts.push(name(parent).ok_or(BAD)?.trim());
                        node = parent;
                    }
                }
                parts.reverse();
                let path = parts.join("/");
                let n = path.as_str();
                if n.is_empty()
                    || n.contains([',', '，'])
                    || n.chars().any(char::is_control)
                    || n.chars().count() > 64
                {
                    return Err(BAD);
                }
                labels
                    .entry(n.to_lowercase())
                    .or_insert_with(|| n.to_owned());
                if let Some(k) = id(def)
                    && cat
                        .names
                        .insert(k.to_owned(), n.to_owned())
                        .is_some_and(|old| old != n)
                {
                    return Err(BAD);
                }
                for link in ["items", "item_uuids"] {
                    for item in values(&def[link]) {
                        let k = item.as_str().or_else(|| id(item)).ok_or(BAD)?;
                        cat.by_item
                            .entry(k.to_owned())
                            .or_default()
                            .push(n.to_owned());
                    }
                }
            }
        }
        cat.labels = labels.into_values().collect();
        Ok(cat)
    }
    pub fn tags(&self, item: &Value) -> Result<String> {
        let mut tags = id(item)
            .and_then(|k| self.by_item.get(k))
            .cloned()
            .unwrap_or_default();
        for key in ["tags", "folders", "tag_ids", "folder_ids"] {
            for val in values(&item[key]) {
                let n = if let Some(n) = name(val) {
                    n
                } else {
                    let k = val.as_str().or_else(|| id(val)).ok_or(BAD)?;
                    if let Some(n) = self.names.get(k) {
                        n
                    } else if key == "tags" && val.is_string() {
                        k
                    } else {
                        return Err(BAD);
                    }
                };
                tags.push(n.to_owned());
            }
        }
        Ok(join_tags(&tags.join(", ")))
    }
}
