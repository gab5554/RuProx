//! Ponte con Chromium (CEF). I gestori girano sul thread della finestra ma possono scattare in
//! mezzo a una nostra chiamata: accodano un evento e l'interfaccia lo tratta quando è libera.
use crate::gfx::Pixels;
use crate::{internal, shield, store};
use cef::*;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering::*};


/// Voce su cui si è fatto clic con il tasto destro.
pub struct Ctx { pub x: i32, pub y: i32, pub link: String, pub src: String, pub image: bool, pub sel: String, pub edit: bool, pub words: Vec<String>, pub back: RunContextMenuCallback }
pub enum Answer { Prompt(PermissionPromptCallback), Media(MediaAccessCallback, u32), Dialog(JsdialogCallback) }
impl Answer {
    pub fn give(self, ok: bool, text: &str) {
        match self {
            Answer::Prompt(c) => c.cont(if ok { PermissionRequestResult::ACCEPT } else { PermissionRequestResult::DENY }),
            Answer::Media(c, m) => if ok { c.cont(m) } else { c.cancel() },
            Answer::Dialog(c) => c.cont(ok as i32, Some(&cs(text))),
        }
    }
    /// Scheda chiusa senza rispondere: il sito potrà chiederlo di nuovo.
    pub fn dismiss(self) {
        match self {
            Answer::Prompt(c) => c.cont(PermissionRequestResult::DISMISS),
            Answer::Media(c, _) => c.cancel(),
            Answer::Dialog(c) => c.cont(0, None),
        }
    }
}
/// Finestra di dialogo chiesta da una pagina.
#[derive(Clone, Copy, PartialEq)]
pub enum Talk { Alert, Confirm, Prompt, Leave }
pub enum Ev {
    Dialog(Talk, String, String, Answer),
    DialogGone,
    Created(Browser),
    /// Nuova scheda aperta dalla pagina: conserva il legame con chi l'ha aperta (accessi, pagamenti).
    Popup(usize, bool),
    Blocked,
    Address(String),
    Title(String),
    /// Per la scheda e, in PNG, per le pagine interne.
    Icon(Option<Pixels>, Vec<u8>),
    /// Icona scaricata, che la pagina deve ancora leggere.
    Decode(Seek, String),
    /// Icona di un sito non ancora aperto, per la pagina iniziale: indirizzo, PNG, se è chiara.
    Early(String, Vec<u8>, bool),
    Loading(bool, bool, bool),
    Progress(f32),
    Status(String),
    Full(bool),
    Found(i32, i32),
    Open(String, bool),
    Do(String),
    Failed(String, String, i32),
    Crash,
    Close,
    Ask(u64, String, u32, bool, Answer),
    AskGone(u64),
    Context(Ctx),
    Key(u16, bool, bool, bool),
    Downloads(Option<String>),
    /// Altra istanza lanciata mentre questa è aperta: indirizzi e se privata.
    /// Il terzo dato chiede solo di mostrare la finestra già aperta.
    Launch(Vec<String>, bool, bool),
}
thread_local! {
    static QUEUE: RefCell<VecDeque<(usize, Ev)>> = RefCell::default();
    /// Finestra che ospita ogni scheda.
    static HOST: RefCell<HashMap<usize, isize>> = RefCell::default();
    static OPEN: Cell<usize> = const { Cell::new(0) };
    static CANCEL: RefCell<HashMap<u32, DownloadItemCallback>> = RefCell::default();
    static SHARED: RefCell<Option<RequestContext>> = const { RefCell::new(None) };
    static PRIVATE: RefCell<Option<RequestContext>> = const { RefCell::new(None) };
    /// Schede non private, in ordine di nascita.
    static ALL: RefCell<std::collections::BTreeMap<i32, Browser>> = RefCell::default();
    /// Quella mostrata.
    pub static NOW: Cell<i32> = const { Cell::new(0) };
    /// Finestra del negozio delle estensioni.
    static SHOP: RefCell<Option<Browser>> = const { RefCell::new(None) };
    pub static WAKE: Cell<fn()> = const { Cell::new(|| {}) };
    /// Scheda con un elemento a schermo intero: Esc ne esce.
    pub static FULL: Cell<bool> = const { Cell::new(false) };
}
static NEXT: AtomicUsize = AtomicUsize::new(1);
pub fn next_id() -> usize { NEXT.fetch_add(1, Relaxed) }
pub fn push(tab: usize, e: Ev) { QUEUE.with_borrow_mut(|q| q.push_back((tab, e))); WAKE.get()() }
pub fn pop() -> Option<(usize, Ev)> { QUEUE.with_borrow_mut(|q| q.pop_front()) }
pub fn host_of(tab: usize) -> Option<isize> { HOST.with_borrow(|h| h.get(&tab).copied()) }
pub fn set_host(tab: usize, h: Option<isize>) { HOST.with_borrow_mut(|m| { match h { Some(h) => m.insert(tab, h), None => m.remove(&tab) }; }) }
pub fn open_count() -> usize { OPEN.get() }
/// Con l'ultima finestra di RuProx si chiude anche il negozio.
pub fn end_store() { if let Some(h) = SHOP.with_borrow(|s| s.clone()).and_then(|b| b.host()) { h.close_browser(1) } }
/// Quante sono le schede, a che posto sta quella mostrata e il suo indirizzo.
pub fn census() -> (usize, usize, String) {
    ALL.with_borrow(|a| (a.len(), a.range(..NOW.get()).count(), a.get(&NOW.get()).and_then(|b| b.main_frame()).map(|f| uf(&f.url())).unwrap_or_default()))
}
pub fn opened() { OPEN.set(OPEN.get() + 1) }
pub fn closed() { OPEN.set(OPEN.get().saturating_sub(1)); WAKE.get()() }

fn st(s: Option<&CefString>) -> String { s.map(|s| s.to_string()).unwrap_or_default() }
fn uf(s: &CefStringUserfree) -> String { CefString::from(s).to_string() }
pub fn cs(s: &str) -> CefString { CefString::from(s) }

// ---------- download ----------
#[derive(Clone)]
pub struct Live { pub id: u32, pub path: String, pub got: i64, pub total: i64, pub speed: i64, pub private: bool }
pub static LIVE: Mutex<Vec<Live>> = Mutex::new(vec![]);
pub fn cancel_download(id: u32) { if let Some(c) = CANCEL.with_borrow(|c| c.get(&id).cloned()) { c.cancel() } }
fn free_path(name: &str) -> String {
    let dir = store::download_dir();
    let name = std::path::Path::new(name).file_name().map_or("download".into(), |n| n.to_string_lossy().into_owned());
    let (a, b) = match name.rfind('.').filter(|&i| i > 0) { Some(i) => name.split_at(i), None => (name.as_str(), "") };
    let live = LIVE.lock().unwrap();
    (0..).map(|n| dir.join(if n == 0 { name.clone() } else { format!("{a} ({n}){b}") })).find(|p| !p.exists() && !live.iter().any(|l| l.path == p.to_string_lossy())).unwrap().to_string_lossy().into_owned()
}

// ---------- pagine interne ----------
wrap_resource_handler! {
    struct Internal { data: Vec<u8>, mime: String, page: bool, at: AtomicUsizeBox, }
    impl ResourceHandler {
        fn open(&self, _request: Option<&mut Request>, handle_request: Option<&mut i32>, _callback: Option<&mut Callback>) -> i32 {
            if let Some(h) = handle_request { *h = 1 }
            1
        }
        fn response_headers(&self, response: Option<&mut Response>, response_length: Option<&mut i64>, _redirect_url: Option<&mut CefString>) {
            if let Some(r) = response {
                r.set_status(200);
                r.set_mime_type(Some(&cs(&self.mime)));
                r.set_charset(Some(&cs("utf-8")));
                r.set_header_by_name(Some(&cs("Cache-Control")), Some(&cs("no-store")), 1);
                if self.page { r.set_header_by_name(Some(&cs("Content-Security-Policy")), Some(&cs("default-src 'none'; style-src 'unsafe-inline'; img-src data:; form-action *")), 1) } else { r.set_header_by_name(Some(&cs("Access-Control-Allow-Origin")), Some(&cs("*")), 1) }
            }
            if let Some(l) = response_length { *l = self.data.len() as i64 }
        }
        fn read(&self, data_out: *mut u8, bytes_to_read: i32, bytes_read: Option<&mut i32>, _callback: Option<&mut ResourceReadCallback>) -> i32 {
            let at = self.at.0.load(Relaxed);
            let n = (self.data.len() - at).min(bytes_to_read.max(0) as usize);
            // Chromium garantisce `bytes_to_read` byte scrivibili in `data_out`.
            unsafe { std::ptr::copy_nonoverlapping(self.data[at..].as_ptr(), data_out, n) };
            self.at.0.store(at + n, Relaxed);
            if let Some(b) = bytes_read { *b = n as i32 }
            (n > 0) as i32
        }
    }
}
/// Risposta costruita da noi al posto di quella del sito.
pub fn serve(data: Vec<u8>, mime: &str) -> ResourceHandler { Internal::new(data, mime.into(), false, AtomicUsizeBox(Default::default())) }
struct AtomicUsizeBox(std::sync::Arc<AtomicUsize>);
impl Clone for AtomicUsizeBox { fn clone(&self) -> Self { AtomicUsizeBox(self.0.clone()) } }
wrap_scheme_handler_factory! {
    struct Pages { private: bool, }
    impl SchemeHandlerFactory {
        fn create(&self, _browser: Option<&mut Browser>, _frame: Option<&mut Frame>, _scheme_name: Option<&CefString>, request: Option<&mut Request>) -> Option<ResourceHandler> {
            let u = request.map(|r| uf(&r.url())).unwrap_or_default();
            let h = internal::page(&u, self.private).unwrap_or_else(|| internal::error(&u, "Questa pagina di RuProx non esiste"));
            Some(Internal::new(h.into_bytes(), "text/html".into(), true, AtomicUsizeBox(Default::default())))
        }
    }
}

// ---------- processo ----------
/// Funzioni di Chromium che non possono funzionare senza la finestra di Chrome.
const OFF: &str = "FedCm";
wrap_app! {
    pub struct RuProxApp;
    impl App {
        /// "Accedi con" del browser (FedCM) apre un riquadro appeso alla finestra di Chrome: qui non c'è e il motore cade.
        /// Spento, i siti usano il loro accesso normale.
        fn on_before_command_line_processing(&self, process_type: Option<&CefString>, command_line: Option<&mut CommandLine>) {
            let Some(c) = command_line.filter(|_| st(process_type).is_empty()) else { return };
            let k = cs("disable-features");
            let v = uf(&c.switch_value(Some(&k)));
            c.append_switch_with_value(Some(&k), Some(&cs(&if v.is_empty() { OFF.into() } else { format!("{v},{OFF}") })));
        }
        fn on_register_custom_schemes(&self, registrar: Option<&mut SchemeRegistrar>) {
            // Isolato: nessun sito può aprire o incorniciare una pagina interna.
            if let Some(r) = registrar { r.add_custom_scheme(Some(&cs("ruprox")), 1 | 4 | 8); }
        }
        fn browser_process_handler(&self) -> Option<BrowserProcessHandler> { Some(Process::new()) }
    }
}
wrap_browser_process_handler! {
    struct Process;
    impl BrowserProcessHandler {
        fn on_context_initialized(&self) {
            crate::tempo("contesto");
            register_scheme_handler_factory(Some(&cs("ruprox")), None, Some(&mut Pages::new(false)));
            theme();
            let c = command_line_get_global();
            let (u, p, m) = c.map(|mut c| arguments(&mut c)).unwrap_or_default();
            push(0, Ev::Launch(u, p, m));
        }
        fn on_already_running_app_relaunch(&self, command_line: Option<&mut CommandLine>, _current_directory: Option<&CefString>) -> i32 {
            let (u, p, m) = command_line.map(arguments).unwrap_or_default();
            push(0, Ev::Launch(u, p, m));
            1
        }
        fn default_client(&self) -> Option<Client> { Some(Stray::new(false)) }
    }
}
// Finestre che un'estensione apre per conto suo: diventano schede di RuProx.
wrap_client! {
    struct Stray { shop: bool, }
    impl Client {
        fn life_span_handler(&self) -> Option<LifeSpanHandler> { Some(StrayLife::new(self.shop)) }
        fn request_handler(&self) -> Option<RequestHandler> { Some(StrayReq::new(self.shop)) }
        fn download_handler(&self) -> Option<DownloadHandler> { Some(Down::new(0, false)) }
    }
}
wrap_life_span_handler! {
    struct StrayLife { shop: bool, }
    impl LifeSpanHandler {
        fn on_before_popup(&self, _browser: Option<&mut Browser>, _frame: Option<&mut Frame>, _popup_id: i32, target_url: Option<&CefString>, _target_frame_name: Option<&CefString>, _target_disposition: WindowOpenDisposition, _user_gesture: i32, _popup_features: Option<&PopupFeatures>, _window_info: Option<&mut WindowInfo>, _client: Option<&mut Option<Client>>, _settings: Option<&mut BrowserSettings>, _extra_info: Option<&mut Option<DictionaryValue>>, _no_javascript_access: Option<&mut i32>) -> i32 {
            push(0, Ev::Launch(vec![st(target_url)], false, false));
            1
        }
        fn on_after_created(&self, browser: Option<&mut Browser>) { opened(); if self.shop { SHOP.with_borrow_mut(|s| *s = browser.cloned()) } }
        fn on_before_close(&self, _browser: Option<&mut Browser>) { if self.shop { SHOP.with_borrow_mut(|s| *s = None) } closed() }
    }
}
wrap_request_handler! {
    struct StrayReq { shop: bool, }
    impl RequestHandler {
        fn on_before_browse(&self, browser: Option<&mut Browser>, frame: Option<&mut Frame>, request: Option<&mut Request>, _user_gesture: i32, _is_redirect: i32) -> i32 {
            let u = request.map(|r| uf(&r.url())).unwrap_or_default();
            if u.starts_with("devtools:") || u.starts_with("about:") || !frame.is_some_and(|f| f.is_main() != 0) { return 0 }
            if self.shop && (is_store(&u) || stays(&u)) { return 0 }
            push(0, Ev::Launch(vec![u], false, false));
            if let Some(h) = browser.filter(|_| !self.shop).and_then(|b| b.host()) { h.close_browser(1) }
            1
        }
    }
}
fn arguments(c: &mut CommandLine) -> (Vec<String>, bool, bool) {
    let mut l = CefStringList::new();
    c.arguments(Some(&mut l));
    (l.into_iter().collect(), c.has_switch(Some(&cs("private"))) != 0, c.has_switch(Some(&cs("mostra"))) != 0)
}
// Le richieste che non partono da una scheda, come quelle dei service worker.
wrap_request_context_handler! {
    struct Workers;
    impl RequestContextHandler {
        fn resource_request_handler(&self, browser: Option<&mut Browser>, _frame: Option<&mut Frame>, request: Option<&mut Request>, is_navigation: i32, _is_download: i32, request_initiator: Option<&CefString>, _disable_default_handling: Option<&mut i32>) -> Option<ResourceRequestHandler> {
            if browser.is_some() { return None }
            shield::guard(0, request, is_navigation != 0, request_initiator)
        }
    }
}
/// Contesto delle finestre private: vive solo in memoria, finché ne resta aperta una.
pub fn context(private: bool) -> Option<RequestContext> {
    if !private { return SHARED.with_borrow_mut(|s| { if s.is_none() { *s = request_context_cef_create_context_shared(request_context_get_global_context().as_mut(), Some(&mut Workers::new())) } s.clone() }).or_else(request_context_get_global_context) }
    let new = PRIVATE.with_borrow(|p| p.is_none());
    let c = PRIVATE.with_borrow_mut(|p| {
        if p.is_none() {
            let c = request_context_create_context(Some(&RequestContextSettings::default()), Some(&mut Workers::new()))?;
            c.register_scheme_handler_factory(Some(&cs("ruprox")), None, Some(&mut Pages::new(true)));
            *p = Some(c);
        }
        p.clone()
    });
    if new { theme() }
    c
}
pub fn end_private() { PRIVATE.with_borrow_mut(|p| *p = None) }
/// Il motore si sta spegnendo: una richiesta di rete nata adesso lo farebbe cadere.
static OVER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn over() -> bool { OVER.load(std::sync::atomic::Ordering::Acquire) }
pub fn end() { OVER.store(true, std::sync::atomic::Ordering::Release); end_private(); SHARED.with_borrow_mut(|p| *p = None) }
/// Tema, cookie e JavaScript per i siti, secondo le impostazioni.
pub fn theme() {
    thread_local!(static RULES: RefCell<std::collections::HashSet<String>> = RefCell::default());
    let (s, sites) = { let g = store::get(); (g.set.clone(), g.sites.iter().filter_map(|(h, s)| Some((h.clone(), s.js?))).collect::<Vec<_>>()) };
    let on = |b: bool| if b { ContentSettingValues::ALLOW } else { ContentSettingValues::BLOCK };
    let old = RULES.replace(sites.iter().map(|s| s.0.clone()).collect());
    let v = match s.theme.as_str() { "dark" => ColorVariant::DARK, "light" => ColorVariant::LIGHT, _ => ColorVariant::SYSTEM };
    for c in [request_context_get_global_context(), PRIVATE.with_borrow(|p| p.clone())].into_iter().flatten() {
        c.set_chrome_color_scheme(v, 0);
        c.set_content_setting(None, None, ContentSettingTypes::JAVASCRIPT, on(s.js));
        let site = |h: &str, v| for p in ["https", "http"] { for w in ["", "www."] { let u = cs(&format!("{p}://{w}{h}/")); c.set_content_setting(Some(&u), Some(&u), ContentSettingTypes::JAVASCRIPT, v) } };
        for h in &old { if !sites.iter().any(|s| s.0 == *h) { site(h, ContentSettingValues::DEFAULT) } }
        for (h, js) in &sites { site(h, on(*js)) }
        // 1: rifiuta i cookie di terze parti; 0: li accetta. Senza una stringa non vuota per l'errore la chiamata non fa nulla.
        if let Some(v) = value_create() { v.set_int(s.cookies as i32); c.set_preference(Some(&cs("profile.cookie_controls_mode")), Some(&mut v.clone()), Some(&mut cs("-"))); }
    }
}
/// Fa sapere ai siti il tema scelto quando è diverso da quello di Windows, che Chromium segue da solo.
pub fn site_theme(b: &Browser) {
    thread_local!(static SET: RefCell<std::collections::HashSet<i32>> = RefCell::default());
    let force = store::dark() != store::system_dark();
    let id = b.identifier();
    if !force && !SET.with_borrow_mut(|s| s.remove(&id)) { return }
    let (Some(h), Some(d), Some(l), Some(f)) = (b.host(), dictionary_value_create(), list_value_create(), dictionary_value_create()) else { return };
    f.set_string(Some(&cs("name")), Some(&cs("prefers-color-scheme")));
    f.set_string(Some(&cs("value")), Some(&cs(if !force { "" } else if store::dark() { "dark" } else { "light" })));
    l.set_dictionary(0, Some(&mut f.clone()));
    d.set_list(Some(&cs("features")), Some(&mut l.clone()));
    h.execute_dev_tools_method(0, Some(&cs("Emulation.setEmulatedMedia")), Some(&mut d.clone()));
    if force { SET.with_borrow_mut(|s| s.insert(id)); }
}
pub fn clear_sites() {
    if let Some(c) = request_context_get_global_context() {
        if let Some(m) = c.cookie_manager(None) { m.delete_cookies(None, None, None); m.flush_store(None); }
        c.clear_http_cache(None);
        c.clear_http_auth_credentials(None);
    }
}

/// Dal negozio si passa per gli accessi e i consensi di Google e poi si torna indietro.
fn stays(url: &str) -> bool { let h = shield::host(url); h == "google.com" || h.ends_with(".google.com") || url.starts_with("about:") }
pub fn is_store(url: &str) -> bool { url.starts_with("https://chromewebstore.google.com/") }
/// Il negozio vuole una finestra intera di Chromium: a installazione finita mostra un avviso appeso alla
/// barra di Chrome, e dove quella barra non c'è il motore cade.
pub fn store_window(url: &str) {
    if let Some(b) = SHOP.with_borrow(|s| s.clone()) { if let Some(f) = b.main_frame() { f.load_url(Some(&cs(url))) } return if let Some(h) = b.host() { h.set_focus(1) } }
    let w = WindowInfo { runtime_style: RuntimeStyle::CHROME, ..Default::default() }.set_as_popup(Default::default(), "Chrome Web Store");
    browser_host_create_browser(Some(&w), Some(&mut Stray::new(true)), Some(&cs(url)), Some(&view_settings()), None, context(false).as_mut());
}
/// L'elenco delle estensioni di Chromium esiste solo nello stile completo.
pub fn full_style(url: &str) -> bool { url.starts_with("chrome://") || std::env::var("RUPROX_STILE").is_ok_and(|s| s == "chrome") }
pub fn view_info(parent: isize, r: [i32; 4], full: bool) -> WindowInfo {
    WindowInfo { runtime_style: if full { RuntimeStyle::CHROME } else { RuntimeStyle::ALLOY }, ..Default::default() }.set_as_child(sys::HWND(parent as _), &Rect { x: r[0], y: r[1], width: r[2], height: r[3] })
}
// Bianco come in ogni browser: molti siti lo danno per scontato e scrivono in nero.
fn view_settings() -> BrowserSettings { BrowserSettings { background_color: 0xffff_ffff, ..Default::default() } }
pub fn create(tab: usize, parent: isize, r: [i32; 4], url: &str, private: bool) {
    let mut c = View::new(tab, private, full_style(url));
    browser_host_create_browser(Some(&view_info(parent, r, full_style(url))), Some(&mut c), Some(&cs(url)), Some(&view_settings()), None, context(private).as_mut());
}

// ---------- scheda ----------
wrap_client! {
    struct View { tab: usize, private: bool, full: bool, }
    impl Client {
        fn display_handler(&self) -> Option<DisplayHandler> { Some(Display::new(self.tab)) }
        fn life_span_handler(&self) -> Option<LifeSpanHandler> { Some(Life::new(self.tab, self.private, self.full)) }
        fn load_handler(&self) -> Option<LoadHandler> { Some(Load::new(self.tab)) }
        fn request_handler(&self) -> Option<RequestHandler> { Some(Req::new(self.tab, self.full)) }
        fn download_handler(&self) -> Option<DownloadHandler> { Some(Down::new(self.tab, self.private)) }
        fn permission_handler(&self) -> Option<PermissionHandler> { Some(Perms::new(self.tab)) }
        fn jsdialog_handler(&self) -> Option<JsdialogHandler> { Some(Talks::new(self.tab)) }
        fn keyboard_handler(&self) -> Option<KeyboardHandler> { Some(Keys::new(self.tab)) }
        fn find_handler(&self) -> Option<FindHandler> { Some(Finds::new(self.tab)) }
        fn focus_handler(&self) -> Option<FocusHandler> { Some(Focus::new()) }
        fn context_menu_handler(&self) -> Option<ContextMenuHandler> { Some(Menus::new(self.tab)) }
    }
}
wrap_display_handler! {
    struct Display { tab: usize, }
    impl DisplayHandler {
        fn on_address_change(&self, _browser: Option<&mut Browser>, frame: Option<&mut Frame>, url: Option<&CefString>) {
            if frame.is_some_and(|f| f.is_main() != 0) { push(self.tab, Ev::Address(st(url))) }
        }
        fn on_title_change(&self, _browser: Option<&mut Browser>, title: Option<&CefString>) { push(self.tab, Ev::Title(st(title))) }
        fn on_favicon_urlchange(&self, browser: Option<&mut Browser>, icon_urls: Option<&mut CefStringList>) {
            let u = icon_urls.and_then(|l| std::mem::take(l).into_iter().next());
            match (u, browser.and_then(|b| b.host())) {
                (Some(u), Some(h)) => h.download_image(Some(&cs(&u)), 1, 64, 0, Some(&mut Fav::new(self.tab))),
                _ => push(self.tab, Ev::Icon(None, vec![])),
            }
        }
        fn on_fullscreen_mode_change(&self, _browser: Option<&mut Browser>, fullscreen: i32) { FULL.set(fullscreen != 0); push(self.tab, Ev::Full(fullscreen != 0)) }
        fn on_status_message(&self, _browser: Option<&mut Browser>, value: Option<&CefString>) { push(self.tab, Ev::Status(st(value))) }
        fn on_loading_progress_change(&self, _browser: Option<&mut Browser>, progress: f64) { push(self.tab, Ev::Progress(progress as f32)) }
    }
}
wrap_download_image_callback! {
    struct Fav { tab: usize, }
    impl DownloadImageCallback {
        fn on_download_image_finished(&self, _image_url: Option<&CefString>, _http_status_code: i32, image: Option<&mut Image>) {
            let (p, png) = image.map_or((None, vec![]), |i| (pixels(i), to_png(i)));
            push(self.tab, Ev::Icon(p, png));
        }
    }
}
fn to_png(i: &Image) -> Vec<u8> {
    // CEF rifiuta la richiesta se non ha dove scrivere le misure.
    i.as_png(1., 1, Some(&mut 0), Some(&mut 0)).map(|b| { let mut d = vec![0u8; b.size()]; b.data(Some(&mut d), 0); d }).unwrap_or_default()
}
fn pixels(i: &Image) -> Option<Pixels> {
    let (mut w, mut h) = (0, 0);
    let b = i.as_bitmap(1., ColorType::BGRA_8888, AlphaType::PREMULTIPLIED, Some(&mut w), Some(&mut h))?;
    let mut data = vec![0u8; b.size()];
    b.data(Some(&mut data), 0);
    (w > 0 && h > 0 && data.len() >= (w * h * 4) as usize).then_some(Pixels { w: w as u32, h: h as u32, data })
}
/// Un'immagine PNG dal disco, per il menu delle estensioni.
pub fn picture(p: &std::path::Path) -> Option<Pixels> {
    let (b, i) = (std::fs::read(p).ok()?, image_create()?);
    if i.add_png(1., Some(&b)) == 0 { return None }
    pixels(&i)
}
// ---------- icone dei siti non ancora aperti ----------
/// Chiede l'icona a ogni sito, una volta per avvio e senza cookie.
pub fn seek_icons(tab: usize, urls: Vec<String>) {
    thread_local!(static ASKED: RefCell<std::collections::HashSet<String>> = RefCell::default());
    for u in urls { if u.starts_with("http") && ASKED.with_borrow_mut(|a| a.insert(shield::host(&u))) { Seek { tab, url: u, step: 0 }.next(None) } }
}
/// Passi: 0 l'icona al posto solito, 1 la pagina del sito, 2 l'icona che la pagina dichiara.
#[derive(Clone)]
pub struct Seek { tab: usize, url: String, step: u8 }
impl Seek {
    pub fn decode(self, b: &Browser, data: &str) { if let Some(h) = b.host() { h.download_image(Some(&cs(data)), 1, 64, 0, Some(&mut Early::new(self))) } }
    fn next(self, icon: Option<String>) {
        if over() { return }
        let u = match self.step { 0 => url::Url::parse(&self.url).ok().and_then(|p| p.join("/favicon.ico").ok()).map(String::from), 1 => Some(self.url.clone()), _ => icon };
        let (Some(u), Some(mut r)) = (u, request_create()) else { return };
        r.set_url(Some(&cs(&u)));
        r.set_method(Some(&cs("GET")));
        urlrequest_create(Some(&mut r), Some(&mut Look::new(self, Default::default())), request_context_get_global_context().as_mut());
    }
    fn missed(self) { if self.step == 0 { Seek { step: 1, ..self }.next(None) } }
}
wrap_urlrequest_client! {
    struct Look { job: Seek, buf: std::sync::Arc<Mutex<Vec<u8>>>, }
    impl UrlrequestClient {
        fn on_download_data(&self, _request: Option<&mut Urlrequest>, data: *const u8, data_length: usize) {
            let mut b = self.buf.lock().unwrap();
            // Chromium garantisce `data_length` byte leggibili. Le icone stanno in testa alla pagina.
            if !data.is_null() && b.len() < 1_000_000 { b.extend_from_slice(unsafe { std::slice::from_raw_parts(data, data_length) }) }
        }
        fn on_request_complete(&self, request: Option<&mut Urlrequest>) {
            use base64::Engine as _;
            let b = std::mem::take(&mut *self.buf.lock().unwrap());
            let j = self.job.clone();
            let ok = request.is_some_and(|r| r.request_status() == UrlrequestStatus::SUCCESS && r.response().is_some_and(|p| p.status() == 200));
            if j.step == 1 { return if let Some(i) = link_icon(&String::from_utf8_lossy(&b), &j.url) { Seek { step: 2, ..j }.next(Some(i)) } }
            if !ok || b.is_empty() || b.trim_ascii_start().starts_with(b"<") { return j.missed() }
            // A leggere l'immagine è la pagina, nel suo processo isolato: le pagine interne accettano solo immagini `data:`.
            let u = format!("data:image/x-icon;base64,{}", base64::engine::general_purpose::STANDARD.encode(&b));
            push(j.tab, Ev::Decode(j, u));
        }
    }
}
wrap_download_image_callback! {
    struct Early { job: Seek, }
    impl DownloadImageCallback {
        fn on_download_image_finished(&self, _image_url: Option<&CefString>, _http_status_code: i32, image: Option<&mut Image>) {
            let (p, png) = image.map_or((None, vec![]), |i| (pixels(i), to_png(i)));
            match p { Some(p) if !png.is_empty() => push(self.job.tab, Ev::Early(self.job.url.clone(), png, store::pale(&p.data))), _ => self.job.clone().missed() }
        }
    }
}
/// L'icona dichiarata da una pagina con `<link rel=icon>`; le immagini vettoriali il motore non le converte.
fn link_icon(html: &str, base: &str) -> Option<String> {
    let mut best: Option<(u8, String)> = None;
    for t in html.split("<link").skip(1) {
        let t = &t[..t.find('>').unwrap_or(t.len())];
        let at = |k: &str| { let v = t.split_once(&format!(" {k}="))?.1; let q = v.chars().next()?; Some(if q == '"' || q == '\'' { v[1..].split(q).next()? } else { v.split_whitespace().next()?.trim_end_matches('/') }) };
        let (Some(rel), Some(href)) = (at("rel"), at("href")) else { continue };
        let n = match rel.to_lowercase().as_str() { "icon" | "shortcut icon" => 2, r if r.starts_with("apple-touch-icon") => 1, _ => continue };
        if href.split('?').next().is_some_and(|h| h.ends_with(".svg")) || href.starts_with("data:") || best.as_ref().is_some_and(|b| b.0 >= n) { continue }
        if let Ok(u) = url::Url::parse(base).and_then(|b| b.join(&href.replace("&amp;", "&"))) { if u.scheme().starts_with("http") { best = Some((n, u.into())) } }
    }
    best.map(|b| b.1)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn icona_nella_pagina() {
        let h = r#"<link rel="stylesheet" href="/a.css"><link rel="apple-touch-icon" href="/t.png"><link rel="icon" type="image/svg+xml" href="/i.svg"><link href='i.png?a=1&amp;b=2' rel='Shortcut Icon'>"#;
        assert_eq!(link_icon(h, "https://a.it/x/").as_deref(), Some("https://a.it/x/i.png?a=1&b=2"));
        assert_eq!(link_icon("<link rel=icon href=//b.it/i.ico>", "https://a.it/").as_deref(), Some("https://b.it/i.ico"));
        assert_eq!(link_icon("<link rel=\"mask-icon\" href=\"/m.png\">", "https://a.it/"), None);
    }
    #[test]
    fn stile_delle_schede() {
        assert!(full_style("chrome://extensions/") && is_store("https://chromewebstore.google.com/detail/x") && !full_style("https://www.google.com/") && !full_style("chrome-extension://a/p.html"));
        assert!(stays("https://consent.google.com/ml") && !stays("https://google.com.finto.it/") && !stays("ruprox://home/"));
    }
}
wrap_life_span_handler! {
    struct Life { tab: usize, private: bool, full: bool, }
    impl LifeSpanHandler {
        fn on_before_popup(&self, _browser: Option<&mut Browser>, _frame: Option<&mut Frame>, _popup_id: i32, target_url: Option<&CefString>, _target_frame_name: Option<&CefString>, target_disposition: WindowOpenDisposition, user_gesture: i32, _popup_features: Option<&PopupFeatures>, window_info: Option<&mut WindowInfo>, client: Option<&mut Option<Client>>, settings: Option<&mut BrowserSettings>, _extra_info: Option<&mut Option<DictionaryValue>>, _no_javascript_access: Option<&mut i32>) -> i32 {
            let (Some(parent), Some(w), Some(c)) = (host_of(self.tab), window_info, client) else { return 1 };
            if user_gesture == 0 { push(self.tab, Ev::Blocked); return 1 }
            let u = st(target_url);
            // Tra i due stili non si può conservare il legame con chi apre.
            if self.full || full_style(&u) || is_store(&u) { push(self.tab, Ev::Open(u, target_disposition != WindowOpenDisposition::NEW_BACKGROUND_TAB)); return 1 }
            let id = next_id();
            set_host(id, Some(parent));
            *w = view_info(parent, [0, 0, 16, 16], false);
            *c = Some(View::new(id, self.private, false));
            if let Some(s) = settings { *s = view_settings() }
            push(self.tab, Ev::Popup(id, target_disposition != WindowOpenDisposition::NEW_BACKGROUND_TAB));
            0
        }
        fn on_after_created(&self, browser: Option<&mut Browser>) {
            opened();
            if let Some(b) = browser { if !self.private { ALL.with_borrow_mut(|a| a.insert(b.identifier(), b.clone())); } shield::watch(self.tab, b); push(self.tab, Ev::Created(b.clone())) }
        }
        // La finestra della scheda la distrugge l'interfaccia: altrimenti Chromium chiuderebbe quella principale.
        fn do_close(&self, _browser: Option<&mut Browser>) -> i32 { if self.full { return 0 } push(self.tab, Ev::Close); 1 }
        fn on_before_close(&self, browser: Option<&mut Browser>) { if let Some(b) = browser { ALL.with_borrow_mut(|a| a.remove(&b.identifier())); shield::unwatch(b) } shield::forget(self.tab); if self.full { push(self.tab, Ev::Close) } closed() }
    }
}
wrap_load_handler! {
    struct Load { tab: usize, }
    impl LoadHandler {
        fn on_loading_state_change(&self, browser: Option<&mut Browser>, is_loading: i32, can_go_back: i32, can_go_forward: i32) { if let Some(b) = browser.filter(|_| is_loading == 0) { shield::sweep(self.tab, b) } push(self.tab, Ev::Loading(is_loading != 0, can_go_back != 0, can_go_forward != 0)) }
        fn on_load_error(&self, _browser: Option<&mut Browser>, frame: Option<&mut Frame>, error_code: Errorcode, error_text: Option<&CefString>, failed_url: Option<&CefString>) {
            if error_code != Errorcode::ABORTED && frame.is_some_and(|f| f.is_main() != 0) { push(self.tab, Ev::Failed(st(failed_url), st(error_text), error_code.get_raw() as i32)) }
        }
    }
}
wrap_request_handler! {
    struct Req { tab: usize, full: bool, }
    impl RequestHandler {
        fn resource_request_handler(&self, _browser: Option<&mut Browser>, _frame: Option<&mut Frame>, request: Option<&mut Request>, is_navigation: i32, is_download: i32, request_initiator: Option<&CefString>, _disable_default_handling: Option<&mut i32>) -> Option<ResourceRequestHandler> {
            let main = request.as_ref().is_some_and(|r| is_navigation != 0 && r.resource_type() == ResourceType::MAIN_FRAME);
            shield::guard(self.tab, request, main || is_download != 0, request_initiator)
        }
        fn on_before_browse(&self, browser: Option<&mut Browser>, frame: Option<&mut Frame>, request: Option<&mut Request>, _user_gesture: i32, _is_redirect: i32) -> i32 {
            let u = request.map(|r| uf(&r.url())).unwrap_or_default();
            // Le pagine delle estensioni vogliono lo stile completo, tutte le altre no: si passa a una scheda dell'altro tipo.
            if frame.as_ref().is_some_and(|f| f.is_main() != 0) && is_store(&u) || self.full != full_style(&u) && !u.starts_with("about:") { push(self.tab, Ev::Open(u, true)); return 1 }
            if u.starts_with("ruprox://extensions") { crate::ext::refresh() }
            if !u.starts_with("ruprox://do/") { if let (Some(b), true) = (browser, frame.is_some_and(|f| f.is_main() != 0)) { shield::visit(self.tab, b, &u) } return 0 }
            // Le azioni valgono solo se partono da una pagina interna.
            if frame.is_some_and(|f| f.is_main() != 0 && uf(&f.url()).starts_with("ruprox://")) { push(self.tab, Ev::Do(u)) }
            1
        }
        fn on_open_urlfrom_tab(&self, _browser: Option<&mut Browser>, _frame: Option<&mut Frame>, target_url: Option<&CefString>, target_disposition: WindowOpenDisposition, _user_gesture: i32) -> i32 {
            if target_disposition == WindowOpenDisposition::CURRENT_TAB { return 0 }
            push(self.tab, Ev::Open(st(target_url), target_disposition != WindowOpenDisposition::NEW_BACKGROUND_TAB));
            1
        }
        fn on_render_process_terminated(&self, _browser: Option<&mut Browser>, _status: TerminationStatus, _error_code: i32, _error_string: Option<&CefString>) { push(self.tab, Ev::Crash) }
    }
}
wrap_download_handler! {
    struct Down { tab: usize, private: bool, }
    impl DownloadHandler {
        fn can_download(&self, _browser: Option<&mut Browser>, _url: Option<&CefString>, _request_method: Option<&CefString>) -> i32 { 1 }
        fn on_before_download(&self, _browser: Option<&mut Browser>, download_item: Option<&mut DownloadItem>, suggested_name: Option<&CefString>, callback: Option<&mut BeforeDownloadCallback>) -> i32 {
            let (Some(d), Some(c)) = (download_item, callback) else { return 0 };
            // Un'estensione dal negozio la installa il motore: non è un file dell'utente. Senza rispondere noi
            // comparirebbe il riquadro dei download di Chrome, che senza la sua barra fa cadere il motore.
            if self.tab == 0 && uf(&d.mime_type()) == "application/x-chrome-extension" {
                let Some(p) = store::dir().map(|p| p.join("motore").join("Webstore Downloads")) else { return 0 };
                _ = std::fs::create_dir_all(&p);
                c.cont(Some(&cs(&p.join(format!("{}.crx", store::now())).to_string_lossy())), 0);
                return 1;
            }
            let path = free_path(&st(suggested_name));
            LIVE.lock().unwrap().push(Live { id: d.id(), path: path.clone(), got: 0, total: d.total_bytes(), speed: 0, private: self.private });
            c.cont(Some(&cs(&path)), 0);
            push(self.tab, Ev::Downloads(Some(format!("Scarico {}", internal::file_name(&path)))));
            1
        }
        fn on_download_updated(&self, _browser: Option<&mut Browser>, download_item: Option<&mut DownloadItem>, callback: Option<&mut DownloadItemCallback>) {
            let Some(d) = download_item else { return };
            let id = d.id();
            let (done, dead) = (d.is_complete() != 0, d.is_canceled() != 0 || d.is_interrupted() != 0);
            let mut note = None;
            {
                let mut v = LIVE.lock().unwrap();
                let Some(i) = v.iter().position(|l| l.id == id) else { return };
                if let Some(c) = callback { CANCEL.with_borrow_mut(|m| m.insert(id, c.clone())); }
                (v[i].got, v[i].total, v[i].speed) = (d.received_bytes(), d.total_bytes(), d.current_speed());
                if done || dead {
                    let l = v.remove(i);
                    CANCEL.with_borrow_mut(|m| m.remove(&id));
                    note = Some(format!("{} {}", if done { "Scaricato" } else { "Download annullato:" }, internal::file_name(&l.path)));
                    if done && !l.private { let (t, u) = (store::now(), uf(&d.url())); store::edit(move |s| s.downloads.push(store::Entry { t, url: u.clone(), title: l.path.clone() })) }
                }
            }
            push(self.tab, Ev::Downloads(note));
        }
    }
}
wrap_jsdialog_handler! {
    struct Talks { tab: usize, }
    impl JsdialogHandler {
        fn on_jsdialog(&self, _browser: Option<&mut Browser>, _origin_url: Option<&CefString>, dialog_type: JsdialogType, message_text: Option<&CefString>, default_prompt_text: Option<&CefString>, callback: Option<&mut JsdialogCallback>, _suppress_message: Option<&mut i32>) -> i32 {
            let Some(c) = callback else { return 0 };
            let k = match dialog_type { JsdialogType::ALERT => Talk::Alert, JsdialogType::CONFIRM => Talk::Confirm, _ => Talk::Prompt };
            push(self.tab, Ev::Dialog(k, st(message_text), st(default_prompt_text), Answer::Dialog(c.clone())));
            1
        }
        fn on_before_unload_dialog(&self, _browser: Option<&mut Browser>, _message_text: Option<&CefString>, _is_reload: i32, callback: Option<&mut JsdialogCallback>) -> i32 {
            let Some(c) = callback else { return 0 };
            push(self.tab, Ev::Dialog(Talk::Leave, String::new(), String::new(), Answer::Dialog(c.clone())));
            1
        }
        fn on_reset_dialog_state(&self, _browser: Option<&mut Browser>) { push(self.tab, Ev::DialogGone) }
    }
}
wrap_permission_handler! {
    struct Perms { tab: usize, }
    impl PermissionHandler {
        fn on_request_media_access_permission(&self, _browser: Option<&mut Browser>, _frame: Option<&mut Frame>, requesting_origin: Option<&CefString>, requested_permissions: u32, callback: Option<&mut MediaAccessCallback>) -> i32 {
            let Some(c) = callback else { return 0 };
            push(self.tab, Ev::Ask(0, st(requesting_origin), requested_permissions, true, Answer::Media(c.clone(), requested_permissions)));
            1
        }
        fn on_show_permission_prompt(&self, _browser: Option<&mut Browser>, prompt_id: u64, requesting_origin: Option<&CefString>, requested_permissions: u32, callback: Option<&mut PermissionPromptCallback>) -> i32 {
            let Some(c) = callback else { return 0 };
            push(self.tab, Ev::Ask(prompt_id, st(requesting_origin), requested_permissions, false, Answer::Prompt(c.clone())));
            1
        }
        fn on_dismiss_permission_prompt(&self, _browser: Option<&mut Browser>, prompt_id: u64, _result: PermissionRequestResult) { push(self.tab, Ev::AskGone(prompt_id)) }
    }
}
/// Scorciatoie che nessuna pagina può intercettare.
fn reserved(k: u16, c: bool, s: bool) -> bool { k == 0x7a || c && matches!(k, 0x54 | 0x4e | 0x57 | 0x09) || c && s && k == 0x54 }
wrap_keyboard_handler! {
    struct Keys { tab: usize, }
    impl KeyboardHandler {
        fn on_pre_key_event(&self, _browser: Option<&mut Browser>, event: Option<&KeyEvent>, _os_event: Option<&mut sys::MSG>, _is_keyboard_shortcut: Option<&mut i32>) -> i32 {
            let Some((k, c, s, a)) = event.and_then(down) else { return 0 };
            if (c && a) || !(reserved(k, c, s) || k == 0x1b && FULL.get()) { return 0 }
            push(self.tab, Ev::Key(k, c, s, a));
            1
        }
        fn on_key_event(&self, _browser: Option<&mut Browser>, event: Option<&KeyEvent>, _os_event: Option<&mut sys::MSG>) -> i32 {
            let Some((k, c, s, a)) = event.and_then(down) else { return 0 };
            if (c && a) || !crate::ui::shortcut(k, c, s, a) { return 0 }
            push(self.tab, Ev::Key(k, c, s, a));
            1
        }
    }
}
fn down(e: &KeyEvent) -> Option<(u16, bool, bool, bool)> {
    (e.type_ == KeyEventType::RAWKEYDOWN || e.type_ == KeyEventType::KEYDOWN).then_some((e.windows_key_code as u16, e.modifiers & 4 != 0, e.modifiers & 2 != 0, e.modifiers & 8 != 0))
}
wrap_find_handler! {
    struct Finds { tab: usize, }
    impl FindHandler {
        fn on_find_result(&self, _browser: Option<&mut Browser>, _identifier: i32, count: i32, _selection_rect: Option<&Rect>, active_match_ordinal: i32, _final_update: i32) { push(self.tab, Ev::Found(count, active_match_ordinal)) }
    }
}
wrap_focus_handler! {
    struct Focus;
    impl FocusHandler {
        // Una pagina che si carica non deve portare via il cursore dalla barra degli indirizzi.
        fn on_set_focus(&self, _browser: Option<&mut Browser>, source: FocusSource) -> i32 { (source == FocusSource::NAVIGATION) as i32 }
    }
}
wrap_context_menu_handler! {
    struct Menus { tab: usize, }
    impl ContextMenuHandler {
        fn run_context_menu(&self, _browser: Option<&mut Browser>, _frame: Option<&mut Frame>, params: Option<&mut ContextMenuParams>, _model: Option<&mut MenuModel>, callback: Option<&mut RunContextMenuCallback>) -> i32 {
            let (Some(p), Some(c)) = (params, callback) else { return 0 };
            let mut l = CefStringList::new();
            p.dictionary_suggestions(Some(&mut l));
            let c = Ctx { x: p.xcoord(), y: p.ycoord(), link: uf(&p.link_url()), src: uf(&p.source_url()), image: p.media_type() == ContextMenuMediaType::IMAGE, sel: uf(&p.selection_text()), edit: p.is_editable() != 0, words: l.into_iter().take(3).collect(), back: c.clone() };
            push(self.tab, Ev::Context(c));
            1
        }
    }
}
