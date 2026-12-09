use crate::choices::Grid;
use anyhow::{Result, bail, ensure};
use std::collections::VecDeque;

#[derive(PartialEq)]
struct Step {
    view: Grid,
    scene: u64,
    label: String,
}

pub struct History {
    steps: VecDeque<Step>,
    retries: usize,
    misses: usize,
}

impl History {
    pub fn new(retries: u16) -> Self {
        Self {
            steps: VecDeque::new(),
            retries: usize::from(retries),
            misses: 0,
        }
    }

    pub fn missed_target(&mut self) -> Result<()> {
        self.misses += 1;
        ensure!(
            self.misses <= self.retries,
            "Could not verify a click target after {} attempt(s)",
            self.misses
        );
        Ok(())
    }

    pub fn acted(&mut self) {
        self.misses = 0;
    }

    pub fn recent(&self) -> Vec<&str> {
        self.steps
            .iter()
            .skip(self.steps.len().saturating_sub(6))
            .map(|s| s.label.as_str())
            .collect()
    }

    pub fn track(&mut self, view: Grid, scene: u64, label: &str) -> Result<()> {
        let repeats = self.retries + 2;
        if self.steps.len() == 4 * repeats {
            self.steps.pop_front();
        }
        self.steps.push_back(Step {
            view,
            scene,
            label: label.to_owned(),
        });
        let steps = self.steps.make_contiguous();
        for period in 1..=4 {
            if let Some(tail) = steps
                .len()
                .checked_sub(repeats * period)
                .map(|i| &steps[i..])
                && tail
                    .chunks_exact(period)
                    .all(|chunk| chunk == &tail[..period])
            {
                bail!("Stopped before repeating an action cycle on the same observed screen");
            }
        }
        Ok(())
    }
}
