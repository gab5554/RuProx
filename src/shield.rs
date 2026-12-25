//! Blocco di annunci e tracciatori: la libreria `adblock` di Brave con i filtri pubblici di EasyList
//! e uBlock Origin, scaricati dai rispettivi siti e condivisi tra i profili.
//! Tre livelli: richieste di rete fermate, script che disinnescano gli annunci, riquadri nascosti.
use crate::engine::cs;
use crate::{profiles, store};
use adblock::lists::{FilterSet, ParseOptions};
use adblock::request::Request as Ask;
use adblock::resources::{MimeType, PermissionMask, Resource, ResourceType as Kind};
use cef::*;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64, AtomicUsize, Ordering::*};
use std::sync::{Arc, LazyLock, Mutex, RwLock};

/// Nome, indirizzo, se può usare gli script più potenti (solo la fonte che li scrive).
const LISTS: [(&str, &str, bool); 10] = [
    ("easylist.txt", "https://easylist.to/easylist/easylist.txt", false),
    ("easyprivacy.txt", "https://easylist.to/easylist/easyprivacy.txt", false),
    ("italia.txt", "https://easylist-downloads.adblockplus.org/easylistitaly.txt", false),
    ("ubo-filtri.txt", "https://ublockorigin.github.io/uAssetsCDN/filters/filters.min.txt", true),
    ("ubo-rapidi.txt", "https://ublockorigin.github.io/uAssetsCDN/filters/quick-fixes.min.txt", true),
    ("ubo-privacy.txt", "https://ublockorigin.github.io/uAssetsCDN/filters/privacy.min.txt", true),
    ("ubo-pericoli.txt", "https://ublockorigin.github.io/uAssetsCDN/filters/badware.min.txt", true),
    ("ubo-riparazioni.txt", "https://ublockorigin.github.io/uAssetsCDN/filters/unbreak.min.txt", true),
    (HOSTS[0], "https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/thirdparties/pgl.yoyo.org/as/serverlist", false),
    (HOSTS[1], "https://raw.githubusercontent.com/hagezi/dns-blocklists/main/adblock/light.txt", false),
];
/// Gli script vengono da una versione precisa, che nessuno può cambiare a nostra insaputa.
const SCRIPTS: (&str, &str) = ("script.json", "https://raw.githubusercontent.com/ghostery/adblocker/7f5784d0a1dc177171ee3d6d39a7e4ac7a7eecec/packages/adblocker/assets/ublock-origin/resources.json");
/// Domini di sola pubblicità e telemetria. Sono elenchi per DNS, che non distinguono chi chiede: vedi `outside`.
const HOSTS: [&str; 2] = ["domini-lowe.txt", "domini-hagezi.txt"];
const DAY: u64 = 86400;

static ENGINE: RwLock<Option<Arc<adblock::Engine>>> = RwLock::new(None);
static ON: AtomicBool = AtomicBool::new(false);
/// Domini che l'utente vuole sempre fermi, su ogni sito.
static BAN: LazyLock<RwLock<HashSet<String>>> = LazyLock::new(Default::default);
/// Siti su cui l'utente ha spento la protezione.
static OFF: LazyLock<RwLock<HashSet<String>>> = LazyLock::new(Default::default);
/// Sito aperto in ogni scheda e quante richieste vi sono state fermate.
static TABS: LazyLock<Mutex<HashMap<usize, (String, u32)>>> = LazyLock::new(Default::default);
static FRESH: AtomicU64 = AtomicU64::new(0);
static BUSY: AtomicBool = AtomicBool::new(false);
/// Finestra da avvisare quando cambia il conteggio; i blocchi avvengono su un altro thread.
pub static HUB: AtomicIsize = AtomicIsize::new(0);
pub static TOLD: AtomicBool = AtomicBool::new(false);
pub const WM_COUNT: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 9;

/// Dominio senza `www.`: la chiave delle scelte per sito.
pub fn host(url: &str) -> String { url::Url::parse(url).ok().filter(|u| u.scheme().starts_with("http")).and_then(|u| u.host_str().map(|h| h.trim_start_matches("www.").to_string())).unwrap_or_default() }
pub fn ready() -> bool { ENGINE.read().unwrap().is_some() }
/// I filtri ci sono ma si stanno ancora caricando: la prima pagina aspetta un istante.
pub fn waiting() -> bool { ON.load(Relaxed) && !ready() && BUSY.load(Acquire) && updated().is_some() }
pub fn count(tab: usize) -> u32 { TABS.lock().unwrap().get(&tab).map_or(0, |t| t.1) }
pub fn take_fresh() -> u64 { FRESH.swap(0, Relaxed) }
pub fn fresh() -> u64 { FRESH.load(Relaxed) }
pub fn forget(tab: usize) { TABS.lock().unwrap().remove(&tab); }
/// Riprende le scelte dell'utente dopo una modifica.
pub fn sync() {
    let g = store::get();
    ON.store(g.set.ads, Relaxed);
    *OFF.write().unwrap() = g.sites.iter().filter(|s| s.1.ads == Some(false)).map(|s| s.0.clone()).collect();
    *BAN.write().unwrap() = g.banned.iter().cloned().collect();
}
/// La voce dell'elenco che comprende questo dominio: lui stesso o uno da cui dipende.
pub fn covered<'a>(host: &'a str, has: impl Fn(&str) -> bool) -> Option<&'a str> {
    let mut h = host;
    loop { if has(h) { return Some(h) } h = h.split_once('.')?.1 }
}
/// Un dominio come lo scrive l'utente, anche incollando un indirizzo intero.
pub fn domain(s: &str) -> Option<String> {
    let s = s.trim().to_lowercase();
    let s = s.split_once("://").map_or(s.as_str(), |x| x.1).split(['/', '?', '#', ':']).next()?.trim_start_matches("*.").trim_start_matches("www.").trim_matches('.');
    match url::Host::parse(s).ok()? { url::Host::Domain(d) if d.contains('.') => Some(d), url::Host::Ipv4(i) => Some(i.to_string()), _ => None }
}
/// Le pagine con cui Google chiede il consenso non hanno annunci, ma con i filtri la scelta non si salva.
fn consent(site: &str) -> bool { site.starts_with("consent.google.") || site == "consent.youtube.com" }
pub fn active(site: &str) -> bool { ON.load(Relaxed) && !site.is_empty() && !consent(site) && covered(site, |h| OFF.read().unwrap().contains(h)).is_none() }
/// Un dominio fermato dall'utente, chiamato da un sito che non sia lui stesso.
fn banned(url: &str, site: &str) -> bool {
    let b = BAN.read().unwrap();
    if b.is_empty() { return false }
    let Some(h) = url::Url::parse(url).ok().and_then(|u| u.host_str().map(str::to_string)) else { return false };
    covered(&h, |h| b.contains(h)).is_some_and(|d| covered(site, |s| s == d).is_none())
}
fn tell() {
    use windows::Win32::Foundation::*;
    if !TOLD.swap(true, AcqRel) { unsafe { _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(Some(HWND(HUB.load(Relaxed) as _)), WM_COUNT, WPARAM(0), LPARAM(0)) } }
}

// ---------- filtri ----------
fn folder() -> Option<PathBuf> { let d = profiles::base()?.join("filtri"); std::fs::create_dir_all(&d).ok()?; Some(d) }
/// Quando i filtri sono stati scaricati l'ultima volta.
pub fn updated() -> Option<u64> { let t = std::fs::metadata(folder()?.join("aggiornati")).ok()?.modified().ok()?; Some(t.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs()) }
/// Prepara i filtri già presenti e, se hanno più di un giorno, scarica i nuovi.
pub fn start() {
    sync();
    if !ON.load(Relaxed) || BUSY.swap(true, AcqRel) { return }
    if !ready() { std::thread::spawn(|| { build(); BUSY.store(false, Release); tell() }); } else { BUSY.store(false, Release) }
    // Dopo un aggiornamento di RuProx può mancare un elenco nuovo.
    let short = folder().is_some_and(|d| LISTS.iter().any(|l| !d.join(l.0).exists()));
    if short || updated().is_none_or(|t| store::now().saturating_sub(t) > DAY) { download() }
}
fn build() {
    let Some(d) = folder() else { return };
    let mut set = FilterSet::new(false);
    let mut any = false;
    for (name, _, trusted) in LISTS {
        let Ok(t) = std::fs::read(d.join(name)) else { continue };
        any = true;
        let t = conditions(&String::from_utf8_lossy(&t));
        set.add_filter_list(if HOSTS.contains(&name) { outside(&t) } else { t }, ParseOptions { permissions: PermissionMask::from_bits(trusted as u8), ..Default::default() });
    }
    if !any { return }
    let mut e = adblock::Engine::new_with_filter_set(set);
    if let Ok(b) = std::fs::read(d.join(SCRIPTS.0)) { e.use_resources(resources(&b)) }
    *ENGINE.write().unwrap() = Some(Arc::new(e));
}
/// Tiene solo le parti dei filtri uBlock scritte per Chromium.
fn conditions(t: &str) -> String {
    let truth = |c: &str| c.split("||").any(|o| o.split("&&").all(|a| { let a = a.trim(); let (no, a) = a.strip_prefix('!').map_or((false, a), |a| (true, a.trim())); matches!(a, "env_chromium" | "ext_ublock" | "true") != no }));
    let (mut out, mut stack) = (String::with_capacity(t.len()), Vec::<bool>::new());
    for l in t.lines() {
        if let Some(c) = l.strip_prefix("!#if ") { stack.push(truth(c)) }
        else if l.starts_with("!#else") { if let Some(x) = stack.last_mut() { *x = !*x } }
        else if l.starts_with("!#endif") { stack.pop(); }
        else if stack.iter().all(|x| *x) { out += l; out.push('\n') }
    }
    out
}
/// Ferma quei domini solo quando li chiama un altro sito: chi ci va apposta deve poterli usare.
fn outside(t: &str) -> String {
    t.lines().filter_map(|l| l.strip_prefix("||").and_then(|l| l.strip_suffix('^')).or_else(|| l.strip_prefix("127.0.0.1 "))).map(str::trim).filter(|h| h.contains('.') && h.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))).map(|h| format!("||{h}^$third-party\n")).collect()
}
fn resources(b: &[u8]) -> Vec<Resource> {
    use base64::Engine as _;
    let v: serde_json::Value = serde_json::from_slice(b).unwrap_or_default();
    let names = |x: &serde_json::Value| -> Vec<String> { x.as_array().into_iter().flatten().filter_map(|s| Some(s.as_str()?.to_string())).collect() };
    let enc = |s: &str| base64::engine::general_purpose::STANDARD.encode(s);
    let mut out = vec![];
    for s in v["scriptlets"].as_array().into_iter().flatten() {
        let (Some(name), Some(body)) = (s["name"].as_str(), s["body"].as_str()) else { continue };
        let kind = Kind::Mime(if name.ends_with(".fn") { MimeType::FnJavascript } else { MimeType::ApplicationJavascript });
        out.push(Resource { name: name.into(), aliases: names(&s["aliases"]), kind, content: enc(body), dependencies: names(&s["dependencies"]), permission: PermissionMask::from_bits(s["requiresTrust"].as_bool().unwrap_or(false) as u8) });
    }
    for r in v["redirects"].as_array().into_iter().flatten() {
        let (Some(name), Some(body), Some(ty)) = (r["name"].as_str(), r["body"].as_str(), r["contentType"].as_str()) else { continue };
        let (mime, packed) = ty.strip_suffix(";base64").map_or((ty, false), |t| (t, true));
        out.push(Resource { name: name.into(), aliases: names(&r["aliases"]), kind: Kind::Mime(mime.split(';').next().unwrap_or(mime).into()), content: if packed { body.into() } else { enc(body) }, dependencies: vec![], permission: Default::default() });
    }
    out
}
#[derive(Clone)]
struct Job { name: &'static str, buf: Arc<Mutex<Vec<u8>>>, left: Arc<AtomicUsize>, good: Arc<AtomicUsize> }
wrap_urlrequest_client! {
    struct Fetch { job: Job, }
    impl UrlrequestClient {
        fn on_download_data(&self, _request: Option<&mut Urlrequest>, data: *const u8, data_length: usize) {
            // Chromium garantisce `data_length` byte leggibili.
            if !data.is_null() { self.job.buf.lock().unwrap().extend_from_slice(unsafe { std::slice::from_raw_parts(data, data_length) }) }
        }
        fn on_request_complete(&self, request: Option<&mut Urlrequest>) {
            let j = &self.job;
            let ok = request.is_some_and(|r| r.request_status() == UrlrequestStatus::SUCCESS && r.response().is_some_and(|p| p.status() == 200));
            let b = std::mem::take(&mut *j.buf.lock().unwrap());
            // Un file monco o una pagina d'errore non sostituisce i filtri buoni.
            if ok && b.len() > 20_000 && !b.starts_with(b"<") && folder().is_some_and(|d| store::write(&d, j.name, &b)) { j.good.fetch_add(1, AcqRel); }
            if j.left.fetch_sub(1, AcqRel) == 1 {
                let good = j.good.load(Acquire);
                std::thread::spawn(move || {
                    if good > LISTS.len() / 2 { if let Some(d) = folder() { _ = std::fs::write(d.join("aggiornati"), "") } }
                    if good > 0 { build() }
                    tell();
                });
            }
        }
    }
}
fn download() {
    let (left, good) = (Arc::new(AtomicUsize::new(LISTS.len() + 1)), Arc::new(AtomicUsize::new(0)));
    for (name, url) in LISTS.iter().map(|l| (l.0, l.1)).chain([SCRIPTS]) {
        let (Some(mut r), mut c) = (request_create(), request_context_get_global_context()) else { continue };
        r.set_url(Some(&cs(url)));
        r.set_method(Some(&cs("GET")));
        urlrequest_create(Some(&mut r), Some(&mut Fetch::new(Job { name, buf: Default::default(), left: left.clone(), good: good.clone() })), c.as_mut());
    }
}

// ---------- rete ----------
fn kind(t: ResourceType) -> &'static str {
    match t {
        ResourceType::SUB_FRAME => "subdocument", ResourceType::STYLESHEET => "stylesheet", ResourceType::SCRIPT | ResourceType::WORKER | ResourceType::SHARED_WORKER | ResourceType::SERVICE_WORKER => "script",
        ResourceType::IMAGE | ResourceType::FAVICON => "image", ResourceType::FONT_RESOURCE => "font", ResourceType::OBJECT => "object", ResourceType::MEDIA => "media", ResourceType::XHR => "xmlhttprequest", ResourceType::PING => "ping",
        _ => "other",
    }
}
/// `None`: la richiesta passa. `Some`: è fermata, eventualmente con un sostituto innocuo.
fn verdict(url: &str, from: &str, kind: &str, method: &str) -> Option<Option<String>> {
    let e = ENGINE.read().unwrap().clone()?;
    let r = e.check_network_request(&Ask::new(url, from, kind, method).ok()?);
    r.should_block().then_some(r.redirect)
}
/// Decide chi controlla una richiesta. Le pagine principali passano sempre: ci si va apposta.
pub fn guard(tab: usize, request: Option<&mut Request>, main: bool, from: Option<&CefString>) -> Option<ResourceRequestHandler> {
    if main { return None }
    let u = CefString::from(&request?.url()).to_string();
    if !(u.starts_with("http") || u.starts_with("ws")) { return None }
    let from = from.map(|f| f.to_string()).unwrap_or_default();
    let site = if tab == 0 { host(&from) } else { TABS.lock().unwrap().get(&tab)?.0.clone() };
    let ban = banned(&u, &site);
    if !ban && !active(&site) { return None }
    let from = if from.starts_with("http") { from } else { format!("https://{site}/") };
    Some(Guard::new(tab, from, ban, Default::default()))
}
wrap_resource_request_handler! {
    struct Guard { tab: usize, from: String, ban: bool, instead: Arc<Mutex<Option<String>>>, }
    impl ResourceRequestHandler {
        fn on_before_resource_load(&self, _browser: Option<&mut Browser>, _frame: Option<&mut Frame>, request: Option<&mut Request>, _callback: Option<&mut Callback>) -> ReturnValue {
            let Some(r) = request else { return ReturnValue::CONTINUE };
            let (u, m) = (CefString::from(&r.url()).to_string(), CefString::from(&r.method()).to_string());
            let Some(v) = (if self.ban { Some(None) } else { verdict(&u, &self.from, kind(r.resource_type()), &m) }) else { return ReturnValue::CONTINUE };
            if let Some(t) = TABS.lock().unwrap().get_mut(&self.tab) { t.1 += 1 }
            FRESH.fetch_add(1, Relaxed);
            tell();
            if v.is_none() { return ReturnValue::CANCEL }
            *self.instead.lock().unwrap() = v;
            ReturnValue::CONTINUE
        }
        fn resource_handler(&self, _browser: Option<&mut Browser>, _frame: Option<&mut Frame>, _request: Option<&mut Request>) -> Option<ResourceHandler> {
            use base64::Engine as _;
            // Sempre nella forma `data:tipo;base64,contenuto`.
            let d = self.instead.lock().unwrap().take()?;
            let (mime, body) = d.strip_prefix("data:")?.split_once(";base64,")?;
            Some(crate::engine::serve(base64::engine::general_purpose::STANDARD.decode(body).ok()?, mime))
        }
    }
}

// ---------- pagina ----------
/// Messaggio con cui la pagina ci dice classi e nomi usati, per nascondere i riquadri vuoti.
pub const ASK_CLASSES: i32 = 7001;
thread_local! {
    /// Sito per cui la scheda ha già lo script pronto.
    static READY: RefCell<HashMap<i32, String>> = RefCell::default();
    static WATCH: RefCell<HashMap<i32, Registration>> = RefCell::default();
}
pub fn devtools(b: &Browser, id: i32, method: &str, params: &[(&str, &str)]) {
    let (Some(h), Some(d)) = (b.host(), dictionary_value_create()) else { return };
    for (k, v) in params { d.set_string(Some(&cs(k)), Some(&cs(v))); }
    if method == "Runtime.evaluate" { d.set_bool(Some(&cs("returnByValue")), 1); }
    h.execute_dev_tools_method(id, Some(&cs(method)), Some(&mut d.clone()));
}
fn js(v: &impl serde::Serialize) -> String { serde_json::to_string(v).unwrap_or_default() }
/// Fogli di stile costruiti dal codice: valgono anche sui siti che vietano gli stili in pagina.
fn hide(sel: &[String]) -> String {
    let css: String = sel.iter().map(|s| format!("{s}{{display:none!important}}\n")).collect();
    format!("try{{const s=new CSSStyleSheet();s.replaceSync({});document.adoptedStyleSheets=[...document.adoptedStyleSheets,s]}}catch(e){{}}", js(&css))
}
/// Prima che una pagina parta: azzera il conteggio e prepara gli script per quel sito.
pub fn visit(tab: usize, b: &Browser, url: &str) {
    let site = host(url);
    TABS.lock().unwrap().insert(tab, (site.clone(), 0));
    let id = b.identifier();
    let on = active(&site) && ready();
    let ext = url.starts_with("chrome-extension://");
    let key = if ext { url.to_string() } else if on { url::Url::parse(url).ok().and_then(|u| u.host_str().map(str::to_string)).unwrap_or_default() } else { String::new() };
    if READY.with_borrow(|r| r.get(&id).map_or("", |s| s) == key) { return }
    // Spegnere `Page` dimentica lo script del sito precedente.
    devtools(b, 0, "Page.disable", &[]);
    READY.with_borrow_mut(|r| r.insert(id, key.clone()));
    if ext {
        devtools(b, 0, "Page.enable", &[]);
        return devtools(b, 0, "Page.addScriptToEvaluateOnNewDocument", &[("source", &crate::ext::shim(false))]);
    }
    if !on { return }
    let Some(e) = ENGINE.read().unwrap().clone() else { return };
    let r = e.url_cosmetic_resources(url);
    let sel: Vec<String> = r.hide_selectors.into_iter().collect();
    if sel.is_empty() && r.injected_script.is_empty() { return }
    let code = format!("(()=>{{if(location.hostname!=={})return;{}const scriptletGlobals={{}};{}}})()", js(&key), hide(&sel), r.injected_script);
    devtools(b, 0, "Page.enable", &[]);
    devtools(b, 0, "Page.addScriptToEvaluateOnNewDocument", &[("source", &code)]);
}
/// Le scelte sono cambiate: alla prossima pagina gli script si rifanno.
pub fn reset() { READY.with_borrow_mut(|r| for k in r.values_mut() { *k = "?".into() }) }
pub fn watch(tab: usize, b: &Browser) {
    if let Some(r) = b.host().and_then(|h| h.add_dev_tools_message_observer(Some(&mut Watch::new(tab)))) { WATCH.with_borrow_mut(|w| w.insert(b.identifier(), r)); }
}
pub fn unwatch(b: &Browser) { let i = b.identifier(); WATCH.with_borrow_mut(|w| w.remove(&i)); READY.with_borrow_mut(|r| r.remove(&i)); }
/// A pagina caricata cerca i riquadri pubblicitari generici.
pub fn sweep(tab: usize, b: &Browser) {
    let on = TABS.lock().unwrap().get(&tab).is_some_and(|t| active(&t.0));
    if !on || !ready() { return }
    devtools(b, ASK_CLASSES, "Runtime.evaluate", &[("expression", "(()=>{const c=new Set,i=new Set;for(const e of document.querySelectorAll('[class],[id]')){for(const x of e.classList)c.add(x);if(e.id)i.add(e.id);if(c.size>6000)break}return JSON.stringify([location.href,[...c],[...i]])})()")]);
}
wrap_dev_tools_message_observer! {
    struct Watch { tab: usize, }
    impl DevToolsMessageObserver {
        fn on_dev_tools_method_result(&self, browser: Option<&mut Browser>, message_id: i32, success: i32, result: Option<&[u8]>) {
            if message_id != ASK_CLASSES || success == 0 { return }
            let (Some(b), Some(r), Some(e)) = (browser, result, ENGINE.read().unwrap().clone()) else { return };
            let v: serde_json::Value = serde_json::from_slice(r).unwrap_or_default();
            // La pagina può mentire: al peggio ottiene di nascondere i propri riquadri.
            let Ok((url, classes, ids)) = serde_json::from_str::<(String, Vec<String>, Vec<String>)>(v["result"]["value"].as_str().unwrap_or("")) else { return };
            let page = e.url_cosmetic_resources(&url);
            if page.generichide { return }
            let sel = e.hidden_class_id_selectors(&classes, &ids, &page.exceptions);
            if !sel.is_empty() { devtools(b, 0, "Runtime.evaluate", &[("expression", &hide(&sel))]) }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn filtri_per_chromium() {
        let t = "a\n!#if env_firefox\nb\n!#else\nc\n!#endif\n!#if !env_mobile && env_chromium\nd\n!#if env_safari\ne\n!#endif\nf\n!#endif\ng";
        assert_eq!(conditions(t), "a\nc\nd\nf\ng\n");
    }
    #[test]
    fn elenchi_dell_utente() {
        assert_eq!((domain(" https://www.Sito.it/a?b "), domain("*.pub.sito.it"), domain("perché.it")), (Some("sito.it".into()), Some("pub.sito.it".into()), Some("xn--perch-fsa.it".into())));
        assert!(["", "sito", "due parole.it", "a_\"<b.it"].iter().all(|s| domain(s).is_none()));
        BAN.write().unwrap().insert("male.it".into());
        assert!(banned("https://cdn.male.it/x.js", "sito.it") && banned("wss://male.it/", "") && !banned("https://normale.it/", "sito.it"));
        // Chi ci va apposta lo vede intero.
        assert!(!banned("https://cdn.male.it/x.js", "male.it") && !banned("https://male.it/x.js", "www2.male.it"));
    }
    #[test]
    fn domini_solo_da_fuori() {
        assert_eq!(outside("! nota\n||ads.sito.it^\n@@||x.it^\n||y.it^$popup\n127.0.0.1 pub.it\n127.0.0.1 localhost"), "||ads.sito.it^$third-party\n||pub.it^$third-party\n");
    }
    #[test]
    fn blocca_e_disinnesca() {
        let mut set = FilterSet::new(false);
        set.add_filter_list("||ads.example^\n||a.example/lib.js$script,redirect=noop.js\nsito.it##.pub\nsito.it##+js(trusted-x, 1)".to_string(), ParseOptions { permissions: PermissionMask::from_bits(1), ..Default::default() });
        set.add_filter_list("altro.it##+js(trusted-x, 2)".to_string(), Default::default());
        let mut e = adblock::Engine::new_with_filter_set(set);
        e.use_resources(resources(br#"{"scriptlets":[{"name":"base.fn","aliases":[],"body":"function base(){}","dependencies":[]},{"name":"trusted-x.js","aliases":[],"body":"function x(a){base(a)}","dependencies":["base.fn"],"requiresTrust":true}],"redirects":[{"name":"noop.js","aliases":[],"body":"(function(){})()","contentType":"application/javascript"}]}"#));
        let c = e.url_cosmetic_resources("https://sito.it/");
        assert!(c.hide_selectors.contains(".pub") && c.injected_script.contains("function base") && c.injected_script.contains("x(\"1\")"));
        // Una lista qualunque non può usare gli script riservati.
        assert!(e.url_cosmetic_resources("https://altro.it/").injected_script.is_empty());
        *ENGINE.write().unwrap() = Some(Arc::new(e));
        assert_eq!(verdict("https://ads.example/x.png", "https://sito.it/", "image", "GET"), Some(None));
        assert!(verdict("https://a.example/lib.js", "https://sito.it/", "script", "GET").unwrap().unwrap().starts_with("data:application/javascript;base64,"));
        assert_eq!(verdict("https://sito.it/x.png", "https://sito.it/", "image", "GET"), None);
        assert_eq!((host("https://www.sito.it/a"), host("ruprox://home/")), ("sito.it".into(), String::new()));
    }
}
