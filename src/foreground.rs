use crate::{jobs::Cancel, scope::Scope};
use anyhow::Result;

pub fn activate(scope: &Scope, token: &Cancel) -> Result<bool> {
    let Scope::Window { id, pid } = *scope else {
        return Ok(false);
    };
    token.check()?;
    #[cfg(windows)]
    return crate::fullscreen_win::Fullscreen::window(id, pid).activate(token);
    #[cfg(not(windows))]
    {
        if focused(id, pid)? {
            return Ok(false);
        }
        token.dispatch(|| request(id, pid))?;
        for _ in 0..40 {
            if focused(id, pid)? {
                return Ok(true);
            }
            token.wait(25)?;
        }
        anyhow::bail!("The window manager declined foreground access to the selected window")
    }
}

#[cfg(target_os = "linux")]
fn focused(id: u32, pid: u32) -> Result<bool> {
    Ok(crate::scope::owned_window(id, pid)?.is_focused()?)
}

#[cfg(target_os = "macos")]
#[path = "foreground_mac.rs"]
mod mac;
#[cfg(target_os = "macos")]
use mac::{focused, request};

#[cfg(target_os = "linux")]
fn request(id: u32, _pid: u32) -> Result<()> {
    use x11rb::{connection::Connection, protocol::xproto::*};
    let (conn, screen) = x11rb::connect(None)?;
    let root = conn.setup().roots[screen].root;
    let atom = conn
        .intern_atom(false, b"_NET_ACTIVE_WINDOW")?
        .reply()?
        .atom;
    let event = ClientMessageEvent::new(32, id, atom, [2, x11rb::CURRENT_TIME, 0, 0, 0]);
    conn.send_event(
        false,
        root,
        EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
        event,
    )?
    .check()?;
    conn.flush()?;
    Ok(())
}
