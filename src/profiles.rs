//! Profili: ognuno ha una propria cartella (dati, cookie, accessi) e un proprio processo, così gli
//! account restano separati. Il primo profilo usa la cartella principale, gli altri `profili/<id>`.
use crate::store;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::OnceLock;

/// Cambia quando cambiano condizioni o informativa: verranno richieste di nuovo.
pub const TERMS: &str = "2026-12-25";
#[derive(Clone, PartialEq, Debug)]
pub struct Profile { pub id: String, pub name: String, pub color: usize }
#[derive(Default)]
struct Book { all: Vec<Profile>, last: String, terms: String }

static ME: OnceLock<String> = OnceLock::new();
/// Identificativo del profilo di questo processo; vuoto per il principale.
pub fn me() -> &'static str { ME.get().map_or("", |s| s) }
pub fn base() -> Option<PathBuf> {
    let d = std::env::var_os("RUPROX_DATA").map(PathBuf::from).or_else(|| Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("RuProx")))?;
    std::fs::create_dir_all(&d).ok()?;
    Some(d)
}
pub fn folder(id: &str) -> Option<PathBuf> { let b = base()?; Some(if id.is_empty() { b } else { b.join("profili").join(id) }) }

fn read() -> Book {
    let v: Value = base().and_then(|b| std::fs::read(b.join("profili.json")).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let ok = |s: &str| s.len() <= 32 && s.chars().all(|c| c.is_ascii_alphanumeric());
    let mut all: Vec<Profile> = v["profili"].as_array().into_iter().flatten().filter_map(|p| Some(Profile { id: p["id"].as_str().filter(|s| ok(s))?.into(), name: p["nome"].as_str()?.into(), color: p["colore"].as_u64()? as usize })).collect();
    if !all.iter().any(|p| p.id.is_empty()) { all.insert(0, Profile { id: String::new(), name: "Principale".into(), color: 0 }) }
    Book { all, last: v["ultimo"].as_str().unwrap_or("").into(), terms: v["condizioni"].as_str().unwrap_or("").into() }
}
fn change<R>(f: impl FnOnce(&mut Book) -> R) -> R {
    store::exclusive(|| {
        let mut b = read();
        let r = f(&mut b);
        let v = json!({ "profili": b.all.iter().map(|p| json!({ "id": p.id, "nome": p.name, "colore": p.color })).collect::<Value>(), "ultimo": b.last, "condizioni": b.terms });
        if let Some(d) = base() { store::write(&d, "profili.json", v.to_string().as_bytes()); }
        r
    })
}
pub fn list() -> Vec<Profile> { read().all }
pub fn current() -> Profile { let l = list(); l.iter().find(|p| p.id == me()).unwrap_or(&l[0]).clone() }
pub fn terms_ok() -> bool { read().terms == TERMS }
pub fn accept_terms() { change(|b| b.terms = TERMS.into()) }

/// Sceglie il profilo: quello chiesto con `--profilo=`, altrimenti l'ultimo usato.
pub fn choose() {
    let asked = std::env::args().find_map(|a| a.strip_prefix("--profilo=").map(str::to_string));
    let b = read();
    let id = asked.map(|a| if a == "principale" { String::new() } else { a }).unwrap_or_else(|| b.last.clone());
    let id = if b.all.iter().any(|p| p.id == id) { id } else { String::new() };
    if b.last != id { let i = id.clone(); change(|b| b.last = i) }
    _ = ME.set(id);
}
fn clean(name: &str) -> String { let n: String = name.trim().chars().filter(|c| !c.is_control()).take(24).collect(); if n.is_empty() { "Senza nome".into() } else { n } }
pub fn add() -> String {
    let id = format!("p{:x}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis()));
    let i = id.clone();
    change(|b| { let n = b.all.len(); b.all.push(Profile { id: i, name: format!("Profilo {}", n + 1), color: n }) });
    id
}
pub fn update(id: &str, name: Option<&str>, color: Option<usize>) {
    change(|b| if let Some(p) = b.all.iter_mut().find(|p| p.id == id) { if let Some(n) = name { p.name = clean(n) } if let Some(c) = color { p.color = c } })
}
/// Elimina un profilo chiuso con tutti i suoi dati. Il principale e quello in uso non si toccano.
pub fn remove(id: &str) -> Result<(), &'static str> {
    if id.is_empty() || id == me() || !list().iter().any(|p| p.id == id) { return Err("Questo profilo non si può eliminare da qui") }
    if let Some(d) = folder(id).filter(|d| d.exists()) {
        // Rinominare riesce solo se nessun processo lo sta usando.
        let gone = d.with_file_name(format!("eliminato-{id}"));
        std::fs::rename(&d, &gone).map_err(|_| "Il profilo è aperto: chiudi prima le sue finestre")?;
        std::thread::spawn(move || std::fs::remove_dir_all(gone));
    }
    change(|b| { b.all.retain(|p| p.id != id); if b.last == id { b.last.clear() } });
    Ok(())
}
/// Apre il profilo in un processo suo, o ne porta avanti la finestra se è già aperto.
pub fn open(id: &str) {
    let Ok(exe) = std::env::current_exe() else { return };
    _ = std::process::Command::new(exe).arg(format!("--profilo={}", if id.is_empty() { "principale" } else { id })).arg("--mostra").env_remove("RUPROX_PORTA").spawn();
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nomi() {
        assert_eq!(clean("  Lavoro\n "), "Lavoro");
        assert_eq!(clean(" "), "Senza nome");
        assert_eq!(clean(&"a".repeat(80)).len(), 24);
        assert!(remove("").is_err() && remove("../x").is_err());
    }
}
