//! La finestra dell'installatore: una sola, senza barra di Windows, con i colori di RuProx.
use crate::gfx::{self, Canvas, Color};
use installa::*;
use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::*};
use std::sync::Mutex;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Controls::{MARGINS, WM_MOUSELEAVE};
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;
use windows_numerics::{Matrix3x2, Vector2};

pub enum Mode { Install, Remove(PathBuf) }
#[derive(Clone, PartialEq, Debug)]
enum Page { Start, Work, Busy, Done, Fail(String) }
#[derive(Clone, Copy, PartialEq, Debug)]
enum Hit { Main, Other, Tick(usize), Close, Min, None }

static GOT: AtomicU64 = AtomicU64::new(0);
static ALL: AtomicU64 = AtomicU64::new(1);
static CANCEL: AtomicBool = AtomicBool::new(false);
static STEP: Mutex<&str> = Mutex::new("");
static NEXT: Mutex<Option<Page>> = Mutex::new(None);

struct Pal { page: Color, side: Color, art: Color, ink: Color, dim: Color, line: Color, raised: Color, acc: Color, on: Color }
struct App { hwnd: HWND, rt: Option<ID2D1HwndRenderTarget>, k: f32, mode: Mode, dir: PathBuf, old: Option<String>, new: Option<String>, page: Page, ticks: [bool; 2], hot: Hit, down: Hit, focus: usize, keys: bool }
thread_local!(static APP: RefCell<Option<App>> = const { RefCell::new(None) });
const W: f32 = 800.;
const H: f32 = 500.;

fn dark() -> bool { let (mut v, mut n) = (1u32, 4u32); unsafe { _ = RegGetValueW(HKEY_CURRENT_USER, w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"), w!("AppsUseLightTheme"), RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as _), Some(&mut n)) }; v == 0 }
fn pal() -> Pal {
    let h = Color::hex;
    if dark() { Pal { page: h(0x141415), side: h(0x1c1c1e), art: h(0x2a2a2d), ink: h(0xededed), dim: h(0xa6a6aa), line: h(0x3a3a3e), raised: h(0x2a2a2d), acc: h(0x5fc79c), on: h(0x0f0f10) } }
    else { Pal { page: h(0xfafafa), side: h(0xffffff), art: h(0xefefef), ink: h(0x171717), dim: h(0x525252), line: h(0xd0d0d0), raised: h(0xe9e9e9), acc: h(0x1f5c46), on: h(0xffffff) } }
}

pub fn run(mode: Mode) {
    unsafe {
        _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let Ok(m) = GetModuleHandleW(None) else { return };
        let inst: HINSTANCE = m.into();
        // La seconda copia porta avanti la prima.
        if let Ok(h) = FindWindowW(w!("RuProxInstalla"), None) { _ = SetForegroundWindow(h); return }
        let icon = LoadIconW(Some(inst), PCWSTR(1 as _)).unwrap_or_default();
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst, lpszClassName: w!("RuProxInstalla"), hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), hIcon: icon, ..Default::default() });
        let k = GetDpiForSystem() as f32 / 96.;
        let (w, h) = ((W * k) as i32, (H * k) as i32);
        let (x, y) = ((GetSystemMetrics(SM_CXSCREEN) - w) / 2, (GetSystemMetrics(SM_CYSCREEN) - h) / 2);
        let title = if matches!(mode, Mode::Install) { w!("Installa RuProx") } else { w!("Rimuovi RuProx") };
        let Ok(hwnd) = CreateWindowExW(Default::default(), w!("RuProxInstalla"), title, WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX, x, y, w, h, None, None, Some(inst), None) else { return };
        let dir = match &mode { Mode::Remove(d) => d.clone(), _ => sistema::target().unwrap_or_default() };
        let old = installed(&dir).map(|r| r.versione);
        let new = std::env::current_exe().ok().and_then(|e| own(&e)).and_then(|(b, _)| open(&b).ok()).map(|r| r.versione);
        let ticks = [matches!(mode, Mode::Install), matches!(mode, Mode::Install)];
        APP.set(Some(App { hwnd, rt: None, k: GetDpiForWindow(hwnd) as f32 / 96., mode, dir, old, new, page: Page::Start, ticks, hot: Hit::None, down: Hit::None, focus: 0, keys: false }));
        let d = BOOL::from(dark());
        _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &d as *const _ as _, 4);
        _ = DwmExtendFrameIntoClientArea(hwnd, &MARGINS { cyTopHeight: 1, ..Default::default() });
        _ = SetWindowPos(hwnd, None, x, y, w, h, SWP_NOZORDER | SWP_FRAMECHANGED);
        _ = ShowWindow(hwnd, SW_SHOWNORMAL);
        _ = SetForegroundWindow(hwnd);
        SetTimer(Some(hwnd), 1, 60, None);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() { _ = TranslateMessage(&m); DispatchMessageW(&m); }
    }
}
fn finish(p: Page) { *NEXT.lock().unwrap() = Some(p) }

fn install(dir: PathBuf, desktop: bool) {
    let r = (|| -> Res<()> {
        if !sistema::alone() { return Err("È già in corso un altro aggiornamento di RuProx: riprova tra poco".into()) }
        *STEP.lock().unwrap() = "Controllo la versione";
        let (signed, from) = match std::env::current_exe().ok().and_then(|e| own(&e)) { Some(x) => x, None => (crate::latest()?.0, crate::web()) };
        let r = open(&signed)?;
        if installed(&dir).is_some_and(|o| newer(&o.versione, &r.versione)) { return Err("Hai già una versione più recente".into()) }
        *STEP.lock().unwrap() = if matches!(from, Source::Web(_)) { "Scarico i file" } else { "Preparo i file" };
        stage(&r, &from, &dir, &staging(&dir), &mut |a, b| { GOT.store(a, Relaxed); ALL.store(b, Relaxed); !CANCEL.load(Relaxed) })?;
        *STEP.lock().unwrap() = "Metto tutto al suo posto";
        while !sistema::running(&dir).is_empty() { if CANCEL.load(Relaxed) { return Err(STOP.into()) } finish(Page::Busy); std::thread::sleep(std::time::Duration::from_millis(400)) }
        finish(Page::Work);
        apply(&r, &signed, &dir)?;
        sistema::register(&dir, &r.versione, r.file.iter().map(|f| f.byte).sum());
        sistema::shortcuts(&dir, desktop);
        Ok(())
    })();
    finish(match r { Ok(()) => Page::Done, Err(e) if e.contains(STOP) => Page::Start, Err(e) => Page::Fail(e) });
}
fn uninstall(dir: PathBuf, data: bool) {
    *STEP.lock().unwrap() = "Rimuovo i file";
    while !sistema::running(&dir).is_empty() { if CANCEL.load(Relaxed) { return finish(Page::Start) } finish(Page::Busy); std::thread::sleep(std::time::Duration::from_millis(400)) }
    finish(Page::Work);
    let r = sistema::remove(&dir).and_then(|_| {
        sistema::unregister();
        match sistema::data().filter(|d| data && d.exists()) { Some(d) => std::fs::remove_dir_all(d).map_err(|e| format!("RuProx è stato rimosso, ma non tutti i dati: {e}")), None => Ok(()) }
    });
    finish(match r { Ok(()) => Page::Done, Err(e) => Page::Fail(e) });
}

impl App {
    fn removing(&self) -> bool { matches!(self.mode, Mode::Remove(_)) }
    fn texts(&self) -> (String, Vec<String>) {
        let s = |x: &str| x.to_string();
        match (&self.page, self.removing()) {
            (Page::Start, false) => match (&self.old, &self.new) {
                (Some(o), Some(n)) if newer(n, o) => (s("Aggiorna RuProx"), vec![format!("Passi dalla versione {o} alla {n}. Profili, accessi e preferiti restano come sono.")]),
                (Some(o), _) => (s("RuProx è già installato"), vec![format!("Hai la versione {o}. Puoi reinstallarla se qualcosa non funziona: profili, accessi e preferiti restano come sono.")]),
                _ => (s("Installa RuProx"), vec![s("Un browser scritto in Rust, sul motore di Chromium. Ferma annunci e tracciatori e tiene separati i tuoi account.")]),
            },
            (Page::Start, true) => (s("Rimuovi RuProx"), vec![s("I file che hai scaricato restano dove sono. Puoi conservare profili, accessi e preferiti per una prossima installazione.")]),
            (Page::Work, false) => (s("Installazione in corso"), vec![]),
            (Page::Work, true) => (s("Rimozione in corso"), vec![]),
            (Page::Busy, _) => (s("RuProx è aperto"), vec![s("Chiudi le sue finestre, di tutti i profili. Poi continuo da solo.")]),
            (Page::Done, false) => (s("RuProx è installato"), vec![s("Lo trovi nel menu Start. Gli aggiornamenti arrivano da soli e si applicano quando chiudi il browser.")]),
            (Page::Done, true) => (s("RuProx è stato rimosso"), vec![s(if self.ticks[0] { "Ho cancellato anche profili, accessi e preferiti." } else { "Profili, accessi e preferiti sono ancora su questo computer: li ritrovi se lo reinstalli." })]),
            (Page::Fail(e), _) => (s("Qualcosa non ha funzionato"), vec![e.clone()]),
        }
    }
    fn labels(&self) -> (Option<&'static str>, Option<&'static str>) {
        match (&self.page, self.removing()) {
            (Page::Start, false) => (Some(match (&self.old, &self.new) { (Some(o), Some(n)) if newer(n, o) => "Aggiorna", (Some(_), _) => "Reinstalla", _ => "Installa" }), None),
            (Page::Start, true) => (Some("Rimuovi"), Some("Annulla")),
            (Page::Work, false) | (Page::Busy, _) => (None, Some("Annulla")),
            (Page::Work, true) => (None, None),
            (Page::Done, false) => (Some("Apri RuProx"), Some("Chiudi")),
            (Page::Done, true) => (Some("Chiudi"), None),
            (Page::Fail(_), _) => (Some("Riprova"), Some("Chiudi")),
        }
    }
    fn ticks(&self) -> &'static [&'static str] { match (&self.page, self.removing()) { (Page::Start, false) => &["Icona sul desktop", "Apri RuProx alla fine"], (Page::Start, true) => &["Cancella anche profili, accessi, cronologia e preferiti"], _ => &[] } }
    fn wrap(&self, t: &str, f: gfx::FontId, max: f32) -> Vec<String> {
        let mut v = vec![String::new()];
        for w in t.split(' ') { let l = v.last_mut().unwrap(); let n = if l.is_empty() { w.to_string() } else { format!("{l} {w}") }; if l.is_empty() || gfx::measure(f, &n) <= max { *l = n } else { v.push(w.into()) } }
        v
    }
    fn lead(&self) -> Vec<String> { let f = gfx::font("Segoe UI", 15. * self.k, 400, false); self.texts().1.iter().flat_map(|t| self.wrap(t, f, 416. * self.k)).collect() }
    fn boxes(&self) -> Vec<(Hit, [f32; 4])> {
        let k = self.k;
        let r = |x: f32, y: f32, w: f32, h: f32| [x * k, y * k, w * k, h * k];
        let mut v = vec![];
        let y = 168. + 24. * self.lead().len() as f32 + 24.;
        for i in 0..self.ticks().len() { v.push((Hit::Tick(i), r(320., y + 40. * i as f32, 432., 32.))) }
        let (a, b) = self.labels();
        let f = gfx::font("Segoe UI", 14. * k, 600, false);
        let mut x = 320.;
        for (h, l) in [(Hit::Main, a), (Hit::Other, b)] { if let Some(l) = l { let w = (gfx::measure(f, l) / k + 56.).max(112.).round(); v.push((h, r(x, 380., w, 44.))); x += w + 8. } }
        v.extend([(Hit::Min, r(W - 92., 0., 46., 32.)), (Hit::Close, r(W - 46., 0., 46., 32.))]);
        v
    }
    fn stops(&self) -> Vec<Hit> { self.boxes().into_iter().map(|b| b.0).filter(|h| !matches!(h, Hit::Min | Hit::Close)).collect() }
    fn at(&self, x: f32, y: f32) -> Hit { self.boxes().into_iter().find(|(_, r)| x >= r[0] && y >= r[1] && x < r[0] + r[2] && y < r[1] + r[3]).map_or(Hit::None, |b| b.0) }
    fn go(&mut self, h: Hit) {
        let quit = |a: &App| unsafe { _ = PostMessageW(Some(a.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        match (h, self.page.clone()) {
            (Hit::Tick(i), _) => self.ticks[i] = !self.ticks[i],
            (Hit::Min, _) => unsafe { _ = ShowWindow(self.hwnd, SW_MINIMIZE) },
            (Hit::Close, _) => quit(self),
            (Hit::Main, Page::Start | Page::Fail(_)) => {
                CANCEL.store(false, Relaxed);
                GOT.store(0, Relaxed);
                self.page = Page::Work;
                self.focus = 0;
                let (d, t, rem) = (self.dir.clone(), self.ticks[0], self.removing());
                std::thread::spawn(move || if rem { uninstall(d, t) } else { install(d, t) });
            }
            (Hit::Main, Page::Done) => { if !self.removing() { self.launch() } quit(self) }
            (Hit::Other, Page::Work | Page::Busy) => { CANCEL.store(true, Relaxed); *STEP.lock().unwrap() = "Interrompo" }
            (Hit::Other, _) => quit(self),
            _ => {}
        }
        self.redraw();
    }
    fn launch(&self) { if sistema::trial().is_none() { _ = std::process::Command::new(self.dir.join("ruprox.exe")).current_dir(&self.dir).spawn(); } }
    fn tick(&mut self) {
        if let Some(p) = NEXT.lock().unwrap().take() {
            if p != self.page { self.page = p; self.focus = 0 }
            if self.page == Page::Done && !self.removing() && self.ticks[1] && !CANCEL.load(Relaxed) { self.launch(); self.ticks[1] = false; if sistema::trial().is_none() { unsafe { _ = PostMessageW(Some(self.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) } } }
            self.redraw()
        } else if self.page == Page::Work { self.redraw() }
    }
    fn redraw(&self) { unsafe { _ = InvalidateRect(Some(self.hwnd), None, false) } }
    fn mark(&self, c: &Canvas, x: f32, y: f32, h: f32, ink: Color, leg: Color) {
        let s = h / 40.;
        let p = |a: f32, b: f32| Vector2 { X: x + (a - 13.) * s, Y: y + (b - 12.) * s };
        for (pts, col) in [(&[(13., 12.), (22., 12.), (22., 52.), (13., 52.)][..], ink), (&[(26., 12.), (36., 12.), (51., 27.), (36., 42.), (26., 42.), (41., 27.)][..], ink), (&[(31., 45.), (41., 45.), (48., 52.), (38., 52.)][..], leg)] {
            unsafe {
                let Ok(g) = gfx::with(|g| g.d2d.CreatePathGeometry()) else { return };
                let Ok(k) = g.Open() else { return };
                k.BeginFigure(p(pts[0].0, pts[0].1), D2D1_FIGURE_BEGIN_FILLED);
                let v: Vec<Vector2> = pts[1..].iter().map(|q| p(q.0, q.1)).collect();
                k.AddLines(&v);
                k.EndFigure(D2D1_FIGURE_END_CLOSED);
                _ = k.Close();
                c.br.SetColor(&D2D1_COLOR_F { r: col.r, g: col.g, b: col.b, a: col.a });
                c.rt.FillGeometry(&g, &c.br, None);
            }
        }
    }
    fn paint(&mut self) {
        let k = self.k;
        if self.rt.is_none() {
            let mut r = RECT::default();
            unsafe { _ = GetClientRect(self.hwnd, &mut r) };
            let hp = D2D1_HWND_RENDER_TARGET_PROPERTIES { hwnd: self.hwnd, pixelSize: D2D_SIZE_U { width: r.right.max(1) as u32, height: r.bottom.max(1) as u32 }, presentOptions: D2D1_PRESENT_OPTIONS_NONE };
            let mut pr = gfx::rt_props();
            pr.pixelFormat.alphaMode = D2D1_ALPHA_MODE_IGNORE;
            self.rt = gfx::with(|g| unsafe { g.d2d.CreateHwndRenderTarget(&pr, &hp) }).ok();
        }
        let Some(rt) = self.rt.clone() else { return };
        unsafe { rt.BeginDraw(); rt.SetTransform(&Matrix3x2::identity()) };
        if let Some(c) = Canvas::new(&rt) { self.draw(&c, k) }
        if unsafe { rt.EndDraw(None, None) }.is_err() { self.rt = None }
    }
    fn draw(&self, c: &Canvas, k: f32) {
        let p = pal();
        c.fill([0., 0., W * k, H * k], 0., p.page);
        c.fill([0., 0., 272. * k, H * k], 0., p.side);
        c.fill([272. * k, 0., 1., H * k], 0., p.line.alpha(0.6));
        self.mark(c, 32. * k, 40. * k, 28. * k, p.ink, p.acc);
        c.text(gfx::font("Segoe UI", 20. * k, 600, false), "RuProx", 72. * k, 39. * k, p.ink);
        self.mark(c, 32. * k, 232. * k, 216. * k, p.art, p.acc);
        let (title, _) = self.texts();
        c.text(gfx::font("Segoe UI", 30. * k, 600, false), &title, 319. * k, 104. * k, p.ink);
        let f = gfx::font("Segoe UI", 15. * k, 400, false);
        for (i, l) in self.lead().iter().enumerate() { c.text(f, l, 320. * k, (160. + 24. * i as f32) * k, p.dim) }
        let small = gfx::font("Segoe UI", 12.5 * k, 400, false);
        let bold = gfx::font("Segoe UI", 14. * k, 600, false);
        if self.page == Page::Work {
            let v = if self.removing() { 0. } else { GOT.load(Relaxed) as f32 / ALL.load(Relaxed).max(1) as f32 }.min(1.);
            if !self.removing() {
                let big = gfx::font("Segoe UI", 56. * k, 600, false);
                c.text(big, &format!("{}%", (v * 100.) as u32), 317. * k, 164. * k, p.ink);
                c.fill([320. * k, 264. * k, 416. * k, 4. * k], 2. * k, p.raised);
                c.fill([320. * k, 264. * k, (416. * v).max(4.) * k, 4. * k], 2. * k, p.acc);
            }
            c.text(f, *STEP.lock().unwrap(), 320. * k, 284. * k, p.dim);
        }
        let focus = self.stops().get(self.focus).copied().filter(|_| self.keys);
        let (a, b) = self.labels();
        for (h, r) in self.boxes() {
            let hot = self.hot == h;
            match h {
                Hit::Tick(i) => {
                    let q = [r[0], r[1] + 6. * k, 20. * k, 20. * k];
                    if self.ticks[i] {
                        c.fill(q, 5. * k, p.acc);
                        c.text(gfx::font("Segoe MDL2 Assets", 12. * k, 400, false), "\u{E73E}", q[0] + 4. * k, q[1] + 4. * k, p.on);
                    } else { c.stroke(q, 5. * k, 1.5 * k, if hot { p.ink } else { p.dim }) }
                    c.text(gfx::font("Segoe UI", 14. * k, 400, false), self.ticks()[i], r[0] + 32. * k, r[1] + 6. * k, p.ink);
                }
                Hit::Main | Hit::Other => {
                    let main = h == Hit::Main;
                    let l = if main { a } else { b }.unwrap_or("");
                    c.fill(r, 10. * k, if main { p.acc.alpha(if hot { 0.88 } else { 1. }) } else if hot { p.line } else { p.raised });
                    c.text(bold, l, r[0] + (r[2] - gfx::measure(bold, l)) / 2., r[1] + 12. * k, if main { p.on } else { p.ink });
                }
                Hit::Min | Hit::Close => {
                    if hot { c.fill(r, 0., if h == Hit::Close { Color::hex(0xc42b1c) } else { p.raised }) }
                    let g = gfx::font("Segoe MDL2 Assets", 10. * k, 400, false);
                    c.text(g, if h == Hit::Close { "\u{E8BB}" } else { "\u{E921}" }, r[0] + 18. * k, r[1] + 11. * k, if hot && h == Hit::Close { Color::hex(0xffffff) } else { p.ink });
                }
                Hit::None => {}
            }
            if focus == Some(h) { c.stroke([r[0] - 4. * k, r[1] - 4. * k, r[2] + 8. * k, r[3] + 8. * k], 13. * k, 2. * k, p.ink) }
        }
        let foot = if self.page == Page::Start && !self.removing() { "Si installa solo per il tuo utente, senza permessi di amministratore" } else { "" };
        c.text(small, foot, 320. * k, 436. * k, p.dim);
        c.text(small, "Realizzato da Gabriel, gabrielstudio.dev", 320. * k, 456. * k, p.dim);
    }
}

extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match m {
            WM_NCCALCSIZE if w.0 != 0 => return LRESULT(0),
            WM_NCACTIVATE => return DefWindowProcW(h, m, w, LPARAM(-1)),
            WM_ERASEBKGND => return LRESULT(1),
            WM_DESTROY => { PostQuitMessage(0); return LRESULT(0) }
            _ => {}
        }
        let done = APP.with(|a| {
            let Ok(mut a) = a.try_borrow_mut() else { return None };
            let a = a.as_mut()?;
            let (x, y) = ((l.0 & 0xffff) as i16 as f32, ((l.0 >> 16) & 0xffff) as i16 as f32);
            match m {
                WM_PAINT => { a.paint(); _ = ValidateRect(Some(h), None); }
                WM_TIMER => a.tick(),
                WM_NCHITTEST => { let mut p = POINT { x: x as i32, y: y as i32 }; _ = ScreenToClient(h, &mut p); return Some(LRESULT(if a.at(p.x as f32, p.y as f32) == Hit::None { HTCAPTION } else { HTCLIENT } as isize)) }
                WM_MOUSEMOVE => { let z = a.at(x, y); if z != a.hot { a.hot = z; a.redraw() } _ = TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 }); }
                WM_MOUSELEAVE | WM_NCMOUSEMOVE => if a.hot != Hit::None { a.hot = Hit::None; a.redraw() },
                WM_LBUTTONDOWN => { a.down = a.at(x, y); a.keys = false }
                WM_LBUTTONUP => { let z = a.at(x, y); if z == a.down && z != Hit::None { a.go(z) } a.down = Hit::None }
                WM_KEYDOWN => {
                    let s = a.stops();
                    match VIRTUAL_KEY(w.0 as u16) {
                        VK_TAB if !s.is_empty() => { let back = GetKeyState(VK_SHIFT.0 as i32) < 0; a.focus = if !a.keys { 0 } else { (a.focus + if back { s.len() - 1 } else { 1 }) % s.len() }; a.keys = true; a.redraw() }
                        VK_SPACE if a.keys => if let Some(z) = s.get(a.focus) { a.go(*z) },
                        VK_RETURN => { let z = s.get(a.focus).copied().filter(|_| a.keys).unwrap_or(Hit::Main); if s.contains(&z) { a.go(z) } }
                        VK_ESCAPE => a.go(if a.labels().1.is_some() { Hit::Other } else { Hit::Close }),
                        _ => return None,
                    }
                }
                WM_DPICHANGED => { a.k = (w.0 & 0xffff) as f32 / 96.; a.rt = None; let r = *(l.0 as *const RECT); _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE); }
                // Durante lo scambio dei file non si interrompe a metà: prima si annulla, poi si chiude.
                WM_CLOSE if matches!(a.page, Page::Work | Page::Busy) => { CANCEL.store(true, Relaxed); *STEP.lock().unwrap() = "Interrompo" }
                _ => return None,
            }
            Some(LRESULT(0))
        });
        done.unwrap_or_else(|| DefWindowProcW(h, m, w, l))
    }
}
