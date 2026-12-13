use crate::{
    input::{MAX_HOLD, Point},
    operations::Op,
    scope::Rect,
};
use anyhow::{Result, ensure};

pub fn located(mut operation: Op, rect: Rect, area: Rect) -> Op {
    let point = Point {
        x: ((i64::from(rect.x) + i64::from(rect.width / 2)) * 1000
            / i64::from(area.width.saturating_sub(1).max(1))) as i32,
        y: ((i64::from(rect.y) + i64::from(rect.height / 2)) * 1000
            / i64::from(area.height.saturating_sub(1).max(1))) as i32,
    };
    match &mut operation {
        Op::Click { point: p }
        | Op::Hold { point: p, .. }
        | Op::Move { point: p }
        | Op::Fill { point: p, .. }
        | Op::Scroll { point: p, .. } => *p = point,
        Op::Drag { from, .. } => *from = point,
        _ => {}
    }
    operation
}

pub fn validate(op: &Op, running: bool) -> Result<()> {
    let point = |p: &Point| -> Result<()> {
        ensure!(
            (0..=1000).contains(&p.x) && (0..=1000).contains(&p.y),
            "Point is outside target"
        );
        Ok(())
    };
    match op {
        Op::Click { point: p } | Op::Move { point: p } | Op::Scroll { point: p, .. } => point(p)?,
        Op::Hold { point: p, ms } => {
            point(p)?;
            ensure!(*ms <= MAX_HOLD, "Hold exceeds 60 seconds");
        }
        Op::Key { key, ms } => {
            if running || !key.is_empty() {
                crate::device::parse_key(key)?;
            }
            ensure!(*ms <= MAX_HOLD, "Hold exceeds 60 seconds");
        }
        Op::Drag { from, to, ms } => {
            point(from)?;
            point(to)?;
            ensure!(*ms <= MAX_HOLD, "Drag exceeds 60 seconds");
        }
        Op::Fill { point: p, text } => {
            point(p)?;
            ensure!(text.len() <= 4096, "Text is too long");
        }
        Op::Relative { dx, dy } => {
            ensure!(
                dx.abs_diff(0) <= 32767 && dy.abs_diff(0) <= 32767,
                "Motion is too large"
            );
        }
        _ => anyhow::bail!("Unsupported workflow action"),
    }
    Ok(())
}
