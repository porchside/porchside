//! What keys are called. Everyone who shows a screen names them the way browsers
//! do: `code` is the place on the keyboard, and `key` is what it types.

use ironrdp::input::Scancode;

/// The numbers that Windows gives to the places on a keyboard. The ones above
/// 0xe000 were added later and are sent in a slightly different way.
pub fn scancode(code: &str) -> Option<Scancode> {
    const LETTERS: [u8; 26] = [
        0x1e, 0x30, 0x2e, 0x20, 0x12, 0x21, 0x22, 0x23, 0x17, 0x24, 0x25, 0x26, 0x32, 0x31, 0x18,
        0x19, 0x10, 0x13, 0x1f, 0x14, 0x16, 0x2f, 0x11, 0x2d, 0x15, 0x2c,
    ];
    let one = |text: &str| (text.len() == 1).then(|| text.as_bytes()[0]);
    if let Some(letter @ b'A'..=b'Z') = code.strip_prefix("Key").and_then(one) {
        let number = LETTERS[usize::from(letter - b'A')];
        return Some(Scancode::from_u8(false, number));
    }
    if let Some(digit @ b'0'..=b'9') = code.strip_prefix("Digit").and_then(one) {
        let number = if digit == b'0' {
            0x0b
        } else {
            digit - b'0' + 1
        };
        return Some(Scancode::from_u8(false, number));
    }
    let number = match code {
        "Escape" => 0x01,
        "Minus" => 0x0c,
        "Equal" => 0x0d,
        "Backspace" => 0x0e,
        "Tab" => 0x0f,
        "BracketLeft" => 0x1a,
        "BracketRight" => 0x1b,
        "Enter" => 0x1c,
        "ControlLeft" => 0x1d,
        "Semicolon" => 0x27,
        "Quote" => 0x28,
        "Backquote" => 0x29,
        "ShiftLeft" => 0x2a,
        "Backslash" => 0x2b,
        "Comma" => 0x33,
        "Period" => 0x34,
        "Slash" => 0x35,
        "ShiftRight" => 0x36,
        "NumpadMultiply" => 0x37,
        "AltLeft" => 0x38,
        "Space" => 0x39,
        "CapsLock" => 0x3a,
        "F1" => 0x3b,
        "F2" => 0x3c,
        "F3" => 0x3d,
        "F4" => 0x3e,
        "F5" => 0x3f,
        "F6" => 0x40,
        "F7" => 0x41,
        "F8" => 0x42,
        "F9" => 0x43,
        "F10" => 0x44,
        "ScrollLock" => 0x46,
        "Numpad7" => 0x47,
        "Numpad8" => 0x48,
        "Numpad9" => 0x49,
        "NumpadSubtract" => 0x4a,
        "Numpad4" => 0x4b,
        "Numpad5" => 0x4c,
        "Numpad6" => 0x4d,
        "NumpadAdd" => 0x4e,
        "Numpad1" => 0x4f,
        "Numpad2" => 0x50,
        "Numpad3" => 0x51,
        "Numpad0" => 0x52,
        "NumpadDecimal" => 0x53,
        "IntlBackslash" => 0x56,
        "F11" => 0x57,
        "F12" => 0x58,
        "NumpadEnter" => 0xe01c,
        "ControlRight" => 0xe01d,
        "NumpadDivide" => 0xe035,
        "PrintScreen" => 0xe037,
        "AltRight" => 0xe038,
        "NumLock" => 0x45,
        "Home" => 0xe047,
        "ArrowUp" => 0xe048,
        "PageUp" => 0xe049,
        "ArrowLeft" => 0xe04b,
        "ArrowRight" => 0xe04d,
        "End" => 0xe04f,
        "ArrowDown" => 0xe050,
        "PageDown" => 0xe051,
        "Insert" => 0xe052,
        "Delete" => 0xe053,
        "MetaLeft" => 0xe05b,
        "MetaRight" => 0xe05c,
        "ContextMenu" => 0xe05d,
        _ => return None,
    };
    Some(Scancode::from_u16(number))
}

/// The single character that a key types, if it types one.
pub fn character(key: &str) -> Option<char> {
    let mut characters = key.chars();
    let first = characters.next()?;
    (characters.next().is_none() && !first.is_control()).then_some(first)
}

/// Whether a key turns others into shortcuts while it is held. The right Alt
/// doesn't, because it types symbols on many keyboards.
pub fn begins_shortcut(code: &str) -> bool {
    code.starts_with("Control") || code.starts_with("Meta") || code == "AltLeft"
}

/// The letter or digit that an American keyboard has in this place. Shortcuts
/// need it if someone writes in another alphabet, where "c" doesn't exist.
pub fn latin(code: &str) -> Option<char> {
    let name = code.strip_prefix("Key").or(code.strip_prefix("Digit"))?;
    character(name).map(|letter| letter.to_ascii_lowercase())
}

/// The numbers that VNC uses, which come from the X Window System.
pub fn keysym(code: &str, key: &str) -> Option<u32> {
    if let Some(character) = character(key) {
        return Some(keysym_of(character));
    }
    let right = code.ends_with("Right");
    let side = |number: u32| Some(number + u32::from(right));
    match key {
        "Backspace" => Some(0xff08),
        "Tab" => Some(0xff09),
        "Enter" if code == "NumpadEnter" => Some(0xff8d),
        "Enter" => Some(0xff0d),
        "Pause" => Some(0xff13),
        "ScrollLock" => Some(0xff14),
        "Escape" => Some(0xff1b),
        "Home" => Some(0xff50),
        "ArrowLeft" => Some(0xff51),
        "ArrowUp" => Some(0xff52),
        "ArrowRight" => Some(0xff53),
        "ArrowDown" => Some(0xff54),
        "PageUp" => Some(0xff55),
        "PageDown" => Some(0xff56),
        "End" => Some(0xff57),
        "PrintScreen" => Some(0xff61),
        "Insert" => Some(0xff63),
        "ContextMenu" => Some(0xff67),
        "NumLock" => Some(0xff7f),
        "Shift" => side(0xffe1),
        "Control" => side(0xffe3),
        "CapsLock" => Some(0xffe5),
        "Alt" => side(0xffe9),
        "AltGraph" => Some(0xfe03),
        "Meta" => side(0xffeb),
        "Delete" => Some(0xffff),
        _ => {
            let number: u32 = key.strip_prefix('F')?.parse().ok()?;
            (1..=12).contains(&number).then(|| 0xffbd + number)
        }
    }
}

pub fn keysym_of(character: char) -> u32 {
    match u32::from(character) {
        0x0a | 0x0d => 0xff0d,
        0x09 => 0xff09,
        number @ (0x20..=0x7e | 0xa0..=0xff) => number,
        number => 0x0100_0000 + number,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts_know_their_letters() {
        assert_eq!(latin("KeyC"), Some('c'));
        assert_eq!(latin("Digit5"), Some('5'));
        assert_eq!(latin("KeyCC"), None);
        assert_eq!(latin("Comma"), None);
        assert_eq!(latin(""), None);
        assert!(begins_shortcut("ControlRight"));
        assert!(begins_shortcut("MetaLeft"));
        assert!(begins_shortcut("AltLeft"));
        assert!(!begins_shortcut("AltRight"));
        assert!(!begins_shortcut("ShiftLeft"));
    }

    #[test]
    fn keys_have_the_right_numbers() {
        let number = |code| scancode(code).map(Scancode::as_u16);
        assert_eq!(number("KeyA"), Some(0x1e));
        assert_eq!(number("KeyZ"), Some(0x2c));
        assert_eq!(number("Digit1"), Some(0x02));
        assert_eq!(number("Digit0"), Some(0x0b));
        assert_eq!(number("ArrowUp"), Some(0xe048));
        assert_eq!(number("KeyAB"), None);
        assert_eq!(number("Key\u{e9}"), None);
        assert_eq!(number(""), None);

        assert_eq!(keysym("KeyA", "a"), Some(0x61));
        assert_eq!(keysym("KeyE", "\u{e9}"), Some(0xe9));
        assert_eq!(keysym("KeyE", "\u{20ac}"), Some(0x0100_20ac));
        assert_eq!(keysym("ShiftRight", "Shift"), Some(0xffe2));
        assert_eq!(keysym("F12", "F12"), Some(0xffc9));
        assert_eq!(keysym("F13", "F13"), None);
        assert_eq!(keysym("", "Unidentified"), None);
        assert_eq!(keysym("", ""), None);
    }
}
