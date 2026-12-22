//! The launcher's hidden mode for unattended test runs (openspec AX.13).
//!
//! The e2e harness starts a real launcher for every test. With
//! `SKYLANDER_TEST_HIDDEN=1` in its environment, a `test-hooks` build opens
//! the window unfocused, see-through and deaf to the mouse, keeps the app off
//! the Dock and never activates it, so a suite can run on a Mac someone is
//! using. The server, the driver worker and the shutdown path behind the
//! window are the ones a normal run has. A build without `test-hooks` never
//! reads the key.
//!
//! The window stays on screen at zero alpha, above other windows, rather than
//! hidden: eframe shows every window after its first frame and only runs the
//! app's `update` on a redraw, and AppKit stops redrawing a window that is
//! hidden or fully covered. The Farewell countdown that ends a shut-down
//! launcher runs in `update`, so the frames have to keep coming.

use std::sync::OnceLock;

/// The environment key the e2e harness sets on every server it starts.
pub const KEY: &str = "SKYLANDER_TEST_HIDDEN";

/// The gate, apart from the environment so both sides are testable: a release
/// build has no `test-hooks`, so no value of the key can hide a shipped launcher.
fn decide(test_hooks: bool, value: Option<&str>) -> bool {
    test_hooks && value == Some("1")
}

/// Whether this process runs hidden. Read once; a build without `test-hooks`
/// answers `false` without looking at the environment.
pub fn active() -> bool {
    static ACTIVE: OnceLock<bool> = OnceLock::new();
    *ACTIVE.get_or_init(|| {
        if !cfg!(feature = "test-hooks") {
            return false;
        }
        decide(true, std::env::var(KEY).ok().as_deref())
    })
}

/// The viewport for a hidden run: a small plain window that starts without
/// focus, passes the mouse through and sits above other windows so it is
/// never covered. Replaces the fullscreen or desktop sizing; the caller keeps
/// transparency and the icon.
pub fn viewport(vb: egui::ViewportBuilder) -> egui::ViewportBuilder {
    vb.with_fullscreen(false)
        .with_inner_size([640.0, 680.0])
        .with_active(false)
        .with_mouse_passthrough(true)
        .with_taskbar(false)
        .with_always_on_top()
}

/// Keeps the app off the Dock and stops it activating at launch (macOS; a
/// no-op elsewhere).
pub fn configure_event_loop(options: &mut eframe::NativeOptions) {
    #[cfg(target_os = "macos")]
    {
        use winit::platform::macos::{ActivationPolicy, EventLoopBuilderExtMacOS};
        options.event_loop_builder = Some(Box::new(|builder| {
            builder
                .with_activation_policy(ActivationPolicy::Accessory)
                .with_activate_ignoring_other_apps(false);
        }));
    }
    #[cfg(not(target_os = "macos"))]
    let _ = options;
}

/// Makes the window see-through and mouse-deaf before eframe shows it (macOS;
/// a no-op elsewhere). Call from the app creator, where the window exists and
/// hasn't been shown yet.
pub fn hide_window(cc: &eframe::CreationContext<'_>) {
    #[cfg(target_os = "macos")]
    {
        use objc2::msg_send;
        use objc2::runtime::AnyObject;
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};

        let Ok(handle) = cc.window_handle() else {
            tracing::warn!("hidden test mode: no window handle, the window stays visible");
            return;
        };
        let RawWindowHandle::AppKit(appkit) = handle.as_raw() else {
            return;
        };
        let view: *mut AnyObject = appkit.ns_view.as_ptr().cast();
        // SAFETY: `view` is eframe's live `NSView` for the window it just
        // created, and the app creator runs on the main thread. `-window`,
        // `-setAlphaValue:` and `-setIgnoresMouseEvents:` are plain AppKit
        // setters on that window.
        unsafe {
            let window: *mut AnyObject = msg_send![view, window];
            if window.is_null() {
                tracing::warn!("hidden test mode: the view has no window yet");
                return;
            }
            let _: () = msg_send![window, setAlphaValue: 0.0_f64];
            let _: () = msg_send![window, setIgnoresMouseEvents: true];
        }
        tracing::info!("hidden test mode: launcher window is see-through and input-deaf");
    }
    #[cfg(not(target_os = "macos"))]
    let _ = cc;
}

#[cfg(test)]
mod tests {
    use super::decide;

    #[test]
    fn only_the_exact_key_value_hides_a_test_build() {
        assert!(decide(true, Some("1")));
        for other in [
            None,
            Some(""),
            Some("0"),
            Some("true"),
            Some("1 "),
            Some("yes"),
        ] {
            assert!(!decide(true, other), "{other:?} must not hide the launcher");
        }
    }

    #[test]
    fn a_build_without_test_hooks_never_hides() {
        for value in [None, Some("1"), Some("true")] {
            assert!(!decide(false, value));
        }
    }
}
