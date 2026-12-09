use super::Event;
use crate::{input::Point, scope};
use anyhow::{Context, Result};
use x11rb::{connection::Connection, protocol::xproto::*, rust_connection::RustConnection};

pub fn at(p: Point) -> Result<(u32, u32)> {
    for w in xcap::Window::all()? {
        if !w.is_minimized()? && scope::window_rect(&w)?.contains(p) {
            return Ok((w.id()?, w.pid()?));
        }
    }
    anyhow::bail!("No application window at point")
}

pub struct Target {
    conn: RustConnection,
    root: u32,
    id: u32,
    pid: u32,
}
impl Target {
    pub fn receiver(&self) -> u32 {
        self.id
    }
    pub fn restore(id: u32, pid: u32, _receiver: u32, p: Point) -> Result<Self> {
        Self::new(id, pid, p)
    }
    pub fn new(id: u32, pid: u32, _p: Point) -> Result<Self> {
        scope::owned_window(id, pid)?;
        let (conn, screen) = x11rb::connect(None)?;
        let root = conn.setup().roots[screen].root;
        Ok(Self {
            conn,
            root,
            id,
            pid,
        })
    }
    pub fn send(&self, p: Point, e: Event) -> Result<()> {
        scope::owned_window(self.id, self.pid)?;
        let rx = i16::try_from(p.x)?;
        let ry = i16::try_from(p.y)?;
        let rel = self
            .conn
            .translate_coordinates(self.root, self.id, rx, ry)?
            .reply()?;
        let (typ, code, mask) = match e {
            Event::Down => (BUTTON_PRESS_EVENT, 1, EventMask::BUTTON_PRESS),
            Event::Up => (BUTTON_RELEASE_EVENT, 1, EventMask::BUTTON_RELEASE),
            Event::Move => (MOTION_NOTIFY_EVENT, 0, EventMask::POINTER_MOTION),
            Event::Key(k, true) => (KEY_PRESS_EVENT, k.try_into()?, EventMask::KEY_PRESS),
            Event::Key(k, false) => (KEY_RELEASE_EVENT, k.try_into()?, EventMask::KEY_RELEASE),
            Event::Wheel(d) => {
                for _ in 0..d.unsigned_abs() {
                    let k = if d > 0 { 5 } else { 4 };
                    for (t, m) in [
                        (BUTTON_PRESS_EVENT, EventMask::BUTTON_PRESS),
                        (BUTTON_RELEASE_EVENT, EventMask::BUTTON_RELEASE),
                    ] {
                        self.emit(
                            (rx, ry),
                            (rel.dst_x, rel.dst_y),
                            t,
                            k,
                            m,
                            KeyButMask::default(),
                        )?;
                    }
                }
                return Ok(());
            }
            Event::Char(c) => {
                let sym = u32::from(c);
                let sym = if sym > 255 { 0x01000000 | sym } else { sym };
                let (k, shift) = symbol(sym).context("Character unavailable in the X11 keymap")?;
                let state = if shift {
                    KeyButMask::SHIFT
                } else {
                    KeyButMask::default()
                };
                for (typ, mask) in [
                    (KEY_PRESS_EVENT, EventMask::KEY_PRESS),
                    (KEY_RELEASE_EVENT, EventMask::KEY_RELEASE),
                ] {
                    self.emit((rx, ry), (rel.dst_x, rel.dst_y), typ, k, mask, state)?;
                }
                return Ok(());
            }
        };
        self.emit(
            (rx, ry),
            (rel.dst_x, rel.dst_y),
            typ,
            code,
            mask,
            KeyButMask::default(),
        )
    }
    fn emit(
        &self,
        root: (i16, i16),
        p: (i16, i16),
        typ: u8,
        code: u8,
        mask: EventMask,
        state: KeyButMask,
    ) -> Result<()> {
        let ev = KeyPressEvent {
            response_type: typ,
            detail: code,
            sequence: 0,
            time: 0,
            root: self.root,
            event: self.id,
            child: 0,
            root_x: root.0,
            root_y: root.1,
            event_x: p.0,
            event_y: p.1,
            state,
            same_screen: true,
        };
        self.conn.send_event(false, self.id, mask, ev)?.check()?;
        self.conn.flush()?;
        Ok(())
    }
}

fn symbol(sym: u32) -> Option<(u8, bool)> {
    let (c, _) = x11rb::connect(None).ok()?;
    let s = c.setup();
    let reply = c
        .get_keyboard_mapping(s.min_keycode, s.max_keycode - s.min_keycode + 1)
        .ok()?
        .reply()
        .ok()?;
    reply
        .keysyms
        .chunks(usize::from(reply.keysyms_per_keycode))
        .enumerate()
        .find_map(|(n, keys)| {
            let level = keys.iter().take(2).position(|k| *k == sym)?;
            Some((
                s.min_keycode.checked_add(u8::try_from(n).ok()?)?,
                level == 1,
            ))
        })
}
pub fn key(n: &str) -> Option<u16> {
    if let Some(s) = n.strip_prefix("scan:") {
        return s.parse().ok();
    }
    let sym = match n {
        "Enter" | "Return" => 0xff0d,
        "Escape" => 0xff1b,
        "Space" => 32,
        "Tab" => 0xff09,
        "Backspace" => 0xff08,
        "UpArrow" => 0xff52,
        "DownArrow" => 0xff54,
        "LeftArrow" => 0xff51,
        "RightArrow" => 0xff53,
        _ => {
            if n.chars().count() != 1 {
                return None;
            }
            n.chars().next()? as u32
        }
    };
    symbol(sym).map(|(key, _)| u16::from(key))
}
