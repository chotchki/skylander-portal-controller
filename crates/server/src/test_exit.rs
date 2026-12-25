//! Makes a test's hidden launcher die the ways a real one can, so what is left
//! running afterwards can be looked for (openspec AX.121). Compiled into
//! `test-hooks` builds only.

#[cfg(unix)]
use std::sync::Once;
use std::sync::OnceLock;
#[cfg(unix)]
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::Duration;

use serde::Deserialize;
use tokio::sync::Notify;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Death {
    /// A panic on the main thread, inside the event loop.
    PanicMain = 1,
    /// `exit()` from inside the event loop: the run never returns, so nothing
    /// is dropped.
    Exit,
    /// AppKit's own `terminate:`, what Cmd-Q and a logout's quit call. macOS
    /// only; elsewhere it is [`Death::Exit`].
    Quit,
    /// A panic on the server's thread. The window stays up.
    PanicServer,
    /// `abort()`: no handler of any kind runs.
    Abort,
    /// The window closes, as SHUT DOWN and Exit to Desktop close it.
    Close,
    /// No death: from here on a SIGQUIT or an abort ends the process without
    /// macOS filing a crash report (openspec AX.146).
    NoReport,
}

static ASKED: AtomicU8 = AtomicU8::new(0);
static FRAME: OnceLock<egui::Context> = OnceLock::new();

fn server() -> &'static Notify {
    static SERVER: OnceLock<Notify> = OnceLock::new();
    SERVER.get_or_init(Notify::new)
}

/// Dies `how`, a moment from now so the reply asking for it gets out, then
/// `then` a second later. Off a thread of its own: a panic on the server's
/// thread takes the runtime with it.
pub fn ask(how: Death, then: Option<Death>) {
    // In place before the reply, so a signal sent after it finds it.
    if how == Death::NoReport {
        file_no_reports();
        return;
    }
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(100));
        now(how);
        if let Some(then) = then {
            std::thread::sleep(Duration::from_secs(1));
            now(then);
        }
    });
}

fn now(how: Death) {
    match how {
        Death::PanicServer => server().notify_one(),
        Death::Abort => std::process::abort(),
        _ => {
            ASKED.store(how as u8, Ordering::SeqCst);
            if let Some(ctx) = FRAME.get() {
                ctx.request_repaint();
            }
        }
    }
}

/// What SIGABRT and SIGQUIT did before [`file_no_reports`].
#[cfg(unix)]
static BEFORE: [AtomicUsize; 2] = [AtomicUsize::new(0), AtomicUsize::new(0)];
#[cfg(unix)]
const DUMPING: [libc::c_int; 2] = [libc::SIGABRT, libc::SIGQUIT];

/// Puts `_exit` where the core dump was: macOS reports a process that dies of a
/// dumping signal. What was there runs first (the emulator forwarding, on
/// SIGQUIT), and `_exit` runs no exit hook, as the signal wouldn't have.
#[cfg(unix)]
fn file_no_reports() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        for (sig, before) in DUMPING.into_iter().zip(&BEFORE) {
            // SAFETY: zeroed sigactions are valid to be written over, and
            // `exit_quietly` does only async-signal-safe things.
            unsafe {
                let mut old: libc::sigaction = std::mem::zeroed();
                if libc::sigaction(sig, std::ptr::null(), &mut old) != 0
                    || old.sa_sigaction == libc::SIG_IGN
                {
                    continue;
                }
                before.store(old.sa_sigaction, Ordering::SeqCst);
                let mut new: libc::sigaction = std::mem::zeroed();
                new.sa_sigaction = exit_quietly as extern "C" fn(libc::c_int) as libc::sighandler_t;
                libc::sigemptyset(&mut new.sa_mask);
                libc::sigaction(sig, &new, std::ptr::null_mut());
            }
        }
    });
}

#[cfg(not(unix))]
fn file_no_reports() {}

#[cfg(unix)]
extern "C" fn exit_quietly(sig: libc::c_int) {
    for (dumping, before) in DUMPING.into_iter().zip(&BEFORE) {
        let handler = before.load(Ordering::SeqCst);
        if dumping == sig && handler != libc::SIG_DFL {
            // SAFETY: the one-argument handler sigaction gave back for this
            // signal; nothing here installs an SA_SIGINFO one on these two.
            unsafe {
                let handler: extern "C" fn(libc::c_int) = std::mem::transmute(handler);
                handler(sig);
            }
        }
    }
    // SAFETY: _exit(2) takes no memory.
    unsafe { libc::_exit(128 + sig) }
}

/// Returns once a test wants the server's thread to panic.
pub async fn server_panic_asked() {
    server().notified().await;
}

/// Called at the top of each frame, on the main thread.
pub fn on_frame(ctx: &egui::Context) {
    let _ = FRAME.set(ctx.clone());
    match ASKED.swap(0, Ordering::SeqCst) {
        a if a == Death::PanicMain as u8 => panic!("test: the main thread panics"),
        a if a == Death::Exit as u8 => std::process::exit(0),
        a if a == Death::Quit as u8 => quit(),
        a if a == Death::Close as u8 => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
        _ => {}
    }
}

/// `terminate:` on the next turn of the run loop: from inside this frame it
/// would re-enter the event loop's handler.
#[cfg(target_os = "macos")]
fn quit() {
    use objc2::runtime::{AnyClass, AnyObject, Sel};
    use objc2::{msg_send, sel};

    let Some(class) = AnyClass::get(c"NSApplication") else {
        std::process::exit(3);
    };
    let terminate: Sel = sel!(terminate:);
    // SAFETY: the main thread, AppKit's shared application, and a selector it
    // answers with a nil sender.
    unsafe {
        let app: *mut AnyObject = msg_send![class, sharedApplication];
        let _: () = msg_send![
            app,
            performSelector: terminate,
            withObject: std::ptr::null::<AnyObject>(),
            afterDelay: 0.0_f64
        ];
    }
}

#[cfg(not(target_os = "macos"))]
fn quit() {
    std::process::exit(0);
}
