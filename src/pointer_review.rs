use crate::{
    input::Point,
    jobs::Cancel,
    model::Model,
    model_choice::{answer, ask, question},
    pointer_axes::{AxisQuestions, result_area},
    pointer_intent::{PointerIntent, exact_label},
    pointer_view::{Area, grid_view, marker_view, ruler_view},
    sensitivity::{Sensitivity, Threshold},
};
use anyhow::{Context, Result};
use image::DynamicImage;
use serde_json::{Value, json};
use std::collections::BTreeMap;

const SECTIONS: [&str; 9] = [
    "upper left",
    "upper center",
    "upper right",
    "middle left",
    "center",
    "middle right",
    "lower left",
    "lower center",
    "lower right",
];

pub struct Questions {
    sensitivity: Sensitivity,
    state: Value,
    region: Value,
    axes: AxisQuestions,
    placement: Value,
    identity: Value,
    field: Option<(Point, Value)>,
}

impl Questions {
    pub fn new(
        task: &str,
        intent: &PointerIntent,
        field_point: Option<Point>,
        sensitivity: &Sensitivity,
    ) -> Self {
        let target = intent
            .target
            .as_deref()
            .unwrap_or(if intent.text.is_some() {
                "the editable field requested next in the task"
            } else {
                "the exact control or location requested next in the task"
            });
        let mut sections = SECTIONS
            .iter()
            .enumerate()
            .map(|(i, label)| {
                (
                    i.to_string(),
                    format!("The target center is in the {label}"),
                )
            })
            .collect::<BTreeMap<_, _>>();
        sections.insert(
            "missing".into(),
            "The requested control is absent in this image".into(),
        );
        let label = exact_label(target).map(|name| format!("the control labeled “{name}”"));
        let target = label.as_deref().unwrap_or(target);
        let mut identity = json!({
            "target": format!("The marker is on {target}"),
            "other": "The marker is on a different control or row",
            "none": "The marker is on blank background or outside the controls"
        });
        let result = intent.result_value().map(|value| {
            let field = PointerIntent::named(task)
                .into_iter()
                .find(|other| other.text.as_deref() == Some(value))
                .and_then(|other| other.target)
                .unwrap_or_else(|| "the query field".into());
            identity["field"] = json!(format!(
                "The marker is on {field}, which contains “{value}”"
            ));
            let field = if field_point.is_some() {
                "the cyan-marked query field"
            } else {
                &field
            };
            format!("the result item containing “{value}” separate from {field}")
        });
        let location = result.as_deref().unwrap_or(target);
        Self {
            sensitivity: sensitivity.clone(),
            state: json!({
                "task":task,"target":target,"description":intent.target,"textToEnter":intent.text
            }),
            region: question(
                &format!("Which grid section contains the center of the control “{location}”?"),
                sections,
            ),
            axes: AxisQuestions::new(location),
            field: field_point.map(|point| {
                let comparison = question(
                    concat!(
                        "Compare the cyan square with the yellow one. Are their centers ",
                        "within the same visible area, such as a single field, or inside ",
                        "distinct controls?"
                    ),
                    json!({
                        "different": "Each square center is on a different control",
                        "same": "Both square centers are inside the same control"
                    }),
                );
                (point, comparison)
            }),
            placement: question(
                &format!(
                    concat!(
                        "A yellow square surrounds a candidate click pixel. Does the complete ",
                        "square lie inside the visible boundary of “{}”? Inspect the whole ",
                        "square and the control around it. Choose outside if any part ",
                        "touches an edge, background, or a different control."
                    ),
                    target
                ),
                json!({
                    "inside": format!("The yellow square is fully inside {target}"),
                    "outside": "The square crosses a boundary or the target is unclear"
                }),
            ),
            identity: question(
                concat!(
                    "Which control contains the center of the yellow square? Read its entire ",
                    "visible label when specified. Use the described location if labels ",
                    "repeat. Nearby labels can belong to a different row or button. ",
                    "Choose no control for blank background."
                ),
                identity,
            ),
        }
    }

    pub fn search_area(
        &self,
        model: &mut Model,
        image: &DynamicImage,
        token: &Cancel,
    ) -> Result<Area> {
        match self.field {
            Some((field, _)) => result_area(model, image, field, &self.state, token),
            None => Ok(Area::full(image)),
        }
    }

    pub fn sections(
        &self,
        model: &mut Model,
        pixels: &DynamicImage,
        area: Area,
        token: &Cancel,
    ) -> Result<Vec<u32>> {
        let replies = ask(
            model,
            self.state.clone(),
            Some(&grid_view(pixels, area)?),
            &[("region", &self.region)],
            token,
        )?;
        let response = &replies["region"];
        let (selected, probability) = answer(&self.region, response)?;
        let Ok(first) = selected.parse::<u32>() else {
            return Ok(vec![]);
        };
        let mut alternates = (0..SECTIONS.len() as u32)
            .filter(|&i| i != first)
            .filter_map(|i| {
                response["probabilities"][i.to_string()]
                    .as_f64()
                    .map(|p| (i, p))
            })
            .filter(|&(_, p)| p >= probability * 0.4)
            .collect::<Vec<_>>();
        alternates.sort_by(|a, b| b.1.total_cmp(&a.1));
        let count = if self.field.is_some() { 2 } else { 1 };
        Ok([first]
            .into_iter()
            .chain(alternates.into_iter().take(count).map(|(i, _)| i))
            .collect())
    }

    pub fn points(
        &self,
        model: &mut Model,
        pixels: &DynamicImage,
        area: Area,
        token: &Cancel,
    ) -> Result<Vec<Point>> {
        let replies = ask(
            model,
            self.state.clone(),
            Some(&ruler_view(pixels, area)?),
            &[("column", &self.axes.column), ("row", &self.axes.row)],
            token,
        )?;
        self.axes.points(area, &replies["column"], &replies["row"])
    }

    pub fn verifies(
        &self,
        model: &mut Model,
        pixels: &DynamicImage,
        point: Point,
        token: &Cancel,
    ) -> Result<bool> {
        let full = Area::full(pixels);
        let mut crop = full.around(
            point,
            (full.width / 3).clamp(280, 1000),
            (full.height / 3).clamp(180, 640),
        );
        let mut questions = vec![("identity", &self.identity), ("placement", &self.placement)];
        if let Some((field, question)) = &self.field {
            if *field == point {
                return Ok(false);
            }
            crop = crop.include(*field, full);
            questions.push(("separate", question));
        }
        let image = marker_view(pixels, crop, point, 6, 1)?;
        let replies = ask(model, self.state.clone(), Some(&image), &questions, token)?;
        let identity = &replies["identity"];
        let (selected, probability) = answer(&self.identity, identity)?;
        let (placement, confidence) = answer(&self.placement, &replies["placement"])?;
        if selected != "target"
            || lead(identity, selected, probability)?
                < self.sensitivity.value(Threshold::ClickTargetMargin)
            || placement != "inside"
        {
            return Ok(false);
        }
        if let Some((_, question)) = &self.field {
            let reply = &replies["separate"];
            let (choice, probability) = answer(question, reply)?;
            if choice != "different"
                || lead(reply, choice, probability)?
                    < self.sensitivity.value(Threshold::ClickFieldMargin)
            {
                return Ok(false);
            }
        }
        if probability >= self.sensitivity.value(Threshold::ClickTargetConfidence)
            && confidence >= self.sensitivity.value(Threshold::ClickPlacementConfidence)
        {
            return Ok(true);
        }
        let detail = full.around(
            point,
            (full.width / 7).clamp(150, 520),
            (full.height / 10).clamp(64, 220),
        );
        let image = marker_view(pixels, detail, point, 7, 2)?;
        let surface = question(
            "Which surface contains the exact center of the marked square?",
            json!({
                "inside": "Inside the button, text label, field or selectable item",
                "outside": "On an edge or the background outside that control",
            }),
        );
        let replies = ask(
            model,
            self.state.clone(),
            Some(&image),
            &[("surface", &surface)],
            token,
        )?;
        Ok(answer(&surface, &replies["surface"])?.0 == "inside")
    }
}

fn lead(reply: &Value, choice: &str, probability: f64) -> Result<f64> {
    let alternative = reply["probabilities"]
        .as_object()
        .context("Missing pointer probabilities")?
        .iter()
        .filter(|(name, _)| name.as_str() != choice)
        .filter_map(|(_, value)| value.as_f64())
        .fold(0.0, f64::max);
    Ok(probability - alternative)
}
