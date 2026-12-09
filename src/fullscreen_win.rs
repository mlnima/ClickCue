use crate::{
    input::Point,
    jobs::Cancel,
    scope::{Rect, Scope, monitor_rect},
    state::Shared,
};
use anyhow::{Result, bail, ensure};
use windows_sys::Win32::{
    Foundation::{HWND, POINT},
    UI::{
        HiDpi::{
            DPI_AWARENESS_CONTEXT, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
            SetThreadDpiAwarenessContext,
        },
        WindowsAndMessaging::{
            GA_ROOT, GetAncestor, GetCursorPos, GetForegroundWindow, GetPhysicalCursorPos,
            GetWindowThreadProcessId, IsIconic, SW_RESTORE, SetCursorPos, SetForegroundWindow,
            SetPhysicalCursorPos, ShowWindowAsync, WindowFromPhysicalPoint, WindowFromPoint,
        },
    },
};

pub fn with_physical_coords<T>(op: impl FnOnce() -> T) -> Result<T> {
    struct RestoreDpi(DPI_AWARENESS_CONTEXT);
    impl Drop for RestoreDpi {
        fn drop(&mut self) {
            unsafe { SetThreadDpiAwarenessContext(self.0) };
        }
    }

    let previous =
        unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    ensure!(
        !previous.is_null(),
        "Per-monitor DPI context is unavailable"
    );
    let _restore = RestoreDpi(previous);
    Ok(op())
}

pub struct Fullscreen {
    id: u32,
    pid: u32,
}

impl Fullscreen {
    pub fn request_foreground(&self, token: &Cancel) -> Result<bool> {
        let hwnd = self.hwnd();
        ensure!(self.owned(hwnd), "Selected application window closed");
        if self.foreground() && unsafe { IsIconic(hwnd) } == 0 {
            return Ok(false);
        }
        token.dispatch(|| {
            if unsafe { IsIconic(hwnd) } != 0 {
                unsafe { ShowWindowAsync(hwnd, SW_RESTORE) };
            }
            unsafe { SetForegroundWindow(hwnd) };
            Ok(true)
        })
    }

    pub fn activate(&self, token: &Cancel) -> Result<bool> {
        if !self.request_foreground(token)? {
            return Ok(false);
        }
        let hwnd = self.hwnd();
        for _ in 0..40 {
            ensure!(self.owned(hwnd), "Selected application window closed");
            if self.foreground() && unsafe { IsIconic(hwnd) } == 0 {
                return Ok(true);
            }
            token.wait(25)?;
        }
        bail!("Windows declined foreground access to the selected application")
    }

    pub fn window(id: u32, pid: u32) -> Self {
        Self { id, pid }
    }

    pub fn selected(scope: &Scope, area: Rect) -> Result<Option<Self>> {
        let Scope::Window { id, pid } = *scope else {
            return Ok(None);
        };
        let center = area.point(Point { x: 500, y: 500 })?;
        let Ok(monitor) = xcap::Monitor::from_point(center.x, center.y) else {
            return Ok(None);
        };
        Ok((monitor_rect(&monitor)? == area).then_some(Self { id, pid }))
    }

    fn hwnd(&self) -> HWND {
        self.id as usize as HWND
    }

    fn owned(&self, hwnd: HWND) -> bool {
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
        self.pid != 0 && pid == self.pid && unsafe { GetAncestor(hwnd, GA_ROOT) } == self.hwnd()
    }

    fn foreground(&self) -> bool {
        self.owned(unsafe { GetForegroundWindow() })
    }

    fn covers(&self, point: POINT) -> bool {
        self.owned(unsafe { WindowFromPoint(point) })
    }

    pub fn check(&self, p: Point) -> Result<()> {
        ensure!(
            self.foreground(),
            "Bring the selected application to the foreground"
        );
        ensure!(
            self.covers(POINT { x: p.x, y: p.y }),
            "Another window covers the target point"
        );
        Ok(())
    }

    pub fn move_cursor(&self, p: Point) -> Result<()> {
        self.check(p)?;
        let mut cursor = POINT::default();
        ensure!(
            unsafe { GetCursorPos(&mut cursor) } != 0 && self.covers(cursor),
            "Move the pointer inside the selected fullscreen application"
        );
        ensure!(
            unsafe { SetCursorPos(p.x, p.y) } != 0,
            "Windows declined the cursor move"
        );
        Ok(())
    }

    pub fn move_to_pixel(&self, p: Point) -> Result<()> {
        self.check_screen_pixel(p)?;
        ensure!(
            with_physical_coords(|| unsafe { SetPhysicalCursorPos(p.x, p.y) })? != 0,
            "Windows declined the cursor move"
        );
        self.check_pixel(p)
    }

    pub fn check_pixel(&self, p: Point) -> Result<()> {
        self.check_screen_pixel(p)?;
        let mut cursor = POINT::default();
        let valid = with_physical_coords(|| unsafe { GetPhysicalCursorPos(&mut cursor) })? != 0;
        ensure!(
            valid && cursor.x == p.x && cursor.y == p.y,
            "The selected application constrained the cursor"
        );
        Ok(())
    }

    fn check_screen_pixel(&self, p: Point) -> Result<()> {
        ensure!(
            self.foreground(),
            "Bring the selected application to the foreground"
        );
        let hwnd =
            with_physical_coords(|| unsafe { WindowFromPhysicalPoint(POINT { x: p.x, y: p.y }) })?;
        ensure!(self.owned(hwnd), "Another window covers the target point");
        Ok(())
    }
}

pub fn prepare(scope: &Scope, state: &Shared, token: &Cancel, keyboard: bool) -> Result<()> {
    let Scope::Window { id, pid } = *scope else {
        return Ok(());
    };
    let area = crate::scope::bounds(scope)?;
    let window = if keyboard {
        Some(Fullscreen { id, pid })
    } else {
        Fullscreen::selected(scope, area)?
    };
    let Some(window) = window else {
        return Ok(());
    };
    if window.foreground() {
        return Ok(());
    }
    ensure!(
        window.owned(window.hwnd()),
        "Selected application window closed"
    );
    unsafe { SetForegroundWindow(window.hwnd()) };
    state.jobs.status.lock().message =
        "Waiting for focus. Alt+Tab to the selected application.".into();
    for _ in 0..300 {
        if window.foreground() {
            state.jobs.status.lock().message.clear();
            return Ok(());
        }
        token.wait(100)?;
        ensure!(
            window.owned(window.hwnd()),
            "Selected application window closed"
        );
    }
    bail!("Windows did not activate the selected application")
}
