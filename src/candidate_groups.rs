use crate::choices::Choice;
use std::collections::BTreeMap;

pub type Options = Vec<(String, Choice)>;

pub fn group(options: Options) -> Vec<(String, Options)> {
    let mut groups = BTreeMap::<String, Options>::new();
    for (label, choice) in options {
        let category = match &choice {
            Choice::Keyboard(key) if key.len() == 1 && key.as_bytes()[0].is_ascii_alphabetic() => {
                "Letter keys A to Z".into()
            }
            Choice::Keyboard(key) if key.len() == 1 && key.as_bytes()[0].is_ascii_digit() => {
                "Digit keys 0 to 9".into()
            }
            Choice::Keyboard(key) if key.starts_with('F') => "Function keys".into(),
            Choice::Keyboard(key) if key.starts_with("Numpad") => "Numeric keypad keys".into(),
            Choice::Keyboard(key) if key.len() == 1 => "Punctuation keys".into(),
            Choice::Keyboard(_) => "Navigation, modifier and physical keyboard keys".into(),
            Choice::Zoom(_) => "Inspect part of the picture".into(),
            Choice::Locate(intent) if intent.text.is_some() => {
                "Enter the requested text into a visible field".into()
            }
            Choice::Locate(_) => "Click a visible target or a position".into(),
            _ => label.clone(),
        };
        groups.entry(category).or_default().push((label, choice));
    }
    groups
        .into_iter()
        .map(|(label, options)| {
            let label = if options.len() == 1 {
                options[0].0.clone()
            } else {
                label
            };
            (label, options)
        })
        .collect()
}
