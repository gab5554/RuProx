//! Prepara una versione da pubblicare: `compila pubblica`.
//! Crea `Pubblica/ruprox` (da caricare su gabrielstudio.dev/ruprox) e i programmi di installazione.
use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
use ed25519_dalek::{Signer, SigningKey};
use installa::*;
use std::collections::HashMap;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

/// Sotto i 25 MB, il limite di Cloudflare Pages per ogni file.
const PART: usize = 20 << 20;

fn key_path() -> PathBuf { std::env::var_os("RUPROX_CHIAVE").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(std::env::var_os("USERPROFILE").expect("USERPROFILE")).join(".ruprox").join("chiave-aggiornamenti.txt")) }
fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let a: Vec<String> = std::env::args().skip(1).collect();
    let r = if a.first().is_some_and(|x| x == "chiave") { new_key(root) } else { publish(root, a.first().map(PathBuf::from).unwrap_or(root.join("RuProx")), a.get(1).map(PathBuf::from).unwrap_or(root.join("Pubblica")), a.get(2).cloned()) };
    if let Err(e) = r { eprintln!("Non riuscito: {e}"); std::process::exit(1) }
}
/// Crea le due chiavi una volta sola: rifarle taglierebbe fuori chi ha già RuProx.
fn new_key(root: &Path) -> Res<()> {
    let p = key_path();
    if p.exists() { return Err(format!("{} esiste già e non va rifatta", p.display())) }
    let mut s = [0u8; 32];
    getrandom::fill(&mut s).map_err(|e| e.to_string())?;
    let k = SigningKey::from_bytes(&s);
    fs::create_dir_all(p.parent().unwrap()).map_err(|e| e.to_string())?;
    fs::write(&p, B64.encode(s)).map_err(|e| e.to_string())?;
    fs::write(root.join("assets/chiave-pubblica.txt"), B64.encode(k.verifying_key().to_bytes())).map_err(|e| e.to_string())?;
    println!("Chiave segreta in {}", p.display());
    Ok(())
}
fn walk(d: &Path, base: &Path, v: &mut Vec<String>) { for e in fs::read_dir(d).into_iter().flatten().flatten() { let p = e.path(); if p.is_dir() { walk(&p, base, v) } else { v.push(p.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/")) } } }
fn publish(root: &Path, app: PathBuf, out: PathBuf, version: Option<String>) -> Res<()> {
    let io = |e: std::io::Error| e.to_string();
    let secret: [u8; 32] = B64.decode(fs::read_to_string(key_path()).map_err(|e| format!("chiave segreta: {e}"))?.trim()).map_err(|e| e.to_string())?.try_into().map_err(|_| "chiave segreta non valida")?;
    let version = version.unwrap_or(env!("CARGO_PKG_VERSION").into());
    let exe = std::env::current_exe().map_err(io)?.with_file_name("installa.exe");
    // L'installatore viaggia insieme al browser: è lui che lo aggiorna.
    let mine = app.join("installa.exe");
    fs::copy(&exe, &mine).map_err(io)?;
    marchio::brand(&mine, &version, "Installazione di RuProx", true).map_err(|e| e.to_string())?;
    let site = out.join("ruprox");
    let parts = site.join("file");
    fs::create_dir_all(&parts).map_err(io)?;
    // I file non cambiati riusano i pezzi già compressi.
    let last = fs::read(site.join("versione.json")).ok().and_then(|b| open(&b).ok());
    if last.as_ref().is_some_and(|l| newer(&l.versione, &version)) { return Err(format!("hai già pubblicato la {}", last.unwrap().versione)) }
    let mut names = vec![];
    walk(&app, &app, &mut names);
    names.retain(|n| !n.starts_with("versione.") && !n.starts_with("aggiornamento") && !n.contains(".nuovo."));
    names.sort();
    let mut file = vec![];
    for n in names {
        let p = app.join(&n);
        let h = sha_file(&p).map_err(io)?;
        if let Some(o) = last.iter().flat_map(|l| &l.file).find(|o| o.sha256 == h && o.parti.iter().all(|x| parts.join(x).exists())) { file.push(Item { nome: n, ..o.clone() }); continue }
        let b = fs::read(&p).map_err(io)?;
        let threads = std::thread::available_parallelism().map_or(2, |x| (x.get() / 2).clamp(1, 6)) as u32;
        let s = liblzma::stream::MtStreamBuilder::new().preset(9).threads(threads).block_size(64 << 20).encoder().map_err(|e| e.to_string())?;
        let mut z = vec![];
        liblzma::read::XzEncoder::new_stream(&b[..], s).read_to_end(&mut z).map_err(io)?;
        let mut parti = vec![];
        for c in z.chunks(PART) { let x = sha(c); fs::write(parts.join(&x), c).map_err(io)?; parti.push(x) }
        println!("{n}: {} KB -> {} KB", b.len() / 1024, z.len() / 1024);
        file.push(Item { nome: n, sha256: h, byte: b.len() as u64, parti, scarica: z.len() as u64 });
    }
    let note = fs::read_to_string(root.join("NOVITA.txt")).unwrap_or_default().lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect();
    let r = Release { versione: version.clone(), data: std::env::var("RUPROX_DATA_VERSIONE").unwrap_or_default(), note, file };
    let dati = serde_json::to_string(&r).unwrap();
    let signed = serde_json::to_vec(&Signed { firma: B64.encode(SigningKey::from_bytes(&secret).sign(dati.as_bytes()).to_bytes()), dati }).unwrap();
    // Prova del nove: ciò che pubblico deve aprirsi con la chiave che sta nel browser.
    if open(&signed)? != r { return Err("firma non verificata".into()) }
    let keep: std::collections::HashSet<&String> = r.file.iter().flat_map(|f| &f.parti).collect();
    for e in fs::read_dir(&parts).map_err(io)?.flatten() { let n = e.file_name().to_string_lossy().to_string(); if n.len() == 64 && !keep.contains(&n) { _ = fs::remove_file(e.path()); } }
    fs::write(app.join("versione.json"), &signed).map_err(io)?;
    // L'elenco per ultimo: chi controlla in questo momento trova già tutti i pezzi.
    fs::write(site.join("versione.json"), &signed).map_err(io)?;
    fs::write(site.join("_headers"), "/ruprox/versione.json\n  Cache-Control: no-cache\n/ruprox/file/*\n  Cache-Control: public, max-age=31536000, immutable\n  Content-Type: application/octet-stream\n").map_err(io)?;
    fs::copy(&mine, site.join("RuProx-Installa.exe")).map_err(io)?;
    // Il programma completo porta in coda elenco e pezzi.
    let full = out.join(format!("RuProx-{version}-completo.exe"));
    let mut b = fs::read(&mine).map_err(io)?;
    let mut pezzi = HashMap::new();
    for h in keep { let c = fs::read(parts.join(h)).map_err(io)?; pezzi.insert(h.clone(), (b.len() as u64, c.len() as u64)); b.extend(c) }
    let tail = serde_json::to_vec(&Tail { elenco: String::from_utf8(signed).unwrap(), pezzi }).unwrap();
    b.extend(&tail);
    b.extend((tail.len() as u64).to_le_bytes());
    b.extend(MAGIC);
    fs::File::create(&full).and_then(|mut f| f.write_all(&b)).map_err(io)?;
    println!("Versione {version} pronta\n  sito: {}\n  installatore leggero: {}\n  installatore completo: {} ({} MB)", site.display(), site.join("RuProx-Installa.exe").display(), full.display(), b.len() >> 20);
    Ok(())
}
