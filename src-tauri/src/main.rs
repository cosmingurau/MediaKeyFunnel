#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app; mod autostart; mod commands; mod config; mod gfx; mod hook; mod hotkeys; mod menu; mod native; mod overlay; mod smtc; mod speech; mod taskbar; mod tray; mod update; mod util; mod wm;

use std::collections::HashMap;
use tauri::RunEvent;
use util::log;

/// The page needs Microsoft's WebView2 runtime (part of Windows 11 and of current Windows 10). If it is missing, say so plainly.
fn webview_missing_notice() {
    use windows::{core::{w, PCWSTR}, Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::{MessageBoxW, IDYES, MB_ICONINFORMATION, MB_YESNO, SW_SHOWNORMAL}}};
    unsafe {
        let r = MessageBoxW(None,
            w!("Media Key Funnel needs the Microsoft Edge WebView2 Runtime, which was not found on this PC.\n\nOpen the download page now?"),
            w!("Media Key Funnel"), MB_YESNO | MB_ICONINFORMATION);
        if r == IDYES { ShellExecuteW(None, w!("open"), PCWSTR(util::wide("https://developer.microsoft.com/microsoft-edge/webview2/").as_ptr()), None, None, SW_SHOWNORMAL); }
    }
}

fn main() {
    if tauri::webview_version().is_err() { webview_missing_notice(); return; }
    // A tray app must never show an error box: log instead.
    std::panic::set_hook(Box::new(|info| log(&format!("unexpected error: {info}"))));

    let loaded = config::load();
    let (tx, rx) = std::sync::mpsc::channel();
    hook::init(tx);
    hotkeys::set_handler(app::on_hotkey);

    // Key presses arrive from the hook thread, which must stay fast: they are handed to short-lived worker threads here.
    std::thread::spawn(move || { for (k, injected) in rx { std::thread::spawn(move || app::on_key(k, injected)); } });

    let mut icon_rev = HashMap::new();
    for t in &loaded.cfg.targets { if config::icon_file(&t.id).exists() { icon_rev.insert(t.id.clone(), 1u32); } }
    let first_run = loaded.first_run_of_this_engine;
    let (cfg, needs_save) = (loaded.cfg, loaded.needs_save);

    let built = tauri::Builder::default()
        // DO NOT REMOVE. By default the windowing library (tao) registers this process for raw keyboard input, and Windows then
        // stops calling the process's own low-level keyboard hook while one of its windows is in front: media keys leaked to other
        // apps whenever the Funnel window had focus. `Always` removes that registration (tauri-apps/wry#1761).
        .device_event_filter(tauri::DeviceEventFilter::Always)
        .plugin(tauri_plugin_single_instance::init(|_app, argv, _cwd| {
            if !argv.iter().any(|a| a == "--hidden") { std::thread::spawn(wm::show_window); }
        }))
        .register_uri_scheme_protocol("mkficon", |_ctx, req| {
            // App icons live as small PNG files next to the config; the page only gets URLs.
            let stem = req.uri().path().trim_start_matches('/').trim_end_matches(".png").to_string();
            let ok = !stem.is_empty() && stem.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
            match ok.then(|| std::fs::read(util::icons_dir().join(format!("{stem}.png")))).and_then(Result::ok) {
                Some(b) => tauri::http::Response::builder().header("Content-Type", "image/png").header("Cache-Control", "max-age=31536000").body(b),
                None => tauri::http::Response::builder().status(404).body(Vec::new()),
            }.unwrap_or_else(|_| tauri::http::Response::new(Vec::new()))
        })
        .invoke_handler(tauri::generate_handler![
            commands::state_get, commands::active_set, commands::key_send, commands::enabled_set, commands::autostart_set, commands::apps_list,
            commands::apps_add, commands::apps_browse, commands::apps_remove, commands::win_hide, commands::win_minimize, commands::win_drag,
            commands::hotkey_record, commands::hotkey_set, commands::hotkey_reset, commands::overlay_set, commands::sound_set, commands::animspeed_set, commands::page_log, commands::speak_set,
            commands::hideonlaunch_set, commands::onlyrunning_set, commands::open_kofi, commands::open_github, commands::update_install, commands::update_check_now, commands::page_ready,
        ])
        .on_window_event(|window, event| {
            let l = window.label();
            if l.starts_with("main") { wm::on_main_event(window, event); }
        })
        .setup(move |tauri_app| {
            app::init(tauri_app.handle().clone(), cfg, icon_rev);
            if needs_save { app::save(); }
            std::thread::spawn(move || startup(first_run));
            Ok(())
        })
        .build(tauri::generate_context!());

    let app = match built {
        Ok(a) => a,
        Err(e) => { log(&format!("start-up failed: {e}")); return; }
    };
    app.run(|handle, event| match event {
        // A tray app stays alive with no window; only "Quit" (which passes an exit code) really ends it.
        RunEvent::ExitRequested { api, code, .. } => { if code.is_none() { api.prevent_exit(); } }
        RunEvent::Exit => { hook::stop(); smtc::stop(); let _ = handle.remove_tray_by_id("main"); }
        _ => {}
    });
}

/// Everything that used to run when Electron became ready, off the main thread.
fn startup(first_run_after_electron: bool) {
    use app::*;
    refresh_running();
    // the tray icon must be created on the main thread
    let h = app().clone();
    let (tx, rx) = std::sync::mpsc::channel();
    let _ = h.run_on_main_thread(move || { let _ = tx.send(tray::init(&app::app().clone())); });
    if let Ok(Err(e)) = rx.recv() { log(&format!("tray icon failed: {e}")); }

    // Ask Windows not to put this background program into "efficiency mode": key presses must be handled at full speed.
    // It changes nothing while there is nothing to do.
    native::no_power_throttling();
    overlay::init();

    std::thread::spawn(|| {
        autostart::sync();
        push();
    });
    std::thread::spawn(|| { if ensure_icons() > 0 { push(); } });

    if first_run_after_electron {
        { st().cfg.engine = "tauri".into(); }
        std::thread::spawn(|| { autostart::sync(); autostart::restore_after_migration(); save(); push(); });
    } else if st().cfg.engine != "tauri" {
        st().cfg.engine = "tauri".into(); save();
    }

    // Regression guard for the line marked DO NOT REMOVE above: this must say "no".
    log(&format!("raw keyboard input registered by this program: {}", if native::raw_keyboard_registered() { "YES (media keys will leak while the window is in front)" } else { "no" }));

    let hk = st().cfg.hotkey.clone();
    match register_cycle(&hk) { Ok(()) => {} Err(e) => { let busy = e == HOTKEY_IN_USE; st().hotkey_error = e; if busy { retry_cycle_until_free(); } } }
    apply_shortcuts_blocking();
    let exe = autostart::exe_path();
    let (mode, args) = (st().capture_mode.clone(), std::env::args().skip(1).collect::<Vec<_>>().join(" "));
    log(&format!("started v{} exe={exe} capture={mode} args={} portable={}", app().package_info().version, if args.is_empty() { "-" } else { &args }, sh().portable));
    push();

    std::thread::spawn(|| loop {
        std::thread::sleep(std::time::Duration::from_secs(3));
        if wm::main_win().map(|w| w.is_visible().unwrap_or(false)).unwrap_or(false) { refresh_running(); push_if_changed(); }
    });

    update::start();

    let quiet = std::env::args().any(|a| a == "--hidden");
    if st().cfg.hide_on_launch { log("hide to tray upon launch: starting without a window"); }
    else { wm::launch_in_taskbar(quiet); }  // a taskbar button; a quiet start (e.g. with Windows) begins minimised, a normal one visible
}
