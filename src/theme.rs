//! Temi: una scala di grigi appena tinta e un accento, in versione chiara e scura.
//! Gli stessi valori colorano la cornice (Direct2D) e le pagine interne (CSS).
use crate::store;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicUsize, Ordering::*};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Colors { pub page: u32, pub card: u32, pub raised: u32, pub ink: u32, pub dim: u32, pub mute: u32, pub line: u32, pub acc: u32, pub on: u32, pub strip: u32, pub bar: u32, pub field: u32, pub off: u32, pub pop: u32 }
const LIGHT: Colors = Colors { page: 0xfafafa, card: 0xffffff, raised: 0xefefef, ink: 0x171717, dim: 0x525252, mute: 0x666666, line: 0xe0e0e0, acc: 0, on: 0xffffff, strip: 0xdfdfdf, bar: 0xfafafa, field: 0xefefef, off: 0xb8b8b8, pop: 0xffffff };
const DARK: Colors = Colors { page: 0x141415, card: 0x1c1c1e, raised: 0x2a2a2d, ink: 0xededed, dim: 0xa6a6aa, mute: 0x929297, line: 0x2e2e31, acc: 0, on: 0x0f0f10, strip: 0x0f0f10, bar: 0x1f1f21, field: 0x141415, off: 0x55555a, pop: 0x232325 };

pub struct Look { pub id: &'static str, pub name: &'static str, pub hint: &'static str, pub light: Colors, pub dark: Colors }
/// `tint`: quanto rosso, verde e blu si scostano dal grigio, tra -1 e 1.
fn look(id: &'static str, name: &'static str, hint: &'static str, tint: [f32; 3], light: u32, dark: u32) -> Look {
    let mix = |c: u32, k: f32| (0..3).fold(0, |o, i| { let v = (c >> (16 - 8 * i)) & 255; o << 8 | (v as f32 * (1. + tint[i as usize] * k)).round().clamp(0., 255.) as u32 });
    let all = |c: Colors, k: f32, acc: u32| Colors { page: mix(c.page, k), card: mix(c.card, k * 0.4), raised: mix(c.raised, k), line: mix(c.line, k), strip: mix(c.strip, k), bar: mix(c.bar, k), field: mix(c.field, k), pop: mix(c.pop, k * 0.4), acc, ..c };
    Look { id, name, hint, light: all(LIGHT, 0.026, light), dark: all(DARK, 0.22, dark) }
}
pub static LOOKS: LazyLock<Vec<Look>> = LazyLock::new(|| vec![
    look("grafite", "Grafite", "Neutro, con il verde di RuProx", [0., 0., 0.], 0x1f5c46, 0x5fc79c),
    look("ruggine", "Ruggine", "Caldo come il ferro ossidato", [0.7, 0., -0.9], 0x9a3d1c, 0xf08a5d),
    look("mare", "Mare", "Freddo e quieto", [-1., 0., 0.9], 0x1b5685, 0x74b9ea),
    look("prugna", "Prugna", "Scuro e morbido", [0.5, -0.8, 0.5], 0x7a2f63, 0xe59acb),
    look("ocra", "Ocra", "Carta e inchiostro", [0.6, 0.2, -1.4], 0x6f5200, 0xe0b440),
    Look { id: "contrasto", name: "Contrasto", hint: "Bianco, nero e bordi netti",
        light: Colors { page: 0xffffff, card: 0xffffff, raised: 0xe4e4e4, ink: 0, dim: 0x222222, mute: 0x333333, line: 0x767676, acc: 0x0000b8, on: 0xffffff, strip: 0xd0d0d0, bar: 0xffffff, field: 0xffffff, off: 0x949494, pop: 0xffffff },
        dark: Colors { page: 0, card: 0, raised: 0x303030, ink: 0xffffff, dim: 0xe4e4e4, mute: 0xd0d0d0, line: 0x8c8c8c, acc: 0xffd60a, on: 0, strip: 0, bar: 0x0a0a0a, field: 0, off: 0x707070, pop: 0x0a0a0a } },
]);
static NOW: AtomicUsize = AtomicUsize::new(0);
pub fn set(id: &str) { NOW.store(LOOKS.iter().position(|l| l.id == id).unwrap_or(0), Relaxed) }
pub fn colors() -> &'static Colors { let l = &LOOKS[NOW.load(Relaxed)]; if store::dark() { &l.dark } else { &l.light } }
/// Colori dei profili: il testo bianco ci si legge sopra.
pub const FACES: [u32; 8] = [0x1f6b50, 0x9a3d1c, 0x1b5685, 0x7a2f63, 0x7a5a00, 0x4a4fa3, 0xa12b3c, 0x4d5257];
pub fn face(i: usize) -> u32 { FACES[i % FACES.len()] }
pub fn css() -> String {
    let c = colors();
    format!("color-scheme:{};--page:#{:06x};--card:#{:06x};--raised:#{:06x};--ink:#{:06x};--dim:#{:06x};--mute:#{:06x};--line:#{:06x};--acc:#{:06x};--on:#{:06x}", if store::dark() { "dark" } else { "light" }, c.page, c.card, c.raised, c.ink, c.dim, c.mute, c.line, c.acc, c.on)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn lum(c: u32) -> f64 { [(16, 0.2126), (8, 0.7152), (0, 0.0722)].iter().map(|&(s, k)| { let v = ((c >> s) & 255) as f64 / 255.; k * if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } }).sum() }
    fn ratio(a: u32, b: u32) -> f64 { let (a, b) = (lum(a), lum(b)); (a.max(b) + 0.05) / (a.min(b) + 0.05) }
    #[test]
    fn leggibili() {
        for l in LOOKS.iter() { for c in [&l.light, &l.dark] {
            for (n, a, b) in [("testo", c.ink, c.page), ("secondario", c.dim, c.raised), ("spento", c.mute, c.card), ("spento", c.mute, c.page), ("accento", c.acc, c.page), ("pulsante", c.on, c.acc), ("schede", c.dim, c.strip)] {
                assert!(ratio(a, b) >= 4.5, "{} {n}: {:.2}", l.id, ratio(a, b));
            }
        } }
        for f in FACES { assert!(ratio(0xffffff, f) >= 4.5, "{f:06x}") }
    }
}
