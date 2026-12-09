use crate::{input::Point, operations::Op, pointer_intent::PointerIntent};

#[derive(Clone)]
pub enum Choice {
    Act(Op),
    Locate(PointerIntent),
    Zoom(Grid),
    DragStart(Point),
    Keyboard(String),
    Observe,
    Done,
    Blocked,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    pub x: i32,
    pub y: i32,
    pub size: i32,
}
impl Default for Grid {
    fn default() -> Self {
        Self {
            x: 0,
            y: 0,
            size: 1000,
        }
    }
}
impl Grid {
    pub fn center(&self) -> Point {
        Point {
            x: self.x + self.size / 2,
            y: self.y + self.size / 2,
        }
    }
}

pub fn options(
    prompt: &str,
    browser_url: Option<&str>,
    grid: Grid,
    keys: bool,
    relative: bool,
    drag_start: Option<Point>,
) -> Vec<(String, Choice)> {
    let mut list = Vec::new();
    if let Some(current) = browser_url {
        for word in prompt.split_whitespace() {
            let url = word.trim_matches(['"', '\'', '<', '>', '(', ')', ',', '.']);
            if (url.starts_with("https://") || url.starts_with("http://")) && current != url {
                list.push((
                    format!("Navigate to the requested web page at {url}"),
                    Choice::Act(Op::Navigate { url: url.into() }),
                ));
            }
        }
        if current.starts_with("data:text/html,ClickCue") {
            list.push((
                "A starting HTTP(S) URL is required for the new browser tab".into(),
                Choice::Blocked,
            ));
            return list;
        }
        list.push((
            "Collect the visible page text in the task result".into(),
            Choice::Act(Op::Read),
        ));
    }
    list.extend([
        (
            "Task is complete and verified in the screenshot".into(),
            Choice::Done,
        ),
        (
            "The screenshot does not show a usable target for the task".into(),
            Choice::Blocked,
        ),
    ]);

    let named = PointerIntent::named(prompt);
    let typed = if keys {
        crate::prompt::typed_values(prompt)
    } else {
        vec![]
    };
    let pointer_task = (!named.is_empty() || browser_url.is_some() && !typed.is_empty())
        && PointerIntent::is_pointer_task(prompt);
    list.extend(
        named
            .into_iter()
            .map(|intent| (intent.label(), Choice::Locate(intent))),
    );
    if keys {
        let values = if browser_url.is_some() && !pointer_task && typed.is_empty() {
            crate::prompt::values(prompt)
        } else {
            typed
        };
        for value in values {
            if !list.iter().any(|(_, choice)| {
                matches!(choice, Choice::Locate(intent) if intent.text.as_ref() == Some(&value))
            }) {
                let intent = PointerIntent {
                    target: None,
                    text: Some(value),
                    hint: None,
                    after: None,
                    condition: None,
                    starts_retry: false,
                };
                list.push((intent.label(), Choice::Locate(intent)));
            }
        }
    }
    if pointer_task {
        list.retain(|(_, action)| !matches!(action, Choice::Blocked));
        crate::input_choices::options(&mut list, prompt, false);
        return list;
    }
    positions(&mut list, grid);

    let point = grid.center();
    list.extend([
        (
            "Hold the left mouse button here for half a second".into(),
            Choice::Act(Op::Hold { point, ms: 500 }),
        ),
        (
            "Move the pointer to the center of this view".into(),
            Choice::Act(Op::Move { point }),
        ),
        if let Some(from) = drag_start {
            (
                "Drag from the marked point to the center of this view".into(),
                Choice::Act(Op::Drag {
                    from,
                    to: point,
                    ms: 350,
                }),
            )
        } else {
            (
                "Mark the center of this view as the start of a drag".into(),
                Choice::DragStart(point),
            )
        },
    ]);
    for (name, dy) in [("up", -4), ("down", 4)] {
        list.push((
            format!("Scroll {name}"),
            Choice::Act(Op::Scroll { point, dy }),
        ));
    }
    crate::input_choices::options(&mut list, prompt, keys);
    if relative {
        for (name, dx, dy) in [
            ("left", -48, 0),
            ("right", 48, 0),
            ("up", 0, -36),
            ("down", 0, 36),
        ] {
            list.push((
                format!("Move the camera {name} using relative motion"),
                Choice::Act(Op::Relative { dx, dy }),
            ));
        }
    }
    list
}

fn positions(list: &mut Vec<(String, Choice)>, grid: Grid) {
    for (i, name) in [
        "upper left",
        "upper center",
        "upper right",
        "middle left",
        "center",
        "middle right",
        "lower left",
        "lower center",
        "lower right",
    ]
    .iter()
    .enumerate()
    {
        let size = grid.size / 3;
        let cell = Grid {
            x: grid.x + i as i32 % 3 * size,
            y: grid.y + i as i32 / 3 * size,
            size,
        };
        list.push((
            format!("Locate the requested control in the {name} of this view"),
            Choice::Locate(PointerIntent {
                target: None,
                text: None,
                hint: Some(cell),
                after: None,
                condition: None,
                starts_retry: false,
            }),
        ));
        if grid.size >= 27 {
            list.push((
                format!("Inspect the {name} third more closely"),
                Choice::Zoom(cell),
            ));
        }
    }
    if grid != Grid::default() {
        list.push((
            "Inspect the full view".into(),
            Choice::Zoom(Grid::default()),
        ));
    }
}

pub fn require_prior_actions(
    candidates: &mut Vec<(String, Choice)>,
    last_click: Option<&str>,
    completed: impl Fn(&str) -> bool,
) {
    use std::collections::{HashMap, HashSet};
    let parents: HashMap<_, _> = candidates
        .iter()
        .filter_map(|(label, action)| match action {
            Choice::Locate(intent) => Some((label.clone(), intent.after.clone()?)),
            _ => None,
        })
        .collect();
    let mut traversed = HashSet::new();
    let mut step = last_click;
    while let Some(label) = step {
        if !parents.contains_key(label) && !parents.values().any(|parent| parent == label) {
            break;
        }
        if !traversed.insert(label.to_owned()) {
            break;
        }
        step = parents.get(label).map(String::as_str);
    }
    let mut pending = HashSet::new();
    candidates.retain(|(label, action)| {
        let Choice::Locate(intent) = action else {
            return true;
        };
        if let Some(value) = &intent.text
            && !completed(label)
        {
            pending.insert(value.clone());
        }
        !traversed.contains(label)
            && intent
                .after
                .as_deref()
                .is_none_or(|prior| Some(prior) == last_click)
            && intent
                .result_value()
                .is_none_or(|value| !pending.contains(value))
    });
}
