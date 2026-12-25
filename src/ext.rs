//! Estensioni di Chromium. Le installa, le aggiorna e le fa girare il motore; qui stanno il loro
//! elenco, la finestrella che si apre dalla barra e l'elenco delle schede, che il motore non conosce.
use crate::engine::{self, Ev, cs, push};
use crate::{shield, store, theme};
use cef::*;
use serde_json::Value as Json;
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

pub const STORE: &str = "https://chromewebstore.google.com/category/extensions?hl=it";
pub const MANAGE: &str = "chrome://extensions/";

#[derive(Clone)]
pub struct Ext { pub id: String, pub name: String, pub icon: Option<PathBuf>, pub popup: String, pub options: String }

/// Ultimo elenco letto: le pagine interne nascono su un thread che non può chiederlo al motore.
static LAST: Mutex<Vec<Ext>> = Mutex::new(vec![]);
pub fn refresh() { let l = list(); *LAST.lock().unwrap() = l }
pub fn known() -> Vec<Ext> { LAST.lock().unwrap().clone() }
/// Estensioni accese del profilo, in ordine alfabetico. Solo dal thread della finestra.
pub fn list() -> Vec<Ext> {
    let Some(mut v) = request_context_get_global_context().and_then(|c| c.preference(Some(&cs("extensions.settings")))) else { return vec![] };
    let j: Json = serde_json::from_str(&CefString::from(&write_json(Some(&mut v), Default::default())).to_string()).unwrap_or_default();
    let Some(root) = store::dir().map(|d| d.join("motore").join("Default").join("Extensions")) else { return vec![] };
    let mut l: Vec<Ext> = j.as_object().into_iter().flatten().filter_map(|(id, e)| one(id, e, &root)).collect();
    l.sort_by_key(|e| e.name.to_lowercase());
    l
}
fn one(id: &str, e: &Json, root: &Path) -> Option<Ext> {
    let off = match &e["disable_reasons"] { Json::Array(a) => !a.is_empty(), Json::Number(n) => n.as_u64() != Some(0), _ => false };
    // 5 e 10: parti interne di Chromium.
    if off || e["state"] == 0 || matches!(e["location"].as_u64(), Some(5 | 10)) { return None }
    let dir = root.join(e["path"].as_str().filter(|p| !p.is_empty())?);
    let m: Json = std::fs::read(dir.join("manifest.json")).ok().and_then(|b| serde_json::from_slice(b.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&b)).ok())?;
    if !m["theme"].is_null() { return None }
    let icon = m["icons"].as_object().into_iter().flatten().filter_map(|(k, v)| Some((k.parse::<u32>().ok()?, v.as_str()?))).min_by_key(|i| if i.0 >= 32 { i.0 } else { 1000 - i.0 });
    let page = |p: &Json| p.as_str().filter(|p| !p.is_empty()).map(|p| format!("chrome-extension://{id}/{}", p.trim_start_matches('/'))).unwrap_or_default();
    let options = page(&m["options_ui"]["page"]);
    Some(Ext { id: id.into(), name: name(&m, &dir).unwrap_or_else(|| id.into()), icon: icon.map(|i| dir.join(i.1.trim_start_matches('/'))), popup: page(&m["action"]["default_popup"]), options: if options.is_empty() { page(&m["options_page"]) } else { options } })
}
/// Il nome può essere un rinvio alle traduzioni: `__MSG_chiave__`.
fn name(m: &Json, dir: &Path) -> Option<String> {
    let n = m["name"].as_str()?;
    let Some(k) = n.strip_prefix("__MSG_").and_then(|n| n.strip_suffix("__")) else { return Some(n.into()) };
    ["it", m["default_locale"].as_str().unwrap_or("en"), "en"].iter().find_map(|l| {
        let t: Json = serde_json::from_slice(&std::fs::read(dir.join("_locales").join(l).join("messages.json")).ok()?).ok()?;
        t.as_object()?.iter().find(|x| x.0.eq_ignore_ascii_case(k)).and_then(|x| x.1["message"].as_str()).map(str::to_string)
    })
}

// ---------- schede viste dalle estensioni ----------
/// Per il motore ogni pagina è isolata: `chrome.tabs.query` risponderebbe sempre con un elenco vuoto.
/// Le estensioni conoscono le schede con altri numeri, ma nello stesso ordine di nascita: basta dire
/// quante sono, a che posto sta quella attiva e il suo indirizzo. `pop`: la pagina non è una scheda.
pub fn shim(pop: bool) -> String {
    let (n, at, url) = engine::census();
    format!("(()=>{{if(location.protocol!=='chrome-extension:'||!self.chrome||!chrome.tabs)return;const n={n},at={at},url={},pop={pop};{}}})()", serde_json::to_string(&url).unwrap_or_default(), include_str!("../assets/schede.js"))
}

// ---------- finestrella ----------
#[derive(Default)]
struct Pop { hwnd: isize, tab: usize, browser: Option<Browser>, url: String, right: i32, top: i32, scale: f32, shown: bool, closing: bool, watch: Option<Registration> }
thread_local! {
    static POP: RefCell<Option<Pop>> = const { RefCell::new(None) };
    static CLASS: Cell<bool> = const { Cell::new(false) };
}
/// `right`, `top`: angolo dello schermo a cui si appoggia la finestrella.
pub fn open(owner: HWND, tab: usize, url: &str, right: i32, top: i32, scale: f32) {
    unsafe {
        let inst = GetModuleHandleW(None).unwrap_or_default().into();
        if !CLASS.replace(true) { RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(popproc), hInstance: inst, lpszClassName: w!("RuProxEstensione"), hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), ..Default::default() }); }
        close();
        // Nasce fuori dallo schermo: si mostra quando si sa quanto è grande.
        let Ok(h) = CreateWindowExW(WS_EX_TOOLWINDOW, w!("RuProxEstensione"), w!("Estensione"), WS_POPUP | WS_CLIPCHILDREN, -32000, -32000, 320, 400, Some(owner), None, Some(inst), None) else { return };
        _ = ShowWindow(h, SW_SHOWNOACTIVATE);
        POP.set(Some(Pop { hwnd: h.0 as isize, tab, url: url.into(), right, top, scale, ..Default::default() }));
        let set = BrowserSettings { background_color: 0xffff_ffff, ..Default::default() };
        browser_host_create_browser(Some(&engine::view_info(h.0 as isize, [1, 1, 318, 398], false)), Some(&mut Mini::new(h.0 as isize)), Some(&cs("about:blank")), Some(&set), None, engine::context(false).as_mut());
    }
}
pub fn close() { if let Some(h) = POP.with_borrow(|p| p.as_ref().map(|p| p.hwnd)) { unsafe { _ = PostMessageW(Some(HWND(h as _)), WM_CLOSE, WPARAM(0), LPARAM(0)) } } }
fn with<R>(h: isize, f: impl FnOnce(&mut Pop) -> R) -> Option<R> { POP.with_borrow_mut(|p| p.as_mut().filter(|p| p.hwnd == h).map(f)) }
fn reveal(h: isize, size: Option<(i32, i32)>) {
    let Some((r, t, first, k)) = with(h, |p| (p.right, p.top, !std::mem::replace(&mut p.shown, true), p.scale)) else { return };
    let (w, d) = size.unwrap_or((320, 400));
    let px = |v: i32, lo: i32, hi: i32| (v.clamp(lo, hi) as f32 * k).ceil() as i32 + 2;
    let (w, d) = (px(w, 48, 800), px(d, 32, 600));
    unsafe {
        _ = SetWindowPos(HWND(h as _), Some(HWND_TOP), (r - w).max(0), t, w, d, SWP_NOACTIVATE);
        if first { _ = SetForegroundWindow(HWND(h as _)); if let Some(b) = with(h, |p| p.browser.clone()).flatten().and_then(|b| b.host()) { b.set_focus(1) } }
    }
}
extern "system" fn popproc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let id = h.0 as isize;
    unsafe {
        match m {
            WM_SIZE => { if let Some(b) = with(id, |p| p.browser.clone()).flatten().and_then(|b| b.host()) { _ = SetWindowPos(HWND(b.window_handle().0 as _), None, 1, 1, (l.0 & 0xffff) as i32 - 2, (l.0 >> 16 & 0xffff) as i32 - 2, SWP_NOZORDER | SWP_NOACTIVATE) } }
            WM_ERASEBKGND => {
                let c = theme::colors().line;
                let b = CreateSolidBrush(COLORREF((c & 0xff) << 16 | c & 0xff00 | c >> 16 & 0xff));
                let mut r = Default::default();
                _ = GetClientRect(h, &mut r);
                FillRect(HDC(w.0 as _), &r, b);
                _ = DeleteObject(b.into());
                return LRESULT(1);
            }
            WM_ACTIVATE if w.0 & 0xffff == 0 => { if with(id, |p| p.shown) == Some(true) { _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)) } }
            // Prima si chiude la pagina; poi il motore richiede la chiusura e la finestra sparisce.
            WM_CLOSE => match with(id, |p| (std::mem::replace(&mut p.closing, true), p.browser.clone())) {
                Some((false, Some(b))) => { _ = ShowWindow(h, SW_HIDE); if let Some(b) = b.host() { b.close_browser(1) } }
                _ => _ = DestroyWindow(h),
            },
            WM_DESTROY => _ = POP.with_borrow_mut(|p| p.take_if(|p| p.hwnd == id)),
            _ => return DefWindowProcW(h, m, w, l),
        }
    }
    LRESULT(0)
}
wrap_client! {
    struct Mini { win: isize, }
    impl Client {
        fn display_handler(&self) -> Option<DisplayHandler> { Some(MiniDisplay::new(self.win)) }
        fn life_span_handler(&self) -> Option<LifeSpanHandler> { Some(MiniLife::new(self.win)) }
        fn load_handler(&self) -> Option<LoadHandler> { Some(MiniLoad::new(self.win)) }
        fn keyboard_handler(&self) -> Option<KeyboardHandler> { Some(MiniKeys::new()) }
    }
}
fn ready(b: &Option<&mut Browser>) -> bool { b.as_ref().and_then(|b| b.main_frame()).is_some_and(|f| CefString::from(&f.url()).to_string().starts_with("chrome-extension:")) }
wrap_display_handler! {
    struct MiniDisplay { win: isize, }
    impl DisplayHandler {
        fn on_auto_resize(&self, browser: Option<&mut Browser>, new_size: Option<&Size>) -> i32 {
            if let (true, Some(s)) = (ready(&browser), new_size) { reveal(self.win, Some((s.width, s.height))) }
            1
        }
    }
}
wrap_load_handler! {
    struct MiniLoad { win: isize, }
    impl LoadHandler {
        fn on_loading_state_change(&self, browser: Option<&mut Browser>, is_loading: i32, _can_go_back: i32, _can_go_forward: i32) {
            if is_loading == 0 && ready(&browser) && with(self.win, |p| p.shown) == Some(false) { reveal(self.win, None) }
        }
    }
}
wrap_keyboard_handler! {
    struct MiniKeys;
    impl KeyboardHandler {
        fn on_key_event(&self, _browser: Option<&mut Browser>, event: Option<&KeyEvent>, _os_event: Option<&mut sys::MSG>) -> i32 {
            let esc = event.is_some_and(|e| e.type_ == KeyEventType::RAWKEYDOWN && e.windows_key_code == 0x1b);
            if esc { close() }
            esc as i32
        }
    }
}
const SHIM: i32 = 7002;
wrap_dev_tools_message_observer! {
    struct MiniWatch { url: String, }
    impl DevToolsMessageObserver {
        fn on_dev_tools_method_result(&self, browser: Option<&mut Browser>, message_id: i32, _success: i32, _result: Option<&[u8]>) {
            if message_id == SHIM { if let Some(f) = browser.and_then(|b| b.main_frame()) { f.load_url(Some(&cs(&self.url))) } }
        }
    }
}
wrap_life_span_handler! {
    struct MiniLife { win: isize, }
    impl LifeSpanHandler {
        // Ciò che la finestrella apre diventa una scheda.
        fn on_before_popup(&self, _browser: Option<&mut Browser>, _frame: Option<&mut Frame>, _popup_id: i32, target_url: Option<&CefString>, _target_frame_name: Option<&CefString>, _target_disposition: WindowOpenDisposition, _user_gesture: i32, _popup_features: Option<&PopupFeatures>, _window_info: Option<&mut WindowInfo>, _client: Option<&mut Option<Client>>, _settings: Option<&mut BrowserSettings>, _extra_info: Option<&mut Option<DictionaryValue>>, _no_javascript_access: Option<&mut i32>) -> i32 {
            if let (Some(u), Some(t)) = (target_url, with(self.win, |p| p.tab)) { push(t, Ev::Open(u.to_string(), true)); close() }
            1
        }
        fn on_after_created(&self, browser: Option<&mut Browser>) {
            engine::opened();
            let Some(b) = browser else { return };
            let Some(u) = with(self.win, |p| { p.browser = Some(b.clone()); p.url.clone() }) else { if let Some(h) = b.host() { h.close_browser(1) } return };
            if let Some(h) = b.host() { h.set_auto_resize_enabled(1, Some(&Size { width: 48, height: 32 }), Some(&Size { width: 800, height: 600 })) }
            shield::devtools(b, 0, "Page.enable", &[]);
            // La pagina parte quando il motore conferma di avere lo script: vedi `MiniWatch`.
            let r = b.host().and_then(|h| h.add_dev_tools_message_observer(Some(&mut MiniWatch::new(u))));
            with(self.win, |p| p.watch = r);
            shield::devtools(b, SHIM, "Page.addScriptToEvaluateOnNewDocument", &[("source", &shim(true))]);
        }
        fn do_close(&self, _browser: Option<&mut Browser>) -> i32 { with(self.win, |p| p.closing = true); 0 }
        fn on_before_close(&self, _browser: Option<&mut Browser>) { with(self.win, |p| { p.browser = None; p.watch = None }); engine::closed() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn elenco() {
        let d = std::env::temp_dir().join(format!("ruprox-est-{}", std::process::id()));
        let x = d.join("abc").join("1.0_0");
        std::fs::create_dir_all(x.join("_locales/it")).unwrap();
        std::fs::write(x.join("manifest.json"), r#"{"name":"__MSG_appName__","default_locale":"en","icons":{"16":"a.png","48":"b.png","128":"c.png"},"action":{"default_popup":"/p.html"},"options_ui":{"page":"o.html"}}"#).unwrap();
        std::fs::write(x.join("_locales/it/messages.json"), r#"{"appname":{"message":"Prova"}}"#).unwrap();
        let e = one("abc", &serde_json::json!({"path":"abc\\1.0_0","location":1,"state":1,"disable_reasons":[]}), &d).unwrap();
        assert_eq!((e.name.as_str(), e.popup.as_str(), e.options.as_str(), e.icon.unwrap()), ("Prova", "chrome-extension://abc/p.html", "chrome-extension://abc/o.html", x.join("b.png")));
        // Spente, interne o incomplete non compaiono.
        for j in [serde_json::json!({"path":"abc\\1.0_0","disable_reasons":[1]}), serde_json::json!({"path":"abc\\1.0_0","location":5}), serde_json::json!({"path":"manca"}), serde_json::json!({})] { assert!(one("abc", &j, &d).is_none()) }
        std::fs::remove_dir_all(&d).unwrap();
    }
}
