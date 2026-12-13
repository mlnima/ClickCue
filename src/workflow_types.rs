use crate::{
    operations::Op,
    scope::{Rect, Scope},
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Position {
    pub x: f64,
    pub y: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Workflow {
    pub id: String,
    pub name: String,
    pub scope: Option<Scope>,
    pub entry: String,
    pub scan_ms: u64,
    pub ocr_ms: u64,
    pub max_steps: Option<u64>,
    pub conditions: Vec<Condition>,
    pub steps: Vec<Step>,
    pub interrupts: Vec<Interrupt>,
    #[serde(default)]
    pub inputs: Vec<WorkflowInput>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkflowInput {
    pub id: String,
    pub label: String,
    pub value: String,
    pub required: bool,
}

impl Default for Workflow {
    fn default() -> Self {
        let mut start = step_default();
        start.name = "Start".into();
        start.kind = StepKind::Start;
        start.position = Some(Position { x: 80.0, y: 180.0 });
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            name: "New workflow".into(),
            scope: None,
            entry: start.id.clone(),
            scan_ms: 16,
            ocr_ms: 16,
            max_steps: None,
            conditions: vec![],
            steps: vec![start],
            interrupts: vec![],
            inputs: vec![],
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Condition {
    pub id: String,
    pub name: String,
    pub region: Option<Rect>,
    pub absent: bool,
    pub stable_ms: u64,
    pub detector: Detector,
    #[serde(default)]
    pub reference_size: Option<[u32; 2]>,
    #[serde(default)]
    pub text_input: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum Detector {
    Image {
        template: String,
        threshold: f64,
        scales: Vec<f64>,
    },
    Text {
        text: String,
        exact: bool,
        case_sensitive: bool,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Step {
    pub id: String,
    pub name: String,
    pub delay_ms: u64,
    pub next: Option<String>,
    pub kind: StepKind,
    #[serde(default)]
    pub position: Option<Position>,
    #[serde(default)]
    pub text_input: Option<String>,
    #[serde(default)]
    pub replace_text: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum StepKind {
    Start,
    Delay,
    Check {
        condition: String,
        on_miss: Option<String>,
        operation: Option<Op>,
    },
    Action {
        operation: Op,
        target: Option<String>,
        timeout_ms: u64,
    },
    Wait {
        condition: String,
        timeout_ms: u64,
        on_timeout: Option<String>,
        #[serde(default)]
        operation: Option<Op>,
    },
    Finish,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Interrupt {
    pub id: String,
    pub name: String,
    pub condition: String,
    pub next: String,
    #[serde(default)]
    pub position: Option<Position>,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Detection {
    pub id: String,
    pub matched: Option<bool>,
    pub rect: Option<Rect>,
    pub score: Option<f64>,
    pub elapsed_ms: f64,
}

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub workflow: String,
    pub step: String,
    pub node: String,
    pub frames: u64,
    pub actions: u64,
    pub capture_ms: f64,
    pub detection_ms: f64,
    pub detections: Vec<Detection>,
    pub events: Vec<String>,
}

pub fn condition_default() -> Condition {
    Condition {
        id: uuid::Uuid::new_v4().to_string(),
        name: String::new(),
        region: None,
        absent: false,
        stable_ms: 0,
        reference_size: None,
        text_input: None,
        detector: Detector::Image {
            template: String::new(),
            threshold: 0.95,
            scales: vec![1.0],
        },
    }
}

pub fn step_default() -> Step {
    Step {
        id: uuid::Uuid::new_v4().to_string(),
        name: String::new(),
        delay_ms: 0,
        next: None,
        kind: StepKind::Finish,
        position: None,
        text_input: None,
        replace_text: false,
    }
}
