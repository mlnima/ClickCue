use crate::{
    jobs::Cancel,
    state::Shared,
    workflow_detector::Observer,
    workflow_types::{Report, Workflow},
};
use anyhow::{Result, ensure};
use image::DynamicImage;
use std::time::Instant;

pub fn run(state: &Shared, plan: &Workflow, image: &DynamicImage, token: &Cancel) -> Result<()> {
    let mut observer = Observer::open(state, plan, (image.width(), image.height()), token)?;
    let needed = plan.conditions.iter().map(|c| c.id.clone()).collect();
    let started = Instant::now();
    loop {
        token.check()?;
        let tick = Instant::now();
        let detections = observer.observe(plan, image, (0, 0), &needed, token)?;
        let done = detections.iter().all(|d| d.matched.is_some());
        *state.workflow.lock() = Report {
            workflow: plan.id.clone(),
            step: "Condition test · no input sent".into(),
            frames: 1,
            detections,
            detection_ms: tick.elapsed().as_secs_f64() * 1000.0,
            ..Default::default()
        };
        if done {
            return Ok(());
        }
        ensure!(started.elapsed().as_secs() < 60, "OCR test timed out");
        token.wait(20)?;
    }
}
