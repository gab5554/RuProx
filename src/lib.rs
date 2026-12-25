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

/// Da freddo Windows caricherebbe il motore a pezzetti sparsi: leggerlo in fila lo porta in memoria molto prima.
fn warm() {
    use std::{io::Read, os::windows::fs::OpenOptionsExt};
    let Some(p) = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.join("libcef.dll"))) else { return };
    // 0x08000000: lettura in fila.
    let Ok(mut f) = std::fs::OpenOptions::new().read(true).custom_flags(0x0800_0000).open(p) else { return };
    let mut b = vec![0u8; 1 << 20];
    while f.read(&mut b).is_ok_and(|n| n > 0) {}
    tempo("motore letto");
}
/// Con RUPROX_TEMPI=<file> scrive quanto tempo è passato dalla creazione del processo.
pub(crate) fn tempo(cosa: &str) {
    use std::io::Write;
    let Some(f) = std::env::var_os("RUPROX_TEMPI") else { return };
    let mut a = [windows::Win32::Foundation::FILETIME::default(); 4];
    let n;
    let [c, e, k, u] = &mut a;
    unsafe { _ = windows::Win32::System::Threading::GetProcessTimes(windows::Win32::System::Threading::GetCurrentProcess(), c, e, k, u); n = windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime() }
    let v = |t: windows::Win32::Foundation::FILETIME| ((t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64) / 10_000;
    if let Ok(mut f) = std::fs::OpenOptions::new().append(true).create(true).open(f) { _ = writeln!(f, "{:>6} ms {cosa}", v(n).saturating_sub(v(a[0]))) }
}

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
    tempo("processo");
    if std::env::var_os("RUPROX_SENZA_LETTURA").is_none() { _ = std::thread::Builder::new().spawn(warm); }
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
    tempo("dati letti");
    // Se RuProx è già aperto, l'altra istanza riceve la richiesta e questa termina.
    if initialize(Some(&args), Some(&set), Some(&mut app), sandbox) != 1 { return get_exit_code() }
    tempo("motore pronto");
    run_message_loop();
    tempo("ultima finestra chiusa");
    store::save();
    ui::finish();
    engine::end();
    shutdown();
    tempo("motore spento");
    store::save();
    update::leave();
    0
}
