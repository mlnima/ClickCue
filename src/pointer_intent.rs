use crate::{choices::Grid, prompt};

#[path = "pointer_match.rs"]
mod matching;

const RESULT_MATCH_PREFIX: &str = "the visible result item matching “";

#[derive(Clone, Debug)]
pub struct PointerIntent {
    pub target: Option<String>,
    pub text: Option<String>,
    pub hint: Option<Grid>,
    pub after: Option<String>,
    pub condition: Option<String>,
    pub starts_retry: bool,
}

impl PointerIntent {
    pub fn check_retry(&self, completed: usize, retries: u16) -> anyhow::Result<()> {
        anyhow::ensure!(
            !self.starts_retry || completed < usize::from(retries),
            "Task reached its configured limit of {retries} retries"
        );
        Ok(())
    }

    pub fn result_value(&self) -> Option<&str> {
        self.target
            .as_deref()?
            .strip_prefix(RESULT_MATCH_PREFIX)?
            .strip_suffix('”')
    }

    pub fn label(&self) -> String {
        let target = self.target.as_deref().unwrap_or(if self.text.is_some() {
            "the requested text field"
        } else {
            "the requested control"
        });
        if let Some(text) = &self.text {
            format!("Enter “{text}” in {target}")
        } else {
            format!("Click {target}")
        }
    }

    pub fn named(task: &str) -> Vec<Self> {
        let mut targets: Vec<Self> = vec![];
        let mut previous: Option<(u32, usize)> = None;
        let mut links = vec![];
        let mut section = None;
        for line in prompt::instructions(task) {
            let first = targets.len();
            let step = line
                .trim_start()
                .split_once(". ")
                .and_then(|(n, text)| Some((n.parse::<u32>().ok()?, text.trim_start())));
            let instruction =
                step.map_or(line.trim().trim_start_matches(['-', '*']).trim(), |s| s.1);
            if step.is_none() {
                section = instruction.strip_suffix(':');
            }
            Self::read_targets(instruction, section, &mut targets);
            if let Some(intent) = targets.get_mut(first)
                && intent.condition.is_some()
            {
                intent.starts_retry = prompt::requests_retry(instruction);
            }
            if let Some((number, text)) = step.filter(|_| targets.len() > first) {
                let conditional = text.split_whitespace().next().is_some_and(|word| {
                    matches!(
                        word.to_ascii_lowercase().as_str(),
                        "if" | "when" | "otherwise"
                    )
                });
                if let Some((last, index)) = previous
                    && number.checked_sub(1) == Some(last)
                    && !conditional
                {
                    links.push((first, index));
                }
                for (i, intent) in targets.iter_mut().enumerate().skip(first + 1) {
                    if conditional {
                        intent.condition = None;
                    }
                    links.push((i, i - 1));
                }
                previous = Some((number, targets.len() - 1));
            } else {
                previous = None;
            }
            if targets.len() == 24 {
                break;
            }
        }
        matching::resolve_matching_item(task, &mut targets);
        for (next, prior) in links {
            targets[next].after = Some(targets[prior].label());
        }
        targets
    }

    fn read_targets(line: &str, section: Option<&str>, targets: &mut Vec<Self>) {
        let words = line.split_whitespace().collect::<Vec<_>>();
        for (i, verb) in words.iter().enumerate() {
            let verb = verb.trim_matches(['-', ',', '.', ';']).to_ascii_lowercase();
            if !matches!(
                verb.as_str(),
                "click" | "tap" | "press" | "select" | "choose" | "close" | "dismiss"
            ) || words[i.saturating_sub(2)..i]
                .iter()
                .any(|w| matches!(w.to_ascii_lowercase().as_str(), "not" | "don't" | "never"))
            {
                continue;
            }
            let tail = words[i + 1..].join(" ");
            let tail = skip_words(&tail, &["on"]);
            let Some((target, remaining)) = target_and_tail(tail) else {
                continue;
            };
            if verb == "press"
                && !target
                    .split_whitespace()
                    .any(|w| w.eq_ignore_ascii_case("button"))
            {
                continue;
            }
            let fill = skip_words(
                remaining.trim_start_matches([',', '.', ';']),
                &["and", "then"],
            );
            let text = fill
                .split_whitespace()
                .next()
                .filter(|word| {
                    matches!(
                        word.to_ascii_lowercase().as_str(),
                        "type" | "enter" | "write" | "input"
                    )
                })
                .and_then(|_| prompt::typed_values(fill).into_iter().next());
            let prefix = words[..i].join(" ");
            let condition = words[..i]
                .iter()
                .rposition(|word| matches!(word.to_ascii_lowercase().as_str(), "if" | "when"))
                .map(|start| {
                    words[start..i]
                        .join(" ")
                        .trim_end_matches(['.', ','])
                        .to_owned()
                })
                .or_else(|| section.map(str::to_owned));
            let target = match (verb.as_str(), target) {
                ("close" | "dismiss", "it") => format!("the close control for {prefix}"),
                (_, "the button" | "that button" | "the control") => {
                    let labels: Vec<_> = prefix.split('"').skip(1).step_by(2).collect();
                    match labels.as_slice() {
                        [label] => format!("{target} labeled \"{label}\""),
                        _ => target.to_owned(),
                    }
                }
                _ => target.to_owned(),
            };
            let target = Some(target);
            if !targets
                .iter()
                .any(|item| item.target == target && item.text == text)
            {
                targets.push(Self {
                    target,
                    text,
                    hint: None,
                    after: None,
                    condition,
                    starts_retry: false,
                });
            }
            if targets.len() == 24 {
                break;
            }
        }
    }

    pub fn is_pointer_task(task: &str) -> bool {
        let words = task.split_whitespace().collect::<Vec<_>>();
        !words.iter().enumerate().any(|(i, word)| {
            let word = word.to_ascii_lowercase();
            matches!(
                word.as_str(),
                "drag" | "hold" | "scroll" | "move" | "keyboard"
            ) || word == "press"
                && target_and_tail(&words[i + 1..].join(" ")).is_some_and(|(target, _)| {
                    !target
                        .split_whitespace()
                        .any(|w| w.eq_ignore_ascii_case("button"))
                })
        })
    }
}

pub fn exact_label(target: &str) -> Option<&str> {
    let markers = ["says", "labeled", "labelled", "label"];
    let start = target.find(['"', '“', '\''])?;
    let prefix = target[..start].trim_end().trim_end_matches(':');
    let marker = prefix.split_whitespace().last()?;
    if !markers
        .iter()
        .any(|label| marker.eq_ignore_ascii_case(label))
    {
        return None;
    }
    let mut chars = target[start..].chars();
    let first = chars.next()?;
    let last = if first == '“' { '”' } else { first };
    chars.as_str().split_once(last).map(|(label, _)| label)
}

fn target_and_tail(text: &str) -> Option<(&str, &str)> {
    if let Some(first) = text.chars().next() {
        let last = match first {
            '"' | '\'' => Some(first),
            '“' => Some('”'),
            '‘' => Some('’'),
            _ => None,
        };
        if let Some(last) = last {
            return text[first.len_utf8()..]
                .split_once(last)
                .filter(|(target, _)| !target.trim().is_empty() && target.len() <= 160);
        }
    }
    let end = text
        .char_indices()
        .find_map(|(i, c)| {
            if matches!(c, ',' | '.' | ';' | '!' | '?') {
                return Some(i);
            }
            if c.is_whitespace()
                && text[i..].split_whitespace().next().is_some_and(|word| {
                    matches!(
                        word.to_ascii_lowercase().as_str(),
                        "and" | "then" | "when" | "if" | "before"
                    )
                })
            {
                return Some(i);
            }
            None
        })
        .unwrap_or(text.len());
    let target = text[..end].trim();
    (!target.is_empty() && target.len() <= 160).then_some((target, &text[end..]))
}

fn skip_words<'a>(mut text: &'a str, skip: &[&str]) -> &'a str {
    text = text.trim_start();
    while let Some((word, rest)) = text.split_once(char::is_whitespace) {
        if !skip.iter().any(|item| word.eq_ignore_ascii_case(item)) {
            break;
        }
        text = rest.trim_start();
    }
    text
}
