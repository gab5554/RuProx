//! Campo di testo a riga singola o multipla: usato da barra indirizzi e moduli.
#[derive(Default, Clone)]
pub struct Edit {
    pub s: String,
    pub cur: usize,
    pub anchor: usize,
}
impl Edit {
    pub fn new(s: &str) -> Edit {
        Edit { s: s.into(), cur: s.len(), anchor: 0 }
    }
    pub fn range(&self) -> (usize, usize) {
        (self.cur.min(self.anchor), self.cur.max(self.anchor))
    }
    pub fn selected(&self) -> &str {
        let (a, b) = self.range();
        &self.s[a..b]
    }
    pub fn insert(&mut self, t: &str) {
        let (a, b) = self.range();
        self.s.replace_range(a..b, t);
        self.cur = a + t.len();
        self.anchor = self.cur;
    }
    pub fn all(&mut self) {
        (self.anchor, self.cur) = (0, self.s.len());
    }
    fn prev(&self, word: bool) -> usize {
        let h = &self.s[..self.cur];
        if word { h.trim_end().rfind([' ', '/', '.']).map_or(0, |i| i + 1).min(self.cur.saturating_sub(1)) } else { h.char_indices().next_back().map_or(0, |c| c.0) }
    }
    fn next(&self, word: bool) -> usize {
        let t = &self.s[self.cur..];
        if word { t.char_indices().skip(1).find(|c| matches!(c.1, ' ' | '/' | '.')).map_or(self.s.len(), |c| self.cur + c.0) } else { t.chars().next().map_or(self.cur, |c| self.cur + c.len_utf8()) }
    }
    pub fn mv(&mut self, to: usize, sel: bool) {
        self.cur = to;
        if !sel { self.anchor = to }
    }
    /// Gestisce un tasto virtuale; ritorna false se non riguarda la modifica del testo.
    pub fn key(&mut self, vk: u16, ctrl: bool, shift: bool) -> bool {
        let (a, b) = self.range();
        match vk {
            0x25 => { let t = if a != b && !shift { a } else { self.prev(ctrl) }; self.mv(t, shift) }
            0x27 => { let t = if a != b && !shift { b } else { self.next(ctrl) }; self.mv(t, shift) }
            0x24 => self.mv(0, shift),
            0x23 => self.mv(self.s.len(), shift),
            0x08 | 0x2E => {
                if a == b { self.anchor = if vk == 8 { self.prev(ctrl) } else { self.next(ctrl) } }
                self.insert("");
            }
            0x41 if ctrl => self.all(),
            _ => return false,
        }
        true
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn modifica_unicode() {
        let mut e = Edit::new("perché 😀");
        e.mv(e.s.len(), false);
        e.key(0x08, false, false);
        assert_eq!(e.s, "perché ");
        e.key(0x25, false, false);
        e.key(0x08, false, false);
        assert_eq!(e.s, "perch ");
        e.all();
        e.insert("ok");
        assert_eq!((e.s.as_str(), e.cur), ("ok", 2));
        e.key(0x08, true, false);
        assert_eq!(e.s, "");
        e.key(0x08, true, false);
        e.key(0x2E, true, false);
    }
}
