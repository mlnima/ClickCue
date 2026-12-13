use crate::{
    operations::Op,
    scope::Rect,
    workflow_types::{Detection, Step, StepKind, Workflow},
};
use anyhow::{Context, Result, bail};
use std::collections::{HashMap, HashSet};

pub enum Effect {
    Observe,
    Start(Op),
    Finish,
}

pub struct Machine {
    current: Option<String>,
    entered: u64,
    busy: bool,
    stable: HashMap<String, u64>,
    latched: HashSet<String>,
    pub count: u64,
    attempts: u64,
}

impl Machine {
    pub fn new(plan: &Workflow) -> Self {
        Self {
            current: Some(plan.entry.clone()),
            entered: 0,
            busy: false,
            stable: HashMap::new(),
            latched: HashSet::new(),
            count: 0,
            attempts: 0,
        }
    }

    pub fn step<'a>(&self, plan: &'a Workflow) -> Option<&'a Step> {
        plan.steps
            .iter()
            .find(|step| Some(&step.id) == self.current.as_ref())
    }

    pub fn busy(&self) -> bool {
        self.busy
    }

    pub fn needed(&self, plan: &Workflow) -> HashSet<String> {
        let mut ids = plan
            .interrupts
            .iter()
            .map(|r| r.condition.clone())
            .collect::<HashSet<_>>();
        if !self.busy
            && let Some(step) = self.step(plan)
        {
            match &step.kind {
                StepKind::Wait { condition, .. } | StepKind::Check { condition, .. } => {
                    ids.insert(condition.clone());
                }
                StepKind::Action {
                    target: Some(id), ..
                } => {
                    ids.insert(id.clone());
                }
                _ => {}
            }
        }
        ids
    }

    fn ready(&self, plan: &Workflow, id: &str, now: u64) -> bool {
        self.stable.get(id).is_some_and(|since| {
            plan.conditions
                .iter()
                .find(|c| c.id == id)
                .is_some_and(|c| now.saturating_sub(*since) >= c.stable_ms)
        })
    }

    pub fn update(&mut self, plan: &Workflow, found: &[Detection], now: u64) -> Option<String> {
        for c in &plan.conditions {
            let matched = found.iter().find(|d| d.id == c.id).and_then(|d| d.matched);
            if matched == Some(true) {
                self.stable.entry(c.id.clone()).or_insert(now);
            } else {
                self.stable.remove(&c.id);
            }
            if matched == Some(false) {
                self.latched.remove(&c.id);
            }
        }
        // List order is priority. A rule rearms only after an observed disappearance.
        for rule in &plan.interrupts {
            if !self.latched.contains(&rule.condition) && self.ready(plan, &rule.condition, now) {
                self.latched.insert(rule.condition.clone());
                self.enter(Some(rule.next.clone()), now);
                return Some(rule.name.clone());
            }
        }
        None
    }

    fn enter(&mut self, next: Option<String>, now: u64) {
        self.current = next;
        self.entered = now;
        self.busy = false;
    }

    pub fn complete(&mut self, plan: &Workflow, now: u64) {
        let next = self.step(plan).and_then(|s| s.next.clone());
        self.count += 1;
        self.enter(next, now);
    }

    pub fn tick(
        &mut self,
        plan: &Workflow,
        found: &[Detection],
        area: Rect,
        now: u64,
    ) -> Result<Effect> {
        if self.busy {
            return Ok(Effect::Observe);
        }
        let Some(step) = self.step(plan) else {
            return Ok(Effect::Finish);
        };
        let elapsed = now.saturating_sub(self.entered);
        if elapsed < step.delay_ms {
            return Ok(Effect::Observe);
        }
        match &step.kind {
            StepKind::Start | StepKind::Delay => {
                self.enter(step.next.clone(), now);
                Ok(Effect::Observe)
            }
            StepKind::Check {
                condition,
                on_miss,
                operation,
            } => {
                let hit = found.iter().find(|d| &d.id == condition);
                match hit.and_then(|d| d.matched) {
                    Some(true) if self.ready(plan, condition, now) => {
                        if let Some(operation) = operation {
                            let rect =
                                hit.and_then(|d| d.rect).context("Missing match position")?;
                            let operation =
                                crate::workflow_operation::located(operation.clone(), rect, area);
                            self.begin(plan)?;
                            return Ok(Effect::Start(operation));
                        }
                        self.enter(step.next.clone(), now);
                    }
                    Some(false) => self.enter(on_miss.clone(), now),
                    _ => {}
                }
                Ok(Effect::Observe)
            }
            StepKind::Finish => Ok(Effect::Finish),
            StepKind::Wait {
                condition,
                timeout_ms,
                on_timeout,
                operation,
            } => {
                if self.ready(plan, condition, now) {
                    if let Some(operation) = operation {
                        let rect = found
                            .iter()
                            .find(|d| &d.id == condition)
                            .and_then(|d| d.rect)
                            .context("Missing match position")?;
                        let operation =
                            crate::workflow_operation::located(operation.clone(), rect, area);
                        self.begin(plan)?;
                        return Ok(Effect::Start(operation));
                    }
                    let next = step.next.clone();
                    self.enter(next, now);
                } else if elapsed - step.delay_ms >= *timeout_ms {
                    let next = on_timeout.clone().context("Wait condition timed out")?;
                    self.enter(Some(next), now);
                }
                Ok(Effect::Observe)
            }
            StepKind::Action {
                operation,
                target,
                timeout_ms,
            } => {
                let mut operation = operation.clone();
                if let Some(id) = target {
                    let hit = found
                        .iter()
                        .find(|d| &d.id == id && d.matched == Some(true));
                    if !self.ready(plan, id, now) || hit.and_then(|d| d.rect).is_none() {
                        if elapsed - step.delay_ms >= *timeout_ms {
                            bail!("Action target timed out");
                        }
                        return Ok(Effect::Observe);
                    }
                    let rect = hit.and_then(|d| d.rect).context("Missing match position")?;
                    operation = crate::workflow_operation::located(operation, rect, area);
                }
                self.begin(plan)?;
                Ok(Effect::Start(operation))
            }
        }
    }

    fn begin(&mut self, plan: &Workflow) -> Result<()> {
        if plan.max_steps.is_some_and(|limit| self.attempts >= limit) {
            bail!("Workflow action limit reached");
        }
        self.busy = true;
        self.attempts += 1;
        Ok(())
    }
}
