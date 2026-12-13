use crate::model_questions::ModelQuestion;
use anyhow::Result;
use serde::Serialize;
use serde_json::{Value, json};

const MCP_BATCH_SIZE: usize = 25;

#[derive(Serialize)]
pub struct Entry {
    n: u64,
    choice: String,
    probability: Option<f64>,
    result: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
    #[serde(skip)]
    questions: Vec<ModelQuestion>,
}

#[derive(Default)]
pub struct TaskTrace {
    run: u64,
    revision: u64,
    prompt: Option<String>,
    outcome: Option<String>,
    entries: Vec<Entry>,
    completed: usize,
}

impl TaskTrace {
    pub fn begin(&mut self, prompt: &str) {
        self.reset();
        self.prompt = Some(prompt.to_owned());
    }

    pub fn reset(&mut self) {
        self.run += 1;
        self.revision += 1;
        self.prompt = None;
        self.outcome = None;
        self.entries.clear();
        self.completed = 0;
    }

    pub fn choose(
        &mut self,
        n: u64,
        choice: &str,
        probability: Option<f64>,
        questions: Vec<ModelQuestion>,
    ) {
        if self.prompt.is_none() {
            return;
        }
        self.entries.push(Entry {
            n,
            choice: choice.to_owned(),
            probability,
            result: Value::Null,
            error: None,
            questions,
        });
        self.revision += 1;
    }

    pub fn complete_step(&mut self, result: Value) {
        if let Some(entry) = self.entries.last_mut() {
            entry.result = result;
            self.completed = self.entries.len();
            self.revision += 1;
        }
    }

    pub fn finish(&mut self, result: &Result<()>) {
        if self.prompt.is_none() {
            return;
        }
        self.outcome = Some(match result {
            Ok(()) => "Task complete".into(),
            Err(error) => format!("{error:#}"),
        });
        if self.completed < self.entries.len()
            && let Err(error) = result
            && let Some(entry) = self.entries.last_mut()
        {
            entry.error = Some(format!("{error:#}"));
        }
        self.revision += 1;
    }

    pub fn after(&self, n: u64) -> Vec<&Entry> {
        self.entries[..self.completed]
            .iter()
            .filter(|entry| entry.n > n)
            .take(MCP_BATCH_SIZE)
            .collect()
    }

    pub fn pending(&self) -> Option<&str> {
        if self.completed < self.entries.len() && self.outcome.is_none() {
            self.entries.last().map(|entry| entry.choice.as_str())
        } else {
            None
        }
    }

    pub fn chat(&self, request: &Value) -> Value {
        let same_run = request["run"].as_u64() == Some(self.run);
        if same_run && request["revision"].as_u64() == Some(self.revision) {
            return Value::Null;
        }
        let start = if same_run {
            request["after"]
                .as_u64()
                .unwrap_or(0)
                .min(self.completed as u64) as usize
        } else {
            0
        };
        json!({
            "run": self.run, "revision": self.revision, "prompt": self.prompt,
            "outcome": self.outcome, "start": start,
            "entries": self.entries[start..], "completed": self.completed,
        })
    }

    pub fn questions(&self, request: &Value) -> Value {
        if request["run"].as_u64() == Some(self.run)
            && let Some(n) = request["step"].as_u64()
            && let Ok(i) = usize::try_from(n)
            && let Some(entry) = self.entries.get(i.saturating_sub(1))
            && entry.n == n
        {
            return json!(entry.questions);
        }
        Value::Null
    }
}
