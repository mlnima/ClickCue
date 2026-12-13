use crate::{
    input::MAX_DELAY,
    scope::{Rect, Scope},
    workflow_types::{Detector, Position, StepKind, Workflow},
};
use anyhow::{Result, ensure};
use std::collections::HashSet;

pub fn identifier(value: &str) -> Result<()> {
    uuid::Uuid::parse_str(value)?;
    ensure!(value.len() == 36, "Invalid workflow identifier");
    Ok(())
}

pub fn region(rect: Rect) -> Result<()> {
    ensure!(
        rect.x >= 0
            && rect.y >= 0
            && rect.width > 0
            && rect.height > 0
            && i64::from(rect.x) + i64::from(rect.width) <= 1000
            && i64::from(rect.y) + i64::from(rect.height) <= 1000,
        "Search regions use coordinates from 0 to 1000 inside the task area"
    );
    Ok(())
}

fn position(value: Option<Position>) -> Result<()> {
    ensure!(
        value.is_none_or(|p| p.x.is_finite()
            && p.y.is_finite()
            && p.x.abs() <= 100000.0
            && p.y.abs() <= 100000.0),
        "Node position is out of range"
    );
    Ok(())
}

pub fn workflow(plan: &Workflow, running: bool) -> Result<()> {
    crate::workflow_inputs::validate(plan, running)?;
    identifier(&plan.id)?;
    ensure!(
        !plan.name.trim().is_empty() && plan.name.len() <= 160,
        "Enter a workflow name"
    );
    ensure!(
        (1..=60000).contains(&plan.scan_ms),
        "Scan interval must be 1–60000 ms"
    );
    ensure!(
        (1..=60000).contains(&plan.ocr_ms),
        "OCR interval must be 1–60000 ms"
    );
    ensure!(
        plan.max_steps != Some(0),
        "Action limit must be positive or unset"
    );
    ensure!(
        plan.conditions.len() <= 128 && plan.steps.len() <= 512,
        "Workflow is too large"
    );
    ensure!(plan.interrupts.len() <= 128, "Too many interrupt rules");
    ensure!(
        plan.scope != Some(Scope::Browser),
        "Select a visible window, display, or region"
    );
    let mut ids = HashSet::new();
    for c in &plan.conditions {
        identifier(&c.id)?;
        ensure!(ids.insert(&c.id), "Duplicate condition identifier");
        ensure!(
            c.name.len() <= 160 && c.stable_ms <= MAX_DELAY,
            "Invalid condition settings"
        );
        if let Some(rect) = c.region {
            region(rect)?;
        }
        if let Some([width, height]) = c.reference_size {
            ensure!(width > 0 && height > 0, "Invalid reference dimensions");
        }
        match &c.detector {
            Detector::Image {
                template,
                threshold,
                scales,
            } => {
                if running || !template.is_empty() {
                    identifier(template)?;
                }
                ensure!(
                    (0.0..=1.0).contains(threshold),
                    "Image threshold must be 0–1"
                );
                ensure!(
                    !scales.is_empty() && scales.len() <= 16,
                    "Use 1–16 template scales"
                );
                ensure!(
                    scales.iter().all(|v| (0.25..=4.0).contains(v)),
                    "Scale must be 0.25–4"
                );
            }
            Detector::Text { text, .. } => {
                ensure!(text.len() <= 512, "Search text is too long");
                ensure!(
                    !running || c.text_input.is_some() || !text.trim().is_empty(),
                    "Enter text to recognize"
                );
            }
        }
    }
    let conditions = ids;
    let mut steps = HashSet::new();
    for step in &plan.steps {
        position(step.position)?;
        identifier(&step.id)?;
        ensure!(steps.insert(&step.id), "Duplicate step identifier");
    }
    let reference = |value: &Option<String>| -> Result<()> {
        ensure!(
            value.as_ref().is_none_or(|id| steps.contains(id)),
            "Step reference is missing"
        );
        Ok(())
    };
    for step in &plan.steps {
        ensure!(
            step.name.len() <= 160 && step.delay_ms <= MAX_DELAY,
            "Invalid step settings"
        );
        reference(&step.next)?;
        match &step.kind {
            StepKind::Check {
                condition,
                on_miss,
                operation,
            } => {
                ensure!(conditions.contains(condition), "Check condition is missing");
                reference(on_miss)?;
                if let Some(operation) = operation {
                    crate::workflow_operation::validate(operation, running)?;
                    ensure!(
                        !plan
                            .conditions
                            .iter()
                            .any(|c| &c.id == condition && c.absent),
                        "An absent match cannot locate an action"
                    );
                }
            }
            StepKind::Action {
                operation,
                target,
                timeout_ms,
            } => {
                crate::workflow_operation::validate(operation, running)?;
                ensure!(
                    target.as_ref().is_none_or(|id| conditions.contains(id)),
                    "Action condition is missing"
                );
                if let Some(id) = target {
                    ensure!(
                        !plan.conditions.iter().any(|c| &c.id == id && c.absent),
                        "An absent condition cannot locate an action target"
                    );
                }
                ensure!(
                    (1..=MAX_DELAY).contains(timeout_ms),
                    "Set a positive action timeout"
                );
            }
            StepKind::Wait {
                condition,
                timeout_ms,
                on_timeout,
                operation,
            } => {
                ensure!(conditions.contains(condition), "Wait condition is missing");
                ensure!(
                    (1..=MAX_DELAY).contains(timeout_ms),
                    "Set a positive wait timeout"
                );
                reference(on_timeout)?;
                if let Some(operation) = operation {
                    crate::workflow_operation::validate(operation, running)?;
                    ensure!(
                        !plan
                            .conditions
                            .iter()
                            .any(|c| &c.id == condition && c.absent),
                        "An absent match cannot locate an action"
                    );
                }
            }
            StepKind::Start | StepKind::Delay | StepKind::Finish => {}
        }
    }
    let mut rules = HashSet::new();
    for rule in &plan.interrupts {
        position(rule.position)?;
        identifier(&rule.id)?;
        ensure!(rules.insert(&rule.id), "Duplicate interrupt identifier");
        ensure!(
            conditions.contains(&rule.condition),
            "Interrupt condition is missing"
        );
        ensure!(
            (!running && rule.next.is_empty()) || steps.contains(&rule.next),
            "Interrupt destination is missing"
        );
        ensure!(rule.name.len() <= 160, "Interrupt name is too long");
    }
    if running {
        ensure!(plan.scope.is_some(), "Select a task area");
        ensure!(steps.contains(&plan.entry), "Select a starting step");
        if let Some(start) = plan.steps.iter().find(|step| step.id == plan.entry) {
            ensure!(
                !matches!(start.kind, StepKind::Start) || start.next.is_some(),
                "Connect Start to another node before running"
            );
        }
    } else {
        ensure!(
            plan.entry.is_empty() || steps.contains(&plan.entry),
            "Starting step is missing"
        );
    }
    Ok(())
}
