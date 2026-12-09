use super::Event;
use crate::{fullscreen_win::with_physical_coords, input::Point};
use anyhow::{Result, ensure};
use windows_sys::Win32::{
    Foundation::{HWND, POINT},
    Graphics::Gdi::ScreenToClient,
    UI::{
        Input::KeyboardAndMouse::{
            MAPVK_VK_TO_VSC, MAPVK_VSC_TO_VK_EX, MapVirtualKeyW, VkKeyScanW,
        },
        WindowsAndMessaging::*,
    },
};

fn pid(hwnd: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    pid
}

pub fn at(p: Point) -> Result<(u32, u32)> {
    let hwnd = unsafe { WindowFromPoint(POINT { x: p.x, y: p.y }) };
    let root = unsafe { GetAncestor(hwnd, GA_ROOT) };
    ensure!(!root.is_null(), "No window at point");
    Ok((root as usize as u32, pid(root)))
}

pub struct Target {
    root: HWND,
    hwnd: HWND,
    pid: u32,
}
impl Target {
    pub fn receiver(&self) -> u32 {
        self.hwnd as usize as u32
    }

    fn client_point(&self, point: Point) -> Result<POINT> {
        let mut client = POINT {
            x: point.x,
            y: point.y,
        };
        ensure!(
            unsafe { ScreenToClient(self.hwnd, &mut client) } != 0,
            "Window coordinates unavailable"
        );
        Ok(client)
    }

    pub fn from_pixel(point: Point) -> Result<(u32, u32, Self)> {
        let hwnd = with_physical_coords(|| unsafe {
            WindowFromPhysicalPoint(POINT {
                x: point.x,
                y: point.y,
            })
        })?;
        let root = unsafe { GetAncestor(hwnd, GA_ROOT) };
        let id = root as usize as u32;
        let owner = pid(root);
        Ok((
            id,
            owner,
            Self::restore(id, owner, hwnd as usize as u32, point)?,
        ))
    }

    pub fn cursor_in_client(&self) -> Result<Point> {
        let mut point = POINT::default();
        let valid = with_physical_coords(|| unsafe {
            GetPhysicalCursorPos(&mut point) != 0 && ScreenToClient(self.hwnd, &mut point) != 0
        })?;
        ensure!(
            valid
                && (0..=i32::from(i16::MAX)).contains(&point.x)
                && (0..=i32::from(i16::MAX)).contains(&point.y),
            "The verified cursor position is outside the window client area"
        );
        Ok(Point {
            x: point.x,
            y: point.y,
        })
    }

    pub fn restore(id: u32, owner: u32, receiver: u32, _p: Point) -> Result<Self> {
        let root = id as usize as HWND;
        let hwnd = receiver as usize as HWND;
        ensure!(
            owner != 0 && pid(hwnd) == owner && pid(root) == owner,
            "Window closed"
        );
        ensure!(
            root == hwnd || unsafe { IsChild(root, hwnd) } != 0,
            "Control changed owner"
        );
        Ok(Self {
            root,
            hwnd,
            pid: owner,
        })
    }
    pub fn new(id: u32, owner: u32, p: Point) -> Result<Self> {
        let root = id as usize as HWND;
        ensure!(pid(root) == owner && owner != 0, "Window ownership changed");
        let mut hwnd = root;
        let flags = CWP_SKIPDISABLED | CWP_SKIPINVISIBLE | CWP_SKIPTRANSPARENT;
        loop {
            let mut local = POINT { x: p.x, y: p.y };
            ensure!(
                unsafe { ScreenToClient(hwnd, &mut local) } != 0,
                "Window closed"
            );
            let child = unsafe { ChildWindowFromPointEx(hwnd, local, flags) };
            if child.is_null() || child == hwnd {
                break;
            }
            ensure!(
                pid(child) == owner && unsafe { IsChild(root, child) } != 0,
                "Control does not belong to the selected application"
            );
            hwnd = child;
        }
        Ok(Self {
            root,
            hwnd,
            pid: owner,
        })
    }
    pub fn send(&self, p: Point, e: Event) -> Result<()> {
        let pt = self.client_point(p)?;
        self.send_to_client(p, e, Point { x: pt.x, y: pt.y })
    }

    pub fn send_to_client(&self, p: Point, e: Event, pt: Point) -> Result<()> {
        ensure!(
            pid(self.hwnd) == self.pid
                && pid(self.root) == self.pid
                && (self.hwnd == self.root || unsafe { IsChild(self.root, self.hwnd) } != 0),
            "Target window closed"
        );
        let mut rect = Default::default();
        ensure!(
            unsafe { GetClientRect(self.hwnd, &mut rect) } != 0,
            "Client area unavailable"
        );
        let release = matches!(e, Event::Up | Event::Key(_, false));
        ensure!(
            release || (pt.x >= 0 && pt.y >= 0 && pt.x < rect.right && pt.y < rect.bottom),
            "Point is outside the target client area"
        );
        let pack = |x: i32, y: i32| ((y as u16 as u32) << 16 | x as u16 as u32) as isize;
        let pos = pack(pt.x, pt.y);
        let (msg, w, l) = match e {
            Event::Move => (WM_MOUSEMOVE, 0, pos),
            Event::Down => (WM_LBUTTONDOWN, 1, pos),
            Event::Up => (WM_LBUTTONUP, 0, pos),
            Event::Wheel(d) => (
                WM_MOUSEWHEEL,
                ((-d * 120) as u16 as usize) << 16,
                pack(p.x, p.y),
            ),
            Event::Char(c) => {
                for unit in c.encode_utf16(&mut [0; 2]) {
                    ensure!(
                        unsafe { PostMessageW(self.hwnd, WM_CHAR, usize::from(*unit), 1) } != 0,
                        "Window declined text"
                    );
                }
                return Ok(());
            }
            Event::Key(v, down) => {
                let scan = unsafe { MapVirtualKeyW(v.into(), MAPVK_VK_TO_VSC) };
                let flags = 1 | ((scan as isize) << 16);
                if down {
                    (WM_KEYDOWN, v as usize, flags)
                } else {
                    (WM_KEYUP, v as usize, flags | 0xc0000000u32 as isize)
                }
            }
        };
        ensure!(
            unsafe { PostMessageW(self.hwnd, msg, w, l) } != 0,
            "Window declined input"
        );
        Ok(())
    }
}

pub fn key(name: &str) -> Option<u16> {
    if let Some(raw) = name.strip_prefix("scan:") {
        let vk = unsafe { MapVirtualKeyW(raw.parse().ok()?, MAPVK_VSC_TO_VK_EX) };
        return (vk != 0).then_some(vk as u16);
    }
    if name.chars().count() == 1 {
        let v = unsafe { VkKeyScanW(name.encode_utf16().next()?) };
        return (v != -1).then_some(v as u16 & 255);
    }
    Some(match name {
        "Enter" | "Return" => 13,
        "Escape" => 27,
        "Space" => 32,
        "Tab" => 9,
        "Backspace" => 8,
        "UpArrow" => 38,
        "DownArrow" => 40,
        "LeftArrow" => 37,
        "RightArrow" => 39,
        _ => return None,
    })
}
