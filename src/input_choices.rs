use crate::{choices::Choice, keyboard, operations::Op};

pub fn options(list: &mut Vec<(String, Choice)>, prompt: &str, keys: bool) {
    if keys {
        list.extend(
            keyboard::keys(prompt)
                .into_iter()
                .map(|key| (format!("Use keyboard key {key}"), Choice::Keyboard(key))),
        );
    }
    list.push((
        "Observe again without sending input".into(),
        Choice::Observe,
    ));
}

pub fn timings(key: &str, task: &str) -> Vec<(String, Choice)> {
    let mut durations = vec![50, 100, 250, 500, 1000, 2000, 5000, 10000, 30000, 60000];
    let words: Vec<_> = task.split_whitespace().collect();
    for pair in words.windows(2) {
        let Ok(value) = pair[0].parse::<f64>() else {
            continue;
        };
        let unit = pair[1]
            .trim_end_matches(|c: char| !c.is_alphabetic())
            .to_lowercase();
        let factor = match unit.as_str() {
            "ms" | "millisecond" | "milliseconds" => 1.0,
            "s" | "second" | "seconds" => 1000.0,
            _ => continue,
        };
        let ms = value * factor;
        if ms.is_finite() && (1.0..=crate::input::MAX_HOLD as f64).contains(&ms) {
            durations.push(ms.round() as u64);
        }
    }
    durations.sort_unstable();
    durations.dedup();
    let mut options = vec![(
        format!("Tap {key} once: press and release"),
        Choice::Act(Op::Key {
            key: key.into(),
            ms: 30,
        }),
    )];
    options.extend(durations.into_iter().map(|ms| {
        (
            format!("Hold {key} for {ms} ms, then release"),
            Choice::Act(Op::Key {
                key: key.into(),
                ms,
            }),
        )
    }));
    options
}
