//! The text being edited: paragraphs of UTF-16 (what DirectWrite counts in), a style per letter, a caret and a selection.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Text, H1, H2, H3, Check(bool), Bullet, Number, Quote, Pre, Rule,
    /// index into `icons` / `images`
    Callout(u16), Image(u16),
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Cell { pub table: u16, pub row: u16, pub col: u16 }

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Style { pub bold: bool, pub italic: bool, pub underline: bool, pub strike: bool, pub link: bool, pub code: bool, pub color: Option<[f32; 4]>, pub back: Option<[f32; 4]>, pub size: Option<f32> }

#[derive(Clone, Debug)]
pub struct Para {
    pub text: Vec<u16>, /// index into `styles`, one for each letter
    pub style: Vec<u16>,
    pub kind: Kind, pub level: u8, /// first item of its list
    pub first: bool,
    pub forced: Option<bool>, pub cell: Option<Cell>,
}
pub struct Table { pub cols: u16, pub header: bool }
pub struct Image { pub src: String, pub width: Option<f32>, pub size: (f32, f32) }

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
pub struct Pos { pub p: usize, pub i: usize }

pub struct Doc { pub paras: Vec<Para>, pub styles: Vec<Style>, pub tables: Vec<Table>, pub images: Vec<Image>, pub icons: Vec<String>, pub caret: Pos, pub anchor: Pos }

/// Direction of the first strong letter, like the current TakeNote: Some(true) = right to left.
pub fn direction(text: &[u16]) -> Option<bool> {
    char::decode_utf16(text.iter().copied()).flatten().find_map(|c| match c as u32 {
        0x0590..=0x08FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF => (!c.is_numeric()).then_some(true),
        _ if c.is_alphabetic() => Some(false),
        _ => None,
    })
}
fn attr(tag: &str, name: &str) -> Option<String> {
    let i = tag.find(&format!(" {name}="))? + name.len() + 2;
    let q = tag[i..].chars().next()?;
    Some(if q == '"' || q == '\'' { unescape(tag[i + 1..].split(q).next()?) } else { tag[i..].split(' ').next()?.into() })
}
/// One property of a `style="…"` attribute.
fn css(tag: &str, name: &str) -> Option<String> {
    attr(tag, "style")?.split(';').find_map(|d| { let (k, v) = d.split_once(':')?; (k.trim() == name).then(|| v.trim().to_string()) })
}
const BLOCKS: [&str; 10] = ["p", "div", "h1", "h2", "h3", "li", "blockquote", "pre", "td", "th"];

impl Doc {
    pub fn from_html(html: &str) -> Doc {
        let mut d = Doc { paras: vec![], styles: vec![Style::default()], tables: vec![], images: vec![], icons: vec![], caret: Pos::default(), anchor: Pos::default() };
        let (mut lists, mut inline, mut blocks): (Vec<(Kind, bool)>, Vec<(String, u16)>, Vec<String>) = Default::default();
        let mut cur: Option<Para> = None;
        let (mut cell, mut in_table) = (None::<Cell>, false);
        let new = |kind, level, first, forced, cell| Para { text: vec![], style: vec![], kind, level, first, forced, cell };
        let mut rest = html;
        while !rest.is_empty() {
            let a = rest.find('<').unwrap_or(rest.len());
            let words = unescape(&rest[..a]);
            if !words.is_empty() && !(cur.is_none() && words.trim().is_empty()) && !(in_table && cell.is_none()) {
                let p = cur.get_or_insert_with(|| new(Kind::Text, 0, false, None, cell));
                let before = p.text.len();
                p.text.extend(words.encode_utf16());
                p.style.extend(std::iter::repeat_n(inline.last().map_or(0, |s| s.1), p.text.len() - before));
            }
            rest = &rest[a..];
            let Some(b) = rest.find('>') else { break };
            let tag = &rest[1..b];
            rest = &rest[b + 1..];
            let close = tag.starts_with('/');
            let name = tag.trim_start_matches('/').split([' ', '/']).next().unwrap_or("").to_lowercase();
            let n = name.as_str();
            let forced = attr(tag, "data-dir").map(|v| v == "rtl");
            match (n, close) {
                ("ul", false) => lists.push((if attr(tag, "class").is_some_and(|c| c.contains("checklist")) { Kind::Check(false) } else { Kind::Bullet }, true)),
                ("ol", false) => lists.push((Kind::Number, true)),
                ("ul" | "ol", true) => { lists.pop(); }
                ("table", false) => {
                    d.paras.extend(cur.take());
                    d.tables.push(Table { cols: 0, header: !attr(tag, "class").is_some_and(|c| c.contains("no-header")) });
                    in_table = true; cell = None;
                }
                ("table", true) => { d.paras.extend(cur.take()); in_table = false; cell = None; }
                ("tr", false) if in_table => cell = Some(Cell { table: d.tables.len() as u16 - 1, row: cell.map_or(0, |c: Cell| c.row + 1), col: u16::MAX }),
                ("hr", _) => { d.paras.extend(cur.take()); d.paras.push(new(Kind::Rule, 0, false, None, None)); }
                ("img", _) => {
                    // the paragraph around a picture disappears when it holds nothing else
                    d.paras.extend(cur.take().filter(|p| !p.text.is_empty()));
                    let width = css(tag, "width").or(attr(tag, "width")).and_then(|w| w.trim_end_matches("px").parse().ok());
                    d.images.push(Image { src: attr(tag, "src").unwrap_or_default(), width, size: (0., 0.) });
                    d.paras.push(new(Kind::Image(d.images.len() as u16 - 1), 0, false, None, cell));
                }
                ("br", _) => {
                    let p = cur.get_or_insert_with(|| new(Kind::Text, 0, false, None, cell));
                    // the browser keeps an empty line open with a last <br>
                    if !rest.starts_with("</") || !(p.text.is_empty() || rest.starts_with("</li") || rest.starts_with("</p")) { p.text.push(10); p.style.push(0); }
                }
                (_, false) if BLOCKS.contains(&n) => {
                    let nested = matches!(blocks.last().map(String::as_str), Some("li" | "blockquote" | "td" | "th" | "div")) && matches!(n, "p" | "div");
                    if cur.as_ref().is_some_and(|p| !nested || !p.text.is_empty()) { d.paras.extend(cur.take()); }
                    blocks.push(name.clone());
                    if matches!(n, "td" | "th") {
                        if let Some(c) = &mut cell { c.col = c.col.wrapping_add(1); let t = &mut d.tables[c.table as usize]; t.cols = t.cols.max(c.col + 1); }
                    }
                    if nested && cur.is_some() { continue }
                    let inside = blocks.iter().rev().find(|b| matches!(b.as_str(), "li" | "blockquote" | "pre" | "h1" | "h2" | "h3")).cloned().unwrap_or_default();
                    let (mut kind, mut level, mut first) = (Kind::Text, 0, false);
                    match if n == "p" || n == "div" { inside.as_str() } else { n } {
                        "h1" => kind = Kind::H1, "h2" => kind = Kind::H2, "h3" => kind = Kind::H3, "pre" => kind = Kind::Pre,
                        "blockquote" => kind = match attr(tag, "class") {
                            Some(c) if c.contains("callout") => { d.icons.push(attr(tag, "data-icon").unwrap_or("💡".into())); Kind::Callout(d.icons.len() as u16 - 1) }
                            _ => Kind::Quote,
                        },
                        "li" => if let Some(l) = lists.last_mut() {
                            kind = if let Kind::Check(_) = l.0 { Kind::Check(attr(tag, "data-checked").as_deref() == Some("true")) } else { l.0 };
                            first = std::mem::take(&mut l.1); level = lists.len() as u8 - 1;
                        },
                        _ => {}
                    }
                    cur = Some(new(kind, level, first, forced, cell));
                }
                (_, true) if BLOCKS.contains(&n) => {
                    if blocks.last() == Some(&name) { blocks.pop(); }
                    // `<p><img></p>` leaves no empty line behind
                    let after_image = d.paras.last().is_some_and(|p| matches!(p.kind, Kind::Image(_)));
                    d.paras.extend(cur.take().filter(|p| !p.text.is_empty() || !after_image));
                }
                ("b" | "strong" | "i" | "em" | "u" | "s" | "strike" | "del" | "a" | "span" | "mark" | "font" | "code" | "sub" | "sup", false) => {
                    let mut s = d.styles[inline.last().map_or(0, |s| s.1) as usize].clone();
                    match n { "b" | "strong" => s.bold = true, "i" | "em" => s.italic = true, "u" => s.underline = true, "s" | "strike" | "del" => s.strike = true, "a" => (s.link, s.underline) = (true, true), "code" => s.code = true, "mark" => (s.back, s.color) = (Some([1., 1., 0., 1.]), Some([0., 0., 0., 1.])), _ => {} }
                    if let Some(c) = css(tag, "color").or(attr(tag, "color")).and_then(|c| crate::svg::color(&c)) { s.color = Some(c); }
                    if let Some(c) = css(tag, "background-color").or(css(tag, "background")).and_then(|c| crate::svg::color(&c)) { s.back = (c[3] > 0.).then_some(c); }
                    if let Some(w) = css(tag, "font-weight") { s.bold = w == "bold" || w.parse::<u32>().is_ok_and(|w| w >= 600); }
                    if css(tag, "font-style").as_deref() == Some("italic") { s.italic = true; }
                    if let Some(t) = css(tag, "text-decoration").or(css(tag, "text-decoration-line")) { s.underline |= t.contains("underline"); s.strike |= t.contains("line-through"); }
                    if let Some(z) = css(tag, "font-size").and_then(|z| z.trim_end_matches("px").parse().ok()) { s.size = Some(z); }
                    let i = d.styles.iter().position(|x| *x == s).unwrap_or_else(|| { d.styles.push(s); d.styles.len() - 1 });
                    inline.push((name, i as u16));
                }
                (_, true) => if let Some(i) = inline.iter().rposition(|s| s.0 == name) { inline.remove(i); },
                _ => {}
            }
        }
        d.paras.extend(cur);
        // there is always a line to type in after the last block
        if d.paras.last().is_none_or(|p| p.cell.is_some() || matches!(p.kind, Kind::Rule | Kind::Pre | Kind::Quote | Kind::Callout(_))) { d.paras.push(new(Kind::Text, 0, false, None, None)); }
        d
    }

    pub fn selection(&self) -> (Pos, Pos) { (self.caret.min(self.anchor), self.caret.max(self.anchor)) }
    pub fn len(&self, p: usize) -> usize { self.paras[p].text.len() }
    pub fn style_at(&self, at: Pos) -> &Style { let s = &self.paras[at.p].style; &self.styles[s.get(at.i.saturating_sub(1)).copied().unwrap_or(0) as usize] }

    /// Removes the selection. Returns the first changed paragraph.
    pub fn delete_selection(&mut self) -> usize {
        let (a, b) = self.selection();
        if self.paras[a.p].cell != self.paras[b.p].cell {
            // a selection over table cells empties them, the table stays
            for p in a.p..=b.p {
                let (from, to) = (if p == a.p { a.i } else { 0 }, if p == b.p { b.i } else { self.len(p) });
                self.paras[p].text.drain(from..to); self.paras[p].style.drain(from..to);
            }
        } else {
            let (tail, style) = (self.paras[b.p].text.split_off(b.i), self.paras[b.p].style.split_off(b.i));
            let first = &mut self.paras[a.p];
            first.text.truncate(a.i); first.style.truncate(a.i);
            first.text.extend(tail); first.style.extend(style);
            if a.p != b.p && matches!(first.kind, Kind::Rule | Kind::Image(_)) { first.kind = Kind::Text; }
            self.paras.drain(a.p + 1..=b.p);
        }
        (self.caret, self.anchor) = (a, a);
        a.p
    }
    pub fn insert(&mut self, s: &str) -> usize {
        let first = self.delete_selection();
        for (n, line) in s.replace("\r\n", "\n").split('\n').enumerate() {
            let Pos { p, i } = self.caret;
            if n > 0 {
                let q = &mut self.paras[p];
                if q.kind == Kind::Pre { q.text.insert(i, 10); q.style.insert(i, 0); self.caret.i += 1; } else {
                    let (text, style) = (q.text.split_off(i), q.style.split_off(i));
                    let kind = match q.kind { Kind::Check(_) => Kind::Check(false), k @ (Kind::Bullet | Kind::Number | Kind::Quote) => k, _ => Kind::Text };
                    let next = Para { text, style, kind, level: q.level, first: false, forced: q.forced, cell: q.cell };
                    self.paras.insert(p + 1, next);
                    self.caret = Pos { p: p + 1, i: 0 };
                }
            }
            if line.is_empty() { continue }
            let Pos { p, i } = self.caret;
            let q = &mut self.paras[p];
            if matches!(q.kind, Kind::Rule | Kind::Image(_)) { continue }
            let u: Vec<u16> = line.encode_utf16().collect();
            let like = q.style.get(i.wrapping_sub(1)).or(q.style.first()).copied().unwrap_or(0);
            q.text.splice(i..i, u.iter().copied());
            q.style.splice(i..i, std::iter::repeat_n(like, u.len()));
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
    /// Words and letters, for the status bar. List marks, icons and table bars count, as in the saved plain text.
    pub fn count(&self) -> (usize, usize) {
        let (mut n, mut number) = ((0, 0), 0);
        for p in &self.paras {
            number = if p.kind == Kind::Number { if p.first { 1 } else { number + 1 } } else { 0 };
            let mark = match p.kind {
                Kind::Check(_) => "☑ ".into(),
                Kind::Bullet => "• ".into(),
                Kind::Number => format!("{number}. "),
                Kind::Callout(i) => format!("{} ", self.icons[i as usize]),
                Kind::Rule => "———".into(),
                _ if p.cell.is_some_and(|c| c.col > 0) => " | ".into(),
                _ => String::new(),
            };
            for s in [mark, String::from_utf16_lossy(&p.text)] {
                n.0 += s.split_whitespace().count();
                n.1 += s.chars().filter(|c| *c != '\n').map(char::len_utf16).sum::<usize>();
            }
        }
        n
    }
}

fn unescape(s: &str) -> String {
    if !s.contains('&') { return s.into() }
    s.replace("&nbsp;", "\u{a0}").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'").replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    use super::*;
    fn all(d: &Doc) -> Vec<String> { d.paras.iter().map(|p| String::from_utf16_lossy(&p.text)).collect() }
    fn kinds(d: &Doc) -> Vec<Kind> { d.paras.iter().map(|p| p.kind).collect() }

    #[test]
    fn reads_blocks() {
        let d = Doc::from_html(r#"<h1>عنوان</h1><p>a &amp; <b>b</b></p><ul class="checklist"><li data-checked="true">x</li><li>y</li></ul><p><br></p><ul><li>z</li></ul>"#);
        assert_eq!(all(&d), ["عنوان", "a & b", "x", "y", "", "z"]);
        assert_eq!(kinds(&d), [Kind::H1, Kind::Text, Kind::Check(true), Kind::Check(false), Kind::Text, Kind::Bullet]);
        assert!(d.styles[d.paras[1].style[4] as usize].bold && !d.styles[d.paras[1].style[0] as usize].bold);
        assert_eq!(d.paras.iter().map(|p| p.first).collect::<Vec<_>>(), [false, false, true, false, false, true]);
    }
    #[test]
    fn reads_tables_pictures_and_callouts() {
        let d = Doc::from_html(r##"<table class="tn-table"><tbody><tr><td>a</td><td><p>b</p></td></tr><tr><td></td><td>d</td></tr></tbody></table><p><img src="tnasset://n/x.png"></p><blockquote class="callout" data-icon="🔥">hot<br>two</blockquote><p><span style="color: rgb(255, 0, 0); font-size: 20px">r</span></p><hr>"##);
        assert_eq!(all(&d), ["a", "b", "", "d", "", "hot\ntwo", "r", "", ""]);
        assert_eq!(d.paras[..4].iter().map(|p| p.cell.map(|c| (c.row, c.col)).unwrap()).collect::<Vec<_>>(), [(0, 0), (0, 1), (1, 0), (1, 1)]);
        assert_eq!((d.tables[0].cols, d.icons[0].as_str(), d.images[0].src.as_str()), (2, "🔥", "tnasset://n/x.png"));
        let s = &d.styles[d.paras[6].style[0] as usize];
        assert_eq!((s.color, s.size), (Some([1., 0., 0., 1.]), Some(20.)));
    }
    #[test]
    fn directions() {
        let d = |s: &str| direction(&s.encode_utf16().collect::<Vec<_>>());
        assert_eq!((d("123 مرحبا hi"), d("- hi مرحبا"), d("12 😀")), (Some(true), Some(false), None));
    }
    #[test]
    fn edits() {
        let mut d = Doc::from_html("<p>one</p><p>اثنان</p><p><b>three</b></p>");
        d.anchor = Pos { p: 0, i: 1 }; d.caret = Pos { p: 2, i: 2 };
        assert_eq!(d.selected_text(), "ne\r\nاثنان\r\nth");
        d.insert("X\nY😀");
        assert_eq!(all(&d), ["oX", "Y😀ree"]);
        assert_eq!(d.caret, Pos { p: 1, i: 3 });
        assert!(d.paras.iter().all(|p| p.text.len() == p.style.len()));
        let mut t = Doc::from_html("<table><tr><td>ab</td><td>cd</td></tr></table>");
        t.anchor = Pos { p: 0, i: 1 }; t.caret = Pos { p: 1, i: 1 };
        t.insert("");
        assert_eq!(all(&t), ["a", "d", ""]);
    }
}
