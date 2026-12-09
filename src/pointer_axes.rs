use crate::{
    input::Point,
    jobs::Cancel,
    model::Model,
    model_choice::{answer, ask, question},
    pointer_view::{Area, COLUMNS, ROWS, field_axes},
};
use anyhow::Result;
use image::DynamicImage;
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub struct AxisQuestions {
    pub column: Value,
    pub row: Value,
}

struct AxisEstimate {
    center: f64,
    alternate: Option<f64>,
    uncertain: bool,
}

impl AxisQuestions {
    pub fn new(target: &str) -> Self {
        Self {
            column: axis_question(target, "gold-letter column", COLUMNS, |i| {
                format!("Column {}", char::from(b'A' + i as u8))
            }),
            row: axis_question(target, "gold-number row", ROWS, |i| {
                format!("Row {}", i + 1)
            }),
        }
    }

    pub fn points(&self, area: Area, column: &Value, row: &Value) -> Result<Vec<Point>> {
        let Some(x) = axis_positions(&self.column, column, COLUMNS)? else {
            return Ok(vec![]);
        };
        let Some(y) = axis_positions(&self.row, row, ROWS)? else {
            return Ok(vec![]);
        };
        if x.uncertain && y.uncertain {
            return Ok(vec![]);
        }
        let blend = |axis: &AxisEstimate| {
            axis.alternate
                .filter(|&next| (axis.center - next).abs() == 1.0)
                .map_or(axis.center, |next| (axis.center + next) / 2.0)
        };
        let (col, row) = (blend(&x), blend(&y));
        let mut guesses = vec![area.ruler_point(col, row)];
        for point in [
            Some(area.ruler_point(x.center, y.center)),
            y.alternate
                .map(|alternate| area.ruler_point(col, alternate)),
            x.alternate
                .map(|alternate| area.ruler_point(alternate, row)),
        ]
        .into_iter()
        .flatten()
        {
            if !guesses.contains(&point) {
                guesses.push(point);
            }
        }
        Ok(guesses)
    }
}

fn axis_question(target: &str, axis: &str, size: u32, label: impl Fn(u32) -> String) -> Value {
    let mut criteria = (0..size)
        .map(|i| (format!("{i:02}"), label(i)))
        .collect::<BTreeMap<_, _>>();
    criteria.insert(
        "missing".into(),
        "The requested control is absent or ambiguous".into(),
    );
    question(
        &format!("Which {axis} contains the center of the target “{target}” or its visible text?"),
        criteria,
    )
}

fn axis_positions(question: &Value, reply: &Value, size: u32) -> Result<Option<AxisEstimate>> {
    let (selected, p) = answer(question, reply)?;
    let mut ranked = (0..size)
        .filter_map(|i| {
            reply["probabilities"][format!("{i:02}")]
                .as_f64()
                .map(|probability| (i, probability))
        })
        .collect::<Vec<_>>();
    ranked.sort_by(|a, b| b.1.total_cmp(&a.1));
    let Some(&(first, confidence)) = ranked.first() else {
        return Ok(None);
    };
    let uncertain = selected == "missing";
    if uncertain && confidence < p * 0.4 {
        return Ok(None);
    }
    let alternate = ranked
        .get(1)
        .copied()
        .filter(|&(_, probability)| probability >= confidence * 0.45)
        .map(|(i, _)| f64::from(i));
    Ok(Some(AxisEstimate {
        center: f64::from(first),
        alternate,
        uncertain,
    }))
}

pub fn result_area(
    model: &mut Model,
    pixels: &DynamicImage,
    field: Point,
    state: &Value,
    token: &Cancel,
) -> Result<Area> {
    let question_x = question(
        "Where does the separate result appear relative to the vertical cyan line?",
        json!({
            "left": "The result is to the left of the line",
            "right": "The result is to the right of the line",
            "unclear": "The result overlaps the line or is unclear"
        }),
    );
    let question_y = question(
        concat!(
            "Find the separate matching result, using its full label. In which direction ",
            "does that label appear from the horizontal cyan line through the query field?"
        ),
        json!({
            "above": "The matching result appears above the line",
            "below": "The matching result appears below the line",
            "unclear": "The result overlaps the line or is unclear"
        }),
    );
    let image = field_axes(pixels, field)?;
    let replies = ask(
        model,
        state.clone(),
        Some(&image),
        &[("horizontal", &question_x), ("vertical", &question_y)],
        token,
    )?;
    let (side_x, confidence_x) = answer(&question_x, &replies["horizontal"])?;
    let (side_y, confidence_y) = answer(&question_y, &replies["vertical"])?;
    let side = if side_y != "unclear" && confidence_y >= 0.42 {
        side_y
    } else if confidence_x >= 0.55 {
        side_x
    } else {
        "unclear"
    };
    Ok(Area::full(pixels).on_side_of(field, side))
}
