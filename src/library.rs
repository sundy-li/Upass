//! Only vault labels (directory names) are public. Entries never leave the envelope.
use crate::{model::Result, vault};
use std::{
    fs,
    path::{Path, PathBuf},
};
pub const PERSONAL: &str = "私人保管库";
/// Localize only the built-in vault identifier, not user-defined names or paths.
pub fn display_name(name: &str) -> String {
    crate::preferences::current()
        .vault_aliases
        .get(name)
        .cloned()
        .unwrap_or_else(|| {
            if name == PERSONAL {
                crate::i18n::tr(PERSONAL).to_owned()
            } else {
                name.to_owned()
            }
        })
}
pub fn validate(name: &str) -> Result<()> {
    #[cfg(windows)]
    if matches!(
        name.to_ascii_uppercase().as_str(),
        "CON" | "PRN" | "AUX" | "NUL"
    ) || ["COM", "LPT"].iter().any(|prefix| {
        name.to_ascii_uppercase()
            .strip_prefix(prefix)
            .is_some_and(|s| {
                matches!(
                    s,
                    "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                )
            })
    }) {
        return Err("此名称为系统保留名称。");
    }
    if name.is_empty()
        || name.chars().count() > 32
        || !name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'))
        || name.trim() != name
    {
        return Err("名称限 1–32 个字，可使用文字、数字、空格、短横线和下划线。");
    }
    Ok(())
}
pub fn path(root: &Path, name: &str) -> Result<PathBuf> {
    if name == PERSONAL {
        return Ok(root.to_owned());
    }
    validate(name)?;
    let libs = root.join("vaults");
    let dir = libs.join(name);
    for d in [&libs, &dir] {
        if d.symlink_metadata().is_ok_and(|m| m.is_symlink()) {
            return Err("不支持符号链接保管库目录。");
        }
    }
    Ok(dir)
}
pub fn names(root: &Path) -> Vec<String> {
    let mut v = vec![];
    if let Ok(list) = fs::read_dir(root.join("vaults")) {
        for e in list.flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            if n != PERSONAL
                && validate(&n).is_ok()
                && e.file_type().is_ok_and(|t| t.is_dir())
                && vault::exists(&e.path())
            {
                v.push(n);
            }
        }
    }
    v.sort();
    v.insert(0, PERSONAL.into());
    v
}
