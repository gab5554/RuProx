//! Dati dell'utente: impostazioni, cronologia, preferiti, elenco dei download, sessione.
//! Cookie e dati dei siti li conserva Chromium, nella cartella `motore` accanto a questi.
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::*};
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};
use windows::Win32::System::Registry::*;
use windows::core::w;

#[derive(Clone)]
pub struct Settings {
    pub engine: String,
    pub home: String,
    /// "new", "home" o "session".
    pub startup: String,
    /// "system", "light" o "dark".
    pub theme: String,
    /// Tavolozza, tra quelle di `theme::LOOKS`.
    pub look: String,
    pub keep: bool,
    pub history: bool,
    pub js: bool,
    pub bar: bool,
    pub zoom: u32,
    /// Blocco di annunci e tracciatori.
    pub ads: bool,
    /// Rifiuta i cookie dei siti diversi da quello aperto.
    pub cookies: bool,
    /// Cerca da solo le versioni nuove.
    pub updates: bool,
    /// Configurazione iniziale completata.
    pub setup: bool,
}
impl Default for Settings {
    fn default() -> Self { Settings { engine: "DuckDuckGo".into(), home: String::new(), startup: "new".into(), theme: "system".into(), look: "grafite".into(), keep: true, history: true, js: true, bar: false, zoom: 100, ads: true, cookies: true, updates: true, setup: false } }
}
#[derive(Clone)]
pub struct Entry { pub t: u64, pub url: String, pub title: String }
/// Scelte per un sito; `None` segue l'impostazione generale.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Site { pub ads: Option<bool>, pub js: Option<bool> }
#[derive(Default)]
pub struct Store {
    pub set: Settings,
    pub history: Vec<Entry>,
    pub marks: Vec<Entry>,
    /// `title` è il percorso del file.
    pub downloads: Vec<Entry>,
    pub session: Vec<String>,
    pub sites: std::collections::BTreeMap<String, Site>,
    /// Domini che l'utente vuole sempre fermi.
    pub banned: std::collections::BTreeSet<String>,
    /// Annunci e tracciatori fermati da sempre.
    pub blocked: u64,
}
pub const ENGINES: [(&str, &str); 4] = [("DuckDuckGo", "https://duckduckgo.com/?q="), ("Bing", "https://www.bing.com/search?q="), ("Google", "https://www.google.com/search?q="), ("Brave", "https://search.brave.com/search?q=")];

static S: LazyLock<Mutex<Store>> = LazyLock::new(Default::default);
static DARK: AtomicBool = AtomicBool::new(false);

pub fn get() -> MutexGuard<'static, Store> { S.lock().unwrap_or_else(|e| e.into_inner()) }
pub fn dark() -> bool { DARK.load(Relaxed) }
pub fn now() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()) }
pub fn search_url() -> String {
    let e = get().set.engine.clone();
    ENGINES.iter().find(|x| x.0 == e).unwrap_or(&ENGINES[0]).1.into()
}

/// Ricalcola il tema; `system` segue Windows.
pub fn apply() {
    let s = get().set.clone();
    DARK.store(match s.theme.as_str() { "dark" => true, "light" => false, _ => system_dark() }, Relaxed);
    crate::theme::set(&s.look);
}
pub fn system_dark() -> bool {
    unsafe {
        let (mut v, mut n) = (1u32, 4u32);
        _ = RegGetValueW(HKEY_CURRENT_USER, w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"), w!("AppsUseLightTheme"), RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as _), Some(&mut n));
        v == 0
    }
}

/// Cartella del profilo in uso.
pub fn dir() -> Option<PathBuf> {
    let d = crate::profiles::folder(crate::profiles::me())?;
    std::fs::create_dir_all(&d).ok()?;
    Some(d)
}
/// Scrive accanto e poi rinomina: un'interruzione non lascia file a metà.
pub fn write(d: &std::path::Path, name: &str, b: &[u8]) -> bool {
    let t = d.join(format!("{name}.tmp{}", std::process::id()));
    std::fs::write(&t, b).is_ok() && std::fs::rename(&t, d.join(name)).is_ok()
}
/// Il motore tiene aperto `lockfile` finché lavora: gli altri lo possono leggere ma non scrivere. Un file rimasto da uno spegnimento brusco si apre senza errori.
pub fn in_use(root: &std::path::Path) -> bool { let f = root.join("lockfile"); f.exists() && std::fs::OpenOptions::new().write(true).open(f).is_err() }
/// Toglie cookie, dati dei siti e copie delle pagine dal profilo del motore. Restano le estensioni e le loro impostazioni.
pub fn wipe(profile: &std::path::Path) {
    for e in std::fs::read_dir(profile).into_iter().flatten().flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        if n.contains("Extension") || n.ends_with("Preferences") { continue }
        _ = if e.path().is_dir() { std::fs::remove_dir_all(e.path()) } else { std::fs::remove_file(e.path()) };
    }
}
/// Icone dei siti visitati, una per dominio. Seguono la cronologia: spenta o cancellata quella, spariscono.
fn icon_file(url: &str) -> Option<String> {
    let h = crate::shield::host(url);
    (!h.is_empty() && h.len() < 200 && h.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-'))).then(|| format!("{h}.png"))
}
pub fn save_icon(url: &str, png: &[u8], pale: bool) {
    if png.is_empty() || png.len() > 100_000 || !get().set.history { return }
    let (Some(n), Some(d)) = (icon_file(url), dir().map(|d| d.join("icone"))) else { return };
    // Le icone chiare hanno un nome diverso: nelle pagine vogliono uno sfondo scuro.
    let (n, old) = if pale { (format!("~{n}"), n) } else { (n.clone(), format!("~{n}")) };
    _ = std::fs::remove_file(d.join(old));
    if std::fs::read(d.join(&n)).is_ok_and(|o| o == png) { return }
    if std::fs::create_dir_all(&d).is_ok() { write(&d, &n, png); }
}
/// Vero se i punti visibili (BGRA, già moltiplicati per la trasparenza) sono quasi tutti chiari.
pub fn pale(px: &[u8]) -> bool {
    let (mut sum, mut all) = (0u64, 0u64);
    for p in px.chunks_exact(4) { sum += (p[0] as u64 * 29 + p[1] as u64 * 150 + p[2] as u64 * 77) >> 8; all += p[3] as u64 }
    all > 0 && sum * 100 > all * 82
}
/// L'icona pronta da mettere in una pagina interna, e se è chiara.
pub fn icon(url: &str) -> Option<(String, bool)> {
    use base64::Engine as _;
    let (d, n) = (dir()?.join("icone"), icon_file(url)?);
    let (b, pale) = std::fs::read(d.join(&n)).map(|b| (b, false)).or_else(|_| std::fs::read(d.join(format!("~{n}"))).map(|b| (b, true))).ok()?;
    Some((format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(b)), pale))
}
pub fn forget_icons() { if let Some(d) = dir() { _ = std::fs::remove_dir_all(d.join("icone")) } }
fn list(v: &Value) -> Vec<Entry> {
    v.as_array().into_iter().flatten().filter_map(|e| Some(Entry { t: e[0].as_u64()?, url: e[1].as_str()?.into(), title: e[2].as_str()?.into() })).collect()
}
fn pack(v: &[Entry]) -> Value { v.iter().map(|e| json!([e.t, e.url, e.title])).collect() }

type Change = Box<dyn Fn(&mut Store) + Send>;
/// Modifiche non ancora scritte. Ogni finestra è un processo: al salvataggio si rileggono i dati
/// su disco e vi si riapplicano, così due finestre non si cancellano il lavoro a vicenda.
static LOG: Mutex<Vec<Change>> = Mutex::new(vec![]);
pub fn edit(f: impl Fn(&mut Store) + Send + 'static) {
    let mut g = get();
    f(&mut g);
    LOG.lock().unwrap().push(Box::new(f));
}
/// Un solo processo alla volta legge e riscrive i file.
pub fn exclusive<R>(f: impl FnOnce() -> R) -> R {
    use windows::Win32::System::Threading::*;
    unsafe {
        let m = CreateMutexW(None, false, w!("Local\\RuProxDati")).ok();
        if let Some(m) = m { WaitForSingleObject(m, 5000); }
        let r = f();
        if let Some(m) = m { _ = ReleaseMutex(m); _ = windows::Win32::Foundation::CloseHandle(m); }
        r
    }
}
fn read() -> Option<Store> {
    let v: Value = serde_json::from_slice(&std::fs::read(dir()?.join("dati.json")).ok()?).ok()?;
    let s = &v["impostazioni"];
    let def = Settings::default();
    let st = |k: &str, d: &str| s[k].as_str().unwrap_or(d).to_string();
    let bo = |k: &str, d: bool| s[k].as_bool().unwrap_or(d);
    let set = Settings { engine: st("engine", &def.engine), home: st("home", ""), startup: st("startup", "new"), theme: st("theme", "system"), keep: bo("keep", true), history: bo("history", true), js: bo("js", true), bar: bo("bar", false), zoom: s["zoom"].as_u64().unwrap_or(100).clamp(30, 400) as u32, look: st("look", &def.look), ads: bo("ads", true), cookies: bo("cookies", true), updates: bo("updates", true), setup: bo("setup", false) };
    let sites = v["siti"].as_object().into_iter().flatten().map(|(k, v)| (k.clone(), Site { ads: v["annunci"].as_bool(), js: v["js"].as_bool() })).collect();
    Some(Store { set, history: list(&v["cronologia"]), marks: list(&v["preferiti"]), downloads: list(&v["download"]), session: v["sessione"].as_array().into_iter().flatten().filter_map(|x| Some(x.as_str()?.into())).collect(), sites, banned: v["vietati"].as_array().into_iter().flatten().filter_map(|x| Some(x.as_str()?.into())).collect(), blocked: v["bloccati"].as_u64().unwrap_or(0) })
}
pub fn load() {
    if let Some(s) = read() { *get() = s }
    apply();
}
pub fn save() {
    let n = crate::shield::take_fresh();
    if n > 0 { edit(move |s| s.blocked += n) }
    exclusive(|| {
        let mut g = get();
        let log = std::mem::take(&mut *LOG.lock().unwrap());
        if !log.is_empty() {
            if let Some(mut d) = read() { for f in &log { f(&mut d) } *g = d }
            let s = &g.set;
            let v = json!({
                "impostazioni": { "engine": s.engine, "home": s.home, "startup": s.startup, "theme": s.theme, "keep": s.keep, "history": s.history, "js": s.js, "bar": s.bar, "zoom": s.zoom, "look": s.look, "ads": s.ads, "cookies": s.cookies, "updates": s.updates, "setup": s.setup },
                "cronologia": pack(&g.history), "preferiti": pack(&g.marks), "download": pack(&g.downloads), "sessione": g.session, "bloccati": g.blocked, "vietati": g.banned,
                "siti": g.sites.iter().map(|(k, s)| (k.clone(), json!({ "annunci": s.ads, "js": s.js }))).collect::<serde_json::Map<_, _>>() });
            if !dir().is_some_and(|d| write(&d, "dati.json", v.to_string().as_bytes())) { LOG.lock().unwrap().splice(0..0, log); }
        }
    })
}
/// Cartella Download di Windows; nelle prove, quella dei dati.
pub fn download_dir() -> PathBuf {
    use windows::Win32::UI::Shell::*;
    if std::env::var_os("RUPROX_DATA").is_some() { if let Some(d) = dir().map(|d| d.join("download")) { _ = std::fs::create_dir_all(&d); return d } }
    unsafe {
        let Ok(p) = SHGetKnownFolderPath(&FOLDERID_Downloads, KNOWN_FOLDER_FLAG(0), None) else { return std::env::temp_dir() };
        let s = p.to_string().unwrap_or_default();
        windows::Win32::System::Com::CoTaskMemFree(Some(p.0 as _));
        s.into()
    }
}

impl Store {
    /// Cambia una scelta per un sito; se torna tutto com'è di norma, il sito sparisce dall'elenco.
    pub fn site(&mut self, host: &str, f: impl Fn(&mut Site)) {
        let mut s = self.sites.get(host).copied().unwrap_or_default();
        f(&mut s);
        if s.ads == Some(self.set.ads) { s.ads = None }
        if s.js == Some(self.set.js) { s.js = None }
        if s == Site::default() { self.sites.remove(host); } else { self.sites.insert(host.into(), s); }
    }
    /// Annunci consentiti o fermati su un sito e su quelli che ne dipendono.
    pub fn allow(&mut self, host: &str, yes: bool) {
        if yes { return self.site(host, |x| x.ads = Some(false)) }
        while let Some(h) = crate::shield::covered(host, |h| self.sites.get(h).is_some_and(|s| s.ads == Some(false))).map(str::to_string) { self.site(&h, |x| x.ads = None) }
    }
    pub fn visit(&mut self, url: &str, title: &str) {
        if !self.set.history || !url.starts_with("http") { return }
        if let Some(l) = self.history.last_mut().filter(|l| l.url == url) { l.title = title.into(); l.t = now(); } else { self.history.push(Entry { t: now(), url: url.into(), title: title.into() }) }
        let n = self.history.len();
        if n > 5000 { self.history.drain(..n - 5000); }
    }
    pub fn marked(&self, url: &str) -> bool { self.marks.iter().any(|m| m.url == url) }
    pub fn mark(&mut self, url: &str, title: &str) {
        if self.marked(url) { self.marks.retain(|m| m.url != url) } else { self.marks.push(Entry { t: now(), url: url.into(), title: title.into() }) }
    }
    /// Suggerimenti della barra: preferiti e pagine visitate che contengono tutte le parole.
    pub fn suggest(&self, q: &str, max: usize) -> Vec<Entry> {
        let words: Vec<String> = q.to_lowercase().split_whitespace().map(str::to_string).collect();
        if words.is_empty() { return vec![] }
        let mut n: std::collections::HashMap<&str, (f64, &Entry)> = Default::default();
        for (e, w) in self.history.iter().map(|e| (e, 1.)).chain(self.marks.iter().map(|e| (e, 5.))) {
            let u = e.url.trim_start_matches("https://").trim_start_matches("http://").trim_start_matches("www.").to_lowercase();
            let t = e.title.to_lowercase();
            if !words.iter().all(|w| u.contains(w.as_str()) || t.contains(w.as_str())) { continue }
            let s = n.entry(&e.url).or_insert((0., e));
            s.0 += w + if u.starts_with(words[0].as_str()) { 3. } else { 0. };
            s.1 = e;
        }
        let mut v: Vec<_> = n.into_values().collect();
        v.sort_by(|a, b| b.0.total_cmp(&a.0).then(b.1.t.cmp(&a.1.t)));
        v.into_iter().take(max).map(|x| x.1.clone()).collect()
    }
    /// Siti più visitati, uno per dominio.
    pub fn top(&self, max: usize) -> Vec<(String, String)> {
        let mut n: std::collections::HashMap<String, (u32, u64)> = Default::default();
        for e in &self.history { if let Some(o) = url::Url::parse(&e.url).ok().filter(|u| u.host_str().is_some()) { let k = format!("{}://{}/", o.scheme(), o.host_str().unwrap()); let x = n.entry(k).or_default(); x.0 += 1; x.1 = e.t } }
        let mut v: Vec<_> = n.into_iter().collect();
        v.sort_by_key(|x| std::cmp::Reverse(x.1));
        v.into_iter().take(max).map(|x| (x.0.split("://").nth(1).unwrap().trim_end_matches('/').trim_start_matches("www.").to_string(), x.0)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn due_finestre() {
        let d = std::env::temp_dir().join(format!("ruprox-prova-{}", std::process::id()));
        // Solo questo test usa la cartella dei dati.
        unsafe { std::env::set_var("RUPROX_DATA", &d) };
        edit(|s| s.visit("https://a.it/", "a"));
        save();
        // Un'altra finestra aggiunge un preferito.
        let mut v: Value = serde_json::from_slice(&std::fs::read(d.join("dati.json")).unwrap()).unwrap();
        v["preferiti"] = json!([[1, "https://b.it/", "b"]]);
        std::fs::write(d.join("dati.json"), v.to_string()).unwrap();
        edit(|s| s.visit("https://c.it/", "c"));
        save();
        edit(|s| s.site("d.it", |x| x.ads = Some(false)));
        edit(|s| s.site("e.it", |x| x.js = Some(true)));
        edit(|s| { s.allow("f.it", true); s.allow("m.f.it", false); s.banned.insert("g.it".into()); });
        save();
        let r = read().unwrap();
        // Una scelta uguale alla norma non si conserva.
        assert_eq!((r.sites.len(), r.sites["d.it"].ads, r.set.look.as_str()), (1, Some(false), "grafite"));
        assert!(r.banned.contains("g.it"));
        assert_eq!((r.history.len(), r.marks.len(), get().marks.len()), (2, 1, 1));
        std::fs::remove_dir_all(&d).unwrap();
    }
    #[test]
    fn profilo_in_uso() {
        use std::os::windows::fs::OpenOptionsExt;
        let d = std::env::temp_dir().join(format!("ruprox-uso-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        assert!(!in_use(&d));
        let f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).share_mode(1).open(d.join("lockfile")).unwrap();
        assert!(in_use(&d));
        drop(f);
        assert!(!in_use(&d));
        std::fs::remove_dir_all(&d).unwrap();
    }
    #[test]
    fn cookie_via_estensioni_no() {
        let d = std::env::temp_dir().join(format!("ruprox-via-{}", std::process::id()));
        for x in ["Network/Cookies", "Local Storage/a", "Extensions/abc/m", "Local Extension Settings/abc/x", "Secure Preferences", "Login Data"] { let p = d.join(x); std::fs::create_dir_all(p.parent().unwrap()).unwrap(); std::fs::write(p, "x").unwrap() }
        wipe(&d);
        let mut l: Vec<_> = std::fs::read_dir(&d).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        l.sort();
        assert_eq!(l, ["Extensions", "Local Extension Settings", "Secure Preferences"]);
        std::fs::remove_dir_all(&d).unwrap();
    }
    #[test]
    fn nomi_delle_icone() {
        assert_eq!((icon_file("https://www.sito.it/a?b"), icon_file("ruprox://home/"), icon_file("http://[::1]/")), (Some("sito.it.png".into()), None, None));
        assert_eq!((pale(&[255, 255, 255, 255, 0, 0, 0, 0]), pale(&[0, 0, 0, 255]), pale(&[0, 0, 255, 255]), pale(&[0; 4])), (true, false, false, false));
    }
    #[test]
    fn suggerimenti() {
        let mut s = Store::default();
        for (u, t) in [("https://www.rust-lang.org/", "Rust"), ("https://it.wikipedia.org/wiki/Rust", "Rust - Wikipedia"), ("https://www.rust-lang.org/", "Rust"), ("https://ansa.it/", "ANSA")] { s.visit(u, t) }
        let v = s.suggest("rust", 5);
        assert_eq!((v.len(), v[0].url.as_str()), (2, "https://www.rust-lang.org/"));
        assert_eq!(s.suggest("rust wiki", 5).len(), 1);
        assert_eq!(s.top(1)[0].0, "rust-lang.org");
        s.mark("https://ansa.it/", "ANSA");
        assert!(s.marked("https://ansa.it/"));
        s.set.history = false;
        s.visit("https://x.it/", "x");
        assert!(s.suggest("x.it", 5).is_empty());
    }
}
