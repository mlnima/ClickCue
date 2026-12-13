use crate::{settings::Prompt, state::Shared, storage};
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashSet;

#[derive(Deserialize)]
pub struct Edit {
    index: Option<usize>,
    original: Option<Prompt>,
    prompt: Option<Prompt>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Bundle {
    version: u32,
    prompts: Vec<Prompt>,
}

pub fn parse(text: &str) -> Result<Vec<Prompt>> {
    ensure!(text.len() <= 16 * 1024 * 1024, "Prompt JSON exceeds 16 MB");
    let bundle: Bundle = serde_json::from_str(text).context("Invalid prompt JSON")?;
    ensure!(bundle.version == 1, "Unsupported prompt JSON version");
    ensure!(!bundle.prompts.is_empty(), "The JSON contains no prompts");
    for prompt in &bundle.prompts {
        prompt.validate()?;
    }
    Ok(bundle.prompts)
}

pub fn import(state: &Shared, text: &str) -> Result<Value> {
    let prompts = parse(text)?;
    let _guard = state.control.lock();
    let mut settings = state.settings.lock();
    let mut next = settings.clone();
    let mut names: HashSet<_> = next.prompts.iter().map(|p| p.name.clone()).collect();
    for mut prompt in prompts {
        let original = prompt.name.clone();
        let mut suffix = 2;
        while names.contains(&prompt.name) {
            prompt.name = format!("{original} ({suffix})");
            suffix += 1;
        }
        names.insert(prompt.name.clone());
        next.prompts.push(prompt);
    }
    storage::save(&state.root.join("settings.json"), &next)?;
    settings.prompts = next.prompts;
    Ok(json!(settings.prompts))
}

pub fn edit(state: &Shared, edit: Edit) -> Result<Value> {
    let _guard = state.control.lock();
    let mut settings = state.settings.lock();
    let mut next = settings.clone();
    if let Some(prompt) = &edit.prompt {
        prompt.validate()?;
    }
    if let Some(index) = edit.index {
        let current = next
            .prompts
            .get_mut(index)
            .context("Prompt no longer exists")?;
        ensure!(
            Some(&*current) == edit.original.as_ref(),
            "Saved prompt changed; reopen it before saving"
        );
        if let Some(prompt) = edit.prompt {
            *current = prompt;
        } else {
            next.prompts.remove(index);
        }
    } else {
        next.prompts
            .push(edit.prompt.context("Enter a prompt to save")?);
    }
    storage::save(&state.root.join("settings.json"), &next)?;
    settings.prompts = next.prompts;
    Ok(json!(settings.prompts))
}
