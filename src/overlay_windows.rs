use anyhow::{Context, Result, ensure};
use std::sync::atomic::{AtomicUsize, Ordering};
use tauri::WebviewWindow;
use windows_sys::Win32::{
    Foundation::HWND,
    UI::WindowsAndMessaging::{
        GWL_EXSTYLE, GetWindowDisplayAffinity, GetWindowLongPtrW, GetWindowThreadProcessId,
        HWND_TOPMOST, IsWindow, IsWindowVisible, LWA_ALPHA, SW_HIDE, SWP_NOACTIVATE, SWP_NOMOVE,
        SWP_NOOWNERZORDER, SWP_NOSIZE, SetLayeredWindowAttributes, SetWindowDisplayAffinity,
        SetWindowPos, ShowWindowAsync, WDA_EXCLUDEFROMCAPTURE, WS_EX_LAYERED, WS_EX_NOACTIVATE,
        WS_EX_TRANSPARENT,
    },
};

static OVERLAY: AtomicUsize = AtomicUsize::new(0);

fn checked(success: i32, operation: &str) -> Result<()> {
    if success == 0 {
        return Err(std::io::Error::last_os_error()).context(operation.to_owned());
    }
    Ok(())
}

fn owned(hwnd: HWND) -> Result<()> {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    ensure!(
        pid == std::process::id(),
        "The overlay window is no longer available"
    );
    Ok(())
}

fn protected(hwnd: HWND) -> Result<()> {
    owned(hwnd)?;
    let mut affinity = 0;
    checked(
        unsafe { GetWindowDisplayAffinity(hwnd, &mut affinity) },
        "Reading overlay capture exclusion",
    )?;
    ensure!(
        affinity == WDA_EXCLUDEFROMCAPTURE,
        "Windows did not exclude the overlay from screen capture"
    );
    Ok(())
}

pub fn prepare(window: &WebviewWindow) -> Result<()> {
    let hwnd: HWND = window.hwnd()?.0;
    owned(hwnd)?;
    let required = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE;
    let style = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) } as u32;
    ensure!(
        style & required == required,
        "Windows did not apply the passive overlay styles"
    );
    // Click-through adds WS_EX_LAYERED. Initialize its alpha before making it visible.
    checked(
        unsafe { SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA) },
        "Initializing the overlay's visible layer",
    )?;
    checked(
        unsafe { SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE) },
        "Excluding the overlay from screen capture",
    )?;
    protected(hwnd)?;
    OVERLAY.store(hwnd as usize, Ordering::SeqCst);
    Ok(())
}

pub fn raise(window: &WebviewWindow) -> Result<()> {
    let hwnd: HWND = window.hwnd()?.0;
    if let Err(error) = protected(hwnd) {
        if owned(hwnd).is_ok() {
            unsafe { ShowWindowAsync(hwnd, SW_HIDE) };
        }
        return Err(error);
    }
    checked(
        unsafe {
            SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_NOOWNERZORDER,
            )
        },
        "Keeping the overlay above other windows without taking focus",
    )
}

pub fn check_capture() -> Result<()> {
    let hwnd = OVERLAY.load(Ordering::SeqCst) as HWND;
    if hwnd.is_null() || unsafe { IsWindow(hwnd) } == 0 {
        return Ok(());
    }
    owned(hwnd)?;
    if unsafe { IsWindowVisible(hwnd) } != 0
        && let Err(error) = protected(hwnd)
    {
        unsafe { ShowWindowAsync(hwnd, SW_HIDE) };
        return Err(error).context("Capture stopped because overlay exclusion was lost");
    }
    Ok(())
}

pub fn closed() {
    OVERLAY.store(0, Ordering::SeqCst);
}
