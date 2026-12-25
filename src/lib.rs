//! RuProx: browser scritto in Rust sopra il motore Chromium (CEF). Vedi README.md.
//! È una DLL perché così vuole la sandbox di Chromium: `ruprox.exe` è il suo avviatore, che
//! prepara i processi isolati e poi chiama `RunWinMain`.
#[global_allocator]
static ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

mod edit;
mod engine;
mod ext;
mod gfx;
mod internal;
mod layer;
mod profiles;
mod shield;
mod store;
mod theme;
mod ui;
mod update;

use cef::*;

/// # Safety
/// La chiama l'avviatore di CEF, con puntatori validi per tutta la durata del processo.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn RunWinMain(instance: sys::HINSTANCE, _command_line: *const u8, _show: i32, sandbox: *mut u8) -> i32 {
    _ = api_hash(sys::CEF_API_VERSION_LAST, 0);
    let args = MainArgs { instance };
    let mut app = engine::RuProxApp::new();
    let code = execute_process(Some(&args), Some(&mut app), sandbox);
    // I processi figli (pagine, scheda video, rete) finiscono qui.
    if code >= 0 { return code }
    // Il motore cerca i propri file accanto all'eseguibile.
    profiles::choose();
    ui::prepare();
    store::load();
    let s = store::get().set.clone();
    let root = store::dir().map(|d| d.join("motore"));
    // Il motore accetta solo il nome che usa lui.
    let profile = root.as_ref().map(|r| r.join("Default"));
    // Se RuProx è già aperto questo avvio gli passa solo gli indirizzi: il profilo è in uso e non si tocca.
    if !s.keep && !root.as_ref().is_some_and(|r| store::in_use(r)) { if let Some(p) = &profile { store::wipe(p) } }
    let path = |p: Option<&std::path::PathBuf>| p.map_or(CefString::default(), |p| CefString::from(p.to_string_lossy().as_ref()));
    let set = Settings {
        root_cache_path: path(root.as_ref()),
        cache_path: path(profile.as_ref()),
        persist_session_cookies: (s.startup == "session" || update::ready()) as i32,
        locale: CefString::from("it"),
        accept_language_list: CefString::from("it-IT,it,en-US,en"),
        background_color: 0xff00_0000 | theme::colors().page,
        log_file: path(root.as_ref().map(|r| r.join("registro.txt")).as_ref()),
        log_severity: LogSeverity::ERROR,
        remote_debugging_port: std::env::var("RUPROX_PORTA").ok().and_then(|p| p.parse().ok()).unwrap_or(0),
        ..Default::default()
    };
    // Se RuProx è già aperto, l'altra istanza riceve la richiesta e questa termina.
    if initialize(Some(&args), Some(&set), Some(&mut app), sandbox) != 1 { return get_exit_code() }
    run_message_loop();
    store::save();
    ui::finish();
    engine::end();
    shutdown();
    store::save();
    update::leave();
    0
}
