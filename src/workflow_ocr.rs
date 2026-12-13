use crate::scope::Rect;

#[cfg(not(windows))]
#[path = "workflow_ocr_portable.rs"]
mod platform;
#[cfg(windows)]
#[path = "workflow_ocr_windows.rs"]
mod platform;

pub use platform::{engine, install, recognize};

#[derive(Clone)]
pub struct Text {
    pub value: String,
    pub rect: Rect,
}

pub fn find(items: &[Text], needle: &str, exact: bool, sensitive: bool) -> Option<Rect> {
    let normalize = |value: &str| {
        let value = value.split_whitespace().collect::<Vec<_>>().join(" ");
        if sensitive {
            value
        } else {
            value.to_lowercase()
        }
    };
    let needle = normalize(needle);
    items
        .iter()
        .filter(|item| {
            let text = normalize(&item.value);
            if exact {
                text == needle
            } else {
                text.contains(&needle)
            }
        })
        .min_by_key(|item| u64::from(item.rect.width) * u64::from(item.rect.height))
        .map(|item| item.rect)
}
