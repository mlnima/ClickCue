use crate::{
    jobs::Cancel,
    model::Model,
    model_choice::{DecisionState, answer, ask, question},
    pointer_intent::PointerIntent,
};
use anyhow::{Context, Result};
use serde_json::json;

pub(crate) fn verified(
    model: &mut Model,
    state: &DecisionState<'_>,
    image: &str,
    token: &Cancel,
) -> Result<bool> {
    let actions: Vec<_> = PointerIntent::named(state.task)
        .iter()
        .map(PointerIntent::label)
        .collect();
    let check = question(
        concat!(
            "Has the user's ENTIRE task reached its final requested outcome in this screenshot? ",
            "Check every instruction, including later pages and conditions. A click being sent, ",
            "an earlier step finishing, a target disappearing, ",
            "or a loading screen is insufficient. ",
            "A menu or form with remaining requested actions means the task is unfinished. ",
            "Action history records attempted inputs, not proof they succeeded. ",
            "Choose complete only with visible evidence of the final result. ",
            "Choose unfinished or uncertain when that evidence is missing."
        ),
        json!({
            "complete": concat!("The final requested outcome is visibly achieved ",
                "and all required work is done"),
            "unfinished": "The task still has actions to perform or a transition to wait for",
            "uncertain": "The screenshot does not establish that the entire task succeeded"
        }),
    );
    let answers = ask(
        model,
        json!({"task":state.task, "requestedActions":actions, "attemptedActions":state.recent,
            "collectedPages":state.collected_pages}),
        Some(image),
        &[("completion", &check)],
        token,
    )?;
    let response = answers
        .get("completion")
        .context("Missing completion verification")?;
    let (choice, _) = answer(&check, response)?;
    if choice != "complete" {
        return Ok(false);
    }
    let remaining = question(
        concat!(
            "Does this screenshot show an intermediate step, a pending transition, ",
            "or an unmet part of the task?"
        ),
        json!({
            "pending": "Yes, more work or waiting is required",
            "finished": "No, the screen visibly confirms the final requested result",
            "unknown": "There is insufficient evidence to tell"
        }),
    );
    let answers = ask(
        model,
        json!({"task":state.task, "attemptedActions":state.recent}),
        Some(image),
        &[("remaining", &remaining)],
        token,
    )?;
    let response = answers
        .get("remaining")
        .context("Missing remaining work verification")?;
    Ok(answer(&remaining, response)?.0 == "finished")
}
