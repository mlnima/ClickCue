use serde::Serialize;
use serde_json::Value;

#[derive(Serialize)]
pub struct ModelQuestion {
    question: String,
    answers: Vec<ModelAnswer>,
}

#[derive(Serialize)]
struct ModelAnswer {
    text: String,
    probability: Option<f64>,
    selected: bool,
}

pub fn from_request(request: &Value, response: &Value) -> Vec<ModelQuestion> {
    let Some(questions) = request["questions"].as_object() else {
        return vec![];
    };
    questions
        .iter()
        .filter_map(|(name, question)| {
            let reply = &response["answers"][name.as_str()];
            let selected = reply["choice"].as_str();
            let answers = question["criteria"]
                .as_object()?
                .iter()
                .map(|(id, criterion)| ModelAnswer {
                    text: criterion.as_str().unwrap_or(id).to_owned(),
                    probability: reply["probabilities"][id.as_str()]
                        .as_f64()
                        .filter(|value| (0.0..=1.0).contains(value)),
                    selected: selected == Some(id.as_str()),
                })
                .collect();
            Some(ModelQuestion {
                question: question["instructions"].as_str()?.to_owned(),
                answers,
            })
        })
        .collect()
}
