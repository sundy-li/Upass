//! The handle owns one temporary AppKit monitor; dropping it disarms capture immediately.
use crate::hotkey::Hotkey;
use nsh_core::desktop::{Key, Shortcut};
use std::ffi::c_void;
unsafe extern "C" {
    fn up_recorder_begin() -> *mut c_void;
    fn up_recorder_result(handle: *mut c_void) -> i32;
    fn up_recorder_end(handle: *mut c_void);
}
pub struct Recorder(*mut c_void);
impl Recorder {
    pub fn new() -> Self {
        Self(unsafe { up_recorder_begin() })
    }
    pub fn poll(&self) -> Capture {
        decode(unsafe { up_recorder_result(self.0) })
    }
}
impl Drop for Recorder {
    fn drop(&mut self) {
        unsafe { up_recorder_end(self.0) }
    }
}
pub enum Capture {
    Waiting,
    Cancel,
    Invalid,
    Done(Hotkey),
}
fn decode(n: i32) -> Capture {
    match n {
        0 => Capture::Waiting,
        -1 => Capture::Cancel,
        1..=4095 => {
            let mods = n >> 8;
            let c = (n as u8) as char;
            let key = if c == ' ' {
                Key::Space
            } else if c.is_ascii_alphanumeric() {
                Key::Char(c.to_ascii_lowercase())
            } else {
                return Capture::Invalid;
            };
            let s = Shortcut {
                key,
                ctrl: mods & 1 != 0,
                alt: mods & 2 != 0,
                shift: mods & 4 != 0,
                meta: mods & 8 != 0,
            };
            if mods.count_ones() >= 2 {
                Capture::Done(Hotkey::Keys(s))
            } else {
                Capture::Invalid
            }
        }
        _ => Capture::Invalid,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn decode_recorded_chord() {
        for (n, text) in [
            (0x0c6b, "shift+cmd+k"),
            (0x0320, "ctrl+alt+space"),
            (0x0f31, "ctrl+alt+shift+cmd+1"),
        ] {
            assert!(matches!(decode(n),Capture::Done(h) if h.binding().as_deref()==Some(text)));
        }
        assert!(matches!(decode(0x086b), Capture::Invalid));
        assert!(matches!(decode(-1), Capture::Cancel));
    }
}
