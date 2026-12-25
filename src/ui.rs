//! Finestre, schede, barra indirizzi, tastiera e mouse. La pagina è una finestra figlia di Chromium.
use crate::edit::Edit;
use crate::engine::{self, Answer, Talk, Ev};
use crate::gfx::{self, Canvas, Color};
use crate::layer::Layer;
use crate::{ext, internal, profiles, shield, store, theme, update};
use cef::{Browser, ImplBrowser, ImplBrowserHost, ImplFrame};
#[path = "chrome.rs"]
mod chrome;
use chrome::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering::*};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::*;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;
use windows_numerics::Matrix3x2;

const WM_EVENTS: u32 = WM_APP + 1;
const WM_BLUR: u32 = WM_APP + 2;
const WM_REFIT: u32 = WM_APP + 3;
const T_NOTE: usize = 1;
const T_SAVE: usize = 2;
const T_FIND: usize = 3;

#[derive(Default)]
struct Tab {
    id: usize,
    /// Assente finché la scheda non viene mostrata (sessione ripristinata) o creata.
    browser: Option<Browser>,
    hwnd: HWND,
    /// Creazione già chiesta a Chromium.
    asked: bool,
    /// Nata nello stile completo di Chromium: vedi `engine::full_style`.
    full: bool,
    url: String,
    /// Ultimo indirizzo finito in cronologia.
    seen: String,
    title: String,
    loading: bool,
    progress: f32,
    back: bool,
    fwd: bool,
    icon: Option<Icon>,
    status: String,
    failed: Option<(String, String)>,
    ask: Vec<Ask>,
    /// Chiusura già chiesta: la seconda volta non aspetta la pagina.
    closing: bool,
    /// Una pagina interna resta fuori vista finché non è disegnata: niente lampo bianco con i temi scuri.
    ready: bool,
}
struct Ask { id: u64, text: String, answer: Option<Answer>, talk: Option<Talk>, ed: Edit }
impl Ask {
    /// Etichette dei pulsanti: rifiuto e conferma.
    fn labels(&self) -> (Option<&'static str>, &'static str) { match self.talk { None => (Some("Blocca"), "Consenti"), Some(Talk::Alert) => (None, "OK"), Some(Talk::Leave) => (Some("Resta"), "Lascia"), _ => (Some("Annulla"), "OK") } }
}
#[derive(Clone, Copy, PartialEq)]
enum Drag { None, Tab, Addr }

struct App {
    hwnd: HWND,
    private: bool,
    rt: Option<ID2D1HwndRenderTarget>,
    over: Layer,
    tip: Layer,
    tabs: Vec<Tab>,
    cur: usize,
    addr: Edit,
    addr_focus: bool,
    find: Option<FindBar>,
    find_focus: bool,
    sugg: Vec<store::Entry>,
    sugg_at: Option<usize>,
    pop: Option<Pop>,
    /// Menu della pagina ancora aperto per Chromium.
    ctx: Option<engine::Ctx>,
    press: Option<Zone>,
    drag: Drag,
    mouse: (f32, f32),
    note: Option<String>,
    closed: Vec<String>,
    dpi: f32,
    bar: bool,
    full: Option<WINDOWPLACEMENT>,
    page_full: bool,
    skip_char: bool,
    high: Option<u16>,
    me: profiles::Profile,
    /// Configurazione iniziale: resta solo la barra del titolo.
    setup: bool,
    /// Indirizzi chiesti all'avvio, da aprire a configurazione finita.
    pending: Vec<String>,
    /// Passo del giro guidato.
    tour: Option<usize>,
    /// Scorrimento delle schede quando non ci stanno tutte, e per quale situazione è stato deciso.
    slide: Cell<f32>,
    slid: Cell<(usize, usize, i32)>,
}

type Shared = Rc<RefCell<App>>;
thread_local! {
    static WINS: RefCell<Vec<(isize, Shared)>> = RefCell::default();
    static HUB: Cell<isize> = const { Cell::new(0) };
    static STARTED: Cell<bool> = const { Cell::new(false) };
}
static POSTED: AtomicU32 = AtomicU32::new(0);

fn find_win(h: HWND) -> Option<Shared> { WINS.with_borrow(|w| w.iter().find(|x| x.0 == h.0 as isize).map(|x| x.1.clone())) }
fn wins() -> Vec<Shared> { WINS.with_borrow(|w| w.iter().map(|x| x.1.clone()).collect()) }
fn wake() { if POSTED.swap(1, AcqRel) == 0 { unsafe { _ = PostMessageW(Some(HWND(HUB.get() as _)), WM_EVENTS, WPARAM(0), LPARAM(0)) } } }

pub fn prepare() {
    unsafe {
        _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let inst = GetModuleHandleW(None).unwrap_or_default().into();
        let cur = LoadCursorW(None, IDC_ARROW).unwrap_or_default();
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: inst, lpszClassName: w!("RuProx"), style: CS_DBLCLKS, ..Default::default() });
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(layerproc), hInstance: inst, lpszClassName: w!("RuProxStrato"), hCursor: cur, ..Default::default() });
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(hubproc), hInstance: inst, lpszClassName: w!("RuProxCentro"), ..Default::default() });
        if let Ok(h) = CreateWindowExW(Default::default(), w!("RuProxCentro"), None, Default::default(), 0, 0, 0, 0, Some(HWND_MESSAGE), None, Some(inst), None) { HUB.set(h.0 as isize); shield::HUB.store(h.0 as isize, Relaxed) }
    }
    engine::WAKE.set(wake);
}
pub fn finish() { WINS.with_borrow_mut(|w| w.clear()) }

extern "system" fn hubproc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_EVENTS => {
            POSTED.store(0, Release);
            while let Some((tab, e)) = engine::pop() { route(tab, e) }
            reap();
        }
        shield::WM_COUNT => { shield::TOLD.store(false, Release); for a in wins() { if let Ok(mut a) = a.try_borrow_mut() { if !a.tabs.is_empty() { let i = a.cur; a.create(i) } unsafe { _ = InvalidateRect(Some(a.hwnd), None, false) } } } }
        WM_TIMER => { unsafe { _ = KillTimer(Some(h), T_SAVE) } std::thread::spawn(store::save); }
        _ => return unsafe { DefWindowProcW(h, m, w, l) },
    }
    LRESULT(0)
}
/// Scrive i dati tra poco, raccogliendo le modifiche ravvicinate.
fn save_soon() { unsafe { SetTimer(Some(HWND(HUB.get() as _)), T_SAVE, 1500, None); } }

fn route(tab: usize, e: Ev) {
    match e {
        Ev::Launch(urls, private, show) => launch(urls, private, show),
        Ev::Downloads(n) => {
            if n.is_some() { save_soon() }
            for a in wins() { let mut a = a.borrow_mut(); if n.is_some() && engine::host_of(tab) == Some(a.hwnd.0 as isize) { a.say(n.as_deref().unwrap()) } a.redraw() }
        }
        e => match engine::host_of(tab).and_then(|h| find_win(HWND(h as _))) {
            Some(a) => a.borrow_mut().event(tab, e),
            // La scheda è stata chiusa mentre Chromium la stava ancora creando.
            None => match e { Ev::Created(b) => if let Some(h) = b.host() { h.close_browser(1) }, Ev::Ask(_, _, _, _, a) | Ev::Dialog(_, _, _, a) => a.dismiss(), Ev::Context(c) => cancel(&c), _ => {} },
        },
    }
}
fn cancel(c: &engine::Ctx) { use cef::ImplRunContextMenuCallback; c.back.cancel() }

fn front(h: HWND) { unsafe { if IsIconic(h).as_bool() { _ = ShowWindow(h, SW_RESTORE); } _ = SetForegroundWindow(h); } }
fn launch(mut urls: Vec<String>, private: bool, show: bool) {
    urls = urls.iter().map(|u| internal::to_url(u)).collect();
    let set = store::get().set.clone();
    let first = !STARTED.replace(true);
    // Finché la configurazione è aperta, tutto il resto aspetta.
    if let Some(a) = wins().into_iter().find(|a| a.borrow().setup) { let mut a = a.borrow_mut(); a.pending.extend(urls); return front(a.hwnd) }
    if !set.setup || !profiles::terms_ok() { return window(urls, false, true) }
    if first { shield::start(); update::watch() }
    if show && !first && urls.is_empty() { if let Some(a) = wins().first() { return front(a.borrow().hwnd) } }
    if !first && !urls.is_empty() {
        if let Some(a) = wins().into_iter().find(|a| a.borrow().private == private) {
            let mut a = a.borrow_mut();
            for u in &urls { a.open_tab(u, true); }
            return front(a.hwnd);
        }
    }
    if urls.is_empty() && first && !private {
        match if update::resumed() { "session" } else { set.startup.as_str() } { "session" => urls = store::get().session.clone(), "home" if !set.home.is_empty() => urls = vec![internal::to_url(&set.home)], _ => {} }
    }
    window(urls, private, false);
    if first { crate::tempo("finestra") }
}
/// Apre una finestra; le schede oltre la prima si caricano quando vengono mostrate.
fn window(mut urls: Vec<String>, private: bool, setup: bool) {
    let pending = if setup { std::mem::replace(&mut urls, vec!["ruprox://setup/".into()]) } else { vec![] };
    urls.retain(|u| { let s = engine::is_store(u); if s { engine::store_window(u) } !s });
    if urls.is_empty() { urls.push(internal::HOME.into()) }
    unsafe {
        let inst = GetModuleHandleW(None).unwrap_or_default().into();
        let dpi = GetDpiForSystem() as f32 / 96.;
        let Ok(hwnd) = CreateWindowExW(Default::default(), w!("RuProx"), w!("RuProx"), WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN, CW_USEDEFAULT, CW_USEDEFAULT, (1280. * dpi) as i32, (840. * dpi) as i32, None, None, Some(inst), None) else { return };
        set_icon(hwnd);
        let dpi = GetDpiForWindow(hwnd) as f32 / 96.;
        let a = App { hwnd, private, rt: None, over: Layer::new(hwnd, false), tip: Layer::new(hwnd, true), tabs: vec![], cur: 0, addr: Edit::default(), addr_focus: false, find: None, find_focus: false, sugg: vec![], sugg_at: None, pop: None, ctx: None, press: None, drag: Drag::None, mouse: (-1., -1.), note: None, closed: vec![], dpi, bar: store::get().set.bar, full: None, page_full: false, skip_char: false, high: None, me: profiles::current(), setup, pending, tour: None, slide: Cell::new(0.), slid: Cell::default() };
        let a = Rc::new(RefCell::new(a));
        WINS.with_borrow_mut(|w| w.push((hwnd.0 as isize, a.clone())));
        frame_theme(hwnd);
        _ = SetWindowPos(hwnd, None, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED);
        // Prima la finestra, poi le schede: Chromium non disegna una pagina nata in una finestra nascosta.
        _ = ShowWindow(hwnd, SW_SHOWNORMAL);
        _ = SetForegroundWindow(hwnd);
        let mut a = a.borrow_mut();
        for u in urls { a.add(engine::next_id(), &u); }
        a.switch(0);
    }
}
/// Bordo e ombra della finestra secondo il tema.
fn frame_theme(h: HWND) {
    let d = BOOL::from(store::dark());
    unsafe { _ = DwmSetWindowAttribute(h, DWMWA_USE_IMMERSIVE_DARK_MODE, &d as *const _ as _, 4) }
}
/// Toglie le finestre rimaste senza schede; dopo l'ultima si esce.
fn reap() {
    for a in wins() {
        let Ok(b) = a.try_borrow() else { continue };
        if !b.tabs.is_empty() { continue }
        let (h, private) = (b.hwnd, b.private);
        drop(b);
        WINS.with_borrow_mut(|w| w.retain(|x| x.0 != h.0 as isize));
        unsafe { _ = DestroyWindow(h) };
        if private && !wins().iter().any(|a| a.borrow().private) { engine::end_private() }
    }
    if STARTED.get() && WINS.with_borrow(|w| w.is_empty()) { engine::end_store() }
    if STARTED.get() && WINS.with_borrow(|w| w.is_empty()) && engine::open_count() == 0 { cef::quit_message_loop() }
}

fn lo(l: LPARAM) -> f32 { (l.0 & 0xffff) as i16 as f32 }
fn hi(l: LPARAM) -> f32 { ((l.0 >> 16) & 0xffff) as i16 as f32 }
fn is_down(k: VIRTUAL_KEY) -> bool { unsafe { GetKeyState(k.0 as i32) < 0 } }
fn inside(r: &[f32; 4], x: f32, y: f32) -> bool { x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3] }

extern "system" fn layerproc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if m == WM_MOUSEACTIVATE { return LRESULT(MA_NOACTIVATE as isize) }
        if !matches!(m, WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_LBUTTONDBLCLK | WM_MOUSELEAVE) { return DefWindowProcW(h, m, w, l) }
        let Ok(o) = GetWindow(h, GW_OWNER) else { return LRESULT(0) };
        if m == WM_MOUSEMOVE { _ = TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 }) }
        let mut p = POINT { x: lo(l) as i32, y: hi(l) as i32 };
        _ = ClientToScreen(h, &mut p);
        _ = ScreenToClient(o, &mut p);
        SendMessageW(o, if m == WM_LBUTTONDBLCLK { WM_LBUTTONDOWN } else { m }, Some(w), Some(LPARAM(((p.y & 0xffff) << 16 | p.x & 0xffff) as isize)))
    }
}
extern "system" fn wndproc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match m {
            WM_NCCALCSIZE if w.0 != 0 => return nc_calc(h, w, l),
            WM_ERASEBKGND => return LRESULT(1),
            WM_GETMINMAXINFO => { let k = GetDpiForWindow(h) as f32 / 96.; (*(l.0 as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: (440. * k) as i32, y: (320. * k) as i32 }; return LRESULT(0) }
            // Il fuoco può cambiare mentre l'applicazione è in uso: si guarda dopo.
            WM_KILLFOCUS => { _ = PostMessageW(Some(h), WM_BLUR, WPARAM(0), LPARAM(0)); return LRESULT(0) }
            _ => {}
        }
        let Some(app) = find_win(h) else { return DefWindowProcW(h, m, w, l) };
        let Ok(mut a) = app.try_borrow_mut() else {
            if m == WM_SIZE { _ = PostMessageW(Some(h), WM_REFIT, WPARAM(0), LPARAM(0)); }
            return DefWindowProcW(h, m, w, l);
        };
        match m {
            WM_PAINT => { a.paint(); _ = ValidateRect(Some(h), None) }
            WM_SIZE | WM_REFIT => { if !IsIconic(h).as_bool() { a.fit() } }
            WM_MOVE => a.layers(),
            WM_MOUSEWHEEL => {
                let mut p = POINT { x: lo(l) as i32, y: hi(l) as i32 };
                _ = ScreenToClient(h, &mut p);
                if !a.on_tabs(p.y as f32) { return DefWindowProcW(h, m, w, l) }
                a.roll((w.0 >> 16) as i16 as f32);
                return LRESULT(0);
            }
            WM_DPICHANGED => {
                a.dpi = (w.0 & 0xffff) as f32 / 96.;
                let r = *(l.0 as *const RECT);
                _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                a.fit();
            }
            WM_NCHITTEST => {
                let d = DefWindowProcW(h, m, w, l);
                if d.0 != HTCLIENT as isize { return d }
                let mut p = POINT { x: lo(l) as i32, y: hi(l) as i32 };
                _ = ScreenToClient(h, &mut p);
                return LRESULT(a.nc_hit(p.x as f32, p.y as f32) as isize);
            }
            WM_NCLBUTTONDOWN | WM_NCRBUTTONDOWN => { a.dismiss(); drop(a); return DefWindowProcW(h, m, w, l) }
            WM_SETCURSOR if (l.0 & 0xffff) as u32 == HTCLIENT => { if let Ok(c) = LoadCursorW(None, a.cursor()) { SetCursor(Some(c)); } return LRESULT(1) }
            WM_MOUSEMOVE => a.mouse_move(lo(l), hi(l)),
            WM_MOUSELEAVE => { a.mouse = (-1., -1.); a.redraw() }
            WM_LBUTTONDOWN | WM_MBUTTONDOWN => { SetCapture(h); a.mouse = (lo(l), hi(l)); a.chrome_click(lo(l), hi(l), m == WM_MBUTTONDOWN); a.redraw() }
            WM_LBUTTONDBLCLK => { let z = a.zone(lo(l), hi(l)); if z == Zone::Addr { a.addr.all(); a.drag = Drag::None } else { SetCapture(h); a.chrome_click(lo(l), hi(l), false) } a.redraw() }
            WM_LBUTTONUP | WM_MBUTTONUP => { _ = ReleaseCapture(); a.drag = Drag::None; a.chrome_up(lo(l), hi(l)); a.redraw() }
            WM_RBUTTONUP => a.context(lo(l), hi(l)),
            WM_XBUTTONUP => { a.go_hist(if (w.0 >> 16) & 0xffff == 1 { -1 } else { 1 }); return LRESULT(1) }
            WM_KEYDOWN | WM_SYSKEYDOWN => { let k = w.0 as u16; if a.key(k, is_down(VK_CONTROL), is_down(VK_SHIFT), is_down(VK_MENU)) { a.redraw(); drop(a); reap(); return LRESULT(0) } drop(a); return DefWindowProcW(h, m, w, l) }
            WM_CHAR => a.char(w.0 as u16),
            WM_SETFOCUS => a.land(),
            WM_BLUR => a.blur(),
            WM_TIMER => { _ = KillTimer(Some(h), w.0); match w.0 { T_NOTE => { a.note = None; a.layers() } T_FIND => a.find_now(), _ => {} } }
            WM_SETTINGCHANGE => { store::apply(); frame_theme(h); a.site_themes(); a.redraw() }
            WM_CLOSE => { a.shut(); drop(a); reap() }
            WM_QUERYENDSESSION => { a.remember(); store::save(); return LRESULT(1) }
            _ => { drop(a); return DefWindowProcW(h, m, w, l) }
        }
        LRESULT(0)
    }
}

/// Tasti che RuProx gestisce se la pagina non li ha usati.
pub fn shortcut(k: u16, c: bool, s: bool, alt: bool) -> bool {
    let v = VIRTUAL_KEY(k);
    if alt { return matches!(v, VK_HOME | VK_LEFT | VK_RIGHT | VK_D) }
    if c { return matches!(v, VK_F | VK_G | VK_D | VK_H | VK_J | VK_L | VK_K | VK_R | VK_P | VK_U | VK_1 | VK_2 | VK_3 | VK_4 | VK_5 | VK_6 | VK_7 | VK_8 | VK_9 | VK_0 | VK_NUMPAD0 | VK_OEM_PLUS | VK_ADD | VK_OEM_MINUS | VK_SUBTRACT | VK_F5) || s && matches!(v, VK_O | VK_B | VK_I) }
    matches!(v, VK_F3 | VK_F5 | VK_F12 | VK_ESCAPE)
}

impl App {
    fn n(&self) -> usize { self.tabs.len() }
    fn client(&self) -> (f32, f32) { let mut r = RECT::default(); unsafe { _ = GetClientRect(self.hwnd, &mut r) }; (r.right as f32, r.bottom as f32) }
    fn top(&self) -> f32 { if self.full.is_some() { 0. } else if self.setup { (TABS_H * self.dpi).round() } else { ((TABS_H + BAR_H + if self.bar { MARKS_H } else { 0. }) * self.dpi).round() } }
    fn redraw(&mut self) { unsafe { _ = InvalidateRect(Some(self.hwnd), None, false) } self.layers() }
    fn tab(&self) -> &Tab { &self.tabs[self.cur] }
    fn web(&self) -> Option<&Browser> { self.tabs.get(self.cur)?.browser.as_ref() }
    fn shown_url(&self) -> String { let u = &self.tab().url; if u == internal::HOME { String::new() } else { u.strip_suffix('/').filter(|u| u.starts_with("ruprox://")).unwrap_or(u).to_string() } }
    fn say(&mut self, s: &str) { self.note = Some(s.into()); unsafe { SetTimer(Some(self.hwnd), T_NOTE, 3500, None); } self.layers() }

    // ---------- fuoco ----------
    /// La tastiera serve alla cornice (indirizzo, ricerca, menu) invece che alla pagina.
    fn ours(&self) -> bool { self.addr_focus || self.find_focus || self.pop.is_some() || self.tour.is_some() || self.talking() }
    /// Una finestra di dialogo della pagina aspetta risposta.
    fn talking(&self) -> bool { self.tabs.get(self.cur).and_then(|t| t.ask.first()).is_some_and(|a| a.talk.is_some()) }
    fn reply(&mut self, ok: bool) {
        let t = &mut self.tabs[self.cur];
        if t.ask.is_empty() { return }
        let a = t.ask.remove(0);
        // «Resta»: la chiusura è annullata e la prossima volta si chiederà di nuovo.
        if a.talk == Some(Talk::Leave) && !ok { t.closing = false }
        if let Some(c) = a.answer { c.give(ok, &a.ed.s) }
        self.land();
        self.redraw();
    }
    fn grab(&self) { unsafe { _ = SetFocus(Some(self.hwnd)) } }
    fn give(&self) { if let Some(h) = self.web().and_then(|b| b.host()) { h.set_focus(1) } }
    fn land(&mut self) { if !self.ours() { self.give() } }
    fn blur(&mut self) {
        let f = unsafe { GetFocus() };
        if f == self.hwnd { return }
        // Una pagina che nasce o si carica prende il fuoco da sola: lo cede solo un clic.
        if !f.is_invalid() && self.ours() && !is_down(VK_LBUTTON) && !is_down(VK_RBUTTON) && !is_down(VK_MBUTTON) { return self.grab() }
        self.close_pop();
        // Il fuoco è passato alla pagina; se è andato a un altro programma il testo scritto resta.
        if !f.is_invalid() { self.find_focus = false; if self.addr_focus { self.addr = Edit::new(&self.shown_url()); self.end_edit() } }
        self.redraw();
    }
    /// Chiude ciò che sta aperto sopra la pagina.
    fn dismiss(&mut self) {
        self.close_pop();
        if self.addr_focus { self.addr = Edit::new(&self.shown_url()); self.end_edit(); self.give() }
        self.redraw();
    }

    // ---------- schede ----------
    fn add(&mut self, id: usize, url: &str) -> usize {
        engine::set_host(id, Some(self.hwnd.0 as isize));
        let title = if url == internal::HOME { "Nuova scheda".into() } else { url.split("://").last().unwrap_or(url).trim_end_matches('/').to_string() };
        self.tabs.push(Tab { id, url: url.into(), title, ready: !url.starts_with("ruprox://"), ..Default::default() });
        self.n() - 1
    }
    fn open_tab(&mut self, url: &str, front: bool) -> usize {
        if self.setup { return self.cur }
        if engine::is_store(url) { engine::store_window(url); return self.cur }
        let i = self.add(engine::next_id(), url);
        if front { self.switch(i) } else { self.create(i); self.place() }
        self.redraw();
        i
    }
    fn page_rect(&self) -> [i32; 4] { let (w, h) = self.client(); let t = self.top(); [0, t as i32, (w as i32).max(1), ((h - t) as i32).max(1)] }
    fn create(&mut self, i: usize) {
        if self.tabs[i].asked || self.tabs[i].url.starts_with("http") && shield::waiting() { return }
        self.tabs[i].asked = true;
        self.tabs[i].loading = true;
        self.tabs[i].full = engine::full_style(&self.tabs[i].url);
        engine::create(self.tabs[i].id, self.hwnd.0 as isize, self.page_rect(), &self.tabs[i].url, self.private);
    }
    fn switch(&mut self, i: usize) {
        self.cur = i;
        self.find = None;
        self.find_focus = false;
        self.create(i);
        self.addr = Edit::new(&self.shown_url());
        self.place();
        self.set_title();
        if self.tab().url == internal::HOME { self.edit_addr(); self.addr = Edit::default() } else { self.end_edit(); self.give() }
        self.redraw();
    }
    /// Mostra la pagina della scheda corrente e nasconde le altre.
    fn place(&self) {
        if let Some(b) = self.web().filter(|_| !self.private) { engine::NOW.set(b.identifier()) }
        let r = self.page_rect();
        unsafe {
            for pass in 0..2 {
                for (i, t) in self.tabs.iter().enumerate().filter(|(_, t)| !t.hwnd.is_invalid()) {
                    if i == self.cur && pass == 0 { _ = SetWindowPos(t.hwnd, None, r[0], if t.ready { r[1] } else { r[1] + r[3] }, r[2], r[3], SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW) }
                    if i != self.cur && pass == 1 { _ = ShowWindow(t.hwnd, SW_HIDE); }
                }
            }
        }
    }
    fn close(&mut self, i: usize) {
        if self.n() == 1 { self.remember() }
        let t = &mut self.tabs[i];
        // Una pagina ferma su una finestra di dialogo non si chiuderebbe.
        while let Some(n) = t.ask.iter().position(|a| a.talk.is_some()) { if let Some(a) = t.ask.remove(n).answer { a.dismiss() } }
        match t.browser.as_ref().and_then(|b| b.host()) {
            Some(h) => { let force = std::mem::replace(&mut t.closing, true); h.close_browser(force as i32) }
            None => self.remove(i),
        }
    }
    fn remove(&mut self, i: usize) {
        let t = self.tabs.remove(i);
        engine::set_host(t.id, None);
        for a in t.ask { if let Some(a) = a.answer { a.dismiss() } }
        if !self.private && t.url != internal::HOME && !t.url.starts_with("ruprox://setup") { self.closed.push(t.url) }
        if !t.hwnd.is_invalid() { unsafe { _ = DestroyWindow(t.hwnd) } }
        if self.tabs.is_empty() { return unsafe { _ = PostMessageW(Some(HWND(HUB.get() as _)), WM_EVENTS, WPARAM(0), LPARAM(0)) } }
        let c = if self.cur > i || self.cur == self.n() { self.cur - 1 } else { self.cur };
        if i == self.cur { self.switch(c) } else { self.cur = c; self.redraw() }
    }
    fn remember(&self) {
        if self.private || self.setup { return }
        let v: Vec<String> = self.tabs.iter().map(|t| t.url.clone()).filter(|u| u != internal::HOME).collect();
        store::edit(move |s| s.session = v.clone());
    }
    fn shut(&mut self) {
        let busy = engine::LIVE.lock().unwrap().len();
        if busy > 0 && WINS.with_borrow(|w| w.len()) == 1 {
            let q = unsafe { MessageBoxW(Some(self.hwnd), w!("Un download è ancora in corso. Se chiudi RuProx si interrompe."), w!("Chiudere RuProx?"), MB_OKCANCEL | MB_ICONWARNING) };
            if q != IDOK { return }
        }
        self.remember();
        for i in (0..self.n()).rev() { self.close(i) }
    }
    fn go(&mut self, i: usize, url: &str) {
        if engine::is_store(url) { return engine::store_window(url) }
        // Una scheda nasce in uno stile e non può cambiarlo: se serve l'altro, se ne mette una nuova al suo posto.
        if self.tabs[i].asked && self.tabs[i].full != engine::full_style(url) {
            let n = self.open_tab(url, true);
            let t = self.tabs.remove(n);
            self.tabs.insert(i + 1, t);
            self.cur = i + 1;
            return self.close(i);
        }
        let t = &mut self.tabs[i];
        if site(&t.url) != site(url) { t.icon = None }
        t.url = url.into();
        t.failed = None;
        if let Some(f) = t.browser.as_ref().and_then(|b| b.main_frame()) { f.load_url(Some(&engine::cs(url))) }
        self.addr = Edit::new(&self.shown_url());
        self.end_edit();
        self.give();
        self.redraw();
    }
    fn go_hist(&mut self, d: i32) { if let Some(b) = self.web() { if d < 0 { b.go_back() } else { b.go_forward() } } }
    fn reload(&mut self, hard: bool) {
        // Dopo un errore si riprova l'indirizzo chiesto, non la pagina di errore.
        if self.tab().failed.is_some() { let u = self.tab().url.clone(); return self.go(self.cur, &u) }
        if let Some(b) = self.web() { if hard { b.reload_ignore_cache() } else { b.reload() } }
    }
    fn set_title(&self) { let s = HSTRING::from(format!("{} - RuProx", self.tab().title)); unsafe { _ = SetWindowTextW(self.hwnd, &s) } }

    // ---------- eventi di Chromium ----------
    fn event(&mut self, id: usize, e: Ev) {
        if let Ev::Popup(new, front) = e {
            let i = self.add(new, "about:blank");
            self.tabs[i].asked = true;
            if front { self.switch(i) }
            return self.redraw();
        }
        let Some(i) = self.tabs.iter().position(|t| t.id == id) else { return };
        let cur = i == self.cur;
        match e {
            Ev::Created(b) => {
                if let Some(h) = b.host() { self.tabs[i].hwnd = HWND(h.window_handle().0 as _) }
                engine::site_theme(&b);
                self.tabs[i].browser = Some(b);
                self.place();
                if cur && !self.ours() { self.give() }
            }
            Ev::Address(u) => {
                if u.starts_with("chrome-error:") { return }
                let old = std::mem::replace(&mut self.tabs[i].url, u.clone());
                if site(&old) != site(&u) { self.tabs[i].icon = None }
                if self.tabs[i].seen != u && !self.private { self.tabs[i].seen = u.clone(); let t = self.tabs[i].title.clone(); store::edit(move |s| s.visit(&u, &t)); save_soon() }
                if cur && !self.addr_focus { self.addr = Edit::new(&self.shown_url()) }
            }
            Ev::Title(t) => {
                let u = self.tabs[i].url.clone();
                self.tabs[i].title = if t.is_empty() { u.clone() } else { t.clone() };
                if !self.private { store::edit(move |s| if let Some(l) = s.history.iter_mut().rev().take(20).find(|l| l.url == u) { l.title = t.clone() }) }
                if cur { self.set_title() }
            }
            Ev::Icon(p, png) => {
                if !self.private { store::save_icon(&self.tabs[i].url, &png, p.as_ref().is_some_and(|p| store::pale(&p.data))) }
                self.tabs[i].icon = p.map(Icon::new)
            }
            Ev::Decode(j, d) => { if let Some(b) = &self.tabs[i].browser { j.decode(b, &d) } return }
            Ev::Early(u, png, pale) => {
                store::save_icon(&u, &png, pale);
                // La pagina non si ricarica: chi sta scrivendo nel campo di ricerca non deve perdere nulla.
                let (Some((d, pale)), true) = (store::icon(&u), self.tabs[i].url == internal::HOME) else { return };
                let j = |s: &str| serde_json::to_string(s).unwrap_or_default();
                let js = format!("document.querySelectorAll('i.fav').forEach(e=>{{if(e.dataset.h==={}){{const m=new Image;m.className={};m.alt='';m.src={};e.replaceWith(m)}}}})", j(&shield::host(&u)), j(if pale { "fav pale" } else { "fav" }), j(&d));
                if let Some(f) = self.tabs[i].browser.as_ref().and_then(|b| b.main_frame()) { f.execute_java_script(Some(&engine::cs(&js)), None, 0) }
                return;
            }
            Ev::Loading(l, b, f) => {
                let t = &mut self.tabs[i];
                if l && !t.loading { t.failed = None; t.progress = 0. }
                (t.loading, t.back, t.fwd) = (l, b, f);
                if !l && !self.private && self.tabs[i].url == internal::HOME { engine::seek_icons(id, internal::no_icon()) }
                if !l { self.fail_page(i); self.start_zoom(i); if !std::mem::replace(&mut self.tabs[i].ready, true) { self.place() } }
            }
            Ev::Progress(p) => self.tabs[i].progress = p,
            Ev::Status(s) => { if self.tabs[i].status == s { return } self.tabs[i].status = s; return self.layers() }
            Ev::Full(on) => { if cur && on != self.page_full { self.page_full = on; if on != self.full.is_some() { self.toggle_full() } } }
            Ev::Found(n, at) => if let Some(b) = self.find.as_mut().filter(|_| cur) { 
                (b.count, b.at) = (n, at);
                // Chromium evidenzia ma non sceglie il primo risultato: lo si chiede una volta per ricerca.
                if n > 0 && at == 0 && !std::mem::replace(&mut b.first, true) { self.find_step(false) }
            },
            Ev::Open(u, front) => { self.open_tab(&u, front); }
            Ev::Blocked => self.say("Finestra a comparsa bloccata"),
            Ev::Do(u) => self.internal_do(i, &u),
            // Per i certificati Chromium ha già la sua pagina, con la scelta di proseguire.
            Ev::Failed(u, why, code) => if !(-299..=-200).contains(&code) { self.tabs[i].failed = Some((u, reason(code, &why))) }
            Ev::Crash => { self.tabs[i].failed = Some((self.tabs[i].url.clone(), "La pagina si è chiusa in modo imprevisto".into())); self.tabs[i].loading = false; self.say("La pagina si è chiusa in modo imprevisto. F5 la ricarica") }
            Ev::Close => self.remove(i),
            Ev::Ask(id, origin, mask, media, answer) => { let t = asked(&origin, mask, media); self.tabs[i].ask.push(Ask { id, text: t, answer: Some(answer), talk: None, ed: Edit::default() }) }
            // La pagina è ferma finché non si risponde: viene prima delle richieste di permesso.
            Ev::Dialog(talk, text, default, answer) => {
                let from = shield::host(&self.tabs[i].url);
                let text = if talk == Talk::Leave { "Lasciare la pagina?\nLe modifiche non salvate potrebbero andare perse.".into() } else { format!("{} dice:\n{}", if from.is_empty() { "Questa pagina" } else { &from }, text.chars().take(2000).collect::<String>()) };
                let mut ed = Edit::new(&default);
                ed.all();
                self.tabs[i].ask.insert(0, Ask { id: 0, text, answer: Some(answer), talk: Some(talk), ed });
                if cur { self.close_pop(); self.end_edit(); self.find_focus = false; self.grab() }
            }
            Ev::DialogGone => self.tabs[i].ask.retain(|a| a.talk.is_none()),
            Ev::AskGone(id) => self.tabs[i].ask.retain(|a| a.id != id || id == 0),
            Ev::Context(c) => if cur && !self.setup { self.page_menu(c) } else { cancel(&c) },
            Ev::Key(k, c, s, a) => { self.key(k, c, s, a); }
            Ev::Popup(..) | Ev::Downloads(_) | Ev::Launch(..) => {}
        }
        self.redraw();
    }
    /// Al posto della pagina di errore di Chromium, la nostra, senza aggiungere voci alla cronologia.
    fn fail_page(&mut self, i: usize) {
        let t = &self.tabs[i];
        let (Some((u, why)), Some(f)) = (&t.failed, t.browser.as_ref().and_then(|b| b.main_frame())) else { return };
        let j = |s: &str| serde_json::to_string(s).unwrap_or_default().replace('<', "\\u003c");
        let js = format!("document.title='Pagina non raggiungibile';document.head.innerHTML='<style></style>';document.head.firstChild.textContent={};document.body.className='';document.body.innerHTML={};", j(&internal::error_css()), j(&internal::error_body(u, why)));
        f.execute_java_script(Some(&engine::cs(&js)), None, 0);
    }
    /// Lo zoom iniziale scelto vale per i siti a cui non se n'è dato uno.
    fn start_zoom(&self, i: usize) {
        let z = store::get().set.zoom;
        if let Some(h) = self.tabs[i].browser.as_ref().and_then(|b| b.host()) { if z != 100 && h.zoom_level() == 0. { h.set_zoom_level((z as f64 / 100.).ln() / 1.2f64.ln()) } }
    }
    fn zoom(&self) -> f32 { self.web().and_then(|b| b.host()).map_or(1., |h| 1.2f64.powf(h.zoom_level()) as f32) }
    fn set_zoom(&mut self, d: i32) {
        const STEPS: [f32; 15] = [0.3, 0.5, 0.67, 0.75, 0.8, 0.9, 1., 1.1, 1.25, 1.5, 1.75, 2., 2.5, 3., 4.];
        let z = self.zoom();
        let n = match d { 0 => store::get().set.zoom as f32 / 100., 1 => STEPS.into_iter().find(|&s| s > z + 0.02).unwrap_or(4.), _ => STEPS.into_iter().rev().find(|&s| s < z - 0.02).unwrap_or(0.3) };
        // Zero significa "non scelto": il 100% scelto a mano se ne discosta di un nulla.
        let l = if n == 1. { 1e-6 } else { (n as f64).ln() / 1.2f64.ln() };
        if let Some(h) = self.web().and_then(|b| b.host()) { h.set_zoom_level(l) }
        if self.pop.is_none() { self.say(&format!("Zoom {:.0}%", n * 100.)) }
        self.redraw();
    }

    fn site_themes(&self) { for t in &self.tabs { if let Some(b) = &t.browser { engine::site_theme(b) } } }

    // ---------- finestra ----------
    fn fit(&mut self) {
        let (w, h) = self.client();
        if let Some(rt) = &self.rt { unsafe { _ = rt.Resize(&D2D_SIZE_U { width: w.max(1.) as u32, height: h.max(1.) as u32 }) } }
        self.close_pop();
        self.place();
        self.redraw();
    }
    fn toggle_full(&mut self) {
        self.close_pop();
        unsafe {
            let s = GetWindowLongPtrW(self.hwnd, GWL_STYLE);
            if let Some(p) = self.full.take() {
                SetWindowLongPtrW(self.hwnd, GWL_STYLE, s | WS_OVERLAPPEDWINDOW.0 as isize);
                _ = SetWindowPlacement(self.hwnd, &p);
                _ = SetWindowPos(self.hwnd, None, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED);
                if self.page_full { self.page_full = false; if let Some(h) = self.web().and_then(|b| b.host()) { h.exit_fullscreen(1) } }
            } else {
                let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
                let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
                _ = GetWindowPlacement(self.hwnd, &mut p);
                _ = GetMonitorInfoW(MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTOPRIMARY), &mut mi);
                self.full = Some(p);
                SetWindowLongPtrW(self.hwnd, GWL_STYLE, s & !(WS_OVERLAPPEDWINDOW.0 as isize));
                let r = mi.rcMonitor;
                _ = SetWindowPos(self.hwnd, Some(HWND_TOP), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_FRAMECHANGED);
            }
        }
        self.fit();
        self.land();
    }

    // ---------- mouse ----------
    fn mouse_move(&mut self, x: f32, y: f32) {
        if (x, y) == self.mouse { return }
        if self.mouse.0 < 0. { unsafe { _ = TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: self.hwnd, dwHoverTime: 0 }) } }
        self.mouse = (x, y);
        if self.pop_move(x, y) { return }
        match self.drag {
            Drag::Tab => {
                let i = ((x - self.tab_x(0)) / self.tab_w()).clamp(0., self.n() as f32 - 1.) as usize;
                if i != self.cur { let t = self.tabs.remove(self.cur); self.tabs.insert(i, t); self.cur = i }
            }
            Drag::Addr => { let e = self.addr_at(x); self.addr.mv(e, true) }
            Drag::None => {}
        }
        self.redraw();
    }
    fn addr_at(&self, x: f32) -> usize { char_at(gfx::font("Segoe UI", 14. * self.dpi, 400, false), &self.addr.s, x - self.addr_box()[0] - 36. * self.dpi + self.addr_off()) }
    fn cursor(&self) -> PCWSTR { if self.pop.is_none() && matches!(self.zone(self.mouse.0, self.mouse.1), Zone::Addr | Zone::Find) { IDC_IBEAM } else { IDC_ARROW } }

    // ---------- tastiera ----------
    fn key(&mut self, vk: u16, c: bool, s: bool, alt: bool) -> bool {
        let k = VIRTUAL_KEY(vk);
        // AltGr arriva come Ctrl+Alt: serve per @ # [ ] e non è una scorciatoia.
        if c && alt { return false }
        self.skip_char = false;
        if self.setup { return false }
        if self.tour.is_some() && self.tour_key(k) { self.skip_char = true; return true }
        if !matches!(k, VK_CONTROL | VK_SHIFT | VK_MENU) && self.pop_key(k) { self.skip_char = true; return true }
        if alt { match k { VK_HOME => { let u = self.home(); self.go(self.cur, &u) } VK_LEFT => self.go_hist(-1), VK_RIGHT => self.go_hist(1), VK_D => self.edit_addr(), _ => return false } return true }
        if c {
            let cmd = match k {
                VK_T => Some(if s { Cmd::Reopen } else { Cmd::NewTab }),
                VK_N => Some(if s { Cmd::Private } else { Cmd::Window }),
                VK_F => Some(Cmd::Find),
                VK_D => Some(Cmd::Star),
                VK_P => Some(Cmd::Print),
                VK_U => Some(Cmd::Source),
                VK_H => Some(Cmd::Internal("history")),
                VK_J => Some(Cmd::Internal("downloads")),
                VK_O if s => Some(Cmd::Internal("bookmarks")),
                VK_I if s => Some(Cmd::Tools),
                VK_OEM_PLUS | VK_ADD => Some(Cmd::Zoom(1)),
                VK_OEM_MINUS | VK_SUBTRACT => Some(Cmd::Zoom(-1)),
                VK_0 | VK_NUMPAD0 => Some(Cmd::Zoom(0)),
                VK_R | VK_F5 => { self.reload(s || k == VK_F5); return true }
                VK_G => { self.find_step(s); return true }
                VK_B if s => { store::edit(|s| s.set.bar = !s.set.bar); save_soon(); self.bar = store::get().set.bar; self.fit(); return true }
                VK_1 | VK_2 | VK_3 | VK_4 | VK_5 | VK_6 | VK_7 | VK_8 | VK_9 => { let n = self.n(); let i = if k == VK_9 { n - 1 } else { (vk - VK_1.0) as usize }; if i < n { self.switch(i) } return true }
                VK_W => { self.close(self.cur); return true }
                VK_L | VK_K => { self.edit_addr(); return true }
                VK_TAB => { let n = self.n(); self.switch((self.cur + if s { n - 1 } else { 1 }) % n); return true }
                _ => None,
            };
            if let Some(cmd) = cmd { self.run(cmd); return true }
        }
        match k {
            VK_F3 => { if self.find.is_some() { self.find_step(s) } else { self.run(Cmd::Find) } return true }
            VK_F5 => { self.reload(false); return true }
            VK_F11 => { self.toggle_full(); return true }
            VK_F12 => { self.run(Cmd::Tools); return true }
            _ => {}
        }
        if self.talking() && !self.addr_focus && !self.find_focus {
            match k { VK_RETURN => { self.skip_char = true; self.reply(true); return true } VK_ESCAPE => { self.skip_char = true; self.reply(false); return true } _ => {} }
            let a = &mut self.tabs[self.cur].ask[0];
            if a.talk != Some(Talk::Prompt) { return false }
            if c && matches!(k, VK_C | VK_X) { clip_set(a.ed.selected()); if k == VK_X { a.ed.insert("") } return true }
            if c && k == VK_V { a.ed.insert(clip_get().replace(['\r', '\n'], " ").trim()); return true }
            return a.ed.key(vk, c, s);
        }
        if self.find_focus { return self.find_key(k, c, s) }
        if self.addr_focus && !self.sugg.is_empty() && matches!(k, VK_DOWN | VK_UP) {
            let n = self.sugg.len();
            let i = match (self.sugg_at, k == VK_DOWN) { (None, true) => 0, (None, false) => n - 1, (Some(i), d) => (i + if d { 1 } else { n - 1 }) % n };
            self.sugg_at = Some(i);
            self.addr = Edit::new(&self.sugg[i].url);
            self.addr.anchor = self.addr.cur;
            return true;
        }
        if k == VK_ESCAPE {
            if self.page_full || self.full.is_some() { self.toggle_full() }
            else if self.addr_focus { if self.sugg.is_empty() { self.dismiss() } else { self.sugg.clear(); self.sugg_at = None } }
            else if self.find.is_some() { self.end_find() }
            else if let Some(b) = self.web().filter(|_| self.tab().loading) { b.stop_load() }
            self.redraw();
            return true;
        }
        if !self.addr_focus { return false }
        if c { match k { VK_C => { clip_set(self.addr.selected()); return true } VK_X => { clip_set(self.addr.selected()); self.addr.insert(""); self.suggest(); return true } VK_V => { self.addr.insert(clip_get().replace(['\r', '\n'], " ").trim()); self.suggest(); return true } _ => {} } }
        if k == VK_RETURN {
            self.skip_char = true;
            if self.addr.s.trim().is_empty() { return true }
            let u = internal::to_url(&self.addr.s);
            self.go(self.cur, &u);
            return true;
        }
        if k == VK_TAB { self.dismiss(); return true }
        let old = self.addr.s.clone();
        if !self.addr.key(vk, c, s) { return false }
        if self.addr.s != old { self.suggest() }
        true
    }
    fn char(&mut self, u: u16) {
        if std::mem::take(&mut self.skip_char) { return }
        let s = match (self.high.take(), u) {
            (_, 0xD800..=0xDBFF) => { self.high = Some(u); return }
            (Some(h), 0xDC00..=0xDFFF) => String::from_utf16_lossy(&[h, u]),
            (_, 0..=31 | 127) => return,
            _ => String::from_utf16_lossy(&[u]),
        };
        if self.find_focus { if let Some(b) = &mut self.find { b.ed.insert(&s) } self.find_run() }
        else if self.addr_focus { self.addr.insert(&s); self.suggest() }
        else if self.talking() { let a = &mut self.tabs[self.cur].ask[0]; if a.talk == Some(Talk::Prompt) { a.ed.insert(&s) } }
        self.redraw();
    }

    // ---------- disegno ----------
    fn paint(&mut self) {
        let (w, h) = self.client();
        if self.rt.is_none() {
            let hp = D2D1_HWND_RENDER_TARGET_PROPERTIES { hwnd: self.hwnd, pixelSize: D2D_SIZE_U { width: w.max(1.) as u32, height: h.max(1.) as u32 }, presentOptions: D2D1_PRESENT_OPTIONS_NONE };
            let mut pr = gfx::rt_props();
            pr.pixelFormat.alphaMode = D2D1_ALPHA_MODE_IGNORE;
            self.rt = gfx::with(|g| unsafe { g.d2d.CreateHwndRenderTarget(&pr, &hp) }).ok();
            for t in &self.tabs { if let Some(i) = &t.icon { i.lost() } }
        }
        let Some(rt) = self.rt.clone() else { return };
        unsafe {
            rt.BeginDraw();
            rt.SetTransform(&Matrix3x2::identity());
            if let Some(c) = Canvas::new(&rt) {
                c.fill([0., self.top(), w, h], 0., if self.full.is_some() { Color::BLACK } else { page_color() });
                if self.full.is_none() && !self.tabs.is_empty() { self.chrome(&c, w) }
            }
            // La scheda video può azzerarsi: si ricrea il contesto al prossimo disegno.
            if rt.EndDraw(None, None).is_err() { self.rt = None; self.redraw() }
        }
    }
}
/// Schema e dominio: finché non cambiano, l'icona resta quella.
fn site(u: &str) -> &str { let a = u.find("://").map_or(0, |i| i + 3); &u[..u[a..].find('/').map_or(u.len(), |i| a + i)] }
fn page_color() -> Color { Color::hex(theme::colors().page) }
/// Confine di carattere più vicino a `x`.
fn char_at(f: gfx::FontId, s: &str, x: f32) -> usize {
    let v: Vec<usize> = s.char_indices().map(|c| c.0).chain([s.len()]).collect();
    let k = v.partition_point(|&e| gfx::measure(f, &s[..e]) <= x);
    let (a, b) = (v[k.saturating_sub(1)], v[k.min(v.len() - 1)]);
    if x - gfx::measure(f, &s[..a]) > gfx::measure(f, &s[..b]) - x { b } else { a }
}
/// Perché una pagina non si apre, in parole semplici.
fn reason(code: i32, text: &str) -> String {
    let s = match code {
        -105 | -137 => "Il sito non esiste o il suo nome è scritto male",
        -106 => "Il computer non è collegato a internet",
        -118 | -7 => "Il sito non risponde",
        -102 | -101 | -100 | -324 => "Il sito ha rifiutato o interrotto il collegamento",
        -6 => "Il file non esiste",
        _ => "Il collegamento non è riuscito",
    };
    format!("{s} ({text})")
}
fn asked(origin: &str, mask: u32, media: bool) -> String {
    let names: &[(u32, &str)] = if media { &[(1, "usare il microfono"), (2, "usare la fotocamera"), (4, "ascoltare l'audio del computer"), (8, "vedere il tuo schermo")] } else {
        &[(4, "usare la fotocamera"), (4096, "usare il microfono"), (256, "conoscere la tua posizione"), (32768, "inviarti notifiche"), (16, "leggere ciò che hai copiato"), (16384, "scaricare più file"), (8192, "usare i dispositivi MIDI"), (131072, "bloccare il puntatore del mouse"), (65536, "usare tutti i tasti della tastiera"), (1048576, "usare i cookie di altri siti"), (16777216, "modificare file sul computer"), (128, "leggere i caratteri installati"), (262144, "identificare il dispositivo per i contenuti protetti"), (8388608, "gestire le finestre sugli schermi"), (67108864, "collegarsi ai dispositivi della tua rete"), (134217728, "collegarsi ai programmi di questo computer")]
    };
    let v: Vec<&str> = names.iter().filter(|n| mask & n.0 != 0).map(|n| n.1).collect();
    let o = origin.trim_end_matches('/').trim_start_matches("https://");
    format!("{o} chiede di {}", if v.is_empty() { "usare una funzione del computer".into() } else { v.join(" e ") })
}
fn clip_set(s: &str) {
    if s.is_empty() { return }
    let w: Vec<u16> = s.encode_utf16().chain([0]).collect();
    unsafe {
        if OpenClipboard(None).is_err() { return }
        _ = EmptyClipboard();
        if let Ok(g) = GlobalAlloc(GMEM_MOVEABLE, w.len() * 2) {
            let p = GlobalLock(g) as *mut u16;
            if !p.is_null() { std::ptr::copy_nonoverlapping(w.as_ptr(), p, w.len()); _ = GlobalUnlock(g); _ = SetClipboardData(13, Some(HANDLE(g.0))); }
        }
        _ = CloseClipboard();
    }
}
fn clip_get() -> String {
    unsafe {
        if OpenClipboard(None).is_err() { return String::new() }
        let s = GetClipboardData(13).ok().and_then(|h| {
            let p = GlobalLock(HGLOBAL(h.0)) as *const u16;
            if p.is_null() { return None }
            let max = GlobalSize(HGLOBAL(h.0)) / 2;
            let v = std::slice::from_raw_parts(p, max);
            let s = String::from_utf16_lossy(&v[..v.iter().position(|&c| c == 0).unwrap_or(max)]);
            _ = GlobalUnlock(HGLOBAL(h.0));
            Some(s)
        }).unwrap_or_default();
        _ = CloseClipboard();
        s
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scorciatoie() {
        assert!(shortcut(VK_F.0, true, false, false) && shortcut(VK_LEFT.0, false, false, true) && shortcut(VK_F5.0, false, false, false));
        // La pagina tiene per sé copia, incolla e le frecce.
        assert!(!shortcut(VK_C.0, true, false, false) && !shortcut(VK_V.0, true, false, false) && !shortcut(VK_LEFT.0, false, false, false));
    }
    #[test]
    fn richieste() {
        assert_eq!(asked("https://meet.example/", 3, true), "meet.example chiede di usare il microfono e usare la fotocamera");
        assert_eq!(asked("https://a.it/", 256, false), "a.it chiede di conoscere la tua posizione");
        assert!(reason(-105, "x").starts_with("Il sito non esiste"));
    }
}
