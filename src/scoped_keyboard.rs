use crate::{
    device::Device,
    input::MAX_HOLD,
    jobs::Cancel,
    scope::{self, Rect, Scope},
};
use anyhow::{Result, ensure};
use std::time::{Duration, Instant};

pub fn delay(token: &Cancel, configured: Option<u64>) -> Result<()> {
    match configured.unwrap_or(0) {
        0 => token.check(),
        milliseconds => token.wait(milliseconds),
    }
}

pub fn pulse(
    ms: u64,
    token: &Cancel,
    mut edge: impl FnMut(bool) -> Result<()>,
    mut check: impl FnMut() -> Result<()>,
) -> Result<()> {
    ensure!(ms <= MAX_HOLD, "Hold exceeds 60 seconds");
    token.check()?;
    check()?;
    let result = token.dispatch(|| edge(true)).and_then(|_| {
        let end = Instant::now() + Duration::from_millis(ms);
        loop {
            token.check()?;
            check()?;
            let remaining = end.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Ok(());
            }
            token.wait(remaining.as_millis().clamp(1, 10) as u64)?;
        }
    });
    let released = edge(false);
    result.and(released)
}

pub fn apply(scope: &Scope, expected: Rect, key: &str, ms: u64, token: &Cancel) -> Result<()> {
    ensure!(
        matches!(scope, Scope::All | Scope::Window { .. }),
        "Keyboard input requires an application or all-displays target"
    );
    let check = || -> Result<()> {
        ensure!(scope::bounds(scope)? == expected, "Target geometry changed");
        if let Scope::Window { id, pid } = *scope {
            ensure!(
                scope::window(id, pid)?.is_focused()?,
                "Focus the selected application window"
            );
        }
        Ok(())
    };
    check()?;
    let control = crate::keyboard::physical_key(key)?;
    let mut device = Device::new()?;
    pulse(ms, token, |down| device.set(control, down), check)
}
