use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "camelCase")]
pub enum Threshold {
    ClickTargetMargin,
    ClickFieldMargin,
    ClickTargetConfidence,
    ClickPlacementConfidence,
    CueConfidence,
    KeyConfidence,
    KeyMargin,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(transparent)]
pub struct Sensitivity(BTreeMap<Threshold, f64>);

#[derive(Serialize)]
pub struct Field {
    key: Threshold,
    group: &'static str,
    label: &'static str,
    default: f64,
    help: &'static str,
}

const FIELDS: &[Field] = &[
    Field {
        key: Threshold::ClickTargetMargin,
        group: "Click targeting",
        label: "Target score lead",
        default: 0.18,
        help: "Required lead over the next most likely target, in percentage points.",
    },
    Field {
        key: Threshold::ClickFieldMargin,
        group: "Click targeting",
        label: "Separate control score lead",
        default: 0.06,
        help: "Required lead when distinguishing a result from the previously filled field.",
    },
    Field {
        key: Threshold::ClickTargetConfidence,
        group: "Click targeting",
        label: "Target confidence for direct acceptance",
        default: 0.85,
        help: "Below this score, the agent checks a closer view before accepting the click.",
    },
    Field {
        key: Threshold::ClickPlacementConfidence,
        group: "Click targeting",
        label: "Placement confidence for direct acceptance",
        default: 0.55,
        help: "Confidence that the point is inside the control; lower scores need a closer view.",
    },
    Field {
        key: Threshold::CueConfidence,
        group: "Visual key cues",
        label: "Cue confidence",
        default: 0.6,
        help: "Minimum confidence that a visual key cue is active or inactive.",
    },
    Field {
        key: Threshold::KeyConfidence,
        group: "Visual key cues",
        label: "Key confidence",
        default: 0.2,
        help: "Minimum confidence in the key identified in a visual cue.",
    },
    Field {
        key: Threshold::KeyMargin,
        group: "Visual key cues",
        label: "Key score lead",
        default: 0.07,
        help: "Required lead over the next most likely key, in percentage points.",
    },
];

impl Sensitivity {
    pub fn value(&self, key: Threshold) -> f64 {
        self.0.get(&key).copied().unwrap_or_else(|| {
            FIELDS
                .iter()
                .find(|field| field.key == key)
                .expect("Every sensitivity threshold has a definition")
                .default
        })
    }

    pub fn validate(&self) -> Result<()> {
        for value in self.0.values() {
            ensure!(
                value.is_finite() && (0.0..=1.0).contains(value),
                "Sensitivity values must be between 0 and 1"
            );
        }
        Ok(())
    }
}

pub fn fields() -> Value {
    json!(FIELDS)
}
