use crate::{
    operations::Op,
    workflow_types::{Detector, StepKind, Workflow},
    workflow_validate,
};
use anyhow::{Context, Result, ensure};
use std::collections::HashSet;

pub fn operation(kind: &StepKind) -> Option<&Op> {
    match kind {
        StepKind::Action { operation, .. } => Some(operation),
        StepKind::Check { operation, .. } | StepKind::Wait { operation, .. } => operation.as_ref(),
        _ => None,
    }
}

pub fn validate(plan: &Workflow, running: bool) -> Result<()> {
    ensure!(plan.inputs.len() <= 64, "Use at most 64 workflow inputs");
    let mut ids = HashSet::new();
    let mut labels = HashSet::new();
    for input in &plan.inputs {
        workflow_validate::identifier(&input.id)?;
        ensure!(ids.insert(&input.id), "Duplicate workflow input");
        ensure!(
            !input.label.trim().is_empty() && input.label.len() <= 160,
            "Give each workflow input a label of up to 160 bytes"
        );
        ensure!(
            labels.insert(input.label.trim().to_lowercase()),
            "Duplicate input label"
        );
        ensure!(input.value.len() <= 4096, "Workflow input is too long");
        ensure!(
            !running || !input.required || !input.value.trim().is_empty(),
            "Enter {} before running",
            input.label
        );
    }
    for condition in &plan.conditions {
        if let Some(id) = &condition.text_input {
            ensure!(
                ids.contains(id) && matches!(condition.detector, Detector::Text { .. }),
                "Choose a valid input for the text match"
            );
        }
    }
    for step in &plan.steps {
        if let Some(id) = &step.text_input {
            ensure!(
                ids.contains(id),
                "Workflow input for '{}' is missing",
                step.name
            );
            ensure!(
                matches!(operation(&step.kind), Some(Op::Fill { .. })),
                "Only typing nodes can use a text input"
            );
        }
    }
    Ok(())
}

pub fn resolve(plan: &mut Workflow) -> Result<()> {
    for condition in &mut plan.conditions {
        if let Some(id) = &condition.text_input
            && let Detector::Text { text, .. } = &mut condition.detector
        {
            let input = plan
                .inputs
                .iter()
                .find(|i| &i.id == id)
                .context("Missing text input")?;
            ensure!(
                !input.value.trim().is_empty() && input.value.len() <= 512,
                "Enter 1–512 bytes for {}",
                input.label
            );
            text.clone_from(&input.value);
        }
    }
    for step in &mut plan.steps {
        let Some(id) = &step.text_input else { continue };
        let input = plan
            .inputs
            .iter()
            .find(|input| &input.id == id)
            .context("Workflow input is missing")?;
        let operation = match &mut step.kind {
            StepKind::Action { operation, .. } => Some(operation),
            StepKind::Check { operation, .. } | StepKind::Wait { operation, .. } => {
                operation.as_mut()
            }
            _ => None,
        };
        if let Some(Op::Fill { text, .. }) = operation {
            *text = input.value.clone();
        }
    }
    Ok(())
}
