//! Finestrella trasparente che sta sopra la pagina: menu, suggerimenti, ricerca, avvisi.
//! La pagina è una finestra di Chromium e coprirebbe qualunque disegno fatto nella nostra.
use crate::gfx::{self, Canvas};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;
use windows_numerics::Matrix3x2;

pub struct Layer { pub hwnd: HWND, dc: HDC, bmp: HBITMAP, size: (i32, i32), rt: Option<ID2D1DCRenderTarget> }

impl Layer {
    /// `mute`: non riceve il mouse (avvisi e indirizzi dei collegamenti).
    pub fn new(owner: HWND, mute: bool) -> Layer {
        unsafe {
            let ex = WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | if mute { WS_EX_TRANSPARENT } else { WINDOW_EX_STYLE(0) };
            let hwnd = CreateWindowExW(ex, w!("RuProxStrato"), None, WS_POPUP, 0, 0, 1, 1, Some(owner), None, None, None).unwrap_or_default();
            Layer { hwnd, dc: CreateCompatibleDC(None), bmp: HBITMAP::default(), size: (0, 0), rt: None }
        }
    }
    /// Segnaposto mentre quello vero sta disegnando.
    pub fn none() -> Layer { Layer { hwnd: HWND::default(), dc: HDC::default(), bmp: HBITMAP::default(), size: (0, 0), rt: None } }
    pub fn hide(&self) { unsafe { _ = ShowWindow(self.hwnd, SW_HIDE) } }
    /// `r` è il riquadro in coordinate della finestra principale, le stesse usate da `draw`.
    pub fn show(&mut self, owner: HWND, r: [f32; 4], draw: impl FnOnce(&Canvas)) {
        let (x, y) = (r[0].floor(), r[1].floor());
        let size = ((r[0] + r[2]).ceil() as i32 - x as i32, (r[1] + r[3]).ceil() as i32 - y as i32);
        if size.0 <= 0 || size.1 <= 0 { return self.hide() }
        unsafe {
            if size.0 > self.size.0 || size.1 > self.size.1 || self.bmp.is_invalid() {
                let bi = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: size.0, biHeight: -size.1, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
                let mut bits = std::ptr::null_mut();
                let Ok(b) = CreateDIBSection(Some(self.dc), &bi, DIB_RGB_COLORS, &mut bits, None, 0) else { return };
                SelectObject(self.dc, b.into());
                if !self.bmp.is_invalid() { _ = DeleteObject(self.bmp.into()); }
                self.bmp = b;
                self.size = size;
            }
            if self.rt.is_none() { self.rt = gfx::with(|g| g.d2d.CreateDCRenderTarget(&gfx::rt_props())).ok() }
            let Some(rt) = self.rt.clone() else { return };
            if rt.BindDC(self.dc, &RECT { left: 0, top: 0, right: size.0, bottom: size.1 }).is_err() { self.rt = None; return }
            rt.BeginDraw();
            rt.Clear(Some(&D2D1_COLOR_F::default()));
            rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            rt.SetTransform(&Matrix3x2 { M11: 1., M12: 0., M21: 0., M22: 1., M31: -x, M32: -y });
            if let Some(c) = Canvas::new(&rt) { draw(&c) }
            if rt.EndDraw(None, None).is_err() { self.rt = None; return }
            let mut p = POINT { x: x as i32, y: y as i32 };
            _ = ClientToScreen(owner, &mut p);
            let bf = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
            _ = UpdateLayeredWindow(self.hwnd, None, Some(&p), Some(&SIZE { cx: size.0, cy: size.1 }), Some(self.dc), Some(&POINT::default()), COLORREF(0), Some(&bf), ULW_ALPHA);
            if !IsWindowVisible(self.hwnd).as_bool() { _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE); }
        }
    }
}
impl Drop for Layer {
    fn drop(&mut self) {
        self.rt = None;
        if self.hwnd.is_invalid() { return }
        unsafe { _ = DestroyWindow(self.hwnd); _ = DeleteDC(self.dc); if !self.bmp.is_invalid() { _ = DeleteObject(self.bmp.into()); } }
    }
}
