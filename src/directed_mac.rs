use super::Event;
use crate::{input::Point, scope};
use anyhow::{Result, ensure};
use core_graphics::{
    event::{CGEvent, CGEventType, CGMouseButton, EventField, KeyCode, ScrollEventUnit},
    event_source::{CGEventSource, CGEventSourceStateID},
    geometry::CGPoint,
};

pub fn at(p: Point) -> Result<(u32, u32)> {
    for w in xcap::Window::all()? {
        if !w.is_minimized()? && scope::window_rect(&w)?.contains(p) {
            return Ok((w.id()?, w.pid()?));
        }
    }
    anyhow::bail!("No application window at point")
}

pub struct Target {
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
        Ok(Self { id, pid })
    }
    pub fn send(&self, p: Point, event: Event) -> Result<()> {
        let w = scope::owned_window(self.id, self.pid)?;
        let release = matches!(event, Event::Up | Event::Key(_, false));
        ensure!(
            release || w.is_focused()?,
            "Focus the selected application window"
        );
        let src = CGEventSource::new(CGEventSourceStateID::Private)
            .map_err(|_| anyhow::anyhow!("Input permission unavailable"))?;
        let ev = match event {
            Event::Move | Event::Down | Event::Up => {
                let ty = match event {
                    Event::Down => CGEventType::LeftMouseDown,
                    Event::Up => CGEventType::LeftMouseUp,
                    _ => CGEventType::MouseMoved,
                };
                CGEvent::new_mouse_event(
                    src,
                    ty,
                    CGPoint::new(p.x.into(), p.y.into()),
                    CGMouseButton::Left,
                )
            }
            Event::Wheel(d) => CGEvent::new_scroll_event(src, ScrollEventUnit::LINE, 1, -d, 0, 0),
            Event::Key(k, down) => CGEvent::new_keyboard_event(src, k, down),
            Event::Char(_) => CGEvent::new_keyboard_event(src, 0, true),
        }
        .map_err(|_| anyhow::anyhow!("Could not create Quartz input event"))?;
        if matches!(event, Event::Wheel(_)) {
            ev.set_location(CGPoint::new(p.x.into(), p.y.into()));
        }
        ev.set_integer_value_field(
            EventField::MOUSE_EVENT_WINDOW_UNDER_MOUSE_POINTER,
            self.id.into(),
        );
        if let Event::Char(c) = event {
            ev.set_string_from_utf16_unchecked(c.encode_utf16(&mut [0; 2]));
        }
        ev.post_to_pid(self.pid as i32);
        if matches!(event, Event::Char(_)) {
            ev.set_type(CGEventType::KeyUp);
            ev.post_to_pid(self.pid as i32);
        }
        Ok(())
    }
}

pub fn key(n: &str) -> Option<u16> {
    if let Some(s) = n.strip_prefix("scan:") {
        return s.parse().ok();
    }
    Some(match n {
        "Space" => 49,
        "Enter" | "Return" => 36,
        "Escape" => 53,
        "Tab" => 48,
        "Backspace" => 51,
        "LeftArrow" => 123,
        "RightArrow" => 124,
        "DownArrow" => 125,
        "UpArrow" => 126,
        _ => return printable_key(n),
    })
}

fn printable_key(name: &str) -> Option<u16> {
    Some(match name.to_ascii_lowercase().as_str() {
        "a" => KeyCode::ANSI_A,
        "b" => KeyCode::ANSI_B,
        "c" => KeyCode::ANSI_C,
        "d" => KeyCode::ANSI_D,
        "e" => KeyCode::ANSI_E,
        "f" => KeyCode::ANSI_F,
        "g" => KeyCode::ANSI_G,
        "h" => KeyCode::ANSI_H,
        "i" => KeyCode::ANSI_I,
        "j" => KeyCode::ANSI_J,
        "k" => KeyCode::ANSI_K,
        "l" => KeyCode::ANSI_L,
        "m" => KeyCode::ANSI_M,
        "n" => KeyCode::ANSI_N,
        "o" => KeyCode::ANSI_O,
        "p" => KeyCode::ANSI_P,
        "q" => KeyCode::ANSI_Q,
        "r" => KeyCode::ANSI_R,
        "s" => KeyCode::ANSI_S,
        "t" => KeyCode::ANSI_T,
        "u" => KeyCode::ANSI_U,
        "v" => KeyCode::ANSI_V,
        "w" => KeyCode::ANSI_W,
        "x" => KeyCode::ANSI_X,
        "y" => KeyCode::ANSI_Y,
        "z" => KeyCode::ANSI_Z,
        "0" => KeyCode::ANSI_0,
        "1" => KeyCode::ANSI_1,
        "2" => KeyCode::ANSI_2,
        "3" => KeyCode::ANSI_3,
        "4" => KeyCode::ANSI_4,
        "5" => KeyCode::ANSI_5,
        "6" => KeyCode::ANSI_6,
        "7" => KeyCode::ANSI_7,
        "8" => KeyCode::ANSI_8,
        "9" => KeyCode::ANSI_9,
        "=" => KeyCode::ANSI_EQUAL,
        "-" => KeyCode::ANSI_MINUS,
        "]" => KeyCode::ANSI_RIGHT_BRACKET,
        "[" => KeyCode::ANSI_LEFT_BRACKET,
        "'" => KeyCode::ANSI_QUOTE,
        ";" => KeyCode::ANSI_SEMICOLON,
        "\\" => KeyCode::ANSI_BACKSLASH,
        "," => KeyCode::ANSI_COMMA,
        "/" => KeyCode::ANSI_SLASH,
        "." => KeyCode::ANSI_PERIOD,
        "`" => KeyCode::ANSI_GRAVE,
        _ => return None,
    })
}
