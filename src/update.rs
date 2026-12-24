//! Aggiornamenti: li cerca, scarica e applica `installa.exe`, accanto al browser. Qui si decide solo
//! quando chiamarlo e si legge a che punto è. Senza installatore (copia portatile) non si fa nulla.
use crate::store;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::*};

static AGAIN: AtomicBool = AtomicBool::new(false);
/// Copia di `ready()` per la cornice, che si ridisegna spesso.
pub static DOT: AtomicBool = AtomicBool::new(false);
fn dir() -> Option<PathBuf> { let d = std::env::current_exe().ok()?.parent()?.to_path_buf(); (d.join("installa.exe").exists() && d.join("versione.json").exists()).then_some(d) }
pub fn installed() -> bool { dir().is_some() }
#[derive(PartialEq, Debug)]
pub enum State { Never, Checking, Loading(u32), Ready(String), Fresh(u64), Failed(String) }
fn read(s: &str) -> State {
    let (k, v) = s.split_once(' ').unwrap_or((s, ""));
    match k { "controllo" => State::Checking, "scarico" => State::Loading(v.parse().unwrap_or(0)), "pronto" => State::Ready(v.into()), "aggiornato" => State::Fresh(v.parse().unwrap_or(0)), "errore" => State::Failed(v.into()), _ => State::Never }
}
pub fn state() -> State {
    let Some(d) = dir() else { return State::Never };
    let p = d.join("aggiornamento.txt");
    let s = read(&std::fs::read_to_string(&p).unwrap_or_default());
    // Se il computer si è spento a metà, il file resterebbe fermo per sempre su «controllo».
    let old = std::fs::metadata(&p).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|e| e.as_secs() > 600);
    match s { State::Checking | State::Loading(_) if old => State::Never, State::Ready(_) if !d.join("aggiornamento").join("pronto.json").exists() => State::Never, s => s }
}
pub fn ready() -> bool { matches!(state(), State::Ready(_)) }
fn call(a: &[&str]) { if let Some(d) = dir() { _ = std::process::Command::new(d.join("installa.exe")).args(a).current_dir(d).env_remove("RUPROX_PORTA").spawn(); } }
pub fn check() { call(&["--controlla"]) }
/// All'avvio e ogni sei ore, se l'utente non l'ha spento.
pub fn watch() {
    static ONCE: AtomicBool = AtomicBool::new(false);
    if !installed() || ONCE.swap(true, AcqRel) { return }
    std::thread::spawn(|| {
        for i in 0u32.. {
            // Ogni mezzo minuto guarda se è pronta; ogni sei ore cerca.
            DOT.store(ready(), Relaxed);
            if i % 720 == 1 { let on = store::get().set.updates; if on { check() } }
            std::thread::sleep(std::time::Duration::from_secs(30));
        }
    });
}
/// Alla chiusura riaprirà il browser con le schede di adesso.
pub fn restart() { AGAIN.store(true, Release) }
/// Ultima cosa prima di uscire: se c'è una versione pronta, l'installatore la mette al suo posto.
pub fn leave() { let again = AGAIN.load(Acquire); if ready() || again { call(if again { &["--applica", "--riapri"] } else { &["--applica"] }) } }
/// Riaperto da un aggiornamento: si riprendono le schede.
pub fn resumed() -> bool { std::env::args().any(|a| a == "--riprendi") }
/// Apre la pagina di Windows per scegliere il browser predefinito.
pub fn default_browser() { _ = std::process::Command::new("explorer.exe").arg("ms-settings:defaultapps?registeredAppUser=RuProx").spawn(); }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stati() {
        assert_eq!((read("scarico 45"), read("pronto 0.4.1"), read("errore niente rete"), read("")), (State::Loading(45), State::Ready("0.4.1".into()), State::Failed("niente rete".into()), State::Never));
    }
}
