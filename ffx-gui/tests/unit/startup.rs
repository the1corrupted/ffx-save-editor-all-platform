//! Tests of `ffx-gui/src/startup.rs`.

use super::x11_is_left;

#[test]
fn x11_is_tried_only_after_wayland() {
    let left = |vars: &[&str]| x11_is_left(|name| vars.contains(&name));
    assert!(left(&["WAYLAND_DISPLAY", "DISPLAY"]));
    assert!(left(&["WAYLAND_SOCKET", "DISPLAY"]));
    assert!(!left(&["WAYLAND_DISPLAY"]));
    assert!(!left(&["DISPLAY"]));
}

#[cfg(target_os = "linux")]
#[test]
fn files_can_be_dropped_except_on_wayland() {
    use super::reports_drops;
    use winit::raw_window_handle::{WaylandDisplayHandle, XcbDisplayHandle, XlibDisplayHandle};

    let mut nothing = 0u8;
    assert!(!reports_drops(WaylandDisplayHandle::new(std::ptr::NonNull::from(&mut nothing).cast()).into()));
    assert!(reports_drops(XlibDisplayHandle::new(None, 0).into()));
    assert!(reports_drops(XcbDisplayHandle::new(None, 0).into()));
}
