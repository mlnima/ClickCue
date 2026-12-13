use crate::{
    storage, workflow_store,
    workflow_types::{Detector, Workflow},
    workflow_validate,
};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashSet},
    path::Path,
};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bundle {
    pub format: String,
    pub version: u32,
    pub workflow: Workflow,
    pub images: BTreeMap<String, String>,
}

pub fn export(root: &Path, id: &str) -> Result<Bundle> {
    let mut workflow = workflow_store::find(root, id)?;
    // Targets identify a local window or display and are selected again on import.
    workflow.scope = None;
    let mut images = BTreeMap::new();
    for condition in &workflow.conditions {
        if let Detector::Image { template, .. } = &condition.detector
            && !template.is_empty()
        {
            let path = root
                .join("workflows/images")
                .join(format!("{template}.json"));
            images.insert(template.clone(), storage::load(&path)?);
        }
    }
    Ok(Bundle {
        format: "clickcue.workflow".into(),
        version: 1,
        workflow,
        images,
    })
}

pub fn import(root: &Path, mut bundle: Bundle) -> Result<Workflow> {
    ensure!(
        bundle.format == "clickcue.workflow" && bundle.version == 1,
        "This is not a supported ClickCue workflow file"
    );
    workflow_validate::workflow(&bundle.workflow, false)?;
    let required = bundle
        .workflow
        .conditions
        .iter()
        .filter_map(|c| match &c.detector {
            Detector::Image { template, .. } if !template.is_empty() => Some(template.clone()),
            _ => None,
        })
        .collect::<HashSet<_>>();
    ensure!(
        required.len() == bundle.images.len(),
        "Unexpected or missing workflow images"
    );
    let bytes: usize = bundle.images.values().map(String::len).sum();
    ensure!(bytes <= 96_000_000, "Workflow images exceed 96 MB");
    let mut staged = workflow_store::Images::new(root);
    let mut remapped = BTreeMap::new();
    for id in required {
        workflow_validate::identifier(&id)?;
        let value = bundle
            .images
            .remove(&id)
            .context("Workflow image is missing")?;
        remapped.insert(id, staged.add(workflow_store::decode(&value)?)?);
    }
    for condition in &mut bundle.workflow.conditions {
        if let Detector::Image { template, .. } = &mut condition.detector
            && let Some(id) = remapped.get(template)
        {
            *template = id.clone();
        }
    }
    bundle.workflow.id = uuid::Uuid::new_v4().to_string();
    bundle.workflow.scope = None;
    let library = workflow_store::list(root)?;
    let original = bundle.workflow.name.clone();
    let mut suffix = 2;
    while library.iter().any(|w| w.name == bundle.workflow.name) {
        let tag = format!(" ({suffix})");
        let mut name = original.clone();
        while name.len() + tag.len() > 160 {
            name.pop();
        }
        bundle.workflow.name = name + &tag;
        suffix += 1;
    }
    workflow_store::save(root, bundle.workflow.clone())?;
    staged.commit();
    Ok(bundle.workflow)
}
