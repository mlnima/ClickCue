use crate::{
    jobs::Cancel,
    scope::Rect,
    state::Shared,
    workflow_images::{self, Template},
    workflow_ocr,
    workflow_ocr_worker::Worker,
    workflow_store,
    workflow_types::{Detection, Detector, Workflow},
};
use anyhow::{Context, Result};
use image::{DynamicImage, RgbImage};
use std::{
    collections::{HashMap, HashSet},
    time::Instant,
};

pub struct Observer {
    size: (u32, u32),
    templates: HashMap<String, Template>,
    images: HashMap<String, (RgbImage, Detection)>,
    ocr: Option<Worker>,
}

impl Observer {
    pub fn open(state: &Shared, plan: &Workflow, size: (u32, u32), token: &Cancel) -> Result<Self> {
        opencv::core::set_num_threads(2)?;
        let mut templates = HashMap::new();
        for condition in &plan.conditions {
            if let Detector::Image {
                template, scales, ..
            } = &condition.detector
            {
                token.check()?;
                let scales = workflow_images::scales(condition, size.0, size.1, scales);
                let image = workflow_store::image(&state.root, template)?.into_rgb8();
                templates.insert(condition.id.clone(), Template::new(&image, &scales)?);
            }
        }
        let ocr = if plan
            .conditions
            .iter()
            .any(|c| matches!(c.detector, Detector::Text { .. }))
        {
            workflow_ocr::install(state, token)?;
            Some(Worker::start(
                state.root.join("workflows/ocr"),
                plan.ocr_ms,
            )?)
        } else {
            None
        };
        Ok(Self {
            size,
            templates,
            images: HashMap::new(),
            ocr,
        })
    }

    pub fn bounds(&self, plan: &Workflow, needed: &HashSet<String>) -> Option<Rect> {
        plan.conditions
            .iter()
            .filter(|c| needed.contains(&c.id))
            .map(|c| workflow_images::region(c, self.size.0, self.size.1))
            .reduce(workflow_images::union)
    }

    pub fn observe(
        &mut self,
        plan: &Workflow,
        image: &DynamicImage,
        offset: (u32, u32),
        needed: &HashSet<String>,
        token: &Cancel,
    ) -> Result<Vec<Detection>> {
        self.images.retain(|id, _| needed.contains(id));
        if let Some(worker) = &mut self.ocr {
            worker.retain(needed);
        }
        let mut results = Vec::new();
        for condition in plan.conditions.iter().filter(|c| needed.contains(&c.id)) {
            token.check()?;
            let started = Instant::now();
            let roi = workflow_images::region(condition, self.size.0, self.size.1);
            let pixels = image
                .crop_imm(
                    roi.x as u32 - offset.0,
                    roi.y as u32 - offset.1,
                    roi.width,
                    roi.height,
                )
                .into_rgb8();
            let mut found = match &condition.detector {
                Detector::Image { threshold, .. } => {
                    if let Some((previous, result)) = self.images.get(&condition.id)
                        && *previous == pixels
                    {
                        result.clone()
                    } else {
                        let result = self
                            .templates
                            .get_mut(&condition.id)
                            .context("Image template is missing")?
                            .locate(&workflow_images::mat(&pixels)?, *threshold)?;
                        self.images
                            .insert(condition.id.clone(), (pixels, result.clone()));
                        result
                    }
                }
                Detector::Text {
                    text,
                    exact,
                    case_sensitive,
                } => {
                    let output = self.ocr.as_mut().context("OCR is unavailable")?.read(
                        &condition.id,
                        pixels,
                        text,
                        *exact,
                        *case_sensitive,
                    )?;
                    let mut found = Detection::default();
                    if let Some((rect, elapsed)) = output {
                        found.rect = rect;
                        found.matched = Some(found.rect.is_some());
                        found.elapsed_ms = elapsed;
                    }
                    found
                }
            };
            found.id = condition.id.clone();
            if let Some(rect) = &mut found.rect {
                rect.x += roi.x;
                rect.y += roi.y;
            }
            if !matches!(condition.detector, Detector::Text { .. }) {
                found.elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
            }
            if condition.absent {
                found.matched = found.matched.map(|yes| !yes);
                found.rect = None;
            }
            results.push(found);
        }
        Ok(results)
    }
}
