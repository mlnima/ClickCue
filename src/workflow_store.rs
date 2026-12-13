use crate::{storage, workflow_types::Workflow, workflow_validate};
use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use image::{DynamicImage, ImageReader};
use std::{io::Cursor, path::Path};

pub fn list(root: &Path) -> Result<Vec<Workflow>> {
    let path = root.join("workflows/library.json");
    let items: Vec<Workflow> = if path.exists() {
        storage::load(&path)?
    } else {
        vec![]
    };
    for item in &items {
        workflow_validate::workflow(item, false)?;
    }
    Ok(items)
}

pub fn save(root: &Path, plan: Workflow) -> Result<()> {
    workflow_validate::workflow(&plan, false)?;
    let mut items = list(root)?;
    if let Some(item) = items.iter_mut().find(|p| p.id == plan.id) {
        *item = plan;
    } else {
        ensure!(items.len() < 500, "Workflow library is full");
        items.push(plan);
    }
    storage::save(&root.join("workflows/library.json"), &items)
}

pub fn remove(root: &Path, id: &str) -> Result<()> {
    workflow_validate::identifier(id)?;
    let mut items = list(root)?;
    items.retain(|p| p.id != id);
    storage::save(&root.join("workflows/library.json"), &items)
}

pub fn decode(value: &str) -> Result<DynamicImage> {
    ensure!(value.len() <= 24_000_000, "Image exceeds 18 MB");
    let bytes = STANDARD.decode(value)?;
    let reader = ImageReader::new(Cursor::new(&bytes)).with_guessed_format()?;
    let (width, height) = reader.into_dimensions()?;
    ensure!(width > 0 && height > 0, "Empty image");
    ensure!(
        u64::from(width) * u64::from(height) <= 20_000_000,
        "Image exceeds 20 megapixels"
    );
    Ok(image::load_from_memory(&bytes)?)
}

pub fn image(root: &Path, id: &str) -> Result<DynamicImage> {
    workflow_validate::identifier(id)?;
    let value: String = storage::load(&root.join("workflows/images").join(format!("{id}.json")))?;
    decode(&value)
}

// Remove only files created by the current transaction if the library write fails.
pub struct Images<'a> {
    root: &'a Path,
    pending: Vec<std::path::PathBuf>,
}

impl<'a> Images<'a> {
    pub fn new(root: &'a Path) -> Self {
        Self {
            root,
            pending: vec![],
        }
    }

    pub fn add(&mut self, im: DynamicImage) -> Result<String> {
        let mut png = Cursor::new(Vec::new());
        im.write_to(&mut png, image::ImageFormat::Png)?;
        let value = STANDARD.encode(png.into_inner());
        ensure!(value.len() <= 24_000_000, "Image exceeds 18 MB as PNG");
        let id = uuid::Uuid::new_v4().to_string();
        let path = self
            .root
            .join("workflows/images")
            .join(format!("{id}.json"));
        storage::save(&path, &value)?;
        self.pending.push(path);
        Ok(id)
    }

    pub fn commit(mut self) {
        self.pending.clear();
    }
}

impl Drop for Images<'_> {
    fn drop(&mut self) {
        for path in &self.pending {
            let _ = std::fs::remove_file(path);
        }
    }
}

pub fn add_image(root: &Path, value: &str) -> Result<String> {
    let mut images = Images::new(root);
    let id = images.add(decode(value)?)?;
    images.commit();
    Ok(id)
}

pub fn find(root: &Path, id: &str) -> Result<Workflow> {
    list(root)?
        .into_iter()
        .find(|p| p.id == id)
        .context("Workflow is missing")
}
