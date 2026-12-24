//! Compone la cartella dell'app: `cargo run --release` crea `RuProx/` accanto al progetto,
//! con `ruprox.exe` pronto da aprire. Un argomento cambia la cartella di destinazione.
use std::path::{Path, PathBuf};
#[path = "../../installa/src/marchio.rs"]
mod marchio;

/// File di Chromium necessari all'esecuzione, oltre a `locales`.
const FILES: [&str; 13] = ["libcef.dll", "chrome_elf.dll", "d3dcompiler_47.dll", "dxcompiler.dll", "dxil.dll", "vk_swiftshader.dll", "vk_swiftshader_icd.json", "vulkan-1.dll", "icudtl.dat", "v8_context_snapshot.bin", "resources.pak", "chrome_100_percent.pak", "chrome_200_percent.pak"];

fn main() {
    let from = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)).expect("cartella di compilazione");
    let to = std::env::args().nth(1).map(PathBuf::from).unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("RuProx"));
    if let Err(e) = pack(&from, &to) { eprintln!("Pacchetto non riuscito: {e}"); std::process::exit(1) }
    println!("Pronto: {}", to.join("ruprox.exe").display());
}
fn copy(a: &Path, b: &Path) -> Result<(), String> {
    // I file di Chromium pesano: si ricopiano solo se cambiati.
    let same = |x: &Path, y: &Path| Some(x.metadata().ok()?.len() == y.metadata().ok()?.len() && x.metadata().ok()?.modified().ok()? <= y.metadata().ok()?.modified().ok()?);
    if same(a, b) == Some(true) { return Ok(()) }
    std::fs::copy(a, b).map(|_| ()).map_err(|e| format!("{}: {e}. Se RuProx è aperto, chiudilo e riprova", b.display()))
}
fn pack(from: &Path, to: &Path) -> Result<(), String> {
    std::fs::create_dir_all(to.join("locales")).map_err(|e| e.to_string())?;
    for f in FILES { if from.join(f).exists() { copy(&from.join(f), &to.join(f))? } else if f != "dxil.dll" { return Err(format!("manca {f} in {}", from.display())) } }
    // L'interfaccia è in italiano; l'inglese serve a Chromium come riserva.
    for l in ["it.pak", "en-US.pak"] { copy(&from.join("locales").join(l), &to.join("locales").join(l))? }
    copy(&from.join("CREDITS.html"), &to.join("licenze-chromium.html"))?;
    std::fs::copy(from.join("ruprox.dll"), to.join("ruprox.dll")).map_err(|e| format!("ruprox.dll: {e}. Se RuProx è aperto, chiudilo e riprova"))?;
    let tmp = to.join("ruprox.nuovo.exe");
    std::fs::copy(from.join("bootstrap.exe"), &tmp).map_err(|e| e.to_string())?;
    marchio::brand(&tmp, env!("CARGO_PKG_VERSION"), "RuProx", false).map_err(|e| format!("icona: {e}"))?;
    // L'antivirus può tenere occupato per qualche istante un eseguibile appena scritto.
    let exe = to.join("ruprox.exe");
    let mut done = std::fs::rename(&tmp, &exe);
    for _ in 0..20 { if done.is_ok() { break } std::thread::sleep(std::time::Duration::from_millis(250)); done = std::fs::rename(&tmp, &exe) }
    done.map_err(|e| format!("ruprox.exe: {e}. Se RuProx è aperto, chiudilo e riprova"))
}
