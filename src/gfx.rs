//! Direct2D e DirectWrite: colori, tela, font e misure del testo con cache.
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::*;
use windows_numerics::Vector2;

pub type FontId = u32;

struct Font {
    fmt: IDWriteTextFormat,
    widths: HashMap<Box<str>, f32>,
}
pub struct Gfx {
    pub d2d: ID2D1Factory,
    pub dw: IDWriteFactory,
    fonts: Vec<Font>,
    keys: HashMap<(Rc<str>, u32, u16, bool), FontId>,
    families: HashMap<Rc<str>, Rc<str>>,
    coll: IDWriteFontCollection,
}

// Mai distrutto: rilasciare Direct2D mentre il processo si chiude lo manda in errore.
thread_local!(static G: std::mem::ManuallyDrop<RefCell<Gfx>> = std::mem::ManuallyDrop::new(RefCell::new(Gfx::new().expect("Direct2D/DirectWrite"))));

pub fn with<R>(f: impl FnOnce(&mut Gfx) -> R) -> R {
    G.with(|g| f(&mut g.borrow_mut()))
}

impl Gfx {
    fn new() -> Result<Gfx> {
        unsafe {
            let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let mut coll = None;
            dw.GetSystemFontCollection(&mut coll, false)?;
            Ok(Gfx { d2d: D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?, dw, fonts: vec![], keys: HashMap::new(), families: HashMap::new(), coll: coll.unwrap() })
        }
    }
    /// Primo font installato dell'elenco CSS.
    fn family(&mut self, list: &str) -> Rc<str> {
        if let Some(f) = self.families.get(list) {
            return f.clone();
        }
        let mut res: Rc<str> = "Times New Roman".into();
        for f in list.split(',') {
            let f = f.trim().trim_matches(['"', '\'']);
            let f = match f.to_ascii_lowercase().as_str() {
                "sans-serif" | "helvetica" | "helvetica neue" | "roboto" | "inter" => "Arial",
                "system-ui" | "-apple-system" | "blinkmacsystemfont" | "ui-sans-serif" => "Segoe UI",
                "monospace" | "ui-monospace" => "Consolas",
                "serif" | "ui-serif" => "Times New Roman",
                "cursive" => "Comic Sans MS",
                _ => f,
            };
            let (mut i, mut ex) = (0, BOOL(0));
            unsafe { _ = self.coll.FindFamilyName(&HSTRING::from(f), &mut i, &mut ex) };
            if ex.as_bool() {
                res = f.into();
                break;
            }
        }
        self.families.insert(list.into(), res.clone());
        res
    }
    fn font(&mut self, family: &str, size: f32, weight: u16, italic: bool) -> FontId {
        let fam = self.family(family);
        let size = size.max(0.5);
        let key = (fam.clone(), (size * 64.) as u32, weight, italic);
        if let Some(&f) = self.keys.get(&key) {
            return f;
        }
        let make = |fam: &str| unsafe {
            self.dw.CreateTextFormat(&HSTRING::from(fam), None, DWRITE_FONT_WEIGHT(weight as i32), if italic { DWRITE_FONT_STYLE_ITALIC } else { DWRITE_FONT_STYLE_NORMAL }, DWRITE_FONT_STRETCH_NORMAL, size, w!("it-IT"))
        };
        let fmt = make(&fam).or_else(|_| make("Arial")).expect("formato testo");
        unsafe { _ = fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP) };
        self.fonts.push(Font { fmt, widths: HashMap::new() });
        let id = self.fonts.len() as u32 - 1;
        self.keys.insert(key, id);
        id
    }
    pub fn layout(&self, f: FontId, s: &str) -> Result<IDWriteTextLayout> {
        let w: Vec<u16> = s.encode_utf16().collect();
        unsafe { self.dw.CreateTextLayout(&w, &self.fonts[f as usize].fmt, 1e6, 1e6) }
    }
    fn measure(&mut self, f: FontId, s: &str) -> f32 {
        if let Some(&w) = self.fonts[f as usize].widths.get(s) {
            return w;
        }
        let mut m = DWRITE_TEXT_METRICS::default();
        if let Ok(l) = self.layout(f, s) {
            unsafe { _ = l.GetMetrics(&mut m) };
        }
        let w = m.widthIncludingTrailingWhitespace;
        let c = &mut self.fonts[f as usize].widths;
        if c.len() > 50_000 {
            c.clear();
        }
        c.insert(s.into(), w);
        w
    }
}

pub fn font(family: &str, size: f32, weight: u16, italic: bool) -> FontId {
    with(|g| g.font(family, size, weight, italic))
}
pub fn measure(f: FontId, s: &str) -> f32 {
    with(|g| g.measure(f, s))
}

/// Immagine decodificata: BGRA premoltiplicato.
pub struct Pixels {
    pub w: u32,
    pub h: u32,
    pub data: Vec<u8>,
}
pub fn rt_props() -> D2D1_RENDER_TARGET_PROPERTIES {
    D2D1_RENDER_TARGET_PROPERTIES { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 96., dpiY: 96., ..Default::default() }
}

pub fn bitmap(rt: &ID2D1RenderTarget, p: &Pixels) -> Result<ID2D1Bitmap> {
    let pr = D2D1_BITMAP_PROPERTIES { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 96., dpiY: 96. };
    unsafe { rt.CreateBitmap(D2D_SIZE_U { width: p.w, height: p.h }, Some(p.data.as_ptr() as _), p.w * 4, &pr) }
}


#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}
impl Color {
    pub const BLACK: Color = Color { r: 0., g: 0., b: 0., a: 1. };
    pub const fn hex(v: u32) -> Color {
        Color { r: ((v >> 16) & 255) as f32 / 255., g: ((v >> 8) & 255) as f32 / 255., b: (v & 255) as f32 / 255., a: 1. }
    }
    pub fn alpha(self, a: f32) -> Color {
        Color { a: self.a * a, ..self }
    }
}

fn d2c(c: Color) -> D2D1_COLOR_F { D2D1_COLOR_F { r: c.r, g: c.g, b: c.b, a: c.a } }
fn rc(r: [f32; 4]) -> D2D_RECT_F { D2D_RECT_F { left: r[0], top: r[1], right: r[0] + r[2], bottom: r[1] + r[3] } }
pub struct Canvas<'a> {
    pub rt: &'a ID2D1RenderTarget,
    pub br: ID2D1SolidColorBrush,
}
impl<'a> Canvas<'a> {
    pub fn new(rt: &'a ID2D1RenderTarget) -> Option<Canvas<'a>> {
        let br = unsafe { rt.CreateSolidColorBrush(&d2c(Color::BLACK), None) }.ok()?;
        Some(Canvas { rt, br })
    }
    pub fn fill(&self, r: [f32; 4], radius: f32, c: Color) {
        unsafe {
            self.br.SetColor(&d2c(c));
            if radius > 0. { self.rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rc(r), radiusX: radius, radiusY: radius }, &self.br) } else { self.rt.FillRectangle(&rc(r), &self.br) }
        }
    }
    pub fn stroke(&self, r: [f32; 4], radius: f32, w: f32, c: Color) {
        let i = [r[0] + w / 2., r[1] + w / 2., r[2] - w, r[3] - w];
        unsafe {
            self.br.SetColor(&d2c(c));
            self.rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rc(i), radiusX: radius, radiusY: radius }, &self.br, w, None);
        }
    }
    pub fn text(&self, f: FontId, s: &str, x: f32, y: f32, c: Color) {
        if let Ok(l) = with(|g| g.layout(f, s)) { self.draw(&l, x, y, c) }
    }
    fn draw(&self, l: &IDWriteTextLayout, x: f32, y: f32, c: Color) {
        unsafe {
            self.br.SetColor(&d2c(c));
            self.rt.DrawTextLayout(Vector2 { X: x, Y: y }, l, &self.br, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT);
        }
    }
    pub fn clip(&self, r: [f32; 4], f: impl FnOnce()) {
        unsafe {
            self.rt.PushAxisAlignedClip(&rc(r), D2D1_ANTIALIAS_MODE_ALIASED);
            f();
            self.rt.PopAxisAlignedClip();
        }
    }
}
