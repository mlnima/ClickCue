use crate::device::{Control, parse_key};
use anyhow::{Result, ensure};

pub fn keys(prompt: &str) -> Vec<String> {
    let mut keys: Vec<String> = "abcdefghijklmnopqrstuvwxyz0123456789`-=[]\\;',./"
        .chars()
        .map(|c| c.to_string())
        .collect();
    keys.extend(
        [
            "Enter",
            "Tab",
            "Space",
            "Escape",
            "Backspace",
            "Delete",
            "Insert",
            "Home",
            "End",
            "PageUp",
            "PageDown",
            "UpArrow",
            "DownArrow",
            "LeftArrow",
            "RightArrow",
            "LShift",
            "RShift",
            "LControl",
            "RControl",
            "Alt",
            "RMenu",
            "Meta",
            "CapsLock",
            "Numlock",
            "PrintScr",
            "Pause",
            "Add",
            "Subtract",
            "Multiply",
            "Divide",
            "Decimal",
        ]
        .into_iter()
        .map(str::to_owned),
    );
    keys.extend((1..=24).map(|n| format!("F{n}")));
    keys.extend((0..=9).map(|n| format!("Numpad{n}")));
    keys.extend(
        prompt
            .split(|c: char| !c.is_ascii_alphanumeric() && c != ':')
            .filter(|s| s.starts_with("scan:"))
            .map(str::to_owned),
    );
    keys.retain(|key| parse_key(key).is_ok());
    keys.sort();
    keys.dedup();
    keys
}

pub fn physical_key(name: &str) -> Result<Control> {
    let control = parse_key(name)?;
    #[cfg(windows)]
    if let Control::Named(key) = control {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
            MAPVK_VK_TO_VSC_EX, MapVirtualKeyW, VkKeyScanW,
        };
        let vk = if let enigo::Key::Unicode(c) = key {
            ensure!(c.len_utf16() == 1, "Key has no physical keyboard mapping");
            let vk = unsafe { VkKeyScanW(c as u16) };
            ensure!(vk != -1, "Key has no physical keyboard mapping");
            u32::from(vk as u16 & 255)
        } else {
            return Ok(control);
        };
        let scan = unsafe { MapVirtualKeyW(vk, MAPVK_VK_TO_VSC_EX) };
        ensure!(scan != 0, "Key has no physical keyboard mapping");
        return Ok(Control::Scan(scan.try_into()?));
    }
    if let Control::Scan(scan) = control {
        ensure!(scan != 0, "Physical key code must be nonzero");
    }
    Ok(control)
}
