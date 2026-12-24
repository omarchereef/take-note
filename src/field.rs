//! A single line of text to type in: titles, search, dialogs.
#[derive(Default, Clone)]
pub struct Field { pub text: Vec<u16>, pub caret: usize, pub anchor: usize, undo: Vec<(Vec<u16>, usize)>, redo: Vec<(Vec<u16>, usize)>, typing: Option<usize> }

fn mark(c: u16) -> bool { matches!(c, 0x300..=0x36F | 0x610..=0x61A | 0x64B..=0x65F | 0x670 | 0x200D | 0xFE0F | 0xDC00..=0xDFFF) }

impl Field {
    /// A field that shows `s`, all of it chosen.
    pub fn new(s: &str) -> Field { let text: Vec<u16> = s.encode_utf16().collect(); Field { caret: text.len(), text, ..Default::default() } }
    pub fn str(&self) -> String { String::from_utf16_lossy(&self.text) }
    pub fn sel(&self) -> (usize, usize) { (self.caret.min(self.anchor), self.caret.max(self.anchor)) }
    pub fn chosen(&self) -> String { let (a, b) = self.sel(); String::from_utf16_lossy(&self.text[a..b]) }
    pub fn all(&mut self) { (self.anchor, self.caret) = (0, self.text.len()); }
    pub fn go(&mut self, to: usize, keep: bool) { self.caret = to.min(self.text.len()); if !keep { self.anchor = self.caret; } self.typing = None; }
    fn keep(&mut self) {
        self.undo.push((self.text.clone(), self.caret));
        if self.undo.len() > 100 { self.undo.remove(0); }
        self.redo.clear();
    }
    /// Puts text in place of the chosen part. Line breaks become spaces.
    pub fn insert(&mut self, s: &str) {
        let (a, b) = self.sel();
        let new: Vec<u16> = s.replace("\r\n", " ").replace(['\n', '\r', '\t'], " ").encode_utf16().collect();
        if a == b && new.is_empty() { return }
        if !(a == b && self.typing == Some(a) && new != [32]) { self.keep(); }
        self.caret = a + new.len();
        self.anchor = self.caret;
        self.text.splice(a..b, new);
        self.typing = Some(self.caret);
    }
    pub fn undo(&mut self, redo: bool) -> bool {
        let Some((text, caret)) = (if redo { &mut self.redo } else { &mut self.undo }).pop() else { return false };
        let now = (std::mem::replace(&mut self.text, text), self.caret);
        (if redo { &mut self.undo } else { &mut self.redo }).push(now);
        (self.caret, self.anchor, self.typing) = (caret.min(self.text.len()), caret.min(self.text.len()), None);
        true
    }
    /// The place one letter, or with `word` one word, further.
    pub fn step(&self, forward: bool, word: bool) -> usize {
        let (t, mut i) = (&self.text, self.caret);
        let space = |i: usize| char::from_u32(t[i] as u32).is_some_and(char::is_whitespace);
        if forward {
            if word { while i < t.len() && !space(i) { i += 1; } while i < t.len() && space(i) { i += 1; } return i }
            if i < t.len() { i += 1; while i < t.len() && mark(t[i]) { i += 1; } }
        } else {
            if word { while i > 0 && space(i - 1) { i -= 1; } while i > 0 && !space(i - 1) { i -= 1; } return i }
            if i > 0 { i -= 1; while i > 0 && mark(t[i]) { i -= 1; } }
        }
        i
    }
    pub fn erase(&mut self, forward: bool, word: bool) {
        if self.caret == self.anchor { self.anchor = self.step(forward, word); }
        let had = self.caret != self.anchor;
        if had { self.typing = None; self.insert(""); self.typing = None; }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn typing() {
        let mut f = Field::new("old");
        f.all(); f.insert("n"); f.insert("ew"); f.insert(" "); f.insert("x\ny");
        assert_eq!(f.str(), "new x y");
        f.erase(false, true); assert_eq!(f.str(), "new x ");
        f.undo(false); f.undo(false);
        assert_eq!(f.str(), "new");
        while f.undo(false) {}
        assert_eq!(f.str(), "old");
        f.undo(true); assert_eq!(f.str(), "new");
        let mut e = Field::new("a😀"); e.go(3, false); e.erase(false, false);
        assert_eq!(e.str(), "a");
    }
}
