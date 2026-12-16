//! Machine-local presentation preferences, independent of vault keys and records.
use nsh_core::prelude::*;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Write},
    path::Path,
};

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    #[default]
    System,
    Light,
    Dark,
}
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Light {
    #[default]
    Upass,
    GitHub,
    Solarized,
}
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Dark {
    #[default]
    Upass,
    Dracula,
    Nord,
}
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Language {
    System,
    #[default]
    Chinese,
    English,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AutoLock {
    Minutes(std::num::NonZeroU32),
    UntilQuit,
}
impl Default for AutoLock {
    fn default() -> Self {
        Self::Minutes(std::num::NonZeroU32::new(5).unwrap())
    }
}
impl AutoLock {
    pub fn seconds(self) -> u64 {
        match self {
            Self::Minutes(n) => u64::from(n.get()) * 60,
            Self::UntilQuit => 0,
        }
    }
}
#[derive(Default, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub last_vault: String,
    pub disable_recent: bool,
    pub vault_aliases: std::collections::BTreeMap<String, String>,
    pub auto_lock: AutoLock,
    pub mode: Mode,
    pub light: Light,
    pub dark: Dark,
    pub language: Language,
    pub hotkey: crate::hotkey::Hotkey,
    #[serde(default)]
    pub ssh_agent: bool,
    pub ssh_signing: SshSigning,
    pub ssh_public_email: String,
}
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SshSigning {
    #[default]
    TouchIdDirect,
    Manual,
}
/// Optional, single-token OpenSSH public-key comment. Never emit control characters.
#[cfg(any(test, target_os = "macos"))]
pub fn ssh_email(input: &str) -> Option<&str> {
    if input.chars().any(char::is_control) {
        return None;
    }
    let s = input.trim();
    if s.is_empty() {
        return Some("");
    }
    let (local, domain) = s.split_once('@')?;
    (s.len() <= 254
        && !local.is_empty()
        && !domain.is_empty()
        && !domain.contains('@')
        && s.is_ascii()
        && !s.bytes().any(|c| c.is_ascii_whitespace())
        && domain.split('.').all(|part| {
            !part.is_empty()
                && !part.starts_with('-')
                && !part.ends_with('-')
                && part.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
        })
        && local
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b".!#$%&'*+-/=?^_`{|}~".contains(&c)))
    .then_some(s)
}
impl Prefs {
    pub fn load(root: &Path) -> Self {
        fs::read(root.join("preferences.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }
    pub fn save(&self, root: &Path) -> io::Result<()> {
        crate::private_fs::dir().recursive(true).create(root)?;
        let mut file = tempfile::NamedTempFile::new_in(root)?;
        file.write_all(&serde_json::to_vec_pretty(self)?)?;
        file.as_file().sync_all()?;
        file.persist(root.join("preferences.json"))?;
        Ok(())
    }
    pub fn appearance(self) -> Appearance {
        match self.mode {
            Mode::System => Appearance::System,
            Mode::Light => Appearance::Light,
            Mode::Dark => Appearance::Dark,
        }
    }
}
pub fn current() -> Prefs {
    use_context::<Signal<Prefs>>()
        .map(|s| s.get_untracked())
        .unwrap_or_default()
}
pub fn english() -> bool {
    match current().language {
        Language::English => true,
        Language::Chinese => false,
        Language::System => locale_settings()
            .languages
            .as_slice()
            .iter()
            .find_map(|l| match l.as_str().split('-').next() {
                Some("zh") => Some(false),
                Some("en") => Some(true),
                _ => None,
            })
            .unwrap_or(true),
    }
}

// Semantic roles in the same order for every palette. Palettes are local; no theme code runs.
#[derive(Clone, Copy)]
pub enum Tone {
    Paper,
    Card,
    Ink,
    Muted,
    Line,
    Accent,
    OnAccent,
    Wash,
    Rail,
    RailSelection,
    RailText,
    RailSecondary,
    RailHighlight,
    Alert,
}
type Palette = [u32; 14];
const FOREST_LIGHT: Palette = [
    0xf7f7f1, 0xffffff, 0x162e29, 0x576962, 0xd5ded4, 0x16634e, 0xffffff, 0xe1eee2, 0x103c32,
    0x285346, 0xf8f6dc, 0xb8d0b4, 0xf5c575, 0x9b422e,
];
const FOREST_DARK: Palette = [
    0x18211f, 0x212d29, 0xf2f4e9, 0xb2c2b7, 0x43544b, 0x99dfb5, 0x102d22, 0x2b473b, 0x0d3029,
    0x285346, 0xf8f6dc, 0xb8d0b4, 0xf5c575, 0xffad91,
];
const GITHUB: Palette = [
    0xf6f8fa, 0xffffff, 0x1f2328, 0x59636e, 0xd1d9e0, 0x0969da, 0xffffff, 0xddf4ff, 0x24292f,
    0x394554, 0xffffff, 0xc9d1d9, 0x79c0ff, 0xb42326,
];
const SOLARIZED: Palette = [
    0xfdf6e3, 0xfffbed, 0x294951, 0x526569, 0xdcd5bf, 0x086b83, 0xffffff, 0xeee8d5, 0x002b36,
    0x164553, 0xfdf6e3, 0xc6d5d4, 0xf1c35a, 0xa33929,
];
const DRACULA: Palette = [
    0x282a36, 0x303341, 0xf8f8f2, 0xc4c6dc, 0x55586e, 0xbd93f9, 0x21152f, 0x444056, 0x20212b,
    0x454158, 0xf8f8f2, 0xcecaea, 0xffb1df, 0xff9393,
];
const NORD: Palette = [
    0x2e3440, 0x3b4252, 0xeceff4, 0xd8dee9, 0x596578, 0x88c0d0, 0x202d36, 0x434c5e, 0x242a34,
    0x434c5e, 0xeceff4, 0xd8dee9, 0xebcb8b, 0xf1a0a4,
];
impl From<Tone> for AdaptiveColor {
    fn from(t: Tone) -> Self {
        let p = current();
        let l = match p.light {
            Light::Upass => FOREST_LIGHT,
            Light::GitHub => GITHUB,
            Light::Solarized => SOLARIZED,
        };
        let d = match p.dark {
            Dark::Upass => FOREST_DARK,
            Dark::Dracula => DRACULA,
            Dark::Nord => NORD,
        };
        AdaptiveColor::rgb(l[t as usize], d[t as usize])
    }
}
nsh_core::static_reactive!(AdaptiveColor: Tone);
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn prefs_survive_restart_and_invalid_files_fall_back() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let p = Prefs {
            vault_aliases: [("Original".to_owned(), "本机显示".to_owned())].into(),
            mode: Mode::Dark,
            dark: Dark::Nord,
            auto_lock: AutoLock::UntilQuit,
            language: Language::English,
            hotkey: crate::hotkey::Hotkey::Off,
            ssh_public_email: "test+ssh@example.net".into(),
            ssh_signing: SshSigning::Manual,
            ..Prefs::default()
        };
        p.save(dir).unwrap();
        assert_eq!(Prefs::load(dir), p);
        for json in [r#"{"mode":"dark"}"#, r#"{"mode":"dark","hotkey":"cmd+q"}"#] {
            fs::write(dir.join("preferences.json"), json).unwrap();
            let p = Prefs::load(dir);
            assert_eq!(p.auto_lock.seconds(), 300);
            assert_eq!(p.ssh_signing, SshSigning::TouchIdDirect);
            assert_eq!(p.mode, Mode::Dark);
            assert_eq!(p.hotkey, crate::hotkey::Hotkey::DEFAULT);
        }
        fs::write(dir.join("preferences.json"), "not JSON").unwrap();
        assert_eq!(Prefs::load(dir), Prefs::default());
    }
}
