use crate::{
    device::Device,
    input::{Action, Point},
    jobs::Cancel,
    scope::{self, PixelTarget, Rect, Scope},
};
use anyhow::{Result, bail, ensure};
use enigo::Button;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Op {
    Click {
        point: Point,
    },
    ClickPixel {
        target: PixelTarget,
        text: Option<String>,
    },
    Hold {
        point: Point,
        ms: u64,
    },
    Key {
        key: String,
        ms: u64,
    },
    Relative {
        dx: i32,
        dy: i32,
    },
    Drag {
        from: Point,
        to: Point,
        ms: u64,
    },
    Move {
        point: Point,
    },
    Scroll {
        point: Point,
        dy: i32,
    },
    Fill {
        point: Point,
        text: String,
    },
    Select {
        point: Point,
        value: String,
    },
    Navigate {
        url: String,
    },
    Read,
}

pub fn desktop(scope: &Scope, expected: Rect, op: &Op, token: &Cancel) -> Result<Option<i64>> {
    token.check()?;
    ensure!(
        scope::bounds(scope)? == expected,
        "Target geometry changed. Observe the target again"
    );
    #[cfg(windows)]
    if let Op::ClickPixel { target, text } = op {
        let point = expected.pixel(target)?;
        return crate::directed::click_pixel(scope, expected, point, text.as_deref(), token)
            .map(Some);
    }
    let place = |p: Point| -> Result<Point> {
        let p = expected.point(p)?;
        ensure!(
            xcap::Monitor::from_point(p.x, p.y).is_ok(),
            "Point falls between displays"
        );
        Ok(p)
    };
    if matches!(op, Op::ClickPixel { .. }) || !matches!(scope, Scope::All) {
        return crate::directed::apply(scope, expected, op, token).map(|()| None);
    }
    let mut d = Device::new()?;
    let mut run = |a: Action| d.run(token, &a);
    match op {
        Op::Click { point } | Op::Hold { point, .. } => {
            run(Action::Move {
                point: place(*point)?,
            })?;
            let hold_ms = match op {
                Op::Hold { ms, .. } => *ms,
                _ => 30,
            };
            run(Action::Click {
                button: Button::Left,
                hold_ms,
            })
        }
        Op::Move { point } => run(Action::Move {
            point: place(*point)?,
        }),
        Op::Key { key, ms } => run(Action::Key {
            key: key.clone(),
            hold_ms: *ms,
        }),
        Op::Relative { dx, dy } => run(Action::Relative { dx: *dx, dy: *dy }),
        Op::Drag { from, to, ms } => run(Action::Drag {
            from: place(*from)?,
            to: place(*to)?,
            button: Button::Left,
            duration_ms: *ms,
        }),
        Op::Scroll { point, dy } => {
            run(Action::Move {
                point: place(*point)?,
            })?;
            run(Action::Scroll { dx: 0, dy: *dy })
        }
        Op::Fill { point, text } => {
            ensure!(text.len() <= 4096, "Text is too long");
            run(Action::Move {
                point: place(*point)?,
            })?;
            run(Action::Click {
                button: Button::Left,
                hold_ms: 20,
            })?;
            run(Action::Text { text: text.clone() })
        }
        Op::Read => Ok(()),
        Op::ClickPixel { .. } => unreachable!(),
        Op::Navigate { .. } | Op::Select { .. } => bail!("This action requires a browser target"),
    }?;
    Ok(None)
}
