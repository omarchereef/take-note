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
pub struct Style { pub bold: bool, pub italic: bool, pub underline: bool, pub strike: bool, pub link: bool, pub code: bool, /// where a link leads, 1 above or -1 below the line, and CSS that this program does not show
    pub href: String, pub rise: i8, pub other: String, pub color: Option<[f32; 4]>, pub back: Option<[f32; 4]>, pub size: Option<f32> }

#[derive(Clone, Debug)]
pub struct Para {
    pub text: Vec<u16>, /// index into `styles`, one for each letter
    pub style: Vec<u16>,
    pub kind: Kind, pub level: u8, /// first item of its list
    pub first: bool,
    pub forced: Option<bool>, pub cell: Option<Cell>,
    /// the block of the saved page it belongs to, its place there (None: new or changed too much), and whether it still says the same
    pub block: usize, pub from: Option<From>, pub clean: bool,
}
/// Where a paragraph stands in the saved HTML: its words, the tag of its list item, and what it was.
#[derive(Clone, Copy, Debug)]
pub struct From { inner: (usize, usize), tag: (usize, usize), kind: Kind }
/// A piece of the saved HTML that holds `paras` paragraphs.
pub struct Block { range: (usize, usize), paras: usize }
#[derive(Clone)]
pub struct Table { pub cols: u16, pub header: bool }
#[derive(Clone)]
pub struct Image { pub tag: String, pub src: String, /// in pixels, or in parts of the line
    pub width: Option<f32>, pub part: Option<f32>, pub size: (f32, f32) }
impl Image {
    pub fn new(src: &str, more: &str) -> Image { Image::read(&format!("img src=\"{}\"{more}", escape(src).replace('"', "&quot;"))) }
    fn read(tag: &str) -> Image {
        let w = css(tag, "width").or(attr(tag, "width"));
        Image { tag: format!("<{tag}>"), src: attr(tag, "src").unwrap_or_default(), width: w.as_ref().and_then(|w| w.trim_end_matches("px").parse().ok()), part: w.and_then(|w| w.strip_suffix('%')?.parse::<f32>().ok()).map(|p| p / 100.), size: (0., 0.) }
    }
    /// The same picture, `k` percent of the line wide.
    pub fn sized(&self, k: f32) -> Image {
        let tag = &self.tag[1..self.tag.len() - 1];
        let mut style: String = attr(tag, "style").unwrap_or_default().split(';').filter(|d| !d.trim().is_empty() && !d.trim().starts_with("width")).map(|d| format!("{};", d.trim())).collect();
        style += &format!("width: {k}%");
        let bare = match tag.find(" style=\"") { Some(a) => { let z = tag[a + 8..].find('"').map_or(tag.len(), |z| a + 9 + z); format!("{}{}", &tag[..a], &tag[z..]) } None => tag.into() };
        Image { size: self.size, ..Image::read(&format!("{bare} style=\"{style}\"")) }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
pub struct Pos { pub p: usize, pub i: usize }

pub struct Doc { html: String, blocks: Vec<Block>, pub paras: Vec<Para>, pub styles: Vec<Style>, pub tables: Vec<Table>, pub images: Vec<Image>, pub icons: Vec<String>, pub caret: Pos, pub anchor: Pos,
    /// the look chosen for the next letter
    pub pending: Option<u16>, pub history: crate::edit::History }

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
    /// Plain text, a paragraph for each line.
    pub fn from_text(text: &str) -> Doc {
        let mut d = Doc::from_html("");
        d.paras = text.split('\n').map(|l| { let text: Vec<u16> = l.encode_utf16().collect(); Para { style: vec![0; text.len()], text, kind: Kind::Text, level: 0, first: false, forced: None, cell: None, block: usize::MAX, from: None, clean: false } }).collect();
        d
    }
    pub fn to_text(&self) -> String {
        let mut out = String::with_capacity(self.paras.iter().map(|p| p.text.len() + 1).sum());
        for (i, p) in self.paras.iter().enumerate() { if i > 0 { out.push('\n'); } out.extend(char::decode_utf16(p.text.iter().copied()).map(|c| c.unwrap_or('\u{fffd}'))); }
        out
    }
    /// Tells whether the text is still the one in the file, without keeping a copy of it.
    pub fn text_hash(&self) -> u64 {
        let mut h = 0xcbf29ce484222325u64;
        let mut add = |c: u16| h = (h ^ c as u64).wrapping_mul(0x100000001b3);
        for (i, p) in self.paras.iter().enumerate() { if i > 0 { add(10); } p.text.iter().for_each(|c| add(*c)); }
        h
    }
    /// A place counted in letters from the start of the text, and back.
    pub fn offset(&self, at: Pos) -> usize { self.paras[..at.p].iter().map(|p| p.text.len() + 1).sum::<usize>() + at.i }
    pub fn at_offset(&self, mut n: usize) -> Pos {
        for (p, q) in self.paras.iter().enumerate() { if n <= q.text.len() { return Pos { p, i: n } } n -= q.text.len() + 1; }
        let p = self.paras.len() - 1;
        Pos { p, i: self.len(p) }
    }
    pub fn from_html(html: &str) -> Doc {
        let mut d = Doc { html: html.into(), blocks: vec![], paras: vec![], styles: vec![Style::default()], tables: vec![], images: vec![], icons: vec![], caret: Pos::default(), anchor: Pos::default(), pending: None, history: Default::default() };
        let (mut lists, mut inline, mut blocks): (Vec<(Kind, bool)>, Vec<(String, u16)>, Vec<String>) = Default::default();
        let mut cur: Option<Para> = None;
        let (mut cell, mut in_table) = (None::<Cell>, false);
        let new = |kind, level, first, forced, cell, at: usize, tag: (usize, usize)| Para { text: vec![], style: vec![], kind, level, first, forced, cell, block: 0, from: Some(From { inner: (at, at), tag, kind }), clean: true };
        let mut depth = 0usize;
        d.blocks.push(Block { range: (0, 0), paras: 0 });
        let mut rest = html;
        while !rest.is_empty() {
            let at = html.len() - rest.len();
            let a = rest.find('<').unwrap_or(rest.len());
            let words = unescape(&rest[..a]);
            // the line break between two blocks of the file is not text
            let words = if cur.is_none() { words.trim_start_matches(['\n', '\r']).to_string() } else { words };
            if !words.is_empty() && !(cur.is_none() && words.trim().is_empty()) && !(in_table && cell.is_none()) {
                let p = cur.get_or_insert_with(|| { let mut p = new(Kind::Text, 0, false, None, cell, at, (0, 0)); p.from = None; p });
                let before = p.text.len();
                p.text.extend(words.encode_utf16());
                p.style.extend(std::iter::repeat_n(inline.last().map_or(0, |s| s.1), p.text.len() - before));
            }
            rest = &rest[a..];
            let at = html.len() - rest.len();
            let Some(b) = rest.find('>') else { break };
            let tag = &rest[1..b];
            rest = &rest[b + 1..];
            let close = tag.starts_with('/');
            let name = tag.trim_start_matches('/').split([' ', '/']).next().unwrap_or("").to_lowercase();
            let n = name.as_str();
            let after = html.len() - rest.len();
            // a paragraph ends where a block tag starts
            let straight = inline.is_empty();
            let blocky = BLOCKS.contains(&n) || matches!(n, "ul" | "ol" | "table" | "tbody" | "thead" | "tr" | "hr" | "img");
            if blocky { if let Some(p) = &mut cur { if let Some(f) = &mut p.from { f.inner.1 = at; if !straight { p.from = None; } } } }
            // the empty start of a cell that holds a block of its own
            if blocky && !close && n != "br" && cur.as_ref().is_some_and(|p| p.cell.is_some() && p.kind == Kind::Text && p.text.is_empty() && p.from.is_some_and(|f| f.inner.0 == at)) && !matches!(n, "p" | "div" | "img") { cur = None; }
            // whole blocks of the page are told apart, so that those left alone are saved as they were
            if depth == 0 && !close && blocky && n != "img" {
                d.flush(&mut cur);
                let last = d.blocks.last_mut().unwrap();
                last.range.1 = at;
                d.blocks.push(Block { range: (at, html.len()), paras: 0 });
            }
            if !matches!(n, "br" | "img" | "hr" | "input" | "col" | "wbr") && !tag.starts_with('!') { if close { depth = depth.saturating_sub(1); } else if !tag.ends_with('/') { depth += 1; } }
            let forced = attr(tag, "data-dir").map(|v| v == "rtl");
            match (n, close) {
                ("ul", false) => { d.flush(&mut cur); lists.push((if attr(tag, "class").is_some_and(|c| c.contains("checklist")) { Kind::Check(false) } else { Kind::Bullet }, true)) }
                ("ol", false) => { d.flush(&mut cur); lists.push((Kind::Number, true)) }
                ("ul" | "ol", true) => { lists.pop(); }
                ("table", false) => {
                    d.flush(&mut cur);
                    d.tables.push(Table { cols: 0, header: !attr(tag, "class").is_some_and(|c| c.contains("no-header")) });
                    in_table = true; cell = None;
                }
                ("table", true) => { d.flush(&mut cur); in_table = false; cell = None; }
                ("tr", false) if in_table => cell = Some(Cell { table: d.tables.len() as u16 - 1, row: cell.map_or(0, |c: Cell| c.row + 1), col: u16::MAX }),
                ("hr", _) => { d.flush(&mut cur); d.flush(&mut Some(new(Kind::Rule, 0, false, None, None, at, (0, 0)))); }
                ("img", _) => {
                    // the paragraph around a picture disappears when it holds nothing else
                    if cur.as_ref().is_some_and(|p| p.text.is_empty()) { cur = None; }
                    d.flush(&mut cur);
                    d.images.push(Image::read(tag));
                    d.flush(&mut Some(new(Kind::Image(d.images.len() as u16 - 1), 0, false, None, cell, at, (0, 0))));
                }
                ("br", _) => {
                    let p = cur.get_or_insert_with(|| { let mut p = new(Kind::Text, 0, false, None, cell, at, (0, 0)); p.from = None; p });
                    // the browser keeps an empty line open with a last <br>
                    let mut next = rest;
                    let last = loop {
                        let Some(tag) = next.strip_prefix('<') else { break next.is_empty() };
                        let name = tag.trim_start_matches('/').split(['>', ' ', '/']).next().unwrap_or("").to_lowercase();
                        if BLOCKS.contains(&name.as_str()) || matches!(name.as_str(), "ul" | "ol" | "table" | "hr") { break true }
                        match tag.strip_prefix('/').and_then(|t| t.split_once('>')) { Some((_, after)) => next = after, None => break false }
                    };
                    if !last { p.text.push(10); p.style.push(0); }
                }
                (_, false) if BLOCKS.contains(&n) => {
                    let nested = matches!(blocks.last().map(String::as_str), Some("li" | "blockquote" | "td" | "th" | "div")) && matches!(n, "p" | "div");
                    if cur.as_ref().is_some_and(|p| !nested || !p.text.is_empty()) { d.flush(&mut cur); }
                    blocks.push(name.clone());
                    if matches!(n, "td" | "th") {
                        if let Some(c) = &mut cell { c.col = c.col.wrapping_add(1); let t = &mut d.tables[c.table as usize]; t.cols = t.cols.max(c.col + 1); }
                    }
                    if nested { if let Some(p) = &mut cur { if let Some(f) = &mut p.from { f.inner.0 = after; } continue } }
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
                    cur = Some(new(kind, level, first, forced, cell, after, (at, after)));
                    if !straight { cur.as_mut().unwrap().from = None; }
                }
                (_, true) if BLOCKS.contains(&n) => {
                    if blocks.last() == Some(&name) { blocks.pop(); }
                    // `<p><img></p>` leaves no empty line behind
                    let after_image = d.paras.last().is_some_and(|p| matches!(p.kind, Kind::Image(_)));
                    if after_image && cur.as_ref().is_some_and(|p| p.text.is_empty() && p.from.is_none()) { cur = None; }
                    d.flush(&mut cur);
                }
                ("b" | "strong" | "i" | "em" | "u" | "s" | "strike" | "del" | "a" | "span" | "mark" | "font" | "code" | "sub" | "sup", false) => {
                    let mut s = d.styles[inline.last().map_or(0, |s| s.1) as usize].clone();
                    match n { "b" | "strong" => s.bold = true, "i" | "em" => s.italic = true, "u" => s.underline = true, "s" | "strike" | "del" => s.strike = true, "a" => (s.link, s.underline, s.href) = (true, true, attr(tag, "href").unwrap_or_default()), "sup" => s.rise = 1, "sub" => s.rise = -1, "code" => s.code = true, "mark" => (s.back, s.color) = (Some([1., 1., 0., 1.]), Some([0., 0., 0., 1.])), _ => {} }
                    if let Some(c) = css(tag, "color").or(attr(tag, "color")).and_then(|c| crate::svg::color(&c)) { s.color = Some(c); }
                    if let Some(c) = css(tag, "background-color").or(css(tag, "background")).and_then(|c| crate::svg::color(&c)) { s.back = (c[3] > 0.).then_some(c); }
                    if let Some(w) = css(tag, "font-weight") { s.bold = w == "bold" || w.parse::<u32>().is_ok_and(|w| w >= 600); }
                    if css(tag, "font-style").as_deref() == Some("italic") { s.italic = true; }
                    if let Some(t) = css(tag, "text-decoration").or(css(tag, "text-decoration-line")) { s.underline |= t.contains("underline"); s.strike |= t.contains("line-through"); }
                    if let Some(z) = css(tag, "font-size").and_then(|z| z.trim_end_matches("px").parse().ok()) { s.size = Some(z); }
                    for one in attr(tag, "style").unwrap_or_default().split(';').map(str::trim) {
                        let k = one.split(':').next().unwrap().trim();
                        if one.contains(':') && !matches!(k, "color" | "background-color" | "background" | "font-weight" | "font-style" | "text-decoration" | "text-decoration-line" | "font-size") { s.other.push_str(one); s.other.push(';'); }
                    }
                    if let Some(f) = attr(tag, "face") { s.other.push_str(&format!("font-family:{f};")); }
                    let i = d.styles.iter().position(|x| *x == s).unwrap_or_else(|| { d.styles.push(s); d.styles.len() - 1 });
                    inline.push((name, i as u16));
                }
                (_, true) => if let Some(i) = inline.iter().rposition(|s| s.0 == name) { inline.remove(i); },
                _ => {}
            }
            if depth == 0 && close && blocky {
                d.flush(&mut cur);
                d.blocks.last_mut().unwrap().range.1 = after;
                d.blocks.push(Block { range: (after, html.len()), paras: 0 });
            }
        }
        if let Some(f) = cur.as_mut().and_then(|p| p.from.as_mut()) { f.inner.1 = html.len(); }
        if !inline.is_empty() { if let Some(p) = &mut cur { p.from = None; } }
        d.flush(&mut cur);
        // there is always a line to type in after the last block
        if d.paras.last().is_none_or(|p| p.cell.is_some() || matches!(p.kind, Kind::Rule | Kind::Pre | Kind::Quote | Kind::Callout(_))) { let mut p = new(Kind::Text, 0, false, None, None, 0, (0, 0)); (p.block, p.from) = (usize::MAX, None); d.paras.push(p); }
        d
    }
    /// Ends the paragraph that is being read.
    fn flush(&mut self, cur: &mut Option<Para>) {
        let Some(mut p) = cur.take() else { return };
        p.block = self.blocks.len() - 1;
        self.blocks[p.block].paras += 1;
        self.paras.push(p);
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
                self.paras[p].clean = false;
            }
        } else {
            let (tail, style) = (self.paras[b.p].text.split_off(b.i), self.paras[b.p].style.split_off(b.i));
            let first = &mut self.paras[a.p];
            first.text.truncate(a.i); first.style.truncate(a.i);
            first.text.extend(tail); first.style.extend(style);
            if a != b { first.clean = false; }
            if a.p != b.p && matches!(first.kind, Kind::Rule | Kind::Image(_)) { (first.kind, first.from) = (Kind::Text, None); }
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
                q.clean = false;
                // a table keeps its cells: a new line stays inside
                if q.kind == Kind::Pre || q.cell.is_some() { q.text.insert(i, 10); q.style.insert(i, 0); self.caret.i += 1; } else {
                    let (text, style) = (q.text.split_off(i), q.style.split_off(i));
                    let kind = match q.kind { Kind::Check(_) => Kind::Check(false), k @ (Kind::Bullet | Kind::Number | Kind::Quote) => k, _ => Kind::Text };
                    let next = Para { text, style, kind, level: q.level, first: false, forced: q.forced, cell: q.cell, block: q.block, from: None, clean: false };
                    self.paras.insert(p + 1, next);
                    self.caret = Pos { p: p + 1, i: 0 };
                }
            }
            if line.is_empty() { continue }
            let Pos { p, i } = self.caret;
            let q = &mut self.paras[p];
            if matches!(q.kind, Kind::Rule | Kind::Image(_)) { continue }
            let u: Vec<u16> = line.encode_utf16().collect();
            let like = self.pending.or(q.style.get(i.wrapping_sub(1)).copied()).or(q.style.first().copied()).unwrap_or(0);
            q.clean = false;
            q.text.splice(i..i, u.iter().copied());
            q.style.splice(i..i, std::iter::repeat_n(like, u.len()));
            self.caret.i += u.len();
        }
        (self.anchor, self.pending) = (self.caret, None);
        first
    }
    pub fn selected_text(&self) -> String {
        let (a, b) = self.selection();
        (a.p..=b.p).map(|p| {
            let t = &self.paras[p].text;
            String::from_utf16_lossy(&t[if p == a.p { a.i } else { 0 }..if p == b.p { b.i } else { t.len() }])
        }).collect::<Vec<_>>().join("\r\n")
    }
    /// Ticks or clears a list item.
    pub fn toggle(&mut self, p: usize) {
        let q = &mut self.paras[p];
        if let Kind::Check(on) = q.kind { q.kind = Kind::Check(!on); q.clean = false; }
    }
    /// The words alone, as TakeNote keeps them for search and previews: list marks, icons and table bars included.
    pub fn plain(&self) -> String {
        let mut out = String::new();
        let numbers = crate::edit::numbers(&self.paras);
        for (i, p) in self.paras.iter().enumerate() {
            if i > 0 {
                let beside = match (p.cell, self.paras[i - 1].cell) { (Some(a), Some(b)) if a.table == b.table && a.row == b.row => if a.col == b.col { Some(" ") } else { Some(" | ") }, _ => None };
                out.push_str(beside.unwrap_or("\n"));
            }
            match p.kind {
                Kind::Check(true) => out.push_str("☑ "),
                Kind::Check(false) => out.push_str("☐ "),
                Kind::Bullet => out.push_str("• "),
                Kind::Number => out.push_str(&format!("{}. ", numbers[i])),
                Kind::Callout(i) => { out.push_str(&self.icons[i as usize]); out.push(' '); }
                Kind::Rule => out.push_str("———"),
                _ => {}
            }
            let text = String::from_utf16_lossy(&p.text);
            if p.cell.is_some() { out.push_str(&text.replace('\n', " ")); } else { out.push_str(&text); }
        }
        out
    }
    /// What the note file keeps in `text`.
    pub fn saved_text(&self) -> String {
        let mut t = self.plain();
        while t.contains("\n\n\n") { t = t.replace("\n\n\n", "\n\n"); }
        t.trim().into()
    }
    /// Words and letters, for the status bar.
    pub fn count(&self) -> (usize, usize) {
        let t = self.plain();
        (t.split_whitespace().count(), t.trim_end().chars().filter(|c| *c != '\n').map(char::len_utf16).sum())
    }

    // ---------- back to HTML ----------
    /// The page to save. Blocks that were not touched are copied letter by letter from the page that was opened,
    /// in the others only the changed words are replaced, and what is new is written in the form TakeNote uses.
    pub fn to_html(&self) -> String {
        let mut out = String::new();
        let (mut next, mut i) = (0, 0);
        while i < self.paras.len() {
            let n = self.paras[i].block;
            // items that joined the list before are written with it
            let joined = |j: usize| { let (a, b) = (&self.paras[j - 1], &self.paras[j]); b.kind.list() && !b.first && a.kind.list() && a.cell.is_none() && b.cell.is_none() };
            let end = (i + 1..self.paras.len()).find(|&j| self.paras[j].block != self.paras[j - 1].block && !joined(j)).unwrap_or(self.paras.len());
            let own = &self.paras[i..end];
            i = end;
            let (n, last) = (own.iter().map(|p| p.block).min().unwrap(), own.iter().map(|p| p.block).filter(|b| *b != usize::MAX).max().unwrap_or(n));
            if n == usize::MAX {
                // the line that was only offered to type in
                if i < self.paras.len() || own.len() > 1 || !own[0].text.is_empty() || own[0].kind != Kind::Text { self.write(own, &mut out); }
                continue;
            }
            // what lies between the blocks and holds no paragraph
            while next < n { if self.blocks[next].paras == 0 { out.push_str(self.part(self.blocks[next].range)); } next += 1; }
            next = next.max(last + 1);
            let whole = last == n && own.len() == self.blocks[n].paras && own.iter().all(|p| p.clean || p.from.is_some());
            if !whole { self.write(own, &mut out); continue }
            let mut at = self.blocks[n].range.0;
            for p in own.iter().filter(|p| !p.clean) {
                let f = p.from.unwrap();
                if p.kind != f.kind {
                    let tag = self.part(f.tag);
                    let bare = match tag.find(" data-checked=") { Some(a) => { let z = tag[a + 15..].find('"').map_or(tag.len() - 1, |z| a + 16 + z); format!("{}{}", &tag[..a], &tag[z..]) } None => tag.into() };
                    out.push_str(self.part((at, f.tag.0)));
                    out.push_str(&format!("{} data-checked=\"{}\">", &bare[..bare.len() - 1], p.kind == Kind::Check(true)));
                    at = f.tag.1;
                }
                if !matches!(p.kind, Kind::Rule | Kind::Image(_)) {
                    out.push_str(self.part((at, f.inner.0)));
                    self.words(p, &mut out);
                    at = f.inner.1;
                }
            }
            out.push_str(self.part((at, self.blocks[n].range.1)));
        }
        while next < self.blocks.len() { if self.blocks[next].paras == 0 { out.push_str(self.part(self.blocks[next].range)); } next += 1; }
        if out == "<p><br></p>" { out.clear(); }
        out
    }
    fn part(&self, r: (usize, usize)) -> &str { &self.html[r.0..r.1] }

    /// Writes paragraphs anew.
    pub fn write(&self, own: &[Para], out: &mut String) {
        let mut open: Vec<(&str, Kind, bool)> = vec![]; // lists around: tag, kind, whether an item is open
        fn close(open: &mut Vec<(&str, Kind, bool)>, to: usize, out: &mut String) {
            while open.len() > to { let (tag, _, item) = open.pop().unwrap(); if item { out.push_str("</li>"); } out.push_str(&format!("</{tag}>")); }
        }
        let mut i = 0;
        while i < own.len() {
            let p = &own[i];
            let dir = match p.forced { Some(true) => " data-dir=\"rtl\"", Some(false) => " data-dir=\"ltr\"", None => "" };
            if let Kind::Check(_) | Kind::Bullet | Kind::Number = p.kind {
                let level = p.level as usize;
                close(&mut open, level + 1, out);
                if open.len() == level + 1 && (std::mem::discriminant(&open[level].1) != std::mem::discriminant(&p.kind) || p.first) { close(&mut open, level, out); }
                while open.len() < level + 1 {
                    let (tag, class) = match p.kind { Kind::Number => ("ol", ""), Kind::Bullet => ("ul", ""), _ => ("ul", " class=\"checklist\"") };
                    out.push_str(&format!("<{tag}{class}>"));
                    open.push((tag, p.kind, false));
                }
                if std::mem::replace(&mut open[level].2, true) { out.push_str("</li>"); }
                out.push_str(&format!("<li{dir}{}>", if p.kind == Kind::Check(true) { " data-checked=\"true\"" } else { "" }));
                self.words(p, out);
                i += 1;
                continue;
            }
            close(&mut open, 0, out);
            if let Some(c) = p.cell {
                let end = (i..own.len()).find(|&j| own[j].cell.is_none_or(|k| k.table != c.table)).unwrap_or(own.len());
                out.push_str(if self.tables[c.table as usize].header { "<table class=\"tn-table\"><tbody>" } else { "<table class=\"tn-table no-header\"><tbody>" });
                for row in own[i..end].chunk_by(|a, b| a.cell.unwrap().row == b.cell.unwrap().row) {
                    out.push_str("<tr>");
                    for cell in row.chunk_by(|a, b| a.cell == b.cell) {
                        out.push_str("<td>");
                        let all_text = cell.iter().all(|p| matches!(p.kind, Kind::Text | Kind::Image(_)) && p.forced.is_none());
                        if !all_text { let inner: Vec<Para> = cell.iter().map(|p| Para { cell: None, ..p.clone() }).collect(); self.write(&inner, out); }
                        else { for p in cell { if let Kind::Image(n) = p.kind { out.push_str(&self.images[n as usize].tag) } else if cell.len() > 1 { out.push_str("<p>"); self.words(p, out); out.push_str("</p>"); } else { self.words(p, out) } } }
                        out.push_str("</td>");
                    }
                    out.push_str("</tr>");
                }
                out.push_str("</tbody></table>");
                i = end;
                continue;
            }
            match p.kind {
                Kind::Rule => out.push_str("<hr>"),
                Kind::Image(n) => { out.push_str("<p>"); out.push_str(&self.images[n as usize].tag); out.push_str("</p>"); }
                Kind::Quote => {
                    let end = (i..own.len()).find(|&j| own[j].kind != Kind::Quote).unwrap_or(own.len());
                    out.push_str(&format!("<blockquote{dir}>"));
                    if end - i == 1 { self.words(p, out); } else { for p in &own[i..end] { out.push_str("<p>"); self.words(p, out); out.push_str("</p>"); } }
                    out.push_str("</blockquote>");
                    i = end;
                    continue;
                }
                Kind::Callout(n) => { out.push_str(&format!("<blockquote class=\"callout\" data-icon=\"{}\"{dir}>", escape(&self.icons[n as usize]).replace('"', "&quot;"))); self.words(p, out); out.push_str("</blockquote>"); }
                Kind::Pre => { out.push_str("<pre data-dir=\"ltr\" dir=\"ltr\">"); self.words(p, out); out.push_str("</pre>"); }
                k => {
                    let tag = match k { Kind::H1 => "h1", Kind::H2 => "h2", Kind::H3 => "h3", _ => "p" };
                    out.push_str(&format!("<{tag}{dir}>")); self.words(p, out); out.push_str(&format!("</{tag}>"));
                }
            }
            i += 1;
        }
        close(&mut open, 0, out);
    }
    /// The words of a paragraph with their looks.
    fn words(&self, p: &Para, out: &mut String) {
        if p.text.is_empty() { return out.push_str("<br>") }
        let mut i = 0;
        while i < p.text.len() {
            let k = p.style[i];
            let end = (i..p.text.len()).find(|&j| p.style[j] != k).unwrap_or(p.text.len());
            let s = &self.styles[k as usize];
            let mut css = String::new();
            let rgb = |c: [f32; 4]| { let [r, g, b] = [c[0], c[1], c[2]].map(|v| (v * 255.).round() as u8); if c[3] < 1. { format!("rgba({r}, {g}, {b}, {})", (c[3] * 1000.).round() / 1000.) } else { format!("rgb({r}, {g}, {b})") } };
            if let Some(c) = s.color { css += &format!("color: {};", rgb(c)); }
            if let Some(c) = s.back { css += &format!("background-color: {};", rgb(c)); }
            if let Some(z) = s.size { css += &format!("font-size: {z}px;"); }
            css += &s.other;
            let mut tags: Vec<(&str, String)> = vec![];
            if s.link { tags.push(("a", if s.href.is_empty() { String::new() } else { format!(" href=\"{}\"", escape(&s.href).replace('"', "&quot;")) })); }
            for (on, tag) in [(s.bold, "b"), (s.italic, "i"), (s.underline && !s.link, "u"), (s.strike, "strike"), (s.code, "code"), (s.rise > 0, "sup"), (s.rise < 0, "sub")] { if on { tags.push((tag, String::new())); } }
            if !css.is_empty() { tags.push(("span", format!(" style=\"{}\"", css.trim_end_matches(';').replace('"', "&quot;")))); }
            for (t, a) in &tags { out.push_str(&format!("<{t}{a}>")); }
            let text = escape(&String::from_utf16_lossy(&p.text[i..end]));
            if p.kind == Kind::Pre { out.push_str(&text); } else { out.push_str(&text.replace('\n', "<br>")); }
            for (t, _) in tags.iter().rev() { out.push_str(&format!("</{t}>")); }
            i = end;
        }
        // a break at the very end needs another one to show its empty line
        if p.text.last() == Some(&10) && p.kind != Kind::Pre { out.push_str("<br>"); }
    }
}

fn escape(s: &str) -> String { s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('\u{a0}', "&nbsp;") }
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
    fn plain_text() {
        let s = "one\n\nاثنان\n😀 last";
        let mut d = Doc::from_text(s);
        let h = d.text_hash();
        assert_eq!((d.to_text().as_str(), d.paras.len()), (s, 4));
        for n in 0..s.encode_utf16().count() + 1 { let at = d.at_offset(n); assert_eq!(d.offset(at), n); }
        d.caret = d.at_offset(4); d.anchor = d.caret;
        d.type_in("a\nb");
        d.enter(false);
        assert_eq!(d.to_text(), "one\na\nb\n\nاثنان\n😀 last");
        assert_ne!(d.text_hash(), h);
        while d.undo(false) {}
        assert_eq!(d.text_hash(), h);
        assert_eq!(Doc::from_text("").to_text(), "");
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

    const PAGE: &str = r##"<h1>عنوان</h1>
<p>one <b>two</b> &amp; <a href="https://a.b/?x=1&amp;y=2">link</a><br></p><p data-dir="rtl"><span style="color: rgb(255, 0, 0); letter-spacing: 1px">red</span></p><ul class="checklist"><li data-checked="true">a</li><li>b<ul><li>in</li></ul></li></ul><hr><p><img class="sketch" data-sketch="1" src="tnasset://n/x.png" style="width:120px"></p><blockquote class="callout" data-icon="🔥">hot<br>two</blockquote><table class="tn-table" data-w="3"><tbody><tr><th width="10">h</th><td><p>c</p></td></tr></tbody></table><pre dir="ltr">x &lt; y
z</pre>loose <i>text</i><p><br></p>"##;
    fn at(d: &mut Doc, p: usize, i: usize) { d.caret = Pos { p, i }; d.anchor = d.caret; }
    #[test]
    fn saves_untouched_pages_as_they_were() { assert_eq!(Doc::from_html(PAGE).to_html(), PAGE); }
    #[test]
    fn typing_changes_only_its_words() {
        for (p, text) in all(&Doc::from_html(PAGE)).iter().enumerate() {
            let mut d = Doc::from_html(PAGE);
            if matches!(d.paras[p].kind, Kind::Rule | Kind::Image(_)) { continue }
            let i = d.len(p);
            at(&mut d, p, i);
            d.insert("Z<");
            let html = d.to_html();
            let back = Doc::from_html(&html);
            let mut want = all(&Doc::from_html(PAGE));
            want[p] = format!("{text}Z<");
            assert_eq!(all(&back), want, "{html}");
            assert_eq!(kinds(&back), kinds(&d));
            for keep in ["data-w=\"3\"", "width=\"10\"", "data-sketch=\"1\"", "href=\"https://a.b/?x=1&amp;y=2\"", "letter-spacing: 1px"] { assert!(html.contains(keep), "{keep} lost in {html}"); }
        }
    }
    #[test]
    fn enter_and_joining_survive_a_save() {
        let n = Doc::from_html(PAGE).paras.len();
        for p in 0..n {
            for join in [false, true] {
                let mut d = Doc::from_html(PAGE);
                if join { if p == 0 || d.paras[p].cell != d.paras[p - 1].cell { continue } d.anchor = Pos { p: p - 1, i: d.len(p - 1) }; d.caret = Pos { p, i: 0 }; d.insert(""); } else { at(&mut d, p, 0); d.insert("new\nline"); }
                let back = Doc::from_html(&d.to_html());
                assert_eq!(all(&back), all(&d), "{p} {join} {}", d.to_html());
                assert_eq!(back.paras.iter().map(|p| (p.kind, p.level, p.cell, p.forced)).map(|x| format!("{x:?}")).collect::<Vec<_>>(), d.paras.iter().map(|p| (p.kind, p.level, p.cell, p.forced)).map(|x| format!("{x:?}")).collect::<Vec<_>>(), "{p} {join} {}", d.to_html());
                assert!(d.to_html().contains("href=\"https://a.b/?x=1&amp;y=2\""));
            }
        }
    }
    #[test]
    fn ticks_and_new_notes() {
        let mut d = Doc::from_html(PAGE);
        d.toggle(3); d.toggle(4);
        let h = d.to_html();
        assert!(h.contains(r#"<li data-checked="false">a</li><li data-checked="true">b<ul>"#), "{h}");
        let mut d = Doc::from_html("");
        assert_eq!((d.to_html(), d.paras.len()), (String::new(), 1));
        d.insert("مرحبا\nb & c");
        assert_eq!(d.to_html(), "<p>مرحبا</p><p>b &amp; c</p>");
        assert_eq!(d.saved_text(), "مرحبا\nb & c");
        d.anchor = Pos::default();
        d.insert("");
        assert_eq!(d.to_html(), "");
    }
    #[test]
    fn random_edits_survive_a_save() {
        let mut x = 7u32;
        let mut rnd = |n: usize| { x = x.wrapping_mul(1664525).wrapping_add(1013904223); (x >> 8) as usize % n.max(1) };
        for round in 0..3000 {
            let mut d = Doc::from_html(PAGE);
            for _ in 0..1 + rnd(5) {
                let mut spot = |d: &Doc| { let p = rnd(d.paras.len()); Pos { p, i: rnd(d.len(p) + 1) } };
                d.caret = spot(&d);
                d.anchor = if round % 2 == 0 { spot(&d) } else { d.caret };
                d.insert(["", "a", "\n", "x\ny", "\n\n"][rnd(5)]);
                if rnd(4) == 0 { let p = rnd(d.paras.len()); d.toggle(p); }
            }
            let html = d.to_html();
            let clean = |d: &Doc| { let mut a: Vec<String> = all(d).into_iter().zip(&d.paras).map(|(t, p)| format!("{:?} {t}", p.kind).replace(|c: char| c.is_ascii_digit(), "")).collect(); while a.last().is_some_and(|l| l == "Text ") { a.pop(); } a };
            assert_eq!(clean(&Doc::from_html(&html)), clean(&d), "round {round}: {html}");
        }
    }
}
