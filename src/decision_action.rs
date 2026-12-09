use crate::{
    choices::Choice,
    input_choices,
    jobs::Cancel,
    model::Model,
    model_choice::{self, DecisionState},
};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[path = "decision_completion.rs"]
pub(crate) mod completion;

pub struct Decision {
    pub label: String,
    pub action: Choice,
    pub probability: f64,
    pub parameters: Vec<Value>,
}

fn rank(
    model: &mut Model,
    state: &DecisionState<'_>,
    image: &str,
    options: Vec<(String, Choice)>,
    token: &Cancel,
) -> Result<Decision> {
    let limit = if model.is_native() { 32 } else { 255 };
    if options.len() > limit {
        let groups = crate::candidate_groups::group(options);
        ensure!(
            groups.len() > 1 && groups.len() <= limit,
            "Too many action groups"
        );
        let criteria = groups
            .iter()
            .enumerate()
            .map(|(i, (label, _))| (format!("a{i}"), label.clone()))
            .collect::<BTreeMap<_, _>>();
        let (choice, probability) =
            model_choice::choose(model, state, image, &criteria, false, token)?;
        let index = choice
            .strip_prefix('a')
            .context("Invalid action group")?
            .parse::<usize>()?;
        let (label, options) = groups
            .into_iter()
            .nth(index)
            .context("Missing action group")?;
        let mut selected = rank(model, state, image, options, token)?;
        selected
            .parameters
            .insert(0, json!({"group":label,"probability":probability}));
        return Ok(selected);
    }
    let criteria = options
        .iter()
        .enumerate()
        .map(|(i, (label, choice))| {
            let description = match choice {
                Choice::Locate(intent) => intent
                    .condition
                    .as_ref()
                    .map(|condition| format!("{label} ({condition})")),
                _ => None,
            };
            (
                format!("a{i}"),
                description.unwrap_or_else(|| label.clone()),
            )
        })
        .collect::<BTreeMap<_, _>>();
    let pointer_choices = options
        .iter()
        .any(|(_, op)| matches!(op, Choice::Locate(_)))
        && options
            .iter()
            .all(|(_, op)| !matches!(op, Choice::Keyboard(_) | Choice::Zoom(_)));
    let (choice, probability) =
        model_choice::choose(model, state, image, &criteria, pointer_choices, token)?;
    let index = choice
        .strip_prefix('a')
        .context("Invalid action")?
        .parse::<usize>()?;
    let (label, action) = options
        .into_iter()
        .nth(index)
        .context("Action unavailable")?;
    Ok(Decision {
        label,
        action,
        probability,
        parameters: vec![],
    })
}

pub fn choose(
    model: &mut Model,
    mut state: DecisionState<'_>,
    image: &str,
    options: Vec<(String, Choice)>,
    token: &Cancel,
) -> Result<Decision> {
    let mut selected = rank(model, &state, image, options.clone(), token)?;
    if matches!(selected.action, Choice::Done)
        && !completion::verified(model, &state, image, token)?
    {
        let remaining = options
            .into_iter()
            .filter(|(_, action)| !matches!(action, Choice::Done))
            .collect();
        selected = rank(model, &state, image, remaining, token)?;
        selected
            .parameters
            .push(json!({"completionVerified":false}));
    }
    if let Choice::Keyboard(key) = &selected.action {
        state.keyboard_timing = Some(key.clone());
        let timing = rank(
            model,
            &state,
            image,
            input_choices::timings(key, state.task),
            token,
        )?;
        selected
            .parameters
            .push(json!({"choice":timing.label,"probability":timing.probability}));
        selected.action = timing.action;
    }
    Ok(selected)
}
