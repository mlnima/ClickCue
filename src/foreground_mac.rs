use anyhow::{Context, Result, ensure};
use core_foundation::{
    array::CFArray,
    base::{CFType, CFTypeRef, TCFType},
    string::{CFString, CFStringRef},
};

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn GetProcessForPID(pid: i32, process: *mut [u32; 2]) -> i32;
    fn SetFrontProcessWithOptions(process: *const [u32; 2], options: u32) -> i32;
    fn AXUIElementCreateApplication(pid: i32) -> CFTypeRef;
    fn AXUIElementCopyAttributeValue(el: CFTypeRef, key: CFStringRef, value: *mut CFTypeRef)
    -> i32;
    fn AXUIElementPerformAction(el: CFTypeRef, action: CFStringRef) -> i32;
}

fn attribute(el: CFTypeRef, key: &str) -> Option<CFType> {
    let mut value = std::ptr::null();
    let key = CFString::new(key);
    let result =
        unsafe { AXUIElementCopyAttributeValue(el, key.as_concrete_TypeRef(), &mut value) };
    (result == 0 && !value.is_null()).then(|| unsafe { CFType::wrap_under_create_rule(value) })
}

pub fn focused(id: u32, pid: u32) -> Result<bool> {
    let window = crate::scope::owned_window(id, pid)?;
    let first = xcap::Window::all()?
        .into_iter()
        .find(|w| w.pid().ok() == Some(pid));
    Ok(window.is_focused()? && first.is_some_and(|w| w.id().ok() == Some(id)))
}

pub fn request(id: u32, pid: u32) -> Result<()> {
    let selected = crate::scope::owned_window(id, pid)?;
    let pid = i32::try_from(pid)?;
    let mut process = [0; 2];
    ensure!(
        unsafe { GetProcessForPID(pid, &mut process) } == 0,
        "Selected application closed"
    );
    ensure!(
        unsafe { SetFrontProcessWithOptions(&process, 1) } == 0,
        "macOS declined foreground access to the selected application"
    );
    if focused(id, pid as u32)? {
        return Ok(());
    }
    let app = unsafe { AXUIElementCreateApplication(pid) };
    ensure!(!app.is_null(), "Selected application closed");
    let app = unsafe { CFType::wrap_under_create_rule(app) };
    let windows = attribute(app.as_CFTypeRef(), "AXWindows")
        .and_then(|v| v.downcast::<CFArray>())
        .context("Accessibility permission is required to raise the selected window")?;
    let title = selected.title()?;
    let matching: Vec<_> = windows
        .get_all_values()
        .into_iter()
        .filter(|w| {
            attribute(*w, "AXTitle")
                .and_then(|v| v.downcast::<CFString>())
                .is_some_and(|t| t.to_string() == title)
        })
        .collect();
    let [window] = matching.as_slice() else {
        anyhow::bail!("Cannot identify the selected window")
    };
    let raise = CFString::new("AXRaise");
    ensure!(
        unsafe { AXUIElementPerformAction(*window, raise.as_concrete_TypeRef()) } == 0,
        "macOS declined to raise the selected window"
    );
    Ok(())
}
