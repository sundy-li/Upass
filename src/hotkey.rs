//! Machine-local Quick Access binding. Only validated chords reach the desktop backend.
use nsh_core::desktop::{Key, Shortcut};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hotkey {
    Off,
    Keys(Shortcut),
}
impl Hotkey {
    pub const DEFAULT: Self = Self::Keys(Shortcut {
        ctrl: true,
        alt: true,
        ..Shortcut::key(Key::Space)
    });
    #[cfg(any(test, target_os = "macos"))]
    pub const SHIFT_CMD_SPACE: Self = Self::Keys(Shortcut {
        shift: true,
        meta: true,
        ..Shortcut::key(Key::Space)
    });
    pub fn parse(input: &str) -> Option<Self> {
        let s = Shortcut::parse(input.trim(), true).ok()?;
        if [s.ctrl, s.alt, s.shift, s.meta]
            .into_iter()
            .filter(|&on| on)
            .count()
            < 2
            || !matches!(s.key, Key::Space)
                && !matches!(s.key,Key::Char(c) if c.is_ascii_alphanumeric())
        {
            return None;
        }
        Some(Self::Keys(s))
    }
    pub fn binding(self) -> Option<String> {
        let Self::Keys(s) = self else { return None };
        let mut out = String::new();
        for (enabled, name) in [
            (s.ctrl, "ctrl+"),
            (s.alt, "alt+"),
            (s.shift, "shift+"),
            (s.meta, "cmd+"),
        ] {
            if enabled {
                out.push_str(name)
            }
        }
        out.push_str(&s.key.label().to_ascii_lowercase());
        Some(out)
    }
    pub fn label(self) -> String {
        let Self::Keys(s) = self else {
            return crate::i18n::tr("关闭快捷键").into();
        };
        let mut out = String::new();
        for (enabled, name) in [(s.ctrl, '⌃'), (s.alt, '⌥'), (s.shift, '⇧'), (s.meta, '⌘')]
        {
            if enabled {
                out.push(name)
            }
        }
        if s.key == Key::Space {
            out.push_str(crate::i18n::tr("空格"));
        } else {
            out.push_str(&s.key.label());
        }
        out
    }
}
impl Default for Hotkey {
    fn default() -> Self {
        Self::DEFAULT
    }
}
impl Serialize for Hotkey {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.binding().as_deref().unwrap_or("off"))
    }
}
impl<'de> Deserialize<'de> for Hotkey {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = serde_json::Value::deserialize(d)?;
        Ok(match v.as_str() {
            Some("off") => Self::Off,
            Some(text) => Self::parse(text).unwrap_or_default(),
            None => Self::default(),
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn accepted_chords_round_trip_and_invalid_text_never_registers() {
        assert_eq!(
            Hotkey::parse("Shift+Command+Space"),
            Some(Hotkey::SHIFT_CMD_SPACE)
        );
        for raw in ["Shift+Command+Space", "ctrl+option+K", "cmd+shift+9"] {
            let h = Hotkey::parse(raw).unwrap();
            assert_eq!(Hotkey::parse(&h.binding().unwrap()), Some(h));
        }
        for raw in ["K", "cmd+q", "shift+shift+k", "cmd+alt+tab", "cmd+ctrl+"] {
            assert!(Hotkey::parse(raw).is_none(), "{raw}");
        }
    }
}
