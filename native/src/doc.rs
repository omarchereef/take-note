//! The text being edited: paragraphs of UTF-16 (what DirectWrite counts in), a caret and a selection.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind { Text, H1, H2, Check(bool), Bullet, Quote }

#[derive(Clone, Debug)]
pub struct Para { pub text: Vec<u16>, pub kind: Kind }

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
pub struct Pos { pub p: usize, pub i: usize }

pub struct Doc { pub paras: Vec<Para>, pub caret: Pos, pub anchor: Pos }

/// Direction of the first strong letter, like the current TakeNote: Some(true) = right to left.
pub fn direction(text: &[u16]) -> Option<bool> {
    char::decode_utf16(text.iter().copied()).flatten().find_map(|c| match c as u32 {
        0x0590..=0x08FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF => (!c.is_numeric()).then_some(true),
        _ if c.is_alphabetic() => Some(false),
        _ => None,
    })
}

impl Doc {
    /// Paragraphs of a note's HTML. The trial shows text, headings, lists and quotes; it never saves.
    pub fn from_html(html: &str) -> Doc {
        let mut paras: Vec<Para> = Vec::new();
        let (mut cur, mut kind, mut check) = (String::new(), Kind::Text, false);
        let mut rest = html;
        let mut flush = |cur: &mut String, kind: Kind, paras: &mut Vec<Para>, force: bool| {
            if force || !cur.is_empty() { paras.push(Para { text: std::mem::take(cur).encode_utf16().collect(), kind }); }
        };
        while let Some(a) = rest.find('<') {
            cur.push_str(&unescape(&rest[..a]));
            let Some(b) = rest[a..].find('>') else { break };
            let tag = &rest[a + 1..a + b];
            rest = &rest[a + b + 1..];
            let name = tag.trim_start_matches('/').split([' ', '/']).next().unwrap_or("").to_lowercase();
            let close = tag.starts_with('/');
            match (name.as_str(), close) {
                ("ul", false) => check = tag.contains("checklist"),
                ("br", _) if !rest.starts_with("</") => flush(&mut cur, kind, &mut paras, true),
                ("td" | "th", true) => cur.push_str("   "),
                ("p" | "h1" | "h2" | "h3" | "li" | "blockquote" | "tr" | "pre", false) => {
                    flush(&mut cur, kind, &mut paras, false);
                    kind = match name.as_str() {
                        "h1" => Kind::H1, "h2" | "h3" => Kind::H2, "blockquote" => Kind::Quote,
                        "li" if check => Kind::Check(tag.contains("data-checked=\"true\"")), "li" => Kind::Bullet,
                        _ => Kind::Text,
                    };
                }
                ("p" | "h1" | "h2" | "h3" | "li" | "blockquote" | "tr" | "pre", true) => { flush(&mut cur, kind, &mut paras, name != "blockquote"); kind = Kind::Text }
                _ => {}
            }
        }
        cur.push_str(&unescape(rest));
        flush(&mut cur, kind, &mut paras, false);
        if paras.is_empty() { paras.push(Para { text: vec![], kind: Kind::Text }); }
        Doc { paras, caret: Pos::default(), anchor: Pos::default() }
    }

    pub fn selection(&self) -> (Pos, Pos) { (self.caret.min(self.anchor), self.caret.max(self.anchor)) }
    pub fn len(&self, p: usize) -> usize { self.paras[p].text.len() }

    /// Removes the selection. Returns the first changed paragraph.
    pub fn delete_selection(&mut self) -> usize {
        let (a, b) = self.selection();
        let tail = self.paras[b.p].text.split_off(b.i);
        self.paras[a.p].text.truncate(a.i);
        self.paras[a.p].text.extend(tail);
        self.paras.drain(a.p + 1..=b.p);
        (self.caret, self.anchor) = (a, a);
        a.p
    }
    pub fn insert(&mut self, s: &str) -> usize {
        let first = self.delete_selection();
        for (n, line) in s.replace("\r\n", "\n").split('\n').enumerate() {
            if n > 0 {
                let Pos { p, i } = self.caret;
                let tail = self.paras[p].text.split_off(i);
                let kind = match self.paras[p].kind { Kind::Check(_) => Kind::Check(false), Kind::Bullet => Kind::Bullet, _ => Kind::Text };
                self.paras.insert(p + 1, Para { text: tail, kind });
                self.caret = Pos { p: p + 1, i: 0 };
            }
            let u: Vec<u16> = line.encode_utf16().collect();
            let Pos { p, i } = self.caret;
            self.paras[p].text.splice(i..i, u.iter().copied());
            self.caret.i += u.len();
        }
        self.anchor = self.caret;
        first
    }
    pub fn selected_text(&self) -> String {
        let (a, b) = self.selection();
        (a.p..=b.p).map(|p| {
            let t = &self.paras[p].text;
            String::from_utf16_lossy(&t[if p == a.p { a.i } else { 0 }..if p == b.p { b.i } else { t.len() }])
        }).collect::<Vec<_>>().join("\r\n")
    }
}

fn unescape(s: &str) -> String {
    s.replace("&nbsp;", "\u{a0}").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    use super::*;
    fn all(d: &Doc) -> Vec<String> { d.paras.iter().map(|p| String::from_utf16_lossy(&p.text)).collect() }

    #[test]
    fn reads_blocks() {
        let d = Doc::from_html(r#"<h1>عنوان</h1><p>a &amp; <b>b</b></p><ul class="checklist"><li data-checked="true">x</li><li>y</li></ul><p><br></p><ul><li>z</li></ul>"#);
        assert_eq!(all(&d), ["عنوان", "a & b", "x", "y", "", "z"]);
        assert_eq!(d.paras.iter().map(|p| p.kind).collect::<Vec<_>>(), [Kind::H1, Kind::Text, Kind::Check(true), Kind::Check(false), Kind::Text, Kind::Bullet]);
    }
    #[test]
    fn directions() {
        let d = |s: &str| direction(&s.encode_utf16().collect::<Vec<_>>());
        assert_eq!((d("123 مرحبا hi"), d("- hi مرحبا"), d("12 😀")), (Some(true), Some(false), None));
    }
    #[test]
    fn edits() {
        let mut d = Doc::from_html("<p>one</p><p>اثنان</p><p>three</p>");
        d.anchor = Pos { p: 0, i: 1 }; d.caret = Pos { p: 2, i: 2 };
        assert_eq!(d.selected_text(), "ne\r\nاثنان\r\nth");
        d.insert("X\nY😀");
        assert_eq!(all(&d), ["oX", "Y😀ree"]);
        assert_eq!(d.caret, Pos { p: 1, i: 3 });
    }
}
