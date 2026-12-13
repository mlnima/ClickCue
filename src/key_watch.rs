use crate::{
    choices::{Choice, Grid},
    decision_action::Decision,
    jobs::Cancel,
    model::Model,
    model_choice::{answer, ask, question},
    operations::Op,
    sensitivity::{Sensitivity, Threshold},
};
use anyhow::{Context, Result};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

const REGIONS: [&str; 10] = [
    "Whole screen or unspecified",
    "Upper left",
    "Upper center",
    "Upper right",
    "Middle left",
    "Middle center",
    "Middle right",
    "Lower left",
    "Lower center",
    "Lower right",
];
const COLORS: [&str; 7] = ["White", "Green", "Red", "Blue", "Yellow", "Black", "Other"];
const LETTERS: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";
const DIGITS: &str = "0123456789";

pub struct KeyWatch {
    sensitivity: Sensitivity,
    pub grid: Grid,
    condition: Value,
    key: Value,
    previous: Option<String>,
    can_repeat: bool,
    confirming_repeat: bool,
    empty_frames: u8,
}

fn choices(instructions: &str, labels: impl IntoIterator<Item = impl Into<String>>) -> Value {
    let criteria = labels
        .into_iter()
        .enumerate()
        .map(|(i, label)| (format!("a{i}"), label.into()))
        .collect::<BTreeMap<_, _>>();
    question(instructions, criteria)
}

fn result<'a>(
    responses: &'a Map<String, Value>,
    name: &str,
    question: &Value,
) -> Result<(&'a str, f64)> {
    answer(
        question,
        responses.get(name).context("Missing cue decision")?,
    )
}

impl KeyWatch {
    pub fn plan(
        model: &mut Model,
        task: &str,
        image: Option<&str>,
        sensitivity: &Sensitivity,
        token: &Cancel,
    ) -> Result<Option<Self>> {
        let intent = choices(
            concat!(
                "Which task category explicitly describes the full request? Reserve the second ",
                "choice for a task that only watches and taps the key indicated by the visible cue."
            ),
            [
                "General interactive task; use the normal tools",
                "Repeatedly watch for a visual cue and tap the individual key it requests",
            ],
        );
        let region = choices(
            concat!(
                "Which exact screen region does the user explicitly say will contain the cue? ",
                "Choose whole screen if a location is unspecified."
            ),
            REGIONS,
        );
        let family = choices(
            concat!(
                "Which kind of key does the user explicitly say the on-screen cue can show? ",
                "Choose unspecified if the user does not restrict it to a letter or digit."
            ),
            [
                "Any key or unspecified",
                "One letter A through Z",
                "One digit 0 through 9",
            ],
        );
        let appearance = choices(
            concat!(
                "Which exact text color does the user require on the cue before pressing a key? ",
                "If the user names an acceptance color too, choose the color that requests input. ",
                "Choose any color if the user does not give a required cue color."
            ),
            ["Any color or unspecified"].into_iter().chain(COLORS),
        );
        let plan = ask(
            model,
            json!(task),
            image,
            &[
                ("intent", &intent),
                ("region", &region),
                ("family", &family),
                ("appearance", &appearance),
            ],
            token,
        )?;
        if !matches!(result(&plan, "intent", &intent)?, ("a1", p) if p >= 0.8) {
            return Ok(None);
        }
        let (keys, character) = match result(&plan, "family", &family)? {
            ("a1", p) if p > 0.5 => (LETTERS, "letter"),
            ("a2", p) if p > 0.5 => (DIGITS, "digit"),
            _ => return Ok(None),
        };
        let (region_id, confidence) = result(&plan, "region", &region)?;
        let grid = match region_id[1..].parse::<i32>()? {
            cell @ 1..=9 if confidence > 0.5 => Grid {
                x: (cell - 1) % 3 * 333,
                y: (cell - 1) / 3 * 333,
                size: 333,
            },
            _ => Grid::default(),
        };
        let (appearance_id, confidence) = result(&plan, "appearance", &appearance)?;
        if confidence <= 0.5 || appearance["criteria"][appearance_id] == "Other" {
            return Ok(None);
        }
        let condition = if appearance_id == "a0" {
            choices(
                "According to the user's task, is there a visible cue that requests input now?",
                [
                    "Wait for a cue that needs input",
                    "The visible cue currently requests input",
                ],
            )
        } else {
            let color = appearance["criteria"][appearance_id]
                .as_str()
                .context("Missing trigger color")?;
            choices(
                &format!(
                    concat!(
                        "Inspect the visible key instruction itself. Is its lettering {} ",
                        "and does it match the user's conditions for sending the key now?"
                    ),
                    color,
                ),
                [
                    format!(
                        "Wait. The cue is absent, already accepted, or its text is not {color}"
                    ),
                    format!("A visible key cue has {color} lettering and requests input now"),
                ],
            )
        };
        let key = choices(
            &format!(
                concat!(
                    "Read the single {0} in the larger key prompt in this image. ",
                    "Identify its exact {0} regardless of cue color."
                ),
                character,
            ),
            ["No key cue".to_owned()]
                .into_iter()
                .chain(keys.chars().map(|key| key.to_string())),
        );
        Ok(Some(Self {
            sensitivity: sensitivity.clone(),
            grid,
            condition,
            key,
            previous: None,
            can_repeat: false,
            confirming_repeat: false,
            empty_frames: 0,
        }))
    }

    pub fn choose(
        &mut self,
        model: &mut Model,
        task: &str,
        image: &str,
        token: &Cancel,
    ) -> Result<Decision> {
        let responses = self.read(model, task, image, token)?;
        self.decide(&responses)
    }

    fn read(
        &self,
        model: &mut Model,
        task: &str,
        image: &str,
        token: &Cancel,
    ) -> Result<Map<String, Value>> {
        ask(
            model,
            json!(task),
            Some(image),
            &[("gate", &self.condition), ("readKey", &self.key)],
            token,
        )
    }

    fn decide(&mut self, responses: &Map<String, Value>) -> Result<Decision> {
        let (stage, stage_p) = result(responses, "gate", &self.condition)?;
        let (key_id, key_p) = result(responses, "readKey", &self.key)?;
        let cue_confidence = self.sensitivity.value(Threshold::CueConfidence);
        if stage == "a0" && stage_p >= cue_confidence {
            self.can_repeat = true;
        }
        let other_key_p = responses["readKey"]["probabilities"]
            .as_object()
            .context("Missing key scores")?
            .iter()
            .filter(|(id, _)| id.as_str() != key_id)
            .filter_map(|(_, p)| p.as_f64())
            .reduce(f64::max)
            .unwrap_or(1.0);
        let clear_key = key_id != "a0"
            && key_p >= self.sensitivity.value(Threshold::KeyConfidence)
            && key_p - other_key_p >= self.sensitivity.value(Threshold::KeyMargin);
        let active = stage == "a1" && stage_p >= cue_confidence;
        if !active && !clear_key {
            self.empty_frames = self.empty_frames.saturating_add(1);
            if self.empty_frames >= 2 {
                self.previous = None;
            }
        } else {
            self.empty_frames = 0;
        }
        if active && clear_key {
            let key = self.key["criteria"][key_id]
                .as_str()
                .context("Missing key")?;
            let repeated = self.previous.as_deref() == Some(key);
            if !repeated || (self.can_repeat && self.confirming_repeat) {
                self.previous = Some(key.into());
                self.can_repeat = false;
                self.confirming_repeat = false;
                return Ok(Decision {
                    label: format!("Tap {key} once"),
                    action: Choice::Act(Op::Key {
                        key: key.to_ascii_lowercase(),
                        ms: 30,
                    }),
                    probability: key_p,
                    parameters: vec![json!({"cueProbability":stage_p})],
                });
            }
            // Seeing the same key again requires an inactive cue and two clear active frames.
            self.confirming_repeat = self.can_repeat;
        } else {
            self.confirming_repeat = false;
        }
        Ok(Decision {
            label: "Wait for a new key cue".into(),
            action: Choice::Observe,
            probability: stage_p,
            parameters: vec![],
        })
    }
}
