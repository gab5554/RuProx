//! Ciò che serve sia all'installatore sia a chi prepara le versioni: elenco firmato dei file,
//! scaricamento, scambio dei file con ritorno indietro in caso di errore.
pub mod marchio;
pub mod rete;
pub mod sistema;
use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
use ed25519_dalek::{Signature, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

pub const SITE: &str = "https://raw.githubusercontent.com/gab5554/RuProx/aggiornamenti/";
/// Verifica la firma delle versioni. La chiave segreta corrispondente resta solo all'autore.
const PUBLIC: &str = include_str!("../../assets/chiave-pubblica.txt");
pub const MAGIC: &[u8; 8] = b"RUPROX01";
pub type Res<T> = Result<T, String>;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Item { pub nome: String, pub sha256: String, pub byte: u64, /// Impronte dei pezzi compressi, in ordine.
    pub parti: Vec<String>, pub scarica: u64 }
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Release { pub versione: String, pub data: String, pub note: Vec<String>, pub file: Vec<Item> }
#[derive(Serialize, Deserialize)]
pub struct Signed { pub dati: String, pub firma: String }

pub fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02x}")).collect() }
pub fn sha(b: &[u8]) -> String { hex(&Sha256::digest(b)) }
pub fn sha_file(p: &Path) -> io::Result<String> { let mut h = Sha256::new(); io::copy(&mut File::open(p)?, &mut h)?; Ok(hex(&h.finalize())) }
fn number(v: &str) -> Option<[u32; 3]> { let mut i = v.split('.').map(|x| x.parse().ok()); let r = [i.next()??, i.next()??, i.next()??]; i.next().is_none().then_some(r) }
pub fn newer(a: &str, b: &str) -> bool { matches!((number(a), number(b)), (Some(a), Some(b)) if a > b) }
/// Un nome può indicare solo un file dentro la cartella di RuProx.
fn safe(n: &str) -> bool { !n.is_empty() && n.len() < 120 && n.split('/').all(|p| !p.is_empty() && !p.ends_with('.') && p != ".." && p.chars().all(|c| c.is_ascii_alphanumeric() || "._- ".contains(c))) && !n.starts_with("aggiornamento") }

/// Legge un elenco solo se la firma è dell'autore e i nomi sono innocui.
pub fn open(b: &[u8]) -> Res<Release> { open_with(b, PUBLIC.trim()) }
fn open_with(b: &[u8], key: &str) -> Res<Release> {
    let bad = |_| "L'elenco dei file non è valido".to_string();
    let s: Signed = serde_json::from_slice(b).map_err(|_| bad(()))?;
    let k: [u8; 32] = B64.decode(key).map_err(|_| bad(()))?.try_into().map_err(|_| bad(()))?;
    let f = Signature::from_slice(&B64.decode(&s.firma).map_err(|_| bad(()))?).map_err(|_| bad(()))?;
    VerifyingKey::from_bytes(&k).map_err(|_| bad(()))?.verify_strict(s.dati.as_bytes(), &f).map_err(|_| "La firma non è dell'autore di RuProx: non installo nulla".to_string())?;
    let r: Release = serde_json::from_str(&s.dati).map_err(|_| bad(()))?;
    if number(&r.versione).is_none() || r.file.is_empty() || !r.file.iter().all(|f| safe(&f.nome)) { return Err(bad(())) }
    Ok(r)
}

/// Da dove arrivano i pezzi: il sito, oppure la coda dello stesso programma di installazione.
pub enum Source { Web(String), Own(PathBuf, HashMap<String, (u64, u64)>) }
#[derive(Serialize, Deserialize)]
pub struct Tail { pub elenco: String, pub pezzi: HashMap<String, (u64, u64)> }
/// Elenco (ancora firmato) e pezzi contenuti in fondo a un programma di installazione completo.
pub fn own(exe: &Path) -> Option<(Vec<u8>, Source)> {
    let mut f = File::open(exe).ok()?;
    let mut end = [0u8; 16];
    f.seek(SeekFrom::End(-16)).ok()?;
    f.read_exact(&mut end).ok()?;
    if &end[8..] != MAGIC { return None }
    let n = u64::from_le_bytes(end[..8].try_into().ok()?);
    if n > 4_000_000 { return None }
    f.seek(SeekFrom::End(-16 - n as i64)).ok()?;
    let mut b = vec![0; n as usize];
    f.read_exact(&mut b).ok()?;
    let t: Tail = serde_json::from_slice(&b).ok()?;
    Some((t.elenco.into_bytes(), Source::Own(exe.into(), t.pezzi)))
}
impl Source {
    fn part(&self, h: &str, tick: &mut dyn FnMut(u64) -> bool) -> Res<Vec<u8>> {
        if h.len() != 64 || !h.bytes().all(|c| c.is_ascii_hexdigit()) { return Err("L'elenco dei file non è valido".into()) }
        let mut why = String::new();
        for turn in 0..4 {
            if turn > 0 { std::thread::sleep(std::time::Duration::from_secs(turn * 2)) }
            let mut got = 0;
            let r = match self {
                Source::Web(base) => rete::get(&format!("{base}file/{h}"), 32 << 20, &mut |n| { got += n; tick(n) }),
                Source::Own(p, at) => (|| { let (o, n) = *at.get(h)?; let mut f = File::open(p).ok()?; f.seek(SeekFrom::Start(o)).ok()?; let mut b = vec![0; (n as usize).min(32 << 20)]; f.read_exact(&mut b).ok()?; got = n; tick(n); Some(b) })().ok_or("Il programma di installazione è rovinato: scaricalo di nuovo".to_string()),
            };
            match r {
                Ok(b) if sha(&b) == h => return Ok(b),
                Ok(_) => why = "Un file scaricato è rovinato".into(),
                Err(e) if e == STOP => return Err(e),
                Err(e) => why = e,
            }
            // Un pezzo da rifare non conta due volte nella barra.
            _ = tick(0u64.wrapping_sub(got));
        }
        Err(why)
    }
}
pub const STOP: &str = "Annullato";
/// Legge di seguito i pezzi di un file.
struct Parts<'a> { from: &'a Source, left: std::slice::Iter<'a, String>, now: io::Cursor<Vec<u8>>, tick: &'a mut dyn FnMut(u64) -> bool }
impl Read for Parts<'_> {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        loop {
            let n = self.now.read(b)?;
            if n > 0 || b.is_empty() { return Ok(n) }
            let Some(h) = self.left.next() else { return Ok(0) };
            self.now = io::Cursor::new(self.from.part(h, self.tick).map_err(io::Error::other)?);
        }
    }
}
/// Prepara in `to` i file di `r` che mancano o sono cambiati rispetto alla cartella installata.
pub fn stage(r: &Release, from: &Source, dir: &Path, to: &Path, tick: &mut dyn FnMut(u64, u64) -> bool) -> Res<()> {
    let old = installed(dir);
    let same = |f: &Item| old.as_ref().is_some_and(|o| o.file.iter().any(|x| x.nome == f.nome && x.sha256 == f.sha256)) && fs::metadata(dir.join(&f.nome)).is_ok_and(|m| m.len() == f.byte);
    let need: Vec<&Item> = r.file.iter().filter(|f| !same(f)).collect();
    let total = need.iter().map(|f| f.scarica).sum::<u64>().max(1);
    let mut done = 0u64;
    let io = |e: io::Error| match e.raw_os_error() { Some(112) => "Non c'è abbastanza spazio sul disco".into(), _ => e.to_string() };
    for f in need {
        let p = to.join(&f.nome);
        if let Some(d) = p.parent() { fs::create_dir_all(d).map_err(io)? }
        // Ripresa: ciò che è già arrivato intero non si riscarica.
        if fs::metadata(&p).is_ok_and(|m| m.len() == f.byte) && sha_file(&p).is_ok_and(|h| h == f.sha256) { done += f.scarica; if !tick(done, total) { return Err(STOP.into()) } continue }
        let mut t = |n: u64| { done = done.wrapping_add(n); tick(done, total) };
        let src = Parts { from, left: f.parti.iter(), now: io::Cursor::default(), tick: &mut t };
        let mut x = liblzma::read::XzDecoder::new(src).take(f.byte + 1);
        let (mut out, mut h, mut n, mut b) = (File::create(&p).map_err(io)?, Sha256::new(), 0u64, vec![0u8; 1 << 18]);
        // Spazio riservato subito: su un disco meccanico libcef.dll finirebbe in decine di frammenti.
        out.set_len(f.byte).map_err(io)?;
        loop { let k = x.read(&mut b).map_err(io)?; if k == 0 { break } h.update(&b[..k]); out.write_all(&b[..k]).map_err(io)?; n += k as u64 }
        out.sync_all().map_err(io)?;
        if n != f.byte || hex(&h.finalize()) != f.sha256 { drop(out); _ = fs::remove_file(&p); return Err(format!("{} non è arrivato integro", f.nome)) }
    }
    Ok(())
}
pub fn installed(dir: &Path) -> Option<Release> { open(&fs::read(dir.join("versione.json")).ok()?).ok() }
pub fn staging(dir: &Path) -> PathBuf { dir.join("aggiornamento") }
/// Versione scaricata per intero e pronta da applicare, se più nuova di quella installata.
pub fn pending(dir: &Path) -> Option<Release> {
    let r = open(&fs::read(staging(dir).join("pronto.json")).ok()?).ok()?;
    installed(dir).is_none_or(|o| newer(&r.versione, &o.versione)).then_some(r)
}
fn mv(a: &Path, b: &Path) -> io::Result<()> {
    // L'antivirus può trattenere un file per qualche istante.
    let mut r = fs::rename(a, b);
    for _ in 0..20 { if r.is_ok() || !a.exists() { break } std::thread::sleep(std::time::Duration::from_millis(150)); r = fs::rename(a, b) }
    r
}
/// Scambia i file preparati con quelli installati. Se qualcosa va storto rimette tutto com'era.
/// L'avviatore è il primo a sparire e l'ultimo a tornare: nel mezzo RuProx non può partire a metà.
pub fn apply(r: &Release, signed: &[u8], dir: &Path) -> Res<()> {
    let from = staging(dir);
    let away = from.join(format!("vecchi-{}", std::process::id()));
    fs::create_dir_all(&away).map_err(|e| e.to_string())?;
    let mut names: Vec<&str> = r.file.iter().map(|f| f.nome.as_str()).filter(|n| from.join(n).exists()).collect();
    names.sort_by_key(|n| *n == "ruprox.exe");
    for f in r.file.iter().filter(|f| names.contains(&f.nome.as_str())) { if sha_file(&from.join(&f.nome)).ok().as_ref() != Some(&f.sha256) { _ = fs::remove_file(from.join(&f.nome)); return Err(format!("{} non è integro", f.nome)) } }
    let gone: Vec<String> = installed(dir).into_iter().flat_map(|o| o.file).map(|f| f.nome).filter(|n| !r.file.iter().any(|f| f.nome == *n)).collect();
    let mut out: Vec<&str> = names.iter().rev().copied().chain(gone.iter().map(String::as_str)).collect();
    if !names.contains(&"ruprox.exe") { out.insert(0, "ruprox.exe") }
    let (mut moved, mut put) = (vec![], vec![]);
    let res = (|| -> io::Result<()> {
        for n in out { let p = dir.join(n); if p.exists() { let q = away.join(n); fs::create_dir_all(q.parent().unwrap())?; mv(&p, &q)?; moved.push(n) } }
        for n in &names { let p = dir.join(n); fs::create_dir_all(p.parent().unwrap())?; mv(&from.join(n), &p)?; put.push(*n) }
        fs::write(dir.join("versione.nuova"), signed)?;
        fs::rename(dir.join("versione.nuova"), dir.join("versione.json"))?;
        if !names.contains(&"ruprox.exe") && moved.contains(&"ruprox.exe") { mv(&away.join("ruprox.exe"), &dir.join("ruprox.exe"))? }
        Ok(())
    })();
    if let Err(e) = res {
        for n in put { _ = mv(&dir.join(n), &from.join(n)) }
        for n in moved.iter().rev() { if away.join(n).exists() { _ = mv(&away.join(n), &dir.join(n)) } }
        return Err(format!("Non riesco a sostituire i file: {e}"));
    }
    _ = fs::remove_file(from.join("pronto.json"));
    // L'esito del controllo precedente riguarda la versione di prima: un vecchio errore non deve restare in vista.
    _ = fs::remove_file(dir.join("aggiornamento.txt"));
    // `remove_dir` toglie solo le cartelle rimaste vuote.
    for n in &names { if let Some(d) = Path::new(n).parent().filter(|d| !d.as_os_str().is_empty()) { _ = fs::remove_dir(from.join(d)) } }
    sweep(dir);
    Ok(())
}
/// Toglie i file vecchi; quelli ancora in uso (come questo programma) si tolgono la volta dopo.
pub fn sweep(dir: &Path) {
    for e in fs::read_dir(staging(dir)).into_iter().flatten().flatten() { if e.file_name().to_string_lossy().starts_with("vecchi-") { _ = fs::remove_dir_all(e.path()) } }
    _ = fs::remove_dir(staging(dir));
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};
    #[test]
    fn firme_e_nomi() {
        let k = SigningKey::from_bytes(&[7; 32]);
        let key = B64.encode(k.verifying_key().to_bytes());
        let make = |n: &str| { let r = Release { versione: "1.2.3".into(), data: "".into(), note: vec![], file: vec![Item { nome: n.into(), sha256: "".into(), byte: 1, parti: vec![], scarica: 1 }] }; let d = serde_json::to_string(&r).unwrap(); Signed { firma: B64.encode(k.sign(d.as_bytes()).to_bytes()), dati: d } };
        let good = make("locales/it.pak");
        assert!(open_with(&serde_json::to_vec(&good).unwrap(), &key).is_ok());
        assert!(open_with(&serde_json::to_vec(&good).unwrap(), PUBLIC.trim()).is_err());
        let changed = Signed { dati: good.dati.replace("1.2.3", "1.2.4"), firma: good.firma };
        assert!(open_with(&serde_json::to_vec(&changed).unwrap(), &key).is_err());
        for n in ["../x", "a/../../x", "C:/x", "a\\b", "/x", "", "a//b", "x."] { assert!(open_with(&serde_json::to_vec(&make(n)).unwrap(), &key).is_err(), "{n}") }
        assert!(newer("0.10.0", "0.9.9") && !newer("0.9.9", "0.9.9") && !newer("x", "0.1.0"));
    }
}
