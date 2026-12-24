//! Installa, aggiorna e toglie RuProx. Senza argomenti mostra la finestra; il browser lo chiama con
//! `--controlla` (cerca e scarica una versione nuova, in silenzio) e `--applica` (la mette al suo posto).
#![windows_subsystem = "windows"]
#[path = "../../src/gfx.rs"]
#[allow(dead_code)]
mod gfx;
mod finestra;
use installa::*;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let has = |s: &str| a.iter().any(|x| x == s);
    let exe = std::env::current_exe().unwrap_or_default();
    let here = exe.parent().map(Path::to_path_buf).unwrap_or_default();
    if has("--controlla") { check(&here) }
    else if has("--applica") { swap(&here, has("--riapri")) }
    else if let Some(d) = a.iter().find_map(|x| x.strip_prefix("--da=")) { finestra::run(finestra::Mode::Remove(PathBuf::from(d))) }
    else if has("--disinstalla") {
        // Un programma aperto non può cancellare sé stesso: continua da una copia temporanea.
        let t = std::env::temp_dir().join("RuProx-disinstalla.exe");
        let from = if fs::copy(&exe, &t).is_ok() { &t } else { &exe };
        _ = std::process::Command::new(from).arg(format!("--da={}", here.display())).current_dir(std::env::temp_dir()).spawn();
    }
    else { finestra::run(finestra::Mode::Install) }
}
/// Il browser legge questo file per dire a che punto è l'aggiornamento.
fn state(dir: &Path, s: &str) { _ = fs::write(dir.join("aggiornamento.txt"), s) }
fn site() -> String { std::env::var("RUPROX_SITO").unwrap_or_else(|_| SITE.into()) }
fn now() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()) }
pub fn latest() -> Res<(Vec<u8>, Release)> { let b = rete::get(&format!("{}versione.json?{}", site(), now() / 60), 4 << 20, &mut |_| true)?; let r = open(&b)?; Ok((b, r)) }
pub fn web() -> Source { Source::Web(site()) }

fn check(dir: &Path) {
    let Some(old) = installed(dir) else { return };
    if !sistema::alone() { return }
    sweep(dir);
    state(dir, "controllo");
    let r = (|| -> Res<String> {
        let (signed, r) = latest()?;
        // Mai indietro: una versione vecchia, anche se firmata, riaprirebbe problemi già corretti.
        if !newer(&r.versione, &old.versione) { return Ok(format!("aggiornato {}", now())) }
        if pending(dir).is_some_and(|p| p == r) { return Ok(format!("pronto {}", r.versione)) }
        let to = staging(dir);
        _ = fs::remove_file(to.join("pronto.json"));
        let mut last = 101;
        stage(&r, &web(), dir, &to, &mut |a, b| { let p = a * 100 / b; if p != last { last = p; state(dir, &format!("scarico {p}")) } true })?;
        fs::create_dir_all(&to).and_then(|_| fs::write(to.join("pronto.json"), signed)).map_err(|e| e.to_string())?;
        Ok(format!("pronto {}", r.versione))
    })();
    state(dir, &r.unwrap_or_else(|e| format!("errore {e}")));
}
fn swap(dir: &Path, open_after: bool) {
    // Il browser sta chiudendo: Chromium può impiegarci qualche secondo.
    for _ in 0..120 { if sistema::running(dir).is_empty() { break } std::thread::sleep(Duration::from_millis(500)) }
    if sistema::running(dir).is_empty() && sistema::alone() && let Some(r) = pending(dir) && let Ok(signed) = fs::read(staging(dir).join("pronto.json")) {
        match apply(&r, &signed, dir) {
            Ok(()) => { sistema::register(dir, &r.versione, r.file.iter().map(|f| f.byte).sum()); state(dir, &format!("aggiornato {}", now())) }
            Err(e) => state(dir, &format!("errore {e}")),
        }
    }
    if open_after { _ = std::process::Command::new(dir.join("ruprox.exe")).arg("--riprendi").spawn(); }
}
