//! Cornice della finestra: schede nella barra del titolo, pulsanti, barra indirizzi, menu,
//! ricerca nella pagina e richieste dei siti.
use super::*;
use crate::store;

pub(super) const TABS_H: f32 = 40.;
pub(super) const BAR_H: f32 = 44.;
pub(super) const MARKS_H: f32 = 32.;
/// Larghezza di un pulsante della finestra (riduci, ingrandisci, chiudi).
const WIN_W: f32 = 46.;
const ROW: f32 = 32.;
const POP_W: f32 = 288.;

pub(super) struct Pal { pub strip: Color, pub bar: Color, pub field: Color, pub ink: Color, pub dim: Color, pub off: Color, pub line: Color, pub raised: Color, pub acc: Color, pub on: Color, pub pop: Color }
pub(super) fn pal() -> Pal {
    let (c, h) = (theme::colors(), Color::hex);
    Pal { strip: h(c.strip), bar: h(c.bar), field: h(c.field), ink: h(c.ink), dim: h(c.dim), off: h(c.off), line: h(c.line), raised: h(c.raised), acc: h(c.acc), on: h(c.on), pop: h(c.pop) }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Zone { None, Tab(usize), TabX(usize), NewTab, Strip, Min, Max, Close, Back, Fwd, Reload, Home, Addr, Star, Downloads, Menu, Mark(usize), FindPrev, FindNext, FindX, Find, AskYes, AskNo, Shield, Exts, Profile, TourNext, TourSkip, TourLook(usize) }

#[derive(Clone, PartialEq, Debug)]
pub(super) enum Cmd {
    NewTab, Window, Private, Reopen, Internal(&'static str), Zoom(i32), Full, Find, Exit, Back, Fwd, Reload,
    Open(String), CopyText(String), CloseTab(usize), CloseOthers(usize), Duplicate(usize), Star, Save(String), Copy, Cut, Paste, PasteGo, All,
    OpenPrivate(String), Mute(usize), Print, Source, Tools, Inspect(i32, i32), Spell(String),
    SiteAds(String, bool), SiteJs(String, bool), User(String), AddUser, Tour, Update, Go(String), Ext(String, String, String),
}
pub(super) enum Row { It { icon: &'static str, label: String, key: &'static str, cmd: Cmd, on: bool }, Sep, Zoom, Head(String, String), Switch { label: &'static str, on: bool, cmd: Cmd }, User(profiles::Profile, bool), Ext { icon: Option<Icon>, label: String, cmd: Cmd } }
impl Row { fn h(&self) -> f32 { match self { Row::Sep => 9., Row::Head(..) => 52., _ => ROW } } }
/// Passi del giro guidato: titolo e testo.
const TOUR: [(&str, &str); 6] = [
    ("Le schede", "Stanno nella barra del titolo. Il filo sotto quella attiva si riempie mentre la pagina si carica. Trascinale per riordinarle, con il tasto destro trovi le altre azioni."),
    ("Un solo campo per tutto", "Scrivi un indirizzo o quello che cerchi. Il sito resta in evidenza, così riconosci subito le imitazioni. La stella aggiunge la pagina ai preferiti."),
    ("Lo scudo", "Conta gli annunci e i tracciatori fermati nella pagina. Se un sito non funziona, da qui spegni il blocco o JavaScript solo per lui."),
    ("I profili", "Ogni profilo ha il suo account Google, i suoi cookie e la sua cronologia. Da qui ne aggiungi uno o passi a un altro."),
    ("Il tema", "Scegline uno: cambia subito. Li ritrovi nelle impostazioni, insieme alla luminosità."),
    ("Tutto il resto", "Finestre private, cronologia, download, zoom, stampa e impostazioni. Anche questo giro si può rifare da qui."),
];
pub(super) struct Pop { rows: Vec<Row>, r: [f32; 4], hot: Option<usize>, w: f32 }

fn it(icon: &'static str, label: &str, key: &'static str, cmd: Cmd) -> Row { Row::It { icon, label: label.into(), key, cmd, on: true } }

#[derive(Default)]
pub(super) struct FindBar { pub ed: Edit, pub count: i32, pub at: i32, pub first: bool }

pub(super) struct Icon { px: gfx::Pixels, bmp: RefCell<Option<ID2D1Bitmap>> }
impl Icon {
    pub fn new(px: gfx::Pixels) -> Icon { Icon { px, bmp: RefCell::new(None) } }
    pub fn lost(&self) { *self.bmp.borrow_mut() = None }
    fn draw(&self, c: &Canvas, r: [f32; 4]) {
        let mut b = self.bmp.borrow_mut();
        if b.is_none() { *b = gfx::bitmap(c.rt, &self.px).ok() }
        if let Some(b) = &*b { unsafe { c.rt.DrawBitmap(b, Some(&D2D_RECT_F { left: r[0], top: r[1], right: r[0] + r[2], bottom: r[1] + r[3] }), 1., D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None) } }
    }
}

/// Icona della finestra e della barra delle applicazioni.
pub(super) fn set_icon(h: HWND) {
    let v: [(usize, i32, &[u8]); 2] = [(1, 64, include_bytes!("../assets/ruprox-64.png")), (0, 32, include_bytes!("../assets/ruprox-32.png"))];
    for (kind, size, png) in v { unsafe { if let Ok(ic) = CreateIconFromResourceEx(png, true, 0x30000, size, size, LR_DEFAULTCOLOR) { SendMessageW(h, WM_SETICON, Some(WPARAM(kind)), Some(LPARAM(ic.0 as isize))); } } }
}

/// La barra del titolo di Windows sparisce, ma restano bordi, ombra e aggancio ai lati dello schermo.
pub(super) unsafe fn nc_calc(h: HWND, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        // Con entrambe le forme del messaggio il primo dato è il rettangolo della finestra.
        let p = l.0 as *mut RECT;
        let top = (*p).top;
        let r = DefWindowProcW(h, WM_NCCALCSIZE, w, l);
        // A schermo intero la finestra non ha cornice: vale il calcolo di Windows.
        if GetWindowLongPtrW(h, GWL_STYLE) & WS_THICKFRAME.0 as isize == 0 { return r }
        let dpi = GetDpiForWindow(h);
        (*p).top = top + if IsZoomed(h).as_bool() { GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi) } else { 0 };
        LRESULT(0)
    }
}

/// Larghezza minima di una scheda: l'icona con un po' d'aria.
const TAB_MIN: f32 = 36.;
/// Dove stanno icona e chiusura e quanto spazio ha il titolo, in una scheda larga `w`. Le parti non si toccano mai:
/// quando manca posto sparisce il titolo, poi nella scheda attiva resta solo la chiusura.
fn tab_parts(w: f32, on: bool, over: bool) -> (Option<f32>, f32, Option<f32>) {
    if w >= 84. { let x = on || over; return (Some(12.), w - 36. - if x { 32. } else { 10. }, x.then_some(w - 28.)) }
    if !on { return (Some((w - 16.) / 2.), 0., None) }
    if w >= 60. { (Some(10.), 0., Some(w - 28.)) } else { (None, 0., Some((w - 20.) / 2.)) }
}

impl App {
    fn zoomed(&self) -> bool { unsafe { IsZoomed(self.hwnd).as_bool() } }
    /// Spazio delle schede: restano fuori il pulsante per aprirne una e un tratto per trascinare la finestra.
    fn tab_room(&self) -> f32 { (self.client().0 - (8. + 3. * WIN_W + 40. + 32.) * self.dpi).max(TAB_MIN * self.dpi) }
    pub(super) fn tab_w(&self) -> f32 { (self.tab_room() / self.n() as f32).clamp(TAB_MIN * self.dpi, 232. * self.dpi) }
    /// Quante schede intere si vedono: la striscia scorre a scatti di una scheda, così nessuna resta a metà.
    fn tab_seen(&self) -> usize { ((self.tab_room() / self.tab_w() + 0.01) as usize).clamp(1, self.n().max(1)) }
    /// Prima scheda visibile. Se cambia la scheda attiva, il numero o la larghezza, quella attiva torna in vista.
    fn tab_first(&self) -> usize {
        let (n, see) = (self.n(), self.tab_seen());
        let now = (self.cur, n, self.client().0 as i32);
        let mut f = self.slide.get();
        if self.slid.replace(now) != now { f = f.min(self.cur as f32).max(self.cur as f32 + 1. - see as f32) }
        f = f.clamp(0., (n - see.min(n)) as f32);
        self.slide.set(f);
        f as usize
    }
    pub(super) fn tab_x(&self, i: usize) -> f32 { 8. * self.dpi + (i as f32 - self.tab_first() as f32) * self.tab_w() }
    fn tabs_end(&self) -> f32 { 8. * self.dpi + self.tab_w() * self.tab_seen() as f32 }
    pub(super) fn on_tabs(&self, y: f32) -> bool { self.full.is_none() && !self.setup && self.pop.is_none() && y >= 0. && y < TABS_H * self.dpi }
    /// La rotella sopra le schede le fa scorrere.
    pub(super) fn roll(&mut self, d: f32) { self.tab_first(); self.slide.set(self.slide.get() - d.signum() * 3.); self.tab_first(); self.redraw() }
    fn tool(&self, i: usize) -> [f32; 4] { let k = self.dpi; [(8. + 36. * i as f32) * k, (TABS_H + 6.) * k, 32. * k, 32. * k] }
    pub(super) fn addr_box(&self) -> [f32; 4] { let (k, w) = (self.dpi, self.client().0); [156. * k, (TABS_H + 6.) * k, (w - (156. + 192.) * k).max(80. * k), 32. * k] }
    fn right_tool(&self, i: usize) -> [f32; 4] { let (k, w) = (self.dpi, self.client().0); [w - (184. - 36. * i as f32) * k, (TABS_H + 6.) * k, 32. * k, 32. * k] }
    fn star_box(&self) -> [f32; 4] { let (k, a) = (self.dpi, self.addr_box()); [a[0] + a[2] - 32. * k, a[1], 32. * k, a[3]] }
    fn find_box(&self) -> [f32; 4] { let (k, w) = (self.dpi, self.client().0); [w - 372. * k, self.top() + 8. * k, 340. * k, 44. * k] }
    fn find_btn(&self, i: usize) -> [f32; 4] { let (k, b) = (self.dpi, self.find_box()); [b[0] + b[2] - (102. - 32. * i as f32) * k, b[1] + 8. * k, 28. * k, 28. * k] }
    fn marks(&self) -> Vec<(String, String, [f32; 4])> {
        let k = self.dpi;
        let f = gfx::font("Segoe UI", 12.5 * k, 400, false);
        let mut x = 8. * k;
        let max = self.client().0 - 8. * k;
        let mut v = vec![];
        for m in &store::get().marks {
            let mut t = m.title.clone();
            if t.chars().count() > 24 { t = t.chars().take(23).collect::<String>() + "…" }
            let w = gfx::measure(f, &t) + 20. * k;
            if x + w > max { break }
            v.push((t, m.url.clone(), [x, (TABS_H + BAR_H) * k, w, 28. * k]));
            x += w + 4. * k;
        }
        v
    }
    pub(super) fn zone(&self, x: f32, y: f32) -> Zone {
        if self.ask_box().is_some() { if inside(&self.ask_btn(0), x, y) && self.tab().ask[0].labels().0.is_some() { return Zone::AskNo } if inside(&self.ask_btn(1), x, y) { return Zone::AskYes } }
        if self.full.is_some() { return Zone::None }
        if self.tour.is_some() { for (z, b) in self.tour_zones() { if inside(&b, x, y) { return z } } }
        let (k, w) = (self.dpi, self.client().0);
        if y < TABS_H * k {
            let b = (x - (w - 3. * WIN_W * k)) / (WIN_W * k);
            if b >= 0. { return [Zone::Min, Zone::Max, Zone::Close][(b as usize).min(2)] }
            if self.setup { return Zone::Strip }
            let tw = self.tab_w();
            if x < 8. * k || y < 4. * k { return Zone::Strip }
            let end = self.tabs_end();
            if x < end {
                let i = (((x - 8. * k) / tw) as usize + self.tab_first()).min(self.n() - 1);
                let d = (x - self.tab_x(i)) / k;
                return if tab_parts(tw / k, i == self.cur, true).2.is_some_and(|b| d >= b - 2. && d < b + 22.) { Zone::TabX(i) } else { Zone::Tab(i) };
            }
            return if x < end + 40. * k { Zone::NewTab } else { Zone::Strip };
        }
        if y < self.top() {
            for (i, z) in [Zone::Back, Zone::Fwd, Zone::Reload, Zone::Home].into_iter().enumerate() { if inside(&self.tool(i), x, y) { return z } }
            for (i, z) in [Zone::Shield, Zone::Exts, Zone::Downloads, Zone::Profile, Zone::Menu].into_iter().enumerate() { if inside(&self.right_tool(i), x, y) { return z } }
            if inside(&self.star_box(), x, y) { return Zone::Star }
            if inside(&self.addr_box(), x, y) { return Zone::Addr }
            if self.bar { if let Some(i) = self.marks().iter().position(|m| inside(&m.2, x, y)) { return Zone::Mark(i) } }
            return Zone::None;
        }
        if self.find.is_some() && inside(&self.find_box(), x, y) {
            return [(0, Zone::FindPrev), (1, Zone::FindNext), (2, Zone::FindX)].into_iter().find(|b| inside(&self.find_btn(b.0), x, y)).map_or(Zone::Find, |b| b.1);
        }
        Zone::None
    }
    /// Risposta a WM_NCHITTEST: bordo superiore per ridimensionare, striscia vuota per trascinare.
    pub(super) fn nc_hit(&self, x: f32, y: f32) -> u32 {
        if self.full.is_some() || self.pop.is_some() { return HTCLIENT }
        let z = self.zone(x, y);
        if y < 5. * self.dpi && !self.zoomed() && !matches!(z, Zone::Min | Zone::Max | Zone::Close) { return HTTOP }
        if z == Zone::Strip { HTCAPTION } else { HTCLIENT }
    }
    /// Clic nella cornice o in ciò che la cornice mostra sopra la pagina.
    pub(super) fn chrome_click(&mut self, x: f32, y: f32, middle: bool) {
        if self.pop.is_some() {
            if !self.pop_click(x, y) { self.close_pop(); self.land() }
            return;
        }
        if self.addr_focus && !self.sugg.is_empty() {
            let r = self.sugg_box();
            if inside(&r, x, y) {
                let i = ((y - r[1] - 6. * self.dpi) / (ROW * self.dpi)).max(0.) as usize;
                if let Some(u) = self.sugg.get(i).map(|e| e.url.clone()) { self.go(self.cur, &u) }
                return;
            }
        }
        let z = self.zone(x, y);
        if z == Zone::None { return }
        if z != Zone::Addr && z != Zone::Star && self.addr_focus { self.addr = Edit::new(&self.shown_url()); self.end_edit() }
        let finding = matches!(z, Zone::Find | Zone::FindPrev | Zone::FindNext);
        self.find_focus = finding;
        if finding { self.grab() }
        let ctrl = middle || is_down(VK_CONTROL);
        match z {
            Zone::None | Zone::Strip => {}
            Zone::Tab(i) if middle => self.close(i),
            Zone::Tab(i) => { if i != self.cur { self.switch(i) } self.drag = Drag::Tab }
            Zone::TabX(i) => self.close(i),
            Zone::NewTab => return self.run(Cmd::NewTab),
            // I pulsanti della finestra agiscono al rilascio, come quelli di Windows.
            Zone::Min | Zone::Max | Zone::Close => { self.press = Some(z); return }
            Zone::Back => self.go_hist(-1),
            Zone::Fwd => self.go_hist(1),
            Zone::Reload => if let Some(b) = self.web().filter(|_| self.tab().loading) { b.stop_load() } else { self.reload(false) },
            Zone::Home => { let u = self.home(); if ctrl { self.open_tab(&u, true); } else { self.go(self.cur, &u) } }
            Zone::Star => return self.run(Cmd::Star),
            Zone::Downloads => return self.run(Cmd::Internal("downloads")),
            Zone::Menu => return self.main_menu(),
            Zone::Shield => return self.shield_menu(),
            Zone::Exts => return self.ext_menu(),
            Zone::Profile => return self.user_menu(),
            Zone::TourNext => return self.tour_go(true),
            Zone::TourSkip => return self.tour_go(false),
            Zone::TourLook(i) => { let id = theme::LOOKS[i].id; store::edit(move |s| s.set.look = id.into()); return self.refresh() }
            Zone::Mark(i) => if let Some(m) = self.marks().get(i) { if ctrl { self.open_tab(&m.1, false); } else { self.go(self.cur, &m.1) } },
            Zone::Addr => {
                if self.addr_focus {
                    let e = self.addr_at(x);
                    self.addr.mv(e, is_down(VK_SHIFT));
                    self.drag = Drag::Addr;
                } else { self.edit_addr() }
                return;
            }
            Zone::Find => if let Some(b) = &mut self.find { b.ed.all() },
            Zone::FindPrev | Zone::FindNext => self.find_step(z == Zone::FindPrev),
            Zone::FindX => self.end_find(),
            Zone::AskYes | Zone::AskNo => {
                return self.reply(z == Zone::AskYes);
            }
        }
        self.land();
    }
    pub(super) fn chrome_up(&mut self, x: f32, y: f32) {
        let Some(z) = self.press.take() else { return };
        if self.zone(x, y) != z { return }
        let post = |m, w: u32| unsafe { _ = PostMessageW(Some(self.hwnd), m, WPARAM(w as usize), LPARAM(0)) };
        match z {
            Zone::Min => post(WM_SYSCOMMAND, SC_MINIMIZE),
            Zone::Max => post(WM_SYSCOMMAND, if self.zoomed() { SC_RESTORE } else { SC_MAXIMIZE }),
            _ => post(WM_CLOSE, 0),
        }
    }
    pub(super) fn home(&self) -> String { let h = store::get().set.home.clone(); if h.is_empty() { internal::HOME.into() } else { internal::to_url(&h) } }
    pub(super) fn edit_addr(&mut self) { self.addr_focus = true; self.find_focus = false; self.addr.all(); self.sugg.clear(); self.sugg_at = None; self.grab(); self.redraw() }
    pub(super) fn end_edit(&mut self) { self.addr_focus = false; self.sugg.clear(); self.sugg_at = None }
    pub(super) fn suggest(&mut self) { self.sugg = store::get().suggest(&self.addr.s, 7); self.sugg_at = None }
    fn sugg_box(&self) -> [f32; 4] { let (a, k) = (self.addr_box(), self.dpi); [a[0], a[1] + a[3] + 4. * k, a[2], (ROW * self.sugg.len() as f32 + 12.) * k] }
    fn ask_box(&self) -> Option<[f32; 4]> {
        let k = self.dpi;
        let t = self.tabs.get(self.cur)?.ask.first()?;
        let f = gfx::font("Segoe UI", 13. * k, 400, false);
        let l = self.ask_lines();
        let w = l.iter().map(|l| gfx::measure(f, l)).fold(0., f32::max) + 40. * k;
        let y = if self.full.is_some() { 8. * k } else { (TABS_H + BAR_H - 2.) * k };
        Some([self.addr_box()[0], y, w.max(if t.talk.is_some() { 360. } else { 280. } * k).min(self.client().0 - 170. * k), (76. + 20. * l.len() as f32 + if t.talk == Some(Talk::Prompt) { 44. } else { 0. }) * k])
    }
    /// Testo della richiesta, spezzato in righe.
    fn ask_lines(&self) -> Vec<String> {
        let Some(t) = self.tabs.get(self.cur).and_then(|t| t.ask.first()) else { return vec![] };
        let f = gfx::font("Segoe UI", 13. * self.dpi, 400, false);
        let max = (480. * self.dpi).min(self.client().0 - 210. * self.dpi).max(120.);
        let mut v = vec![];
        for p in t.text.lines() {
            let mut l = String::new();
            for w in p.split(' ') {
                let n = if l.is_empty() { w.to_string() } else { format!("{l} {w}") };
                if gfx::measure(f, &n) <= max || l.is_empty() { l = n } else { v.push(std::mem::replace(&mut l, w.into())) }
            }
            v.push(l);
        }
        if v.len() > 14 { v.truncate(13); v.push("…".into()) }
        v
    }
    fn ask_btn(&self, i: usize) -> [f32; 4] { let k = self.dpi; let b = self.ask_box().unwrap_or_default(); [b[0] + b[2] - (212. - 100. * i as f32) * k, b[1] + b[3] - 48. * k, 92. * k, 32. * k] }
    /// Ridisegna ciò che sta sopra la pagina, o lo nasconde se non c'è nulla.
    pub(super) fn layers(&mut self) {
        if self.tabs.is_empty() || unsafe { IsIconic(self.hwnd).as_bool() } { return }
        let (hwnd, k, (cw, ch)) = (self.hwnd, self.dpi, self.client());
        let mut v = vec![];
        if let Some(p) = &self.pop { v.push(p.r) }
        if self.addr_focus && !self.sugg.is_empty() { v.push(self.sugg_box()) }
        if self.find.is_some() && self.full.is_none() { v.push(self.find_box()) }
        v.extend(self.ask_box());
        if self.tour.is_some() && self.full.is_none() { v.push(self.tour_box()) }
        let mut over = std::mem::replace(&mut self.over, Layer::none());
        match v.into_iter().reduce(|a, b| { let (x, y) = (a[0].min(b[0]), a[1].min(b[1])); [x, y, (a[0] + a[2]).max(b[0] + b[2]) - x, (a[1] + a[3]).max(b[1] + b[3]) - y] }) {
            Some(r) => { let d = 14. * k; over.show(hwnd, [r[0] - d, r[1] - d, r[2] + 2. * d, r[3] + 2. * d], |c| self.popups(c)) }
            None => over.hide(),
        }
        self.over = over;
        let s = self.note.clone().unwrap_or_else(|| self.tab().status.clone());
        if s.is_empty() { return self.tip.hide() }
        let f = gfx::font("Segoe UI", 12. * k, 400, false);
        let r = [8. * k, ch - 36. * k, (gfx::measure(f, &s) + 20. * k).min(cw * 0.6), 28. * k];
        self.tip.show(hwnd, r, |c| {
            c.fill(r, 6. * k, pal().pop);
            c.stroke(r, 6. * k, 1., pal().line);
            c.clip([r[0], r[1], r[2] - 8. * k, r[3]], || c.text(f, &s, r[0] + 10. * k, r[1] + 6. * k, pal().ink));
        });
    }

    // ---------- menu ----------
    pub(super) fn close_pop(&mut self) {
        self.pop = None;
        if let Some(c) = self.ctx.take() { cancel(&c) }
    }
    pub(super) fn main_menu(&mut self) {
        let b = self.right_tool(4);
        let mut rows = vec![
            it("\u{E710}", "Nuova scheda", "Ctrl+T", Cmd::NewTab), it("\u{E8A7}", "Nuova finestra", "Ctrl+N", Cmd::Window), it("\u{E727}", "Nuova finestra privata", "Ctrl+Maiusc+N", Cmd::Private),
            Row::It { icon: "\u{E7A7}", label: "Riapri scheda chiusa".into(), key: "Ctrl+Maiusc+T", cmd: Cmd::Reopen, on: !self.closed.is_empty() }, Row::Sep,
            Row::Zoom, Row::Sep,
            it("\u{E734}", "Preferiti", "Ctrl+Maiusc+O", Cmd::Internal("bookmarks")), it("\u{E81C}", "Cronologia", "Ctrl+H", Cmd::Internal("history")), it("\u{E896}", "Download", "Ctrl+J", Cmd::Internal("downloads")), it("\u{EA86}", "Estensioni", "", Cmd::Internal("extensions")), Row::Sep,
            it("\u{E721}", "Trova nella pagina", "Ctrl+F", Cmd::Find), it("\u{E749}", "Stampa", "Ctrl+P", Cmd::Print), it("\u{E740}", "Schermo intero", "F11", Cmd::Full), it("\u{E943}", "Strumenti per sviluppatori", "F12", Cmd::Tools), Row::Sep,
            it("\u{E713}", "Impostazioni", "", Cmd::Internal("settings")), it("\u{E77B}", "Profili", "", Cmd::Internal("profiles")), it("\u{E897}", "Giro guidato", "", Cmd::Tour), it("\u{E946}", "Informazioni su RuProx", "", Cmd::Internal("about")), Row::Sep, it("\u{E8BB}", "Esci", "", Cmd::Exit),
        ];
        if update::ready() { rows.splice(0..0, [it("\u{E777}", "Riavvia per aggiornare", "", Cmd::Update), Row::Sep]); }
        self.open_pop(rows, b[0] + b[2] - POP_W * self.dpi, b[1] + b[3] + 4. * self.dpi, POP_W);
    }
    fn shield_menu(&mut self) {
        let b = self.right_tool(0);
        let site = shield::host(&self.tab().url);
        let (set, rule, total) = { let g = store::get(); (g.set.clone(), g.sites.get(&site).copied().unwrap_or_default(), g.blocked + shield::fresh()) };
        let mut rows = vec![];
        if site.is_empty() { rows.push(Row::Head(if set.ads { "Protezione attiva" } else { "Protezione spenta" }.into(), format!("{} fermati in questo profilo", internal::thousands(total)))) } else {
            let on = shield::active(&site);
            let n = shield::count(self.tab().id);
            rows.push(Row::Head(if !on { "Protezione spenta qui".into() } else if n == 1 { "1 elemento fermato qui".into() } else { format!("{} elementi fermati qui", internal::thousands(n as u64)) }, site.clone()));
            if set.ads { rows.push(Row::Switch { label: "Blocca annunci e tracciatori", on, cmd: Cmd::SiteAds(site.clone(), !on) }) }
            let js = rule.js.unwrap_or(set.js);
            rows.push(Row::Switch { label: "Permetti JavaScript", on: js, cmd: Cmd::SiteJs(site, !js) });
        }
        rows.extend([Row::Sep, it("\u{E8FD}", "Siti consentiti e bloccati", "", Cmd::Internal("rules")), it("\u{E713}", "Impostazioni di protezione", "", Cmd::Internal("settings"))]);
        self.open_pop(rows, b[0] + b[2] - 300. * self.dpi, b[1] + b[3] + 4. * self.dpi, 300.);
    }
    fn ext_menu(&mut self) {
        let b = self.right_tool(1);
        let mut rows = vec![];
        if self.private { rows.push(Row::Head("Finestra privata".into(), "Qui le estensioni sono spente".into())) } else {
            let l = ext::list();
            if l.is_empty() { rows.push(Row::Head("Nessuna estensione".into(), "Le aggiungi dal Chrome Web Store".into())) }
            rows.extend(l.into_iter().take(16).map(|e| Row::Ext { icon: e.icon.and_then(|p| engine::picture(&p)).map(Icon::new), cmd: Cmd::Ext(e.name.clone(), e.popup, e.options), label: e.name }));
            rows.extend([Row::Sep, it("\u{E719}", "Apri il Chrome Web Store", "", Cmd::Go(ext::STORE.into())), it("\u{E713}", "Gestisci estensioni", "", Cmd::Internal("extensions"))]);
        }
        self.open_pop(rows, b[0] + b[2] - 300. * self.dpi, b[1] + b[3] + 4. * self.dpi, 300.);
    }
    fn user_menu(&mut self) {
        let b = self.right_tool(3);
        self.me = profiles::current();
        let mut rows: Vec<Row> = profiles::list().into_iter().map(|p| { let mine = p.id == self.me.id; Row::User(p, mine) }).collect();
        rows.extend([Row::Sep, it("\u{E8FA}", "Aggiungi profilo", "", Cmd::AddUser), it("\u{E77B}", "Gestisci profili", "", Cmd::Internal("profiles"))]);
        self.open_pop(rows, b[0] + b[2] - 260. * self.dpi, b[1] + b[3] + 4. * self.dpi, 260.);
    }

    // ---------- giro guidato ----------
    /// Ciò che il passo indica nella cornice.
    fn tour_at(&self) -> [f32; 4] {
        let k = self.dpi;
        match self.tour.unwrap_or(0) { 0 => [8. * k, 6. * k, self.tabs_end() - 8. * k + 40. * k, 34. * k], 1 => self.addr_box(), 2 => self.right_tool(0), 3 => self.right_tool(3), _ => self.right_tool(4) }
    }
    fn tour_text(&self) -> Vec<String> {
        let f = gfx::font("Segoe UI", 13.5 * self.dpi, 400, false);
        let mut v = vec![String::new()];
        for w in TOUR[self.tour.unwrap_or(0)].1.split(' ') {
            let l = v.last_mut().unwrap();
            let t = if l.is_empty() { w.to_string() } else { format!("{l} {w}") };
            if gfx::measure(f, &t) <= 312. * self.dpi { *l = t } else { v.push(w.into()) }
        }
        v
    }
    fn tour_box(&self) -> [f32; 4] {
        let (k, t) = (self.dpi, self.tour_at());
        let h = 20. + 32. + 20. * self.tour_text().len() as f32 + if self.tour == Some(4) { 60. } else { 0. } + 20. + 36. + 16.;
        let x = (t[0] + t[2] / 2. - 180. * k).min(self.client().0 - 376. * k).max(16. * k);
        [x.round(), (t[1] + t[3] + 12. * k).round(), 360. * k, h * k]
    }
    fn tour_zones(&self) -> Vec<(Zone, [f32; 4])> {
        let (k, b) = (self.dpi, self.tour_box());
        let y = b[1] + b[3] - 52. * k;
        let mut v = vec![(Zone::TourNext, [b[0] + b[2] - 116. * k, y, 100. * k, 36. * k]), (Zone::TourSkip, [b[0] + b[2] - 208. * k, y, 84. * k, 36. * k])];
        if self.tour == Some(4) { v.extend((0..theme::LOOKS.len()).map(|i| (Zone::TourLook(i), [b[0] + (24. + 52. * i as f32) * k, y - 64. * k, 44. * k, 44. * k]))) }
        v
    }
    pub(super) fn tour_start(&mut self) { self.close_pop(); self.end_edit(); self.tour = Some(0); self.grab(); self.redraw() }
    fn tour_go(&mut self, on: bool) {
        self.tour = self.tour.map(|t| t + 1).filter(|&t| on && t < TOUR.len());
        if self.tour.is_none() { if self.tab().url == internal::HOME { self.edit_addr() } else { self.land() } }
        self.redraw();
    }
    pub(super) fn tour_key(&mut self, k: VIRTUAL_KEY) -> bool {
        match k { VK_RETURN | VK_RIGHT | VK_SPACE => self.tour_go(true), VK_LEFT => { self.tour = self.tour.map(|t| t.saturating_sub(1)); self.redraw() } VK_ESCAPE => self.tour_go(false), _ => return false }
        true
    }
    fn draw_tour(&self, c: &Canvas) {
        let (Some(n), k, p) = (self.tour, self.dpi, pal()) else { return };
        let b = self.tour_box();
        self.panel(c, b, 14. * k);
        let (x, mut y) = (b[0] + 24. * k, b[1] + 20. * k);
        c.text(gfx::font("Segoe UI", 17. * k, 600, false), TOUR[n].0, x, y - 2. * k, p.ink);
        y += 32. * k;
        let f = gfx::font("Segoe UI", 13.5 * k, 400, false);
        for l in self.tour_text() { c.text(f, &l, x, y, p.dim); y += 20. * k }
        let hot = self.zone(self.mouse.0, self.mouse.1);
        for (z, r) in self.tour_zones() {
            let (s, w) = match z {
                Zone::TourLook(i) => {
                    let l = &theme::LOOKS[i];
                    let l = if store::dark() { &l.dark } else { &l.light };
                    c.fill(r, 10. * k, Color::hex(l.strip));
                    c.fill([r[0] + 5. * k, r[1] + 14. * k, r[2] - 10. * k, r[3] - 19. * k], 5. * k, Color::hex(l.page));
                    c.fill([r[0] + 5. * k, r[1] + 7. * k, 18. * k, 3. * k], 1.5 * k, Color::hex(l.acc));
                    let on = std::ptr::eq(l, theme::colors());
                    c.stroke(r, 10. * k, if on { 2. * k } else { 1. }, if on { p.acc } else if hot == z { p.dim } else { p.line });
                    continue;
                }
                Zone::TourNext => (if n + 1 == TOUR.len() { "Fine" } else { "Avanti" }, true),
                _ => ("Salta", false),
            };
            if !w && n + 1 == TOUR.len() { continue }
            if w || hot == z { c.fill(r, 8. * k, if !w { p.raised } else if hot == z { p.acc.alpha(0.88) } else { p.acc }) }
            c.text(f, s, (r[0] + (r[2] - gfx::measure(f, s)) / 2.).round(), r[1] + 8. * k, if w { p.on } else { p.dim });
        }
        for i in 0..TOUR.len() { c.fill([x + 12. * k * i as f32, b[1] + b[3] - 37. * k, 6. * k, 6. * k], 3. * k, if i == n { p.acc } else { p.line }) }
    }
    fn open_pop(&mut self, rows: Vec<Row>, x: f32, y: f32, w: f32) {
        let (k, (cw, ch)) = (self.dpi, self.client());
        let h = (12. + rows.iter().map(Row::h).sum::<f32>()) * k;
        let w = w * k;
        self.pop = Some(Pop { rows, r: [x.min(cw - w - 4. * k).max(4. * k), y.min(ch - h - 4. * k).max(4. * k), w, h], hot: None, w });
        // Con il fuoco qui, le frecce scorrono il menu e un clic sulla pagina lo chiude.
        self.grab();
        self.redraw();
    }
    pub(super) fn context(&mut self, x: f32, y: f32) {
        self.close_pop();
        match self.zone(x, y) {
            Zone::Tab(i) | Zone::TabX(i) => {
                let id = self.tabs[i].id;
                let mute = self.tabs[i].browser.as_ref().and_then(|b| b.host()).is_some_and(|h| h.is_audio_muted() != 0);
                let rows = vec![it("\u{E710}", "Nuova scheda", "", Cmd::NewTab), it("\u{E8C8}", "Duplica", "", Cmd::Duplicate(id)), it(if mute { "\u{E767}" } else { "\u{E74F}" }, if mute { "Riattiva l'audio" } else { "Disattiva l'audio" }, "", Cmd::Mute(id)), Row::Sep,
                    it("\u{E711}", "Chiudi", "Ctrl+W", Cmd::CloseTab(id)), Row::It { icon: "", label: "Chiudi le altre schede".into(), key: "", cmd: Cmd::CloseOthers(id), on: self.n() > 1 },
                    Row::It { icon: "\u{E7A7}", label: "Riapri scheda chiusa".into(), key: "", cmd: Cmd::Reopen, on: !self.closed.is_empty() }];
                self.open_pop(rows, x, y, 260.)
            }
            Zone::Addr => {
                if !self.addr_focus { self.edit_addr() }
                self.open_pop(vec![it("\u{E8C6}", "Taglia", "Ctrl+X", Cmd::Cut), it("\u{E8C8}", "Copia", "Ctrl+C", Cmd::Copy), it("\u{E77F}", "Incolla", "Ctrl+V", Cmd::Paste), it("\u{E72A}", "Incolla e vai", "", Cmd::PasteGo), it("", "Seleziona tutto", "Ctrl+A", Cmd::All)], x, y, 240.)
            }
            _ => {}
        }
    }
    /// Menu del tasto destro sulla pagina.
    pub(super) fn page_menu(&mut self, c: engine::Ctx) {
        self.close_pop();
        self.end_edit();
        let mut rows = vec![];
        for w in &c.words { rows.push(it("\u{E8D2}", w, "", Cmd::Spell(w.clone()))) }
        if !rows.is_empty() { rows.push(Row::Sep) }
        if !c.link.is_empty() {
            rows.extend([it("\u{E8A7}", "Apri in una nuova scheda", "", Cmd::Open(c.link.clone())), it("\u{E727}", "Apri in una finestra privata", "", Cmd::OpenPrivate(c.link.clone())), it("\u{E896}", "Salva il file del link", "", Cmd::Save(c.link.clone())), it("\u{E71B}", "Copia indirizzo del link", "", Cmd::CopyText(c.link.clone())), Row::Sep]);
        }
        if c.image && !c.src.is_empty() {
            rows.extend([it("\u{E8B9}", "Apri immagine in una nuova scheda", "", Cmd::Open(c.src.clone())), it("\u{E896}", "Salva immagine", "", Cmd::Save(c.src.clone())), it("\u{E71B}", "Copia indirizzo dell'immagine", "", Cmd::CopyText(c.src.clone())), Row::Sep]);
        }
        let has = !c.sel.trim().is_empty();
        if c.edit {
            rows.extend([Row::It { icon: "\u{E8C6}", label: "Taglia".into(), key: "Ctrl+X", cmd: Cmd::Cut, on: has }, Row::It { icon: "\u{E8C8}", label: "Copia".into(), key: "Ctrl+C", cmd: Cmd::Copy, on: has }, it("\u{E77F}", "Incolla", "Ctrl+V", Cmd::Paste), it("", "Seleziona tutto", "Ctrl+A", Cmd::All), Row::Sep]);
        } else if has {
            let short: String = c.sel.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(24).collect();
            let q = store::search_url() + &url::form_urlencoded::byte_serialize(c.sel.trim().as_bytes()).collect::<String>();
            rows.extend([it("\u{E8C8}", "Copia", "Ctrl+C", Cmd::Copy), it("\u{E721}", &format!("Cerca «{short}»"), "", Cmd::Open(q)), Row::Sep]);
        }
        if rows.is_empty() {
            let t = self.tab();
            rows.extend([Row::It { icon: "\u{E72B}", label: "Indietro".into(), key: "Alt+←", cmd: Cmd::Back, on: t.back }, Row::It { icon: "\u{E72A}", label: "Avanti".into(), key: "Alt+→", cmd: Cmd::Fwd, on: t.fwd }, it("\u{E72C}", "Ricarica", "F5", Cmd::Reload), Row::Sep,
                it("\u{E734}", "Aggiungi o togli dai preferiti", "Ctrl+D", Cmd::Star), it("\u{E749}", "Stampa", "Ctrl+P", Cmd::Print), it("\u{E943}", "Sorgente della pagina", "Ctrl+U", Cmd::Source)]);
        }
        rows.push(it("\u{E9D9}", "Ispeziona", "", Cmd::Inspect(c.x, c.y)));
        let (x, y) = (c.x as f32 * self.dpi, c.y as f32 * self.dpi + self.top());
        self.open_pop(rows, x, y, 300.);
        self.ctx = Some(c);
    }
    fn pop_row(&self, x: f32, y: f32) -> Option<usize> {
        let p = self.pop.as_ref()?;
        if x < p.r[0] || x > p.r[0] + p.w { return None }
        let mut t = p.r[1] + 6. * self.dpi;
        for (i, r) in p.rows.iter().enumerate() {
            let h = r.h() * self.dpi;
            if y >= t && y < t + h { return Some(i) }
            t += h;
        }
        None
    }
    pub(super) fn pop_move(&mut self, x: f32, y: f32) -> bool {
        let h = self.pop_row(x, y);
        let Some(p) = &mut self.pop else { return false };
        if p.hot != h || matches!(h.map(|i| &p.rows[i]), Some(Row::Zoom)) { p.hot = h; self.layers() }
        true
    }
    pub(super) fn pop_key(&mut self, k: VIRTUAL_KEY) -> bool {
        let Some(p) = &mut self.pop else { return false };
        let n = p.rows.len();
        let ok = |r: &Row| matches!(r, Row::It { on: true, .. } | Row::Switch { .. } | Row::User(..) | Row::Ext { .. });
        match k {
            VK_DOWN | VK_UP => { let mut i = p.hot.unwrap_or(if k == VK_DOWN { n - 1 } else { 0 }); for _ in 0..n { i = if k == VK_DOWN { (i + 1) % n } else { (i + n - 1) % n }; if ok(&p.rows[i]) { p.hot = Some(i); break } } }
            VK_RETURN => { let c = p.hot.and_then(|i| match &p.rows[i] { Row::It { cmd, on: true, .. } | Row::Switch { cmd, .. } | Row::Ext { cmd, .. } => Some(cmd.clone()), Row::User(p, _) => Some(Cmd::User(p.id.clone())), _ => None }); self.act(c) }
            _ => { self.close_pop(); self.land() }
        }
        self.redraw();
        true
    }
    /// Chiude il menu ed esegue la voce scelta, con il fuoco già tornato dov'era.
    fn act(&mut self, c: Option<Cmd>) {
        self.pop = None;
        self.land();
        if let Some(c) = c { self.run(c) }
        if let Some(c) = self.ctx.take() { cancel(&c) }
    }
    fn pop_click(&mut self, x: f32, y: f32) -> bool {
        let Some(i) = self.pop_row(x, y) else { return false };
        let p = self.pop.as_ref().unwrap();
        let c = match &p.rows[i] {
            Row::It { cmd, on: true, .. } | Row::Switch { cmd, .. } | Row::Ext { cmd, .. } => cmd.clone(),
            Row::User(p, _) => Cmd::User(p.id.clone()),
            Row::Zoom => { let d = (p.r[0] + p.w - x) / self.dpi; self.run(Cmd::Zoom(if d < 46. { 1 } else if d < 96. { 0 } else if d < 136. { -1 } else { return true })); return true }
            _ => return true,
        };
        self.act(Some(c));
        true
    }
    fn by(&self, id: usize) -> Option<usize> { self.tabs.iter().position(|t| t.id == id) }
    pub(super) fn run(&mut self, c: Cmd) {
        let i = self.cur;
        let frame = |a: &App| a.web().and_then(|b| b.focused_frame().or_else(|| b.main_frame()));
        let host = self.web().and_then(|b| b.host());
        match c {
            Cmd::NewTab => { self.open_tab(internal::HOME, true); }
            Cmd::Window | Cmd::Private => window(vec![], c == Cmd::Private, false),
            Cmd::Update => { update::restart(); return self.act(Some(Cmd::Exit)) }
            Cmd::Tour => return self.tour_start(),
            Cmd::User(id) => if id != self.me.id { profiles::open(&id) },
            Cmd::AddUser => profiles::open(&profiles::add()),
            Cmd::SiteAds(h, on) => { store::edit(move |s| s.allow(&h, !on)); self.refresh(); self.reload(false) }
            Cmd::SiteJs(h, on) => { store::edit(move |s| s.site(&h, |x| x.js = Some(on))); self.refresh(); self.reload(false) }
            Cmd::OpenPrivate(u) => window(vec![u], true, false),
            Cmd::Reopen => if let Some(u) = self.closed.pop() { self.open_tab(&u, true); },
            Cmd::Internal(p) => {
                let u = format!("ruprox://{p}/");
                match self.tabs.iter().position(|t| t.url == u) { Some(j) => { self.switch(j); self.reload(false) } None => if self.tabs[i].url == internal::HOME { self.go(i, &u) } else { self.open_tab(&u, true); } }
            }
            Cmd::Zoom(d) => self.set_zoom(d),
            Cmd::Full => self.toggle_full(),
            Cmd::Find => { let mut b = self.find.take().unwrap_or_default(); b.ed.all(); self.find = Some(b); self.end_edit(); self.find_focus = true; self.grab(); self.find_run() }
            Cmd::Exit => for w in wins() { if let Ok(a) = w.try_borrow() { unsafe { _ = PostMessageW(Some(a.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) } } else { unsafe { _ = PostMessageW(Some(self.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) } } },
            Cmd::Back => self.go_hist(-1),
            Cmd::Fwd => self.go_hist(1),
            Cmd::Reload => self.reload(false),
            Cmd::Open(u) => { self.open_tab(&u, false); }
            Cmd::Go(u) => if self.tabs[i].url == internal::HOME { self.go(i, &u) } else { self.open_tab(&u, true); },
            Cmd::Ext(name, popup, options) => {
                if popup.is_empty() { if options.is_empty() { self.say(&format!("{name} lavora da sola sulle pagine")) } else { self.open_tab(&options, true); } }
                else {
                    let b = self.right_tool(1);
                    let mut p = POINT { x: (b[0] + b[2]) as i32, y: (b[1] + b[3] + 4. * self.dpi) as i32 };
                    unsafe { _ = ClientToScreen(self.hwnd, &mut p) }
                    ext::open(self.hwnd, self.tab().id, &popup, p.x, p.y, self.dpi);
                }
            }
            Cmd::CopyText(s) => clip_set(&s),
            Cmd::CloseTab(id) => if let Some(j) = self.by(id) { self.close(j) },
            Cmd::CloseOthers(id) => for j in (0..self.n()).rev() { if self.tabs[j].id != id { self.close(j) } },
            Cmd::Duplicate(id) => if let Some(j) = self.by(id) { let u = self.tabs[j].url.clone(); self.open_tab(&u, true); },
            Cmd::Mute(id) => if let Some(h) = self.by(id).and_then(|j| self.tabs[j].browser.as_ref()?.host()) { h.set_audio_muted((h.is_audio_muted() == 0) as i32) },
            Cmd::Star => {
                let t = self.tab();
                if !t.url.starts_with("http") { return }
                let (u, n) = (t.url.clone(), t.title.clone());
                { let (u, n) = (u.clone(), n); store::edit(move |s| s.mark(&u, &n)); }
                save_soon();
                let on = store::get().marked(&u);
                self.say(if on { "Aggiunta ai preferiti" } else { "Tolta dai preferiti" });
            }
            Cmd::Save(u) => if let Some(h) = host { h.start_download(Some(&engine::cs(&u))) },
            Cmd::Print => if let Some(h) = host { h.print() },
            Cmd::Source => { let u = format!("view-source:{}", self.tab().url); self.open_tab(&u, true); }
            Cmd::Tools | Cmd::Inspect(..) => if let Some(h) = host {
                let at = if let Cmd::Inspect(x, y) = c { Some(cef::Point { x, y }) } else { None };
                if at.is_none() && h.has_dev_tools() != 0 { h.close_dev_tools() } else { h.show_dev_tools(Some(&cef::WindowInfo::default().set_as_popup(Default::default(), "Strumenti per sviluppatori")), None, None, at.as_ref()) }
            },
            Cmd::Spell(w) => if let Some(h) = host { h.replace_misspelling(Some(&engine::cs(&w))) },
            Cmd::Copy | Cmd::Cut if self.addr_focus => { clip_set(self.addr.selected()); if c == Cmd::Cut { self.addr.insert(""); self.suggest() } }
            Cmd::Paste if self.addr_focus => { self.addr.insert(clip_get().replace(['\r', '\n'], " ").trim()); self.suggest() }
            Cmd::PasteGo => { let u = internal::to_url(&clip_get().replace(['\r', '\n'], " ")); self.go(i, &u) }
            Cmd::All if self.addr_focus => self.addr.all(),
            Cmd::Copy => if let Some(f) = frame(self) { f.copy() },
            Cmd::Cut => if let Some(f) = frame(self) { f.cut() },
            Cmd::Paste => if let Some(f) = frame(self) { f.paste() },
            Cmd::All => if let Some(f) = frame(self) { f.select_all() },
        }
        self.redraw();
    }
    /// Azioni delle pagine interne, `ruprox://do/...`: il motore le lascia passare solo da lì.
    pub(super) fn internal_do(&mut self, i: usize, url: &str) {
        let Ok(u) = url::Url::parse(url) else { return };
        let q: std::collections::HashMap<String, String> = u.query_pairs().into_owned().collect();
        let g = |k: &str| q.get(k).cloned().unwrap_or_default();
        match u.path().trim_matches('/') {
            "set" => {
                let (k, v) = (g("k"), g("v"));
                store::edit(move |s| {
                    let (s, on, v) = (&mut s.set, v == "1", v.clone());
                    match k.as_str() {
                        "theme" => s.theme = v,
                        "look" => s.look = v,
                        "ads" => s.ads = on,
                        "cookies" => s.cookies = on,
                        "updates" => s.updates = on,
                        "engine" => s.engine = v,
                        "startup" => s.startup = v,
                        "home" => s.home = v.trim().into(),
                        "keep" => s.keep = on,
                        "history" => s.history = on,
                        "js" => s.js = on,
                        "bar" => s.bar = on,
                        "zoom" => s.zoom = v.parse().unwrap_or(100),
                        _ => {}
                    }
                });
            }
            "clear" => match g("w").as_str() { "history" => { store::edit(|s| s.history.clear()); store::forget_icons() } "downloads" => store::edit(|s| s.downloads.clear()), "sites" => { engine::clear_sites(); self.say("Cookie e dati dei siti cancellati") } _ => {} },
            "forget" => { let (t, x) = (g("t").parse::<u64>().unwrap_or(0), g("u")); store::edit(move |s| s.history.retain(|e| e.t != t || e.url != x)) }
            "unmark" => { let x = g("u"); store::edit(move |s| s.marks.retain(|m| m.url != x)) }
            "allow" | "ban" => {
                let Some(d) = shield::domain(&g("d")) else { return self.go(i, "ruprox://rules/?errore=1") };
                let ban = u.path().contains("ban");
                store::edit(move |s| if ban { s.banned.insert(d.clone()); } else { s.allow(&d, true) });
            }
            "unallow" => { let d = g("d"); store::edit(move |s| s.allow(&d, false)) }
            "unban" => { let d = g("d"); store::edit(move |s| { s.banned.remove(&d); }) }
            "store" => return self.run(Cmd::Go(ext::STORE.into())),
            "manage" => return self.run(Cmd::Go(ext::MANAGE.into())),
            "options" => { if let Some(e) = ext::list().into_iter().find(|e| e.id == g("id") && !e.options.is_empty()) { self.open_tab(&e.options, true); } return }
            "unrule" => { let h = g("h"); store::edit(move |s| { s.sites.remove(&h); }) }
            "accept" => profiles::accept_terms(),
            "profile" => { profiles::update(&g("id"), Some(&g("n")), g("c").parse().ok()); for w in wins() { if let Ok(mut a) = w.try_borrow_mut() { a.me = profiles::current() } } self.me = profiles::current() }
            "finish" if self.setup && profiles::terms_ok() => {
                store::edit(|s| s.set.setup = true);
                self.setup = false;
                let mut urls = std::mem::take(&mut self.pending).into_iter();
                let first = urls.next().unwrap_or(internal::HOME.into());
                // In una scheda nuova: «indietro» non deve riportare alla configurazione.
                self.open_tab(&first, true);
                for u in urls { self.open_tab(&u, false); }
                self.close(i);
                self.refresh();
                return if g("tour") == "1" { self.tour_start() } else if first == internal::HOME { self.edit_addr() };
            }
            "tour" => return self.tour_start(),
            "check" => { update::check(); return self.go(i, "ruprox://updates/?attendi=1") }
            "restart" => { update::restart(); return self.act(Some(Cmd::Exit)) }
            "default" => return update::default_browser(),
            "open" => return profiles::open(&g("id")),
            "new" => profiles::open(&profiles::add()),
            "drop" => return match profiles::remove(&g("id")) { Ok(()) => self.go(i, "ruprox://profiles/"), Err(e) => { let u = format!("ruprox://profiles/?errore={}", url::form_urlencoded::byte_serialize(e.as_bytes()).collect::<String>()); self.go(i, &u) } },
            "stop" => engine::cancel_download(g("i").parse().unwrap_or(0)),
            // Si mostra il file nella cartella, non lo si esegue mai.
            "show" => { use std::os::windows::process::CommandExt; if let Some(p) = g("i").parse::<usize>().ok().and_then(|i| store::get().downloads.get(i).cloned()) { _ = std::process::Command::new("explorer.exe").raw_arg(format!("/select,\"{}\"", p.title)).spawn(); } return }
            _ => return,
        }
        self.refresh();
        // La pagina interna si ridisegna, o passa a quella indicata.
        let go = g("go");
        if !go.is_empty() { return self.go(i, &format!("ruprox://{go}")) }
        if let Some(b) = &self.tabs[i].browser { b.reload() }
    }
    /// Applica ovunque le impostazioni appena cambiate.
    fn refresh(&mut self) {
        save_soon();
        store::apply();
        engine::theme();
        shield::reset();
        if self.setup { shield::sync() } else { shield::start() }
        frame_theme(self.hwnd);
        self.bar = store::get().set.bar;
        self.site_themes();
        self.fit();
        // Le altre finestre rileggono le impostazioni appena sono libere.
        for w in wins() { if let Ok(mut a) = w.try_borrow_mut() { a.bar = self.bar; frame_theme(a.hwnd); a.site_themes(); a.fit() } }
        if self.tour.is_some() && self.tab().url.starts_with("ruprox://") { if let Some(b) = self.web() { b.reload() } }
    }

    // ---------- trova ----------
    /// Cerca appena la digitazione si ferma: ricerche troppo ravvicinate si annullano a vicenda.
    pub(super) fn find_run(&mut self) { unsafe { SetTimer(Some(self.hwnd), T_FIND, 120, None); } }
    pub(super) fn find_now(&mut self) {
        let (Some(b), Some(h)) = (&mut self.find, self.tabs[self.cur].browser.as_ref().and_then(|b| b.host())) else { return };
        if b.ed.s.is_empty() { (b.count, b.at) = (0, 0); h.stop_finding(1) } else { b.first = false; h.find(Some(&engine::cs(&b.ed.s)), 1, 0, 0) }
    }
    pub(super) fn find_step(&mut self, back: bool) {
        if let (Some(b), Some(h)) = (&self.find, self.web().and_then(|b| b.host())) { if !b.ed.s.is_empty() { h.find(Some(&engine::cs(&b.ed.s)), !back as i32, 0, 1) } }
    }
    pub(super) fn end_find(&mut self) {
        self.find = None;
        self.find_focus = false;
        if let Some(h) = self.web().and_then(|b| b.host()) { h.stop_finding(0) }
        self.land();
        self.redraw();
    }
    pub(super) fn find_key(&mut self, k: VIRTUAL_KEY, c: bool, s: bool) -> bool {
        let Some(b) = &mut self.find else { self.find_focus = false; return false };
        match k {
            VK_ESCAPE => { self.end_find(); return true }
            VK_RETURN => { self.skip_char = true; self.find_step(s); return true }
            VK_C if c => { clip_set(b.ed.selected()); return true }
            VK_V if c => b.ed.insert(clip_get().replace(['\r', '\n'], " ").trim()),
            _ => {
                let old = b.ed.s.clone();
                if !b.ed.key(k.0, c, s) { return false }
                if b.ed.s == old { return true }
            }
        }
        self.find_run();
        true
    }

    // ---------- disegno ----------
    fn glyph(&self, c: &Canvas, r: [f32; 4], g: &str, size: f32, col: Color) {
        let f = gfx::font("Segoe MDL2 Assets", size * self.dpi, 400, false);
        let w = gfx::measure(f, g);
        c.text(f, g, (r[0] + (r[2] - w) / 2.).round(), (r[1] + (r[3] - size * self.dpi) / 2.).round(), col);
    }
    fn face(&self, c: &Canvas, r: [f32; 4], u: &profiles::Profile) {
        c.fill(r, r[2] / 2., Color::hex(theme::face(u.color)));
        let (s, f) = (u.name.chars().next().unwrap_or('?').to_uppercase().to_string(), gfx::font("Segoe UI", r[2] * 0.52, 600, false));
        c.text(f, &s, r[0] + (r[2] - gfx::measure(f, &s)) / 2., r[1] + r[3] * 0.15, Color::hex(0xffffff));
    }
    fn button(&self, c: &Canvas, r: [f32; 4], z: Zone, g: &str, on: bool) {
        let p = pal();
        if on && self.pop.is_none() && self.zone(self.mouse.0, self.mouse.1) == z { c.fill(r, 8. * self.dpi, p.raised) }
        self.glyph(c, r, g, 14., if on { p.ink } else { p.off });
    }
    pub(super) fn chrome(&self, c: &Canvas, w: f32) {
        let (k, p) = (self.dpi, pal());
        let hot = if self.pop.is_some() { Zone::None } else { self.zone(self.mouse.0, self.mouse.1) };
        c.fill([0., 0., w, TABS_H * k], 0., p.strip);
        c.fill([0., TABS_H * k, w, self.top() - TABS_H * k], 0., p.bar);
        let f = gfx::font("Segoe UI", 12.5 * k, 400, false);
        for (i, (z, g)) in [(Zone::Min, "\u{E921}"), (Zone::Max, if self.zoomed() { "\u{E923}" } else { "\u{E922}" }), (Zone::Close, "\u{E8BB}")].into_iter().enumerate() {
            let r = [w - (3 - i) as f32 * WIN_W * k, 0., WIN_W * k, 32. * k];
            let over = hot == z;
            if over { c.fill(r, 0., if z == Zone::Close { Color::hex(0xc42b1c) } else { p.ink.alpha(0.1) }) }
            self.glyph(c, r, g, 10., if over && z == Zone::Close { Color::hex(0xffffff) } else { p.ink });
        }
        if self.setup { c.text(f, "Configurazione di RuProx", 16. * k, 12. * k, p.dim); return }
        let (tw, first) = (self.tab_w(), self.tab_first());
        let (lo, room) = (8. * k, self.tabs_end() - 8. * k);
        for (i, t) in self.tabs.iter().enumerate().skip(first).take(self.tab_seen()) {
            let x = self.tab_x(i);
            let (on, over) = (i == self.cur, matches!(hot, Zone::Tab(j) | Zone::TabX(j) if j == i));
            let r = [x, 6. * k, tw, 34. * k];
            if on {
                c.fill(r, 8. * k, p.bar);
                c.fill([x, 24. * k, tw, 16. * k], 0., p.bar);
                // La firma: un filo verde sotto la scheda attiva, che si riempie durante il caricamento.
                let m = if tw < 64. * k { 6. * k } else { 12. * k };
                let (fx, fw) = (x + m, (tw - 2. * m).max(0.));
                let done = if t.loading { c.fill([fx, 37. * k, fw, 2. * k], 1. * k, p.acc.alpha(0.22)); t.progress.clamp(0.08, 1.) } else { 1. };
                c.fill([fx, 37. * k, fw * done, 2. * k], 1. * k, p.acc);
            } else if over { c.fill([x + 2. * k, 8. * k, tw - 4. * k, 28. * k], 6. * k, p.bar.alpha(0.55)) }
            else if i + 1 != self.cur && i + 1 < self.n() { c.fill([x + tw - 1., 14. * k, 1., 16. * k], 0., p.dim.alpha(0.3)) }
            let (icon, text, close) = tab_parts(tw / k, on, over);
            if let Some(d) = icon {
                let ib = [x + d * k, 15. * k, 16. * k, 16. * k];
                match &t.icon { Some(ic) => ic.draw(c, ib), None => self.glyph(c, ib, if t.url.starts_with("ruprox://") { "\u{E737}" } else { "\u{E774}" }, 13., p.dim) }
            }
            if text > 0. {
                // Un ritaglio solo: il testo resta nella scheda e la scheda nella striscia.
                let (l, r) = ((x + 36. * k).max(lo), (x + (36. + text) * k).min(lo + room));
                if r > l { c.clip([l, 0., r - l, TABS_H * k], || c.text(f, &t.title, x + 36. * k, 14. * k, if on { p.ink } else { p.dim })) }
            }
            if let Some(d) = close {
                let b = [x + d * k, 13. * k, 20. * k, 20. * k];
                if hot == Zone::TabX(i) { c.fill(b, 5. * k, p.raised) }
                self.glyph(c, b, "\u{E711}", 9., p.dim);
            }
        }
        // Altre schede fuori vista: un segno sul lato da cui continuano.
        if first > 0 { c.fill([2. * k, 14. * k, 3. * k, 16. * k], 1.5 * k, p.acc) }
        let nx = self.tabs_end();
        if first + self.tab_seen() < self.n() { c.fill([nx, 14. * k, 3. * k, 16. * k], 1.5 * k, p.acc) }
        self.button(c, [nx + 4. * k, 7. * k, 30. * k, 30. * k], Zone::NewTab, "\u{E710}", true);
        if self.private { let s = "Finestra privata"; let q = gfx::measure(f, s); let x = w - 3. * WIN_W * k - q - 12. * k; if x > nx + 44. * k { c.text(f, s, x, 13. * k, p.dim) } }
        let t = &self.tabs[self.cur];
        self.button(c, self.tool(0), Zone::Back, "\u{E72B}", t.back);
        self.button(c, self.tool(1), Zone::Fwd, "\u{E72A}", t.fwd);
        self.button(c, self.tool(2), Zone::Reload, if t.loading { "\u{E711}" } else { "\u{E72C}" }, true);
        self.button(c, self.tool(3), Zone::Home, "\u{E80F}", true);
        // Lo scudo dice quanto è stato fermato in questa pagina.
        let site = shield::host(&t.url);
        let (sr, on) = (self.right_tool(0), if site.is_empty() { store::get().set.ads } else { shield::active(&site) });
        if hot == Zone::Shield { c.fill(sr, 8. * k, p.raised) }
        self.glyph(c, sr, "\u{EA18}", 16., if on { p.acc } else { p.off });
        let n = shield::count(t.id);
        if on && n > 0 {
            let (s, fb) = (if n > 99 { "99+".into() } else { n.to_string() }, gfx::font("Segoe UI", 9.5 * k, 600, false));
            let bw = (gfx::measure(fb, &s) + 7. * k).max(14. * k);
            let b = [sr[0] + sr[2] - bw + 1. * k, sr[1] + sr[3] - 14. * k, bw, 14. * k];
            c.fill([b[0] - 1.5 * k, b[1] - 1.5 * k, b[2] + 3. * k, b[3] + 3. * k], 8.5 * k, p.bar);
            c.fill(b, 7. * k, p.acc);
            c.text(fb, &s, b[0] + (bw - gfx::measure(fb, &s)) / 2., b[1] + 0.5 * k, p.on);
        }
        let ur = self.right_tool(3);
        if hot == Zone::Profile { c.fill(ur, 8. * k, p.raised) }
        self.face(c, [ur[0] + 5. * k, ur[1] + 5. * k, 22. * k, 22. * k], &self.me);
        self.button(c, self.right_tool(1), Zone::Exts, "\u{EA86}", true);
        self.button(c, self.right_tool(2), Zone::Downloads, "\u{E896}", true);
        // Lo stesso filo delle schede segue i download in corso.
        let live = engine::LIVE.lock().unwrap().clone();
        if !live.is_empty() {
            let (got, total) = live.iter().filter(|l| l.total > 0).fold((0, 0), |a, l| (a.0 + l.got, a.1 + l.total));
            let r = self.right_tool(2);
            c.fill([r[0] + 6. * k, r[1] + r[3] - 4. * k, 20. * k, 2. * k], 1. * k, p.acc.alpha(0.22));
            c.fill([r[0] + 6. * k, r[1] + r[3] - 4. * k, 20. * k * if total > 0 { got as f32 / total as f32 } else { 1. }, 2. * k], 1. * k, p.acc);
        }
        self.button(c, self.right_tool(4), Zone::Menu, "\u{E712}", true);
        if update::DOT.load(std::sync::atomic::Ordering::Relaxed) { let r = self.right_tool(4); c.fill([r[0] + r[2] - 11. * k, r[1] + 5. * k, 7. * k, 7. * k], 3.5 * k, p.acc) }
        let r = self.addr_box();
        c.fill(r, 8. * k, p.field);
        if self.addr_focus { c.stroke(r, 8. * k, 2. * k, p.acc) } else if hot == Zone::Addr { c.stroke(r, 8. * k, 1. * k, p.line) }
        let lock = if self.addr_focus || t.url.starts_with("ruprox://") { "\u{E721}" } else if t.url.starts_with("https:") { "\u{E72E}" } else { "\u{E7BA}" };
        self.glyph(c, [r[0] + 6. * k, r[1], 24. * k, r[3]], lock, 12., p.dim);
        let fa = gfx::font("Segoe UI", 14. * k, 400, false);
        let (x, y, iw) = (r[0] + 36. * k, r[1] + 6. * k, r[2] - 76. * k);
        c.clip([x, r[1], iw, r[3]], || {
            let e = &self.addr;
            if e.s.is_empty() { c.text(fa, "Cerca o scrivi un indirizzo", x, y, p.dim) }
            if !self.addr_focus {
                // Il dominio in evidenza aiuta a riconoscere i siti falsi.
                let u = e.s.strip_prefix("https://").unwrap_or(&e.s);
                let cut = if t.url.starts_with("http") { u.find(['/', '?', '#']).unwrap_or(u.len()) } else { u.len() };
                c.text(fa, u, x, y, p.dim);
                if cut > 0 { c.clip([x, r[1], gfx::measure(fa, &u[..cut]), r[3]], || { c.fill([x, r[1] + 1., iw, r[3] - 2.], 0., p.field); c.text(fa, u, x, y, p.ink) }) }
                return;
            }
            let off = self.addr_off();
            let (a, b) = e.range();
            if a != b { let xa = gfx::measure(fa, &e.s[..a]); c.fill([x + xa - off, y, gfx::measure(fa, &e.s[..b]) - xa, 20. * k], 0., Color::hex(0x3390ff).alpha(0.35)) }
            c.text(fa, &e.s, x - off, y, p.ink);
            c.fill([x + gfx::measure(fa, &e.s[..e.cur]) - off, y + 1., 1.2 * k, 18. * k], 0., p.ink);
        });
        if t.url.starts_with("http") { let on = store::get().marked(&t.url); let s = self.star_box(); self.glyph(c, s, if on { "\u{E735}" } else { "\u{E734}" }, 14., if on { p.acc } else if hot == Zone::Star { p.ink } else { p.dim }) }
        if self.bar && store::get().marks.is_empty() { c.text(f, "Le pagine aggiunte con la stella compaiono qui", 18. * k, (TABS_H + BAR_H + 5.) * k, p.dim) }
        if self.bar {
            for (i, (s, _, r)) in self.marks().iter().enumerate() {
                if hot == Zone::Mark(i) { c.fill(*r, 6. * k, p.raised) }
                c.text(f, s, r[0] + 10. * k, r[1] + 5. * k, p.ink);
            }
        }
        c.fill([0., self.top() - 1., w, 1.], 0., p.line);
        if self.tour.is_some() { let (t, d) = (self.tour_at(), 3. * k); c.stroke([t[0] - d, t[1] - d, t[2] + 2. * d, t[3] + 2. * d], 11. * k, 2. * k, p.acc) }
    }
    pub(super) fn addr_off(&self) -> f32 {
        let k = self.dpi;
        let fa = gfx::font("Segoe UI", 14. * k, 400, false);
        (gfx::measure(fa, &self.addr.s[..self.addr.cur]) - (self.addr_box()[2] - 76. * k) + 2. * k).max(0.)
    }
    fn panel(&self, c: &Canvas, r: [f32; 4], radius: f32) {
        let k = self.dpi;
        // Ombra morbida e neutra, a strati.
        let a = if store::dark() { 0.035 } else { 0.014 };
        for i in 1..=8 { let d = i as f32 * 1.3 * k; c.fill([r[0] - d, r[1] - d + 3. * k, r[2] + 2. * d, r[3] + 2. * d], radius + d, Color::hex(0).alpha(a)) }
        c.fill(r, radius, pal().pop);
        c.stroke(r, radius, 1., pal().line);
    }
    /// Ciò che sta sopra la pagina: suggerimenti, ricerca, menu.
    pub(super) fn popups(&self, c: &Canvas) {
        let (k, p) = (self.dpi, pal());
        let f = gfx::font("Segoe UI", 13. * k, 400, false);
        if let Some(b) = self.find.as_ref().filter(|_| self.full.is_none()) {
            let r = self.find_box();
            self.panel(c, r, 10. * k);
            let (x, y) = (r[0] + 14. * k, r[1] + 13. * k);
            let n = if b.ed.s.is_empty() { String::new() } else if b.count == 0 { "nessuno".into() } else { format!("{}/{}", b.at, b.count) };
            let nw = gfx::measure(f, &n);
            let end = r[0] + r[2] - 112. * k;
            c.text(f, &n, end - nw, y, p.dim);
            c.clip([x, r[1], end - nw - 8. * k - x, r[3]], || {
                if b.ed.s.is_empty() { c.text(f, "Trova nella pagina", x, y, p.dim) }
                let (s, e) = b.ed.range();
                if s != e && self.find_focus { let q = gfx::measure(f, &b.ed.s[..s]); c.fill([x + q, y, gfx::measure(f, &b.ed.s[..e]) - q, 18. * k], 0., Color::hex(0x3390ff).alpha(0.35)) }
                c.text(f, &b.ed.s, x, y, p.ink);
                if self.find_focus { c.fill([x + gfx::measure(f, &b.ed.s[..b.ed.cur]), y, 1.2 * k, 18. * k], 0., p.ink) }
            });
            for (i, (z, g)) in [(Zone::FindPrev, "\u{E70E}"), (Zone::FindNext, "\u{E70D}"), (Zone::FindX, "\u{E711}")].into_iter().enumerate() {
                let q = self.find_btn(i);
                if self.zone(self.mouse.0, self.mouse.1) == z { c.fill(q, 6. * k, p.raised) }
                self.glyph(c, q, g, 11., p.dim);
            }
        }
        if self.addr_focus && !self.sugg.is_empty() {
            let r = self.sugg_box();
            self.panel(c, r, 10. * k);
            for (i, e) in self.sugg.iter().enumerate() {
                let q = [r[0] + 6. * k, r[1] + (6. + ROW * i as f32) * k, r[2] - 12. * k, ROW * k];
                if self.sugg_at == Some(i) || inside(&q, self.mouse.0, self.mouse.1) { c.fill(q, 6. * k, p.raised) }
                self.glyph(c, [q[0], q[1], 30. * k, q[3]], "\u{E81C}", 12., p.dim);
                let u = e.url.trim_start_matches("https://").trim_start_matches("www.");
                c.clip([q[0] + 30. * k, q[1], q[2] - 40. * k, q[3]], || { let t = if e.title.is_empty() { u } else { &e.title }; c.text(f, t, q[0] + 30. * k, q[1] + 7. * k, p.ink); c.text(f, u, q[0] + 46. * k + gfx::measure(f, t), q[1] + 7. * k, p.dim) });
            }
        }
        if let Some(r) = self.ask_box() {
            self.panel(c, r, 10. * k);
            let a = &self.tab().ask[0];
            c.clip([r[0], r[1], r[2] - 12. * k, r[3]], || for (i, l) in self.ask_lines().iter().enumerate() {
                c.text(f, l, r[0] + 20. * k, r[1] + (16. + 20. * i as f32) * k, if i == 0 && a.talk.is_some_and(|t| t != Talk::Leave) { p.dim } else { p.ink })
            });
            if a.talk == Some(Talk::Prompt) {
                let q = [r[0] + 20. * k, r[1] + r[3] - 92. * k, r[2] - 40. * k, 32. * k];
                c.fill(q, 8. * k, p.field);
                c.stroke(q, 8. * k, 1.5 * k, p.acc);
                let end = gfx::measure(f, &a.ed.s[..a.ed.cur]);
                let x = q[0] + 10. * k - (end - q[2] + 24. * k).max(0.);
                c.clip([q[0] + 6. * k, q[1], q[2] - 12. * k, q[3]], || {
                    let (s, e) = a.ed.range();
                    if s != e { let b = gfx::measure(f, &a.ed.s[..s]); c.fill([x + b, q[1] + 7. * k, gfx::measure(f, &a.ed.s[..e]) - b, 18. * k], 0., Color::hex(0x3390ff).alpha(0.35)) }
                    c.text(f, &a.ed.s, x, q[1] + 7. * k, p.ink);
                    c.fill([x + end, q[1] + 7. * k, 1.2 * k, 18. * k], 0., p.ink);
                });
            }
            let (no, yes) = a.labels();
            for (i, z, s) in [(0, Zone::AskNo, no), (1, Zone::AskYes, Some(yes))] {
                let Some(s) = s else { continue };
                let q = self.ask_btn(i);
                let over = self.zone(self.mouse.0, self.mouse.1) == z;
                c.fill(q, 8. * k, if i == 1 { p.acc.alpha(if over { 0.88 } else { 1. }) } else if over { p.line } else { p.raised });
                let col = if i == 0 { p.ink } else { p.on };
                c.text(f, s, (q[0] + (q[2] - gfx::measure(f, s)) / 2.).round(), q[1] + 7. * k, col);
            }
        }
        if self.full.is_none() { self.draw_tour(c) }
        let Some(m) = &self.pop else { return };
        self.panel(c, m.r, 12. * k);
        let mut y = m.r[1] + 6. * k;
        let small = gfx::font("Segoe UI", 12. * k, 400, false);
        for (i, r) in m.rows.iter().enumerate() {
            let q = [m.r[0] + 6. * k, y, m.r[2] - 12. * k, ROW * k];
            match r {
                Row::Sep => { c.fill([m.r[0] + 14. * k, y + 4. * k, m.r[2] - 28. * k, 1.], 0., p.line); y += 9. * k; continue }
                Row::Zoom => {
                    self.glyph(c, [q[0] + 6. * k, q[1], 24. * k, q[3]], "\u{E8A3}", 13., p.dim);
                    c.text(f, "Zoom", q[0] + 40. * k, q[1] + 7. * k, p.ink);
                    let e = m.r[0] + m.r[2];
                    for (x, s) in [(136., "\u{E738}"), (46., "\u{E710}")] {
                        let b = [e - x * k, y + 2. * k, 36. * k, 28. * k];
                        if inside(&b, self.mouse.0, self.mouse.1) { c.fill(b, 6. * k, p.raised) }
                        self.glyph(c, b, s, 11., p.ink);
                    }
                    let s = format!("{:.0}%", self.zoom() * 100.);
                    c.text(f, &s, e - 73. * k - gfx::measure(f, &s) / 2., q[1] + 7. * k, p.ink);
                }
                Row::Head(a, b) => {
                    c.text(gfx::font("Segoe UI", 14. * k, 600, false), a, q[0] + 12. * k, q[1] + 5. * k, p.ink);
                    c.clip([q[0], q[1], q[2] - 12. * k, 52. * k], || c.text(small, b, q[0] + 12. * k, q[1] + 26. * k, p.dim));
                }
                Row::Switch { label, on, .. } => {
                    if m.hot == Some(i) { c.fill(q, 6. * k, p.raised) }
                    c.text(f, label, q[0] + 12. * k, q[1] + 7. * k, p.ink);
                    let b = [q[0] + q[2] - 44. * k, q[1] + 7. * k, 32. * k, 18. * k];
                    if *on { c.fill(b, 9. * k, p.acc) } else { c.stroke(b, 9. * k, 1.2 * k, p.dim) }
                    c.fill([b[0] + if *on { 17. } else { 3. } * k, b[1] + 3. * k, 12. * k, 12. * k], 6. * k, if *on { p.on } else { p.dim });
                }
                Row::User(u, mine) => {
                    if m.hot == Some(i) { c.fill(q, 6. * k, p.raised) }
                    self.face(c, [q[0] + 8. * k, q[1] + 6. * k, 20. * k, 20. * k], u);
                    c.text(f, &u.name, q[0] + 40. * k, q[1] + 7. * k, p.ink);
                    if *mine { self.glyph(c, [q[0] + q[2] - 32. * k, q[1], 24. * k, q[3]], "\u{E73E}", 12., p.acc) }
                }
                Row::Ext { icon, label, .. } => {
                    if m.hot == Some(i) { c.fill(q, 6. * k, p.raised) }
                    match icon { Some(g) => g.draw(c, [q[0] + 9. * k, q[1] + 7. * k, 18. * k, 18. * k]), None => self.glyph(c, [q[0] + 6. * k, q[1], 24. * k, q[3]], "\u{EA86}", 13., p.dim) }
                    c.clip([q[0] + 40. * k, q[1], q[2] - 52. * k, q[3]], || c.text(f, label, q[0] + 40. * k, q[1] + 7. * k, p.ink));
                }
                Row::It { icon, label, key, on, .. } => {
                    if m.hot == Some(i) && *on { c.fill(q, 6. * k, p.raised) }
                    self.glyph(c, [q[0] + 6. * k, q[1], 24. * k, q[3]], icon, 13., if *on { p.dim } else { p.off });
                    let kw = gfx::measure(small, key);
                    c.clip([q[0] + 40. * k, q[1], q[2] - 56. * k - kw, q[3]], || c.text(f, label, q[0] + 40. * k, q[1] + 7. * k, if *on { p.ink } else { p.off }));
                    c.text(small, key, q[0] + q[2] - 10. * k - kw, q[1] + 8. * k, p.dim);
                }
            }
            y += r.h() * k;
        }
    }
}

#[cfg(test)]
mod tests {
    /// A nessuna larghezza icona, titolo e chiusura si sovrappongono o escono dalla scheda.
    #[test]
    fn schede_senza_sovrapposizioni() {
        for w in 36..=232 { for (on, over) in [(true, false), (true, true), (false, false), (false, true)] {
            let w = w as f32;
            let (icon, text, close) = super::tab_parts(w, on, over);
            let mut v = vec![];
            if let Some(x) = icon { v.push((x, x + 16.)) }
            if text > 0. { v.push((36., 36. + text)) }
            if let Some(x) = close { v.push((x, x + 20.)) }
            assert!(!v.is_empty() && v[0].0 >= 0. && v.last().unwrap().1 <= w && v.windows(2).all(|p| p[0].1 <= p[1].0), "{w} {on} {over} {v:?}");
            assert!(!on || close.is_some());
        } }
    }
}
