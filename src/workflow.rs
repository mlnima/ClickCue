use crate::{
    desktop_capture::DesktopCapture,
    jobs::Cancel,
    scope,
    state::Shared,
    workflow_detector::Observer,
    workflow_execution::{Controls, Executor},
    workflow_machine::{Effect, Machine},
    workflow_types::{Report, Workflow},
    workflow_validate,
};
use anyhow::{Context, Result, ensure};
use std::{
    sync::{Arc, atomic::Ordering},
    time::Instant,
};

pub fn start(state: &Shared, mut plan: Workflow) -> Result<()> {
    let _guard = state.control.lock();
    workflow_validate::workflow(&plan, true)?;
    crate::workflow_inputs::resolve(&mut plan)?;
    ensure!(
        state.bindings_ready.load(Ordering::SeqCst),
        "Register the emergency stop shortcut"
    );
    state.work("workflow", move |state, token| run(state, &plan, token))
}

fn run(state: &Shared, plan: &Workflow, token: &Cancel) -> Result<()> {
    let scope = plan.scope.clone().context("Select a task area")?;
    crate::foreground::activate(&scope, token)?;
    let area = scope::bounds(&scope)?;
    *state.workflow.lock() = Report {
        workflow: plan.id.clone(),
        ..Default::default()
    };
    let mut observer = Observer::open(state, plan, (area.width, area.height), token)?;
    let mut capture = DesktopCapture::streaming();
    let controls = Arc::new(Controls::default());
    std::thread::scope(|threads| {
        let controls = controls.clone();
        let relay = controls.clone();
        threads.spawn(move || relay.relay(token));
        let mut executor = Executor::new(controls);
        let mut machine = Machine::new(plan);
        let started = Instant::now();
        loop {
            token.check()?;
            let cycle = Instant::now();
            let needed = machine.needed(plan);
            let mut captured = 0.0;
            let mut detection = 0.0;
            let found = if let Some(region) = observer.bounds(plan, &needed) {
                let (frame, offset) = capture
                    .workflow_frame(&scope, area, region, token)
                    .context("Workflow capture failed")?;
                captured = cycle.elapsed().as_secs_f64() * 1000.0;
                let observe = Instant::now();
                let found = observer.observe(plan, &frame, offset, &needed, token)?;
                detection = observe.elapsed().as_secs_f64() * 1000.0;
                found
            } else {
                vec![]
            };
            let result = if needed.is_empty() {
                executor.wait()
            } else {
                executor.finished()
            };
            let now = started.elapsed().as_millis() as u64;
            let completed = if let Some(result) = result {
                result?;
                if let Some(step) = machine.step(plan) {
                    state
                        .jobs
                        .record_action(&format!("Workflow · {}", step.name));
                }
                machine.complete(plan, now);
                state.jobs.status.lock().count = machine.count;
                true
            } else {
                false
            };
            let interrupted = if let Some(rule) = machine.update(plan, &found, now) {
                executor.interrupt();
                event(state, format!("Interrupt: {rule}"));
                true
            } else {
                false
            };
            let step = machine
                .step(plan)
                .map(|s| s.name.clone())
                .unwrap_or_default();
            {
                let mut report = state.workflow.lock();
                report.actions = machine.count;
                if !needed.is_empty() {
                    report.frames += 1;
                    report.capture_ms = captured;
                    report.detection_ms = detection;
                    report.detections.clone_from(&found);
                }
                report.step = step.clone();
                report.node = machine.step(plan).map(|s| s.id.clone()).unwrap_or_default();
            }
            let effect = if completed || interrupted {
                Effect::Observe
            } else {
                machine.tick(plan, &found, area, now)?
            };
            match effect {
                Effect::Observe => {}
                Effect::Finish => {
                    event(state, "Workflow complete".into());
                    return Ok(());
                }
                Effect::Start(operation) => {
                    event(state, format!("Action: {step}"));
                    let replace = machine.step(plan).is_some_and(|step| step.replace_text);
                    executor.start(scope.clone(), area, operation, replace, token)?;
                }
            }
            if machine.busy() && plan.interrupts.is_empty() {
                continue;
            }
            token.wait(
                plan.scan_ms
                    .saturating_sub(cycle.elapsed().as_millis() as u64),
            )?;
        }
    })
}

fn event(state: &Shared, text: String) {
    let mut report = state.workflow.lock();
    report.events.push(text);
    if report.events.len() > 80 {
        report.events.remove(0);
    }
}
