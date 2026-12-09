use super::{PointerIntent, RESULT_MATCH_PREFIX, prompt, skip_words};

pub(super) fn resolve_matching_item(task: &str, targets: &mut Vec<PointerIntent>) {
    let values = prompt::typed_values(task);
    let [value] = values.as_slice() else { return };
    let match_target = format!("{RESULT_MATCH_PREFIX}{value}”");
    let search = value.to_lowercase();
    let search_words: Vec<_> = search.split_whitespace().collect();
    if search_words.is_empty() {
        return;
    }
    let mut explicit = false;
    for intent in targets.iter_mut().filter(|intent| intent.text.is_none()) {
        let Some(target) = intent.target.as_deref() else {
            continue;
        };
        let lower = target.to_ascii_lowercase();
        if matches!(
            lower.trim_start_matches("the "),
            "matching item" | "matching row" | "matching result" | "matching entry"
        ) {
            intent.target = Some(match_target.clone());
            explicit = true;
        }
    }

    let mut matching_condition = false;
    let mut selection_gate = false;
    let mut matching_pronoun = None;
    for clause in task.split(['\n', '.', ';', ',']) {
        let lower = clause.to_lowercase();
        let mut words = lower
            .split_whitespace()
            .skip_while(|w| !matches!(*w, "if" | "when"));
        let condition = words
            .by_ref()
            .take_while(|w| !matches!(*w, "click" | "tap" | "press" | "type" | "enter"))
            .map(|w| w.trim_matches(['"', '\'', '“', '”', '?', '!']))
            .collect::<Vec<_>>();
        let predicate = condition.iter().position(|&word| {
            matches!(word, "has" | "contains" | "matches" | "equals" | "includes")
        });
        if predicate.is_some_and(|index| {
            condition[index + 1..]
                .windows(search_words.len())
                .any(|words| words == search_words)
        }) {
            matching_condition = true;
            let action = words.collect::<Vec<_>>().join(" ");
            let action = skip_words(&action, &["on"]);
            if matches!(action, "it" | "that item" | "that one" | "that result") {
                matching_pronoun = Some(action.to_owned());
            }
        }
        selection_gate |= condition
            .iter()
            .any(|&word| matches!(word, "selected" | "chosen" | "highlighted"));
    }
    if !matching_condition {
        return;
    }
    if let Some(intent) = targets.iter_mut().find(|intent| {
        matching_pronoun.as_ref().is_some_and(|pronoun| {
            intent
                .target
                .as_deref()
                .is_some_and(|target| target.eq_ignore_ascii_case(pronoun))
        }) && intent.text.is_none()
    }) {
        intent.target = Some(match_target);
    } else if selection_gate && !explicit && targets.len() < 24 {
        targets.push(PointerIntent {
            target: Some(match_target),
            text: None,
            hint: None,
            after: None,
            condition: None,
            starts_retry: false,
        });
    }
    let field_label = targets
        .iter()
        .find(|i| i.text.as_deref() == Some(value))
        .map(PointerIntent::label);
    let mut result_label = None;
    for intent in targets
        .iter_mut()
        .filter(|i| i.result_value() == Some(value.as_str()))
    {
        if intent.after.is_none() {
            intent.after = field_label.clone();
        }
        result_label = Some(intent.label());
    }
    for intent in targets {
        let selection = intent.condition.as_ref().is_some_and(|condition| {
            condition.split_whitespace().any(|word| {
                matches!(
                    word.to_ascii_lowercase().as_str(),
                    "selected" | "chosen" | "highlighted"
                )
            })
        });
        if selection && intent.after.is_none() {
            intent.after = result_label.clone();
        }
    }
}
