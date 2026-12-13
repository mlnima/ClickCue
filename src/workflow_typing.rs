use crate::{
    device::{Control, Device},
    input::{Action, Point},
    jobs::Cancel,
    operations::{self, Op},
    scope::{self, Rect, Scope},
};
use anyhow::{Result, ensure};

pub fn replace(scope: &Scope, area: Rect, point: Point, text: &str, token: &Cancel) -> Result<()> {
    ensure!(text.len() <= 4096, "Text is too long");
    ensure!(
        matches!(scope, Scope::Window { .. } | Scope::All),
        "Typing requires an application or all-displays target"
    );
    let check = || -> Result<()> {
        token.check()?;
        ensure!(scope::bounds(scope)? == area, "Target geometry changed");
        if let Scope::Window { id, pid } = *scope {
            ensure!(
                scope::window(id, pid)?.is_focused()?,
                "Focus the selected application"
            );
        }
        Ok(())
    };
    check()?;
    operations::desktop(scope, area, &Op::Hold { point, ms: 20 }, token)?;
    token.wait(20)?;
    let mut device = Device::new()?;
    let modifier = if cfg!(target_os = "macos") {
        enigo::Key::Meta
    } else {
        enigo::Key::Control
    };
    let modifier = Control::Named(modifier);
    let select = crate::keyboard::physical_key("a")?;
    check()?;
    token.dispatch(|| device.set(modifier, true))?;
    let selected = crate::scoped_keyboard::pulse(20, token, |down| device.set(select, down), check);
    let released = device.set(modifier, false);
    selected.and(released)?;
    check()?;
    device.run(
        token,
        &Action::Key {
            key: "Backspace".into(),
            hold_ms: 20,
        },
    )?;
    for character in text.chars() {
        check()?;
        device.run(
            token,
            &Action::Text {
                text: character.to_string(),
            },
        )?;
    }
    Ok(())
}
