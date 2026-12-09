use crate::{
    input::Point,
    jobs::Cancel,
    operations::Op,
    scope::{self, Rect, Scope},
};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Deserialize, Serialize)]
pub struct Release {
    id: u32,
    pid: u32,
    receiver: u32,
    point: Point,
    key: Option<u16>,
    #[cfg(windows)]
    client: Option<Point>,
}

impl Release {
    pub fn send(self) -> Result<()> {
        let target = platform::Target::restore(self.id, self.pid, self.receiver, self.point)?;
        let event = self.key.map_or(Event::Up, |k| Event::Key(k, false));
        #[cfg(windows)]
        if let Some(client) = self.client {
            return target.send_to_client(self.point, event, client);
        }
        target.send(self.point, event)
    }
}

#[cfg(windows)]
#[path = "directed_win.rs"]
mod platform;
#[cfg(target_os = "linux")]
#[path = "directed_x11.rs"]
mod platform;
#[cfg(target_os = "macos")]
#[path = "directed_mac.rs"]
mod platform;

#[derive(Clone, Copy)]
pub enum Event {
    Move,
    Down,
    Up,
    Wheel(i32),
    Key(u16, bool),
    Char(char),
}

#[cfg(windows)]
pub fn click_pixel(
    scope: &Scope,
    area: Rect,
    point: Point,
    text: Option<&str>,
    token: &Cancel,
) -> Result<i64> {
    use crate::{
        fullscreen_win::Fullscreen,
        watchdog::{Guard, Held},
    };

    let (id, pid, target) = platform::Target::from_pixel(point)?;
    if let Scope::Window {
        id: expected,
        pid: owner,
    } = *scope
    {
        ensure!(
            id == expected && pid == owner,
            "Another window covers the target point"
        );
    }
    ensure!(
        text.is_none() || matches!(scope, Scope::Window { .. } | Scope::All),
        "Keyboard input requires a window target"
    );
    ensure!(
        text.is_none_or(|value| value.len() <= 4096),
        "Text is too long"
    );
    let window = Fullscreen::window(id, pid);
    let check_area = || -> Result<()> {
        ensure!(scope::bounds(scope)? == area, "Target geometry changed");
        Ok(())
    };
    let client = token.dispatch(|| {
        check_area()?;
        window.move_to_pixel(point)?;
        let client = target.cursor_in_client()?;
        window.check_pixel(point)?;
        target.send_to_client(point, Event::Move, client)?;
        Ok(client)
    })?;
    let send = |event| {
        token.dispatch(|| {
            check_area()?;
            ensure!(
                target.cursor_in_client()? == client,
                "The pointer left the verified client position"
            );
            let (_, _, current) = platform::Target::from_pixel(point)?;
            ensure!(
                current.receiver() == target.receiver(),
                "Target control changed"
            );
            window.check_pixel(point)?;
            target.send_to_client(point, event, client)
        })
    };
    let mut guard = Guard::start()?;
    let control = Held::Window(Release {
        id,
        pid,
        point,
        receiver: target.receiver(),
        key: None,
        client: Some(client),
    });
    guard.update(control, true)?;
    if let Err(error) = send(Event::Down) {
        guard.update(control, false)?;
        return Err(error);
    }
    let released = crate::windows_capture::composition_time();
    target.send_to_client(point, Event::Up, client)?;
    guard.update(control, false)?;
    token.check()?;
    let mut rendered_after = released?;
    let mut chars = text.into_iter().flat_map(str::chars).peekable();
    while let Some(c) = chars.next() {
        if chars.peek().is_none() {
            rendered_after = crate::windows_capture::composition_time()?;
        }
        send(Event::Char(c))?;
    }
    Ok(rendered_after)
}

pub fn apply(scope: &Scope, area: Rect, op: &Op, token: &Cancel) -> Result<()> {
    let p = match op {
        Op::Click { point }
        | Op::Hold { point, .. }
        | Op::Move { point }
        | Op::Scroll { point, .. }
        | Op::Fill { point, .. } => area.point(*point)?,
        Op::ClickPixel { target, .. } => area.pixel(target)?,
        Op::Drag { from, .. } => area.point(*from)?,
        Op::Key { .. } => area.point(Point { x: 500, y: 500 })?,
        Op::Relative { .. } => bail!("Relative camera motion requires the all-displays target"),
        Op::Navigate { .. } | Op::Select { .. } => bail!("This action requires a browser target"),
        Op::Read => return Ok(()),
    };
    let (id, pid) = match *scope {
        Scope::Window { id, pid } => (id, pid),
        _ => {
            ensure!(
                matches!(scope, Scope::All)
                    || !matches!(
                        op,
                        Op::Fill { .. } | Op::Key { .. } | Op::ClickPixel { text: Some(_), .. }
                    ),
                "Keyboard input requires a window target"
            );
            platform::at(p)?
        }
    };
    let target = platform::Target::new(id, pid, p)?;
    #[cfg(windows)]
    let fullscreen = crate::fullscreen_win::Fullscreen::selected(scope, area)?;
    let protect = |key| -> Result<_> {
        use crate::watchdog::{Guard, Held};
        let control = Held::Window(Release {
            id,
            pid,
            receiver: target.receiver(),
            point: p,
            key,
            #[cfg(windows)]
            client: None,
        });
        let mut guard = Guard::start()?;
        guard.update(control, true)?;
        Ok((guard, control))
    };
    let send = |point, event| {
        token.dispatch(|| {
            ensure!(scope::bounds(scope)? == area, "Target geometry changed");
            ensure!(area.contains(point), "Point left the selected area");
            #[cfg(windows)]
            if let Some(window) = &fullscreen {
                if matches!(event, Event::Move | Event::Wheel(_)) {
                    window.move_cursor(point)?;
                } else {
                    window.check(point)?;
                }
            }
            target.send(point, event)
        })
    };
    let hold = |down, up, ms: u64| -> Result<()> {
        ensure!(ms <= crate::input::MAX_HOLD, "Hold exceeds 60 seconds");
        let key = if let Event::Key(k, _) = down {
            Some(k)
        } else {
            None
        };
        if matches!(down, Event::Down) {
            send(p, Event::Move)?;
        }
        let (mut guard, control) = protect(key)?;
        if let Err(error) = send(p, down) {
            guard.update(control, false)?;
            return Err(error);
        }
        let result = if ms == 0 {
            token.check()
        } else {
            token.wait(ms)
        };
        target.send(p, up)?;
        guard.update(control, false)?;
        result
    };
    match op {
        Op::Click { .. } => hold(Event::Down, Event::Up, 20),
        Op::ClickPixel { text: None, .. } => hold(Event::Down, Event::Up, 0),
        Op::Hold { ms, .. } => hold(Event::Down, Event::Up, *ms),
        Op::Move { .. } => send(p, Event::Move),
        Op::Scroll { dy, .. } => send(p, Event::Wheel((*dy).clamp(-100, 100))),
        Op::Key { key, ms } => {
            let key = platform::key(key).context("Unsupported key for window-directed input")?;
            hold(Event::Key(key, true), Event::Key(key, false), *ms)
        }
        Op::Fill { text, .. }
        | Op::ClickPixel {
            text: Some(text), ..
        } => {
            ensure!(text.len() <= 4096, "Text is too long");
            let ms = if matches!(op, Op::ClickPixel { .. }) {
                0
            } else {
                20
            };
            hold(Event::Down, Event::Up, ms)?;
            for c in text.chars() {
                send(p, Event::Char(c))?;
            }
            Ok(())
        }
        Op::Drag { to, ms, .. } => {
            ensure!(*ms <= crate::input::MAX_HOLD, "Drag exceeds 60 seconds");
            let to = area.point(*to)?;
            let n = (ms / 16).clamp(1, 1000);
            let (mut guard, control) = protect(None)?;
            send(p, Event::Move)?;
            send(p, Event::Down)?;
            let mut last = p;
            let result = (|| -> Result<()> {
                for i in 1..=n {
                    token.wait(ms * i / n - ms * (i - 1) / n)?;
                    let lerp = |a: i32, b: i32| {
                        (i64::from(a) + (i64::from(b) - i64::from(a)) * i as i64 / n as i64) as i32
                    };
                    let next = Point {
                        x: lerp(p.x, to.x),
                        y: lerp(p.y, to.y),
                    };
                    send(next, Event::Move)?;
                    last = next;
                }
                Ok(())
            })();
            target.send(last, Event::Up)?;
            guard.update(control, false)?;
            result
        }
        _ => unreachable!(),
    }
}
