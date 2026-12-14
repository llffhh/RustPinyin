//! Virtual-key to engine-key mapping (C-59). Portable: the caller supplies the virtual key, the modifier
//! state and the character the active layout produces (`ToUnicodeEx`), so this module has no Windows
//! dependency and its tests run on any platform.

use rpy_engine::{Key, KeyEvent};

pub const VK_BACK: u16 = 0x08;
pub const VK_TAB: u16 = 0x09;
pub const VK_RETURN: u16 = 0x0D;
pub const VK_ESCAPE: u16 = 0x1B;
pub const VK_SPACE: u16 = 0x20;
pub const VK_PRIOR: u16 = 0x21;
pub const VK_NEXT: u16 = 0x22;
pub const VK_END: u16 = 0x23;
pub const VK_HOME: u16 = 0x24;
pub const VK_LEFT: u16 = 0x25;
pub const VK_UP: u16 = 0x26;
pub const VK_RIGHT: u16 = 0x27;
pub const VK_DOWN: u16 = 0x28;
pub const VK_DELETE: u16 = 0x2E;
pub const VK_NUMPAD0: u16 = 0x60;
pub const VK_NUMPAD9: u16 = 0x69;
pub const VK_LETTER_A: u16 = 0x41;
pub const VK_LETTER_Z: u16 = 0x5A;
pub const VK_DIGIT_0: u16 = 0x30;
pub const VK_DIGIT_9: u16 = 0x39;
/// C-59: the touch keyboard sends these for page down and page up.
pub const VK_TOUCH_PAGE_DOWN: u16 = 0xF003;
pub const VK_TOUCH_PAGE_UP: u16 = 0xF004;

/// The modifier state at the time of the key event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Modifiers {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
}

/// Maps one key event to the engine's key. `printable` is the character the active layout produces for
/// the key with the current modifiers, if any. Ctrl and Alt combinations are never the IME's keys—except
/// Ctrl+Delete (C-15, forget highlighted learned candidate)—so they map to `None` and reach the application.
pub fn key_event(vk: u16, mods: Modifiers, printable: Option<char>) -> Option<KeyEvent> {
    if mods.alt {
        return None;
    }
    if mods.ctrl {
        if vk == VK_DELETE {
            return Some(KeyEvent {
                key: Key::Delete,
                shift: mods.shift,
                ctrl: true,
                alt: false,
            });
        }
        return None;
    }
    let key = match vk {
        VK_LETTER_A..=VK_LETTER_Z => {
            let base = (vk - VK_LETTER_A) as u8 + b'a';
            Key::Letter(char::from(base))
        }
        VK_NUMPAD0..=VK_NUMPAD9 => Key::Digit((vk - VK_NUMPAD0) as u8),
        VK_DIGIT_0..=VK_DIGIT_9 if !mods.shift => Key::Digit((vk - VK_DIGIT_0) as u8),
        VK_SPACE => Key::Space,
        VK_RETURN => Key::Enter,
        VK_ESCAPE => Key::Escape,
        VK_BACK => Key::Backspace,
        VK_DELETE => Key::Delete,
        VK_TAB => Key::Tab,
        VK_LEFT => Key::Left,
        VK_RIGHT => Key::Right,
        VK_UP => Key::Up,
        VK_DOWN => Key::Down,
        VK_PRIOR | VK_TOUCH_PAGE_UP => Key::PageUp,
        VK_NEXT | VK_TOUCH_PAGE_DOWN => Key::PageDown,
        VK_HOME => Key::Home,
        VK_END => Key::End,
        _ => match printable {
            Some(c) if !c.is_control() && c != ' ' => Key::Punct(c),
            _ => return None,
        },
    };
    Some(KeyEvent {
        key,
        shift: mods.shift,
        ctrl: false,
        alt: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain() -> Modifiers {
        Modifiers::default()
    }

    fn shifted() -> Modifiers {
        Modifiers {
            shift: true,
            ..Modifiers::default()
        }
    }

    #[test]
    fn letters_map_to_lowercase_with_shift_flag() {
        let e = key_event(0x41, shifted(), Some('A')).unwrap();
        assert_eq!(e.key, Key::Letter('a'));
        assert!(e.shift);
        let e = key_event(0x5A, plain(), Some('z')).unwrap();
        assert_eq!(e.key, Key::Letter('z'));
        assert!(!e.shift);
    }

    #[test]
    fn digits_are_candidate_keys_without_shift() {
        assert_eq!(
            key_event(0x33, plain(), Some('3')).unwrap().key,
            Key::Digit(3)
        );
        assert_eq!(key_event(0x60, plain(), None).unwrap().key, Key::Digit(0));
        assert_eq!(key_event(0x69, plain(), None).unwrap().key, Key::Digit(9));
    }

    #[test]
    fn shifted_digit_is_punctuation_from_the_layout() {
        assert_eq!(
            key_event(0x31, shifted(), Some('!')).unwrap().key,
            Key::Punct('!')
        );
    }

    #[test]
    fn oem_keys_use_the_layout_character() {
        assert_eq!(
            key_event(0xBC, plain(), Some(',')).unwrap().key,
            Key::Punct(',')
        );
        assert_eq!(
            key_event(0xBE, shifted(), Some('>')).unwrap().key,
            Key::Punct('>')
        );
    }

    #[test]
    fn editing_and_navigation_keys() {
        assert_eq!(
            key_event(VK_SPACE, plain(), Some(' ')).unwrap().key,
            Key::Space
        );
        assert_eq!(key_event(VK_RETURN, plain(), None).unwrap().key, Key::Enter);
        assert_eq!(
            key_event(VK_ESCAPE, plain(), None).unwrap().key,
            Key::Escape
        );
        assert_eq!(
            key_event(VK_BACK, plain(), None).unwrap().key,
            Key::Backspace
        );
        assert_eq!(
            key_event(VK_DELETE, plain(), None).unwrap().key,
            Key::Delete
        );
        assert_eq!(key_event(VK_TAB, plain(), None).unwrap().key, Key::Tab);
        assert_eq!(key_event(VK_LEFT, plain(), None).unwrap().key, Key::Left);
        assert_eq!(key_event(VK_HOME, plain(), None).unwrap().key, Key::Home);
        assert_eq!(key_event(VK_END, plain(), None).unwrap().key, Key::End);
    }

    #[test]
    fn touch_keyboard_page_keys() {
        assert_eq!(
            key_event(VK_TOUCH_PAGE_DOWN, plain(), None).unwrap().key,
            Key::PageDown
        );
        assert_eq!(
            key_event(VK_TOUCH_PAGE_UP, plain(), None).unwrap().key,
            Key::PageUp
        );
        assert_eq!(key_event(VK_PRIOR, plain(), None).unwrap().key, Key::PageUp);
        assert_eq!(
            key_event(VK_NEXT, plain(), None).unwrap().key,
            Key::PageDown
        );
    }

    #[test]
    fn control_and_alt_combinations_are_never_ime_keys() {
        let ctrl = Modifiers {
            ctrl: true,
            ..Modifiers::default()
        };
        let alt = Modifiers {
            alt: true,
            ..Modifiers::default()
        };
        assert!(key_event(0x41, ctrl, Some('a')).is_none());
        assert!(key_event(0x41, alt, Some('a')).is_none());
        let forget =
            key_event(VK_DELETE, ctrl, None).expect("Ctrl+Delete maps to Delete with ctrl");
        assert_eq!(forget.key, Key::Delete);
        assert!(forget.ctrl && !forget.alt);
        assert!(
            key_event(
                VK_DELETE,
                Modifiers {
                    ctrl: true,
                    alt: true,
                    shift: false
                },
                None
            )
            .is_none()
        );
    }

    #[test]
    fn unmapped_keys_are_none() {
        assert!(
            key_event(0x70, plain(), None).is_none(),
            "F1 is not an IME key"
        );
        assert!(
            key_event(0x10, shifted(), None).is_none(),
            "Shift itself is not an IME key"
        );
        assert!(
            key_event(0xBC, plain(), None).is_none(),
            "no layout character"
        );
    }
}
