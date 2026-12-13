use crate::{
    agent_session::{PointerFrame, Session},
    input::Point,
    jobs::Cancel,
    model::Model,
    operations::Op,
    pointer_intent::PointerIntent,
    pointer_review::Questions,
    pointer_view::{Area, mark_field},
    scope::PixelTarget,
    sensitivity::Sensitivity,
};
use anyhow::Result;
use image::DynamicImage;

pub struct Request<'a> {
    pub task: &'a str,
    pub intent: &'a PointerIntent,
    pub last_fill: Option<PixelTarget>,
    pub sensitivity: &'a Sensitivity,
}

pub fn locate(
    session: &mut Session,
    model: &mut Model,
    frame: &PointerFrame,
    request: Request<'_>,
    token: &Cancel,
) -> Result<Option<Op>> {
    let Request {
        task,
        intent,
        last_fill,
        sensitivity,
    } = request;
    frame.check_pixel_dimensions()?;
    let field = last_fill
        .filter(|target| {
            intent.result_value().is_some()
                && (target.width, target.height) == (frame.pixels.width(), frame.pixels.height())
        })
        .map(|target| Point {
            x: target.x,
            y: target.y,
        });
    let marked = field.map(|point| mark_field(&frame.pixels, point));
    let pixels = marked.as_ref().unwrap_or(&frame.pixels);
    let questions = Questions::new(task, intent, field, sensitivity);
    let point = choose_point(model, &questions, intent, pixels, token, |point| {
        if intent.text.is_some() {
            return session.editable_at(&frame.observation, point, token);
        }
        Ok(None)
    })?;
    Ok(point.map(|point| Op::ClickPixel {
        target: PixelTarget {
            x: point.x,
            y: point.y,
            width: frame.pixels.width(),
            height: frame.pixels.height(),
        },
        text: intent.text.clone(),
    }))
}

fn choose_point(
    model: &mut Model,
    questions: &Questions,
    intent: &PointerIntent,
    pixels: &DynamicImage,
    token: &Cancel,
    mut confirm_hit: impl FnMut(Point) -> Result<Option<bool>>,
) -> Result<Option<Point>> {
    let full = Area::full(pixels);
    let search = if let Some(hint) = intent.hint {
        let center = hint.center();
        let project = |offset, size| (i64::from(size) * i64::from(offset) / 1000) as i32;
        full.around(
            Point {
                x: project(center.x, full.width),
                y: project(center.y, full.height),
            },
            (full.width / 2).max(1),
            (full.height / 2).max(1),
        )
    } else {
        questions.search_area(model, pixels, token)?
    };
    let mut checked = Vec::new();
    let mut refined = false;
    let mut verify =
        |model: &mut Model, point| -> Result<bool> {
            if checked.contains(&point) {
                return Ok(false);
            }
            checked.push(point);
            Ok(confirm_hit(point)? != Some(false)
                && questions.verifies(model, pixels, point, token)?)
        };
    for section in questions.sections(model, pixels, search, token)? {
        let coarse = search.section(section).center();
        let focus = search.around(
            coarse,
            (search.width / 2).max(1),
            (search.height / 2).max(1),
        );
        let mut candidates = questions.points(model, pixels, focus, token)?.into_iter();
        if let Some(estimate) = candidates.next() {
            if verify(model, estimate)? {
                return Ok(Some(estimate));
            }
            if !refined {
                refined = true;
                let zoom = search.around(
                    estimate,
                    (focus.width / 2).max(1),
                    (focus.height / 2).max(1),
                );
                for point in questions
                    .points(model, pixels, zoom, token)?
                    .into_iter()
                    .take(2)
                {
                    if verify(model, point)? {
                        return Ok(Some(point));
                    }
                }
            }
        }
        for point in candidates.chain([coarse]) {
            if verify(model, point)? {
                return Ok(Some(point));
            }
        }
    }
    Ok(None)
}
