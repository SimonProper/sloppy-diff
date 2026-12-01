//! owner: D1-WP4 (written by P0) — 10 §6.1 R1–R9; 04 §2.6
//! Startup: single instance, login environment, the tokio runtime, then the Rune window.

use std::io::Write;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::time::Duration;

use rune::{AppSpec, Chrome, FontSmoothing, Titlebar};
use sloppy_app::AppState;
use sloppy_app::bridge::Bridge;
use sloppy_app::scenes::{SCENES, playground};
use sloppy_app::ui::pr::Images;
use sloppy_app::ui::shell::menu::menu_items;
use sloppy_app::ui::shell::root;
use sloppy_app::ui::shell::router::{poll, reload, restore_location, window_key};
use sloppy_app::ui::visual::ThemeStore;

fn main() {
    // D1-R3: before anything slow; a second launch hands over and exits
    // POST-V1(PV2): Windows / Linux single instance
    // not a headless run (`--snap`, `--tree`, a script): it would hand over to the open app and render nothing
    let socket = (!rune::is_headless())
        .then(|| rune::dirs::AppDirs::new("sloppy-code").map(|d| d.state().join("sloppy-code.sock")))
        .flatten();
    let listener = match &socket {
        Some(path) => match single_instance(path) {
            Instance::Forwarded => return,
            Instance::First(l) => l,
        },
        None => None,
    };
    // C-R1: before any thread exists
    sloppy_core::env::login_env();
    // INT (gaps/INT-fixtures.md): canned data instead of IO; Rune passes the arg through
    if std::env::args().any(|a| a == "--fixture") || sloppy_core::env::var("SLOPPY_FIXTURE").is_some() {
        sloppy_core::fixtures::enable();
    }
    let runtime = match tokio::runtime::Builder::new_multi_thread().enable_all().build() {
        Ok(rt) => rt,
        Err(e) => could_not_start(&e.to_string()),
    };
    sloppy_core::init(runtime.handle().clone());
    if let Some(repo) = sloppy_core::env::var("REPO") {
        sloppy_core::log("app", &format!("REPO={repo}"));
    }
    let mut app = rune::App::new(AppSpec {
        scenes: SCENES,
        // SP-VIS: the macOS system font by name, Inter as the fallback; greyscale AA
        families: ("System Font, Inter", "ui-monospace, Menlo"),
        // for the terminal; Inter was only ever the fallback of a system font that's always there
        fonts: sloppy_app::ui::agents::terminal_look::fonts(),
        poll: Some(poll),
        on_key: Some(window_key),
        ..AppSpec::new("sloppy-code", (1440.0, 900.0), AppState::default, root)
    })
    .font_smoothing(FontSmoothing::Off)
    // D1-R4: the old `hiddenInset` window, traffic lights centred in the 48 px strip
    .chrome(Chrome {
        full_size_content: true,
        traffic_lights: Some((16.0, 17.0)),
        drag_regions: true,
    })
    .titlebar(Titlebar::new(48.0))
    // D1-R6: closing the window keeps the app; the Dock icon brings it back (Rune's default)
    .keep_running()
    .on_reopen(|_, _, _| false)
    .standard_menus()
    // debug builds: ⌘⇧D, the bar along the bottom or View ▸ Playground opens the stories of `scenes.rs`
    .playground(playground());
    for item in menu_items() {
        app = app.menu_item(item);
    }
    let handle = app.handle();
    if let Some(listener) = listener {
        let handle = handle.clone();
        std::thread::spawn(move || {
            for _ in listener.incoming() {
                handle.open();
            }
        });
    }
    app.init(move || {
        // D2-R20/R21 (gaps/D2-WP2.md 1–2): the persistent store; a change from any window redraws this one
        let mut s = AppState {
            theme: ThemeStore::with_prefs(sloppy_core::prefs()),
            ..AppState::default()
        };
        let redraw = handle.clone();
        s.theme.on_change(move || redraw.update(|_, tx| tx.instant()));
        // 70 §3.4: GitHub images; a decode wakes the window, `poll` re-runs the view
        let wake = handle.clone();
        s.pr.images = Some(Images::new(std::sync::Arc::new(move || {
            wake.update(|_, tx| tx.instant())
        })));
        let visible = handle.clone();
        s.shell.connect(Bridge::new(handle), move || visible.is_visible());
        // images pasted and never sent: what waits in a field isn't kept across a restart
        if !sloppy_core::fixtures::enabled() {
            std::thread::spawn(|| std::fs::remove_dir_all(sloppy_ai::images::pending_dir()));
        }
        // it opens where it was last, unless it's told where (REPO) or runs on the fixtures
        if !sloppy_core::fixtures::enabled() && sloppy_core::env::var("REPO").is_none() {
            restore_location(&mut s);
        }
        // D1-R10, D1-R60: the first open loads the location (`/` the first time) with force
        let b = s.shell.bridge().clone();
        reload(&mut s, &b, true);
        s
    })
    .run();
    // D1-R6: quit cancels the runtime; each domain kills its children on drop
    sloppy_core::prefs().flush();
    runtime.shutdown_timeout(Duration::from_secs(2));
    if let Some(path) = socket {
        let _ = std::fs::remove_file(path);
    }
}

enum Instance {
    /// another instance was told to show its window
    Forwarded,
    /// this is the first; None when the socket couldn't be bound (no single instance then)
    First(Option<UnixListener>),
}

/// D1-R3: connect → `focus\n` and exit; else remove a stale socket and bind it.
fn single_instance(path: &Path) -> Instance {
    if let Ok(mut s) = UnixStream::connect(path)
        && s.write_all(b"focus\n").is_ok()
    {
        return Instance::Forwarded;
    }
    let _ = std::fs::remove_file(path);
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    Instance::First(UnixListener::bind(path).ok())
}

/// D1-R7: an error dialog, then quit. Rune has no message box, so AppKit's via osascript; the text is
/// an argument, never spliced into the script.
fn could_not_start(error: &str) -> ! {
    eprintln!("sloppy-code could not start: {error}");
    let _ = std::process::Command::new("osascript")
        .args([
            "-e",
            "on run argv",
            "-e",
            "display alert \"sloppy-code could not start\" message (item 1 of argv) as critical",
            "-e",
            "end run",
            error,
        ])
        .status();
    std::process::exit(1);
}

#[cfg(test)]
mod tests {
    use std::io::Read;

    use super::*;

    #[test]
    fn second_launch_forwards_focus() {
        let dir = std::env::temp_dir().join(format!("sloppy-si-{}", std::process::id()));
        let path = dir.join("s.sock");
        let Instance::First(Some(first)) = single_instance(&path) else {
            panic!("the first launch binds")
        };
        assert!(matches!(single_instance(&path), Instance::Forwarded));
        let mut got = String::new();
        first.accept().unwrap().0.read_to_string(&mut got).unwrap();
        assert_eq!(got, "focus\n");
        // a stale socket (its listener gone) is replaced
        drop(first);
        assert!(matches!(single_instance(&path), Instance::First(Some(_))));
        let _ = std::fs::remove_dir_all(dir);
    }
}
