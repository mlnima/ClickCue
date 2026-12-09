use crate::{
    agent_session::Session,
    choices::{self, Choice, Grid},
    decision_history::History,
    jobs::Cancel,
    key_frames::KeyFrames,
    key_watch::KeyWatch,
    model::Model,
    model_choice::DecisionState,
    operations::Op,
    pointer_intent::PointerIntent,
    pointer_target,
    scope::{PixelTarget, Scope},
    settings::Settings,
    state::Shared,
    storage,
};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
};

#[derive(Clone, Serialize, Deserialize)]
pub struct Recorded {
    pub scope: Scope,
    pub ops: Vec<Op>,
}

pub fn run(state: &Shared, settings: Settings, prompt: String, token: &Cancel) -> Result<()> {
    token.dispatch(|| {
        state.trace.lock().begin(&prompt);
        Ok(())
    })?;
    ensure!(
        !prompt.trim().is_empty() && prompt.len() <= 16000,
        "Enter a task of up to 16000 bytes"
    );
    let scope = settings.scope.clone().context("Select a task area")?;
    let mut record = Recorded {
        scope: scope.clone(),
        ops: vec![],
    };
    if settings.record_decisions {
        storage::save(&state.root.join("decisions.json"), &record)?;
    }
    let pointer_task = !PointerIntent::named(&prompt).is_empty();
    if pointer_task {
        crate::foreground::activate(&scope, token)?;
    }
    let mut model = Model::open(state, &settings, token)?;
    let mut session = Session::open(state, &settings, token)?;
    let mut watch = if !pointer_task && matches!(scope, Scope::Window { .. } | Scope::All) {
        let preview = if model.is_native() {
            Some(session.key_preview(token)?.image)
        } else {
            None
        };
        KeyWatch::plan(&mut model, &prompt, preview.as_deref(), token)?
    } else {
        None
    };
    #[cfg(windows)]
    if !pointer_task {
        crate::fullscreen_win::prepare(&scope, state, token, true)?;
    }
    let frames = watch
        .as_ref()
        .map(|watch| KeyFrames::open(scope.clone(), watch.grid, session.take_capture()))
        .transpose()?;
    let mut grid = Grid::default();
    let retries = settings.retries.unwrap_or(crate::settings::DEFAULT_RETRIES);
    let mut history = History::new(retries);
    let mut collected = vec![];
    let mut drag_start = None;
    let mut last_fill: Option<(String, PixelTarget)> = None;
    let mut rejected_click = None;
    let mut clicked = HashMap::<String, usize>::new();
    let mut last_click = None;
    let keys = matches!(scope, Scope::Window { .. } | Scope::All | Scope::Browser);
    for n in 1.. {
        token.check()?;
        let mut missed_target = false;
        let selection = (|| {
            if let Some((watch, frames)) = watch.as_mut().zip(frames.as_ref()) {
                let obs = frames.next(token)?;
                let selected = watch.choose(&mut model, &prompt, &obs.image, token)?;
                return Ok((obs, selected, None));
            }
            let limit = 80.max(4 * (u64::from(retries) + 2));
            ensure!(n <= limit, "Task reached its {limit}-decision limit");
            if pointer_task {
                crate::foreground::activate(&scope, token)?;
            }
            let frame = session.pointer_frame(grid, token)?;
            let mut hash = DefaultHasher::new();
            frame.observation.image.hash(&mut hash);
            let data = DecisionState {
                task: &prompt,
                recent: history.recent(),
                collected_pages: collected.len(),
                zoomed: grid != Grid::default(),
                keyboard_timing: None,
            };
            let mut candidates = choices::options(
                &prompt,
                frame.observation.url(),
                grid,
                keys,
                scope == Scope::All,
                drag_start,
            );
            let skip = rejected_click.take();
            choices::require_prior_actions(&mut candidates, last_click.as_deref(), |label| {
                clicked.contains_key(label)
            });
            candidates.retain(|(label, _)| {
                if skip.as_ref() == Some(label) {
                    return false;
                }
                last_fill.as_ref().is_none_or(|(filled, _)| label != filled)
            });
            ensure!(
                candidates.len() >= 2,
                "Include a starting HTTP(S) URL for the new browser tab"
            );
            let mut selected = crate::decision_action::choose(
                &mut model,
                data,
                &frame.observation.image,
                candidates,
                token,
            )?;
            if let Choice::Locate(intent) = &selected.action {
                match pointer_target::locate(
                    &mut session,
                    &mut model,
                    &prompt,
                    intent,
                    &frame,
                    last_fill.as_ref().map(|(_, target)| *target),
                    token,
                )? {
                    Some(op) => {
                        selected.label = intent.label();
                        let completed = clicked.get(&selected.label).copied().unwrap_or(0);
                        intent.check_retry(completed, retries)?;
                        if let Op::ClickPixel { target, .. } = &op {
                            selected.parameters.push(json!({"verifiedPixel":target}));
                        }
                        selected.action = Choice::Act(op);
                    }
                    None => {
                        rejected_click = Some(selected.label.clone());
                        selected.label = format!("No verified point for {}", intent.label());
                        selected.action = Choice::Observe;
                        missed_target = true;
                    }
                }
            }
            let scene = if missed_target {
                Some(0)
            } else {
                (pointer_task || !matches!(&selected.action, Choice::Observe))
                    .then(|| hash.finish())
            };
            Ok((frame.observation, selected, scene))
        })();
        let questions = model.take_questions();
        let (obs, selected, scene) = match selection {
            Ok(selection) => selection,
            Err(error) => {
                if !questions.is_empty() {
                    state
                        .trace
                        .lock()
                        .choose(n, "Decision interrupted", None, questions);
                }
                return Err(error);
            }
        };
        let (label, action) = (&selected.label, &selected.action);
        if matches!(action, Choice::Act(Op::ClickPixel { .. }))
            && crate::foreground::activate(&scope, token)?
        {
            let mut trace = state.trace.lock();
            trace.choose(n, "Observe the refocused window", None, questions);
            trace.complete_step(Value::Null);
            continue;
        }
        state
            .trace
            .lock()
            .choose(n, label, Some(selected.probability), questions);
        token.check()?;
        if missed_target {
            history.missed_target()?;
        }
        if let Some(scene) = scene {
            history.track(grid, scene, label)?;
        }
        let mut result = Value::Null;
        match action {
            Choice::Zoom(next) => grid = *next,
            Choice::DragStart(p) => {
                drag_start = Some(*p);
                grid = Grid::default();
            }
            Choice::Done => result = json!({"status":"complete","collected":collected}),
            Choice::Blocked => result = json!({"status":"blocked","collected":collected}),
            Choice::Act(op) => {
                ensure!(
                    record.ops.len() < 1000,
                    "Decision recording reached 1000 actions"
                );
                drag_start = None;
                result = session.act(op, &obs, token)?;
                history.acted();
                if matches!(op, Op::ClickPixel { .. }) {
                    last_click = Some(label.clone());
                    *clicked.entry(label.clone()).or_default() += 1;
                }
                if !matches!(op, Op::Read) {
                    last_fill = match op {
                        Op::ClickPixel {
                            target,
                            text: Some(_),
                        } => Some((label.clone(), *target)),
                        _ => None,
                    };
                }
                if matches!(op, Op::Read) {
                    collected.push(result.clone());
                }
                if settings.record_decisions {
                    record.ops.push(op.clone());
                    storage::save(&state.root.join("decisions.json"), &record)?;
                }
                grid = Grid::default();
            }
            Choice::Observe => {}
            Choice::Keyboard(_) | Choice::Locate(_) => unreachable!(),
        }
        drop(obs);
        let pause = match action {
            Choice::Act(_) => true,
            Choice::Observe => watch.is_none(),
            Choice::Zoom(_) | Choice::DragStart(_) => settings.action_delay_ms.is_some(),
            _ => false,
        };
        if pause {
            crate::scoped_keyboard::delay(token, settings.action_delay_ms)?;
        }
        if !selected.parameters.is_empty() {
            result = json!({"parameters":selected.parameters,"result":result});
        }
        state.trace.lock().complete_step(result);
        state.jobs.status.lock().count = n;
        if matches!(action, Choice::Done) {
            return Ok(());
        }
        if matches!(action, Choice::Blocked) {
            bail!("Decision model reported it could not complete the task")
        }
    }
    unreachable!()
}

pub fn replay(state: &Shared, s: Settings, token: &Cancel) -> Result<()> {
    let record: Recorded = storage::load(&state.root.join("decisions.json"))?;
    ensure!(
        Some(&record.scope) == s.scope.as_ref(),
        "Select the original task area to replay"
    );
    ensure!(
        !record.ops.is_empty() && record.ops.len() <= 1000,
        "Invalid decision recording"
    );
    let mut session = Session::open(state, &s, token)?;
    #[cfg(windows)]
    crate::fullscreen_win::prepare(&record.scope, state, token, false)?;
    for op in record.ops {
        token.check()?;
        let obs = session.observe(Grid::default(), false, token)?;
        session.act(&op, &obs, token)?;
        state.jobs.status.lock().count += 1;
        crate::scoped_keyboard::delay(token, s.action_delay_ms)?;
    }
    Ok(())
}
