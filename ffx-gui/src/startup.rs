//! Opening the app's window, and saying what went wrong if that fails.

use crate::languages;
use crate::widgets::{ACCENT, BIG, NORMAL, SMALL};
use crate::App;
use eframe::egui::{self, Color32, TextStyle};
use std::path::PathBuf;

pub fn run() {
    std::panic::set_hook(Box::new(|info| log_error(&format!("The editor crashed: {info}"))));

    languages::follow_system();
    let arg = std::env::args().nth(1);
    let renderer = pick_renderer();
    let prefer_x11 = prefer_x11();
    #[allow(unused_mut)]
    let mut opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1180.0, 800.0]).with_min_inner_size([900.0, 600.0]).with_title("FFX Save Editor"),
        renderer,
        ..Default::default()
    };
    #[cfg(target_os = "linux")]
    if prefer_x11 {
        opts.event_loop_builder = Some(Box::new(|builder| {
            winit::platform::x11::EventLoopBuilderExtX11::with_x11(builder);
        }));
    }
    let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        eframe::run_native(
            "FFX Save Editor",
            opts,
            Box::new(move |cc| {
                STARTED.store(true, std::sync::atomic::Ordering::SeqCst);
                Ok(Box::new(App::new(cc, arg.clone())))
            }),
        )
    }));
    let e = match run {
        Ok(Ok(())) => return,
        Ok(Err(e)) => e.to_string(),
        Err(p) => {
            let what = p.downcast_ref::<String>().cloned().or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
            if STARTED.load(std::sync::atomic::Ordering::SeqCst) {
                show_error(&format!("The editor crashed: {what}"));
                std::process::exit(1);
            }
            format!("crashed during start-up: {what}")
        }
    };
    // A window system can only be set up once per process, so try the other choices in a fresh copy.
    if prefer_x11 {
        log_error(&format!("Could not open the window through X11, trying Wayland: {e}"));
        relaunch(&[(WINDOW_SYSTEM_VAR, "wayland")]);
    }
    let first = format!("Could not open the window with the {} renderer: {e}", renderer_name(renderer));
    log_error(&first);
    if std::env::var_os(FALLBACK_VAR).is_none() {
        let other = if renderer == eframe::Renderer::Wgpu { "glow" } else { "wgpu" };
        relaunch(&[(RENDERER_VAR, other), (FALLBACK_VAR, "1")]);
    }
    show_error(&format!("{first}\n\nYour graphics driver may not support Direct3D 12, Vulkan or OpenGL 2. Updating the graphics driver usually fixes this."));
    std::process::exit(1);
}

/// Run a fresh copy of the app with these environment variables, and exit when it does. Returns only if it can't start.
fn relaunch(vars: &[(&str, &str)]) {
    let copy = std::env::current_exe().and_then(|exe| std::process::Command::new(exe).args(std::env::args_os().skip(1)).envs(vars.iter().copied()).status());
    match copy {
        Ok(st) if st.success() => std::process::exit(0),
        Ok(_) => std::process::exit(1), // the copy already reported its own failure
        Err(e) => log_error(&format!("Could not relaunch with {vars:?}: {e}")),
    }
}

pub fn style(ctx: &egui::Context) {
    let mut v = egui::Visuals::dark();
    v.panel_fill = Color32::from_rgb(24, 26, 31);
    v.window_fill = Color32::from_rgb(30, 33, 40);
    v.faint_bg_color = Color32::from_rgb(32, 35, 43);
    v.extreme_bg_color = Color32::from_rgb(18, 20, 24);
    v.selection.bg_fill = ACCENT.linear_multiply(0.6);
    v.hyperlink_color = ACCENT;
    v.widgets.noninteractive.corner_radius = 6.0.into();
    v.widgets.inactive.corner_radius = 6.0.into();
    v.widgets.hovered.corner_radius = 6.0.into();
    v.widgets.active.corner_radius = 6.0.into();
    v.window_corner_radius = 10.0.into();
    ctx.set_visuals(v);
    ctx.style_mut(|s| {
        for (style, font) in &mut s.text_styles {
            font.size = match style {
                TextStyle::Small => SMALL,
                TextStyle::Heading => BIG,
                _ => NORMAL,
            };
        }
        s.spacing.item_spacing = egui::vec2(8.0, 6.0);
        s.spacing.button_padding = egui::vec2(10.0, 5.0);
        s.spacing.interact_size.y = 24.0;
    });
}

/// Environment variable naming the renderer: `wgpu` (Direct3D 12 / Vulkan / Metal) or `glow` (OpenGL).
const RENDERER_VAR: &str = "FFX_RENDERER";
/// Set on the relaunched copy so a second failure is reported instead of retried forever.
const FALLBACK_VAR: &str = "FFX_RENDERER_FALLBACK";

/// Environment variable naming the window system on Linux: `x11` or `wayland`.
const WINDOW_SYSTEM_VAR: &str = "FFX_WINDOW_SYSTEM";

/// Whether to open the window through X11 although the desktop runs Wayland. winit 0.30 doesn't report files
/// dropped on a Wayland window. Nearly every Wayland desktop also runs X11 apps (through Xwayland), and there it does.
fn prefer_x11() -> bool {
    let set = |name: &str| std::env::var_os(name).is_some_and(|v| !v.is_empty());
    cfg!(target_os = "linux") && choose_x11(std::env::var(WINDOW_SYSTEM_VAR).ok().as_deref(), set("WAYLAND_DISPLAY") || set("WAYLAND_SOCKET"), set("DISPLAY"))
}

/// Without Wayland there is nothing to choose: winit takes X11 by itself.
fn choose_x11(asked: Option<&str>, wayland: bool, x11: bool) -> bool {
    wayland && x11 && asked != Some("wayland")
}

/// Set once the window is up, so a later crash is reported rather than retried with another renderer.
static STARTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn renderer_name(r: eframe::Renderer) -> &'static str {
    match r {
        eframe::Renderer::Glow => "glow",
        eframe::Renderer::Wgpu => "wgpu",
    }
}

/// Windows defaults to wgpu (Direct3D 12): OpenGL drivers are often missing there (virtual machines,
/// Remote Desktop, the basic display driver). Elsewhere OpenGL is the well-tested default.
pub fn pick_renderer() -> eframe::Renderer {
    match std::env::var(RENDERER_VAR).as_deref() {
        Ok("glow") => eframe::Renderer::Glow,
        Ok("wgpu") => eframe::Renderer::Wgpu,
        _ if cfg!(windows) => eframe::Renderer::Wgpu,
        _ => eframe::Renderer::Glow,
    }
}

/// Startup problems go here, because release builds on Windows have no console to print to.
fn error_log_path() -> PathBuf {
    std::env::temp_dir().join("ffx-save-editor-error.log")
}

fn log_error(msg: &str) {
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(error_log_path()) {
        let _ = writeln!(f, "[{}] {msg}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0));
    }
    eprintln!("{msg}");
}

fn show_error(msg: &str) {
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title("FFX Save Editor could not start")
        .set_description(format!("{msg}\n\nThis was also written to {}", error_log_path().display()))
        .show();
}

#[cfg(test)]
mod tests {
    use super::choose_x11;

    #[test]
    fn x11_is_chosen_only_where_both_are_available() {
        assert!(choose_x11(None, true, true));
        assert!(choose_x11(Some("x11"), true, true));
        assert!(!choose_x11(Some("wayland"), true, true));
        assert!(!choose_x11(None, true, false));
        assert!(!choose_x11(None, false, true));
    }
}
