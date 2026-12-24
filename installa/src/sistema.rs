//! Cartelle, processi, collegamenti e registro di Windows. Tutto vale solo per l'utente corrente.
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::*;
use windows::core::*;

/// Nelle prove tutto finisce in una cartella e in una chiave del registro separate.
pub fn trial() -> Option<PathBuf> { std::env::var_os("RUPROX_PROVA").map(PathBuf::from) }
fn known(id: &GUID) -> Option<PathBuf> { unsafe { let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?; let s = p.to_string().ok(); CoTaskMemFree(Some(p.0 as _)); s.map(PathBuf::from) } }
pub fn target() -> Option<PathBuf> { trial().map(|t| t.join("RuProx")).or_else(|| Some(known(&FOLDERID_LocalAppData)?.join("Programs").join("RuProx"))) }
pub fn data() -> Option<PathBuf> { trial().map(|t| t.join("dati")).or_else(|| Some(known(&FOLDERID_LocalAppData)?.join("RuProx"))) }
fn links() -> [Option<PathBuf>; 2] { let f = |id, n: &str| trial().map(|t| t.join(n)).or_else(|| known(id)).map(|d| d.join("RuProx.lnk")); [f(&FOLDERID_Programs, "menu"), f(&FOLDERID_Desktop, "desktop")] }

/// Processi di RuProx avviati da quella cartella.
pub fn running(dir: &Path) -> Vec<u32> {
    let exe = dir.join("ruprox.exe").to_string_lossy().to_lowercase();
    let mut v = vec![];
    unsafe {
        let Ok(s) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return v };
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(s, &mut e).is_ok();
        while more {
            let n = String::from_utf16_lossy(&e.szExeFile);
            if n.trim_end_matches('\0').eq_ignore_ascii_case("ruprox.exe") && let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, e.th32ProcessID) {
                let (mut b, mut l) = ([0u16; 1024], 1024);
                if QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut l).is_ok() && String::from_utf16_lossy(&b[..l as usize]).to_lowercase() == exe { v.push(e.th32ProcessID) }
                _ = CloseHandle(h);
            }
            more = Process32NextW(s, &mut e).is_ok();
        }
        _ = CloseHandle(s);
    }
    v
}
/// Una sola installazione o un solo aggiornamento alla volta. Resta valido finché il processo vive.
pub fn alone() -> bool { unsafe { let n = HSTRING::from(if trial().is_some() { "RuProx-aggiorna-prova" } else { "RuProx-aggiorna" }); CreateMutexW(None, false, &n).is_ok() && GetLastError() != ERROR_ALREADY_EXISTS } }

fn key(k: &str) -> String { if trial().is_some() { format!("Software\\RuProx-prova\\{k}") } else { k.into() } }
fn put(k: &str, name: &str, v: &str) {
    let w: Vec<u16> = v.encode_utf16().chain([0]).collect();
    unsafe { _ = RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(key(k)), &HSTRING::from(name), REG_SZ.0, Some(w.as_ptr() as _), w.len() as u32 * 2) }
}
fn put_n(k: &str, name: &str, v: u32) { unsafe { _ = RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(key(k)), &HSTRING::from(name), REG_DWORD.0, Some(&v as *const _ as _), 4) } }
const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\RuProx";
const PATHS: &str = r"Software\Microsoft\Windows\CurrentVersion\App Paths\ruprox.exe";
const CLIENT: &str = r"Software\Clients\StartMenuInternet\RuProx";
const CLASS: &str = r"Software\Classes\RuProxHTML";

/// Voce tra le app di Windows, collegamenti e candidatura a browser predefinito.
pub fn register(dir: &Path, version: &str, bytes: u64) {
    let exe = dir.join("ruprox.exe").display().to_string();
    let un = format!("\"{}\" --disinstalla", dir.join("installa.exe").display());
    for (n, v) in [("DisplayName", "RuProx"), ("DisplayVersion", version), ("Publisher", "Gabriel (gabrielstudio.dev)"), ("URLInfoAbout", "https://gabrielstudio.dev/"), ("DisplayIcon", &exe), ("InstallLocation", &dir.display().to_string()), ("UninstallString", &un)] { put(UNINSTALL, n, v) }
    put_n(UNINSTALL, "EstimatedSize", (bytes / 1024) as u32);
    put_n(UNINSTALL, "NoModify", 1);
    put_n(UNINSTALL, "NoRepair", 1);
    put(PATHS, "", &exe);
    let cmd = format!("\"{exe}\" \"%1\"");
    let icon = format!("{exe},0");
    put(CLASS, "", "Documento RuProx");
    put(&format!("{CLASS}\\DefaultIcon"), "", &icon);
    put(&format!("{CLASS}\\shell\\open\\command"), "", &cmd);
    put(CLIENT, "", "RuProx");
    put(&format!("{CLIENT}\\DefaultIcon"), "", &icon);
    put(&format!("{CLIENT}\\shell\\open\\command"), "", &format!("\"{exe}\""));
    let cap = format!("{CLIENT}\\Capabilities");
    put(&cap, "ApplicationName", "RuProx");
    put(&cap, "ApplicationIcon", &icon);
    put(&cap, "ApplicationDescription", "Browser scritto in Rust, con blocco degli annunci e profili separati");
    for s in ["http", "https"] { put(&format!("{cap}\\URLAssociations"), s, "RuProxHTML") }
    for s in [".htm", ".html"] { put(&format!("{cap}\\FileAssociations"), s, "RuProxHTML") }
    put(r"Software\RegisteredApplications", "RuProx", &key(&cap));
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) }
}
pub fn shortcuts(dir: &Path, desktop: bool) {
    unsafe {
        _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        for (i, l) in links().into_iter().enumerate() {
            let Some(l) = l.filter(|_| i == 0 || desktop) else { continue };
            _ = l.parent().map(std::fs::create_dir_all);
            let r = (|| -> Result<()> {
                let s: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
                s.SetPath(&HSTRING::from(dir.join("ruprox.exe").as_path()))?;
                s.SetWorkingDirectory(&HSTRING::from(dir))?;
                s.SetDescription(w!("Browser di Gabriel, gabrielstudio.dev"))?;
                s.cast::<IPersistFile>()?.Save(&HSTRING::from(l.as_path()), true)
            })();
            _ = r;
        }
    }
}
/// Disfa `register` e `shortcuts`.
pub fn unregister() {
    for l in links().into_iter().flatten() { _ = std::fs::remove_file(l) }
    unsafe {
        for k in [UNINSTALL, PATHS, CLIENT, CLASS] { _ = RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(key(k))) }
        _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(key(r"Software\RegisteredApplications")), w!("RuProx"));
        SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None)
    }
}
/// Toglie i soli file che RuProx ha installato; una cartella con altro dentro resta.
pub fn remove(dir: &Path) -> std::result::Result<(), String> {
    if !running(dir).is_empty() { return Err("RuProx è aperto: chiudilo e riprova".into()) }
    let mut names: Vec<String> = crate::installed(dir).map(|r| r.file.into_iter().map(|f| f.nome).collect()).unwrap_or_default();
    names.extend(["versione.json", "aggiornamento.txt", "installa.exe", "ruprox.exe"].map(String::from));
    let mut left = vec![];
    for n in names { let p = dir.join(&n); for _ in 0..20 { if !p.exists() || std::fs::remove_file(&p).is_ok() { break } std::thread::sleep(std::time::Duration::from_millis(150)) } if p.exists() { left.push(n) } }
    _ = std::fs::remove_dir_all(crate::staging(dir));
    _ = std::fs::remove_dir(dir.join("locales"));
    _ = std::fs::remove_dir(dir);
    if left.is_empty() { Ok(()) } else { Err(format!("Non riesco a togliere {}", left.join(", "))) }
}
