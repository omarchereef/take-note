//! One open note: cover, icon, title, text with its formatting, and typing.
use crate::{
    doc::{direction, Cell, Doc, Kind, Pos},
    field::Field,
    gfx::{boxes, fade, measure, r, rgba, Align, Face, Gfx, R},
    library::s,
    look::{asset, cover, date, pattern, t, Theme},
    over::Target,
    ui::{Act, App, Focus},
};
use serde_json::Value;
use windows::Win32::Graphics::DirectWrite::*;

#[derive(Default)]
pub struct Line { layout: Option<IDWriteTextLayout>, rtl: bool, list_rtl: bool, /// text box, from the top of the page
    pub x: f32, pub y: f32, w: f32, h: f32, /// box of the whole block (background, cell)
    pub area: R, number: usize, /// whether `h` is measured or guessed already
    known: bool, /// misspelled words, the question that asks for them (0: not asked yet), and how long the text was then
    pub wrong: crate::spell::Wrong, pub asked: u32, letters: u32 }

pub struct Open {
    pub note: Value, pub doc: Doc, pub lines: Vec<Line>, pub scroll: f32, pub content_h: f32, pub goal_x: Option<f32>,
    /// the name as it is typed, and which properties were changed here since the last save
    pub title: Field, mine: Vec<&'static str>, pub zoom: f32,
    width: f32, size: f32, weight: u16, line: f32, count: (usize, usize),
    /// changed since the last save, and whether that save failed
    pub touched: bool, pub failed: bool,
    /// set when the tab shows a text file instead of a note
    pub file: Option<File>,
}
#[derive(Default)]
pub struct File { pub path: String, pub name: String, pub eol: String, pub encoding: String, pub dir: Option<bool>, /// what the file holds, and whether the text differs from it
    pub saved: u64, pub dirty: bool, pub wrap: bool, /// how far lines that are not wrapped are moved to the side, and how far they can be
    pub side: f32, pub most: (f32, f32), /// lines and letters
    pub size: usize }

impl Open {
    pub fn new(note: Value, settings: &Value, g: &Gfx, store: &crate::store::Store) -> Open {
        let mut doc = Doc::from_html(s(&note, "html"));
        for i in &mut doc.images { i.size = asset(store, &i.src).and_then(|p| g.picture_size(&p)).unwrap_or((0., 0.)); }
        let mut title = Field::new(s(&note, "title"));
        title.go(0, false);
        let mut o = Open {
            title, mine: vec![], zoom: 1., size: 16., weight: 400, line: 1.7,
            lines: doc.paras.iter().map(|_| Line::default()).collect(), count: doc.count(), doc, note, scroll: 0., content_h: 0., goal_x: None, width: 0., touched: false, failed: false, file: None,
        };
        o.measure(settings);
        o
    }
    pub fn text_file(text: &str, file: File, settings: &Value) -> Open {
        let doc = Doc::from_text(text);
        let mut o = Open {
            title: Field::default(), mine: vec![], zoom: 1., size: 16., weight: 400, line: 1.6, lines: doc.paras.iter().map(|_| Line::default()).collect(), count: (0, 0), note: Value::Null, scroll: 0., content_h: 0., goal_x: None, width: 0., touched: false, failed: false,
            file: Some(File { saved: doc.text_hash(), size: letters(&doc), ..file }), doc,
        };
        o.measure(settings);
        o
    }
    pub fn text(&self, k: &str) -> &str { s(&self.note, k) }
    /// A number of the note's own font, or the one of the settings.
    pub fn pick(&self, settings: &Value, k: &str, d: &str, or: f64) -> f64 { self.note["font"][k].as_f64().or(settings[d].as_f64()).unwrap_or(or) }
    /// Takes over the font size, weight and zoom.
    pub fn measure(&mut self, settings: &Value) {
        self.size = self.pick(settings, "size", "fontSize", 16.) as f32 * self.zoom;
        self.weight = self.pick(settings, "weight", "fontWeight", 400.) as u16;
        self.line = if self.file.is_some() { 1.6 } else { settings["lineHeight"].as_f64().unwrap_or(1.7) as f32 };
        if let Some(f) = &mut self.file { f.wrap = settings["wordWrap"] != false; f.side = 0.; }
        self.drop_layouts();
    }
    pub fn set(&mut self, k: &'static str, v: Value) { self.note[k] = v; if !self.mine.contains(&k) { self.mine.push(k); } }
    /// Nothing written yet, not even a title.
    pub fn empty(&self) -> bool { self.file.is_none() && self.title.str().trim().is_empty() && self.bare() }
    pub fn bare(&self) -> bool { self.doc.paras.iter().all(|p| !matches!(p.kind, Kind::Image(_)) && p.text.iter().all(|c| char::from_u32(*c as u32).is_some_and(char::is_whitespace))) }
    pub fn font(&self, settings: &Value) -> String { let f = s(&self.note["font"], "family"); if f.is_empty() { s(settings, "fontFamily") } else { f }.into() }
    pub fn drop_layouts(&mut self) { self.lines.iter_mut().for_each(|l| { l.layout = None; l.known = false; }); }
    /// Moves lines that are not wrapped to the side.
    pub fn slide(&mut self, by: f32) { if let Some(f) = &mut self.file { f.side = (f.side + by).clamp(f.most.0, f.most.1); } }
    /// Brings the caret of a long line into view.
    pub fn slide_to_caret(&mut self, x: f32, w: f32) {
        let cx = self.caret().0;
        let Some(f) = &mut self.file else { return };
        let at = cx + f.side - x; // as if nothing were moved
        f.side = if at >= 0. && at <= w { 0. } else if at - f.side < 0. { at - 20. } else if at - f.side > w { at - w + 20. } else { f.side };
    }
    /// Lines of a text file. Only those near the window are laid out, so a long file costs little memory.
    fn arrange_file(&mut self, g: &Gfx, c: &Theme, x: f32, top: f32, w: f32, ar: bool, view: f32) {
        if self.width != w { self.width = w; self.drop_layouts(); }
        let f = self.file.as_ref().unwrap();
        let (wrap, side, dir) = (f.wrap, if f.wrap { 0. } else { f.side }, f.dir);
        let (mut y, mut before, one) = (top, ar, self.size * self.line);
        let (near, far) = (self.scroll - view, self.scroll + 2. * view);
        let mut most = (0f32, 0f32);
        for i in 0..self.doc.paras.len() {
            let p = &self.doc.paras[i];
            let rtl = dir.or_else(|| direction(&p.text)).unwrap_or(before);
            before = rtl;
            if !self.lines[i].known { self.lines[i].h = if wrap { (p.text.len() as f32 * self.size * 0.5 / w).ceil().max(1.) * one } else { one }; self.lines[i].known = true; }
            if y + self.lines[i].h >= near && y <= far {
                let fresh = self.lines[i].layout.is_none() || self.lines[i].rtl != rtl;
                self.shape(g, c, i, w, rtl, false);
                let l = &mut self.lines[i];
                if let (Some(t), true) = (&l.layout, fresh) { unsafe { if !wrap { let _ = t.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP); } let _ = t.SetIncrementalTabStop(self.size * 1.1); } l.h = if wrap { measure(t).1.max(one) } else { one }; }
                if let (Some(t), false) = (&l.layout, wrap) { let over = (measure(t).0 - w + 20.).max(0.); if over > 20. { if rtl { most.0 = most.0.min(-over) } else { most.1 = most.1.max(over) } } }
            } else { self.lines[i].layout = None; self.lines[i].rtl = rtl; }
            let l = &mut self.lines[i];
            (l.x, l.y) = (x - side, y);
            l.area = r(x, y, w, l.h);
            y += l.h;
        }
        self.content_h = y;
        if let Some(f) = &mut self.file { f.most = (most.0.min(f.side), most.1.max(f.side)); }
    }
    fn scale(k: Kind) -> f32 { match k { Kind::H1 => 1.6, Kind::H2 => 1.3, Kind::H3 => 1.1, Kind::Pre => 0.88, _ => 1. } }

    /// Lays out changed paragraphs and places every block, like the page's CSS. `x`, `w`: the text column.
    pub fn arrange(&mut self, g: &Gfx, c: &Theme, x: f32, top: f32, w: f32, ar: bool) {
        if self.width != w { self.width = w; self.drop_layouts(); }
        let em = self.size;
        let (mut y, mut margin, mut before) = (top, 0f32, ar);
        let (mut list_rtl, mut number) = (ar, 0);
        let numbers = crate::edit::numbers(&self.doc.paras);
        let mut i = 0;
        while i < self.doc.paras.len() {
            if let Some(cell) = self.doc.paras[i].cell {
                let end = (i..self.doc.paras.len()).find(|&j| self.doc.paras[j].cell.is_none_or(|k| k.table != cell.table)).unwrap_or(self.doc.paras.len());
                y += if i == 0 { 0. } else { margin.max(0.6 * em) };
                y = self.table(g, c, i..end, x, y, w, ar, &mut before) ;
                margin = 0.6 * em;
                i = end;
                continue;
            }
            let p = &self.doc.paras[i];
            let kind = p.kind;
            let rtl = p.forced.or_else(|| direction(&p.text)).unwrap_or(before);
            before = rtl;
            let z = em * Self::scale(kind);
            let list = matches!(kind, Kind::Check(_) | Kind::Bullet | Kind::Number);
            if kind == Kind::Number { number = numbers[i]; }
            if list && (p.first || i == 0 || !matches!(self.doc.paras[i - 1].kind, Kind::Check(_) | Kind::Bullet | Kind::Number)) { list_rtl = rtl; }
            let last = list && self.doc.paras.get(i + 1).is_none_or(|n| n.first || !matches!(n.kind, Kind::Check(_) | Kind::Bullet | Kind::Number));
            let (mt, mb) = match kind {
                Kind::Text => (0., 0.35 * z),
                Kind::H1 | Kind::H2 => (0.6 * z, 0.3 * z),
                Kind::H3 => (0.5 * z, 0.25 * z),
                Kind::Check(_) | Kind::Bullet | Kind::Number => (if p.first { 0.2 } else { 0.15 } * em, if last { 0.5 } else { 0.15 } * em),
                Kind::Quote | Kind::Image(_) => (0.4 * em, 0.4 * em),
                Kind::Callout(_) | Kind::Pre => (0.5 * z, 0.5 * z),
                Kind::Rule => (em, em),
            };
            y += if i == 0 { 0. } else { margin.max(mt) };
            margin = mb;
            // space inside the block: at the start and end side of the line, and above/below
            let (start, end, pad) = match kind {
                Kind::Check(_) => (1.9 * em, 0., 0.), Kind::Quote => (3. + em, em, 0.2 * em), Kind::Callout(_) => (2.8 * em, em, 0.7 * em), Kind::Pre => (z, z, 0.8 * z), _ => (0., 0., 0.),
            };
            let (mut bx, mut bw) = (x, w);
            if list {
                let d = (if let Kind::Check(_) = kind { 0.2 } else { 1.6 } + 1.6 * p.level as f32) * em;
                bw -= d;
                if !list_rtl { bx += d; }
            }
            if let Kind::Image(n) = kind {
                let m = &self.doc.images[n as usize];
                let iw = m.part.map(|p| p * bw).or(m.width).unwrap_or(m.size.0).min(bw);
                let ih = if m.size.0 > 0. { iw * m.size.1 / m.size.0 } else { 0. };
                let ix = if rtl { bx + bw - iw } else { bx };
                self.lines[i] = Line { rtl, x: ix, y, w: iw, h: ih, area: r(ix, y, iw, ih), ..Default::default() };
                y += ih; i += 1;
                continue;
            }
            if kind == Kind::Rule { self.lines[i] = Line { rtl, x: bx, y, w: bw, h: 1., area: r(bx, y, bw, 1.), ..Default::default() }; y += 1.; i += 1; continue }
            let ltr = kind == Kind::Pre;
            self.shape(g, c, i, bw - start - end, rtl && !ltr, false);
            let l = &mut self.lines[i];
            (l.list_rtl, l.number) = (list_rtl, number);
            l.x = if l.rtl { bx + end } else { bx + start };
            l.y = y + pad;
            l.area = r(bx, y, bw, l.h + 2. * pad);
            y += l.area.h;
            i += 1;
        }
        self.content_h = y;
    }

    fn table(&mut self, g: &Gfx, c: &Theme, range: std::ops::Range<usize>, x: f32, top: f32, w: f32, ar: bool, before: &mut bool) -> f32 {
        let em = self.size;
        let cell = |p: usize, o: &Open| -> Cell { o.doc.paras[p].cell.unwrap() };
        let tb = &self.doc.tables[cell(range.start, self).table as usize];
        let (cols, header) = (tb.cols.max(1) as f32, tb.header);
        let cw = (w - 1.) / cols;
        let (px, py) = (0.65 * em + 0.5, 0.4 * em + 0.5);
        let mut y = top + 0.5;
        let mut i = range.start;
        while i < range.end {
            let row = cell(i, self).row;
            let end = (i..range.end).find(|&j| cell(j, self).row != row).unwrap_or(range.end);
            let (mut tall, mut from, mut col) = (0f32, 0f32, u16::MAX);
            for p in i..end {
                let k = cell(p, self);
                if k.col != col { (col, from) = (k.col, 0.); }
                let q = &self.doc.paras[p];
                let rtl = q.forced.or_else(|| direction(&q.text)).unwrap_or(*before);
                *before = rtl;
                self.shape(g, c, p, cw - 2. * px, rtl, header && row == 0);
                let l = &mut self.lines[p];
                let cx = x + 0.5 + if ar { w - 1. - cw * (col + 1) as f32 } else { cw * col as f32 };
                (l.x, l.y) = (cx + px, y + py + from);
                l.area = r(cx, y, cw, 0.);
                from += l.h;
                tall = tall.max(from);
            }
            for p in i..end { self.lines[p].area.h = tall + 2. * py; }
            y += tall + 2. * py;
            i = end;
        }
        y + 0.5
    }

    /// Makes the text layout of a paragraph when it changed.
    fn shape(&mut self, g: &Gfx, c: &Theme, i: usize, w: f32, rtl: bool, head: bool) {
        let p = &self.doc.paras[i];
        let l = &mut self.lines[i];
        if l.layout.is_some() && l.rtl == rtl && l.w == w { return }
        (l.rtl, l.w) = (rtl, w);
        let z = self.size * Self::scale(p.kind);
        let face = if p.kind == Kind::Pre { Face::Mono } else { Face::Note };
        let weight = if matches!(p.kind, Kind::H1 | Kind::H2 | Kind::H3) { 700 } else if head { 600 } else { self.weight };
        let Ok(t) = g.layout(&p.text, face, z, weight, z * self.line, w, rtl) else { return };
        let all = DWRITE_TEXT_RANGE { startPosition: 0, length: p.text.len() as u32 };
        unsafe {
            if p.kind == Kind::Check(true) { let _ = t.SetStrikethrough(true, all); }
            let mut a = 0;
            while a < p.style.len() {
                let k = p.style[a];
                let b = p.style[a..].iter().position(|x| *x != k).map_or(p.style.len(), |n| a + n);
                let st = &self.doc.styles[k as usize];
                let q = DWRITE_TEXT_RANGE { startPosition: a as u32, length: (b - a) as u32 };
                if st.bold { let _ = t.SetFontWeight(DWRITE_FONT_WEIGHT_BOLD, q); }
                if st.italic { let _ = t.SetFontStyle(DWRITE_FONT_STYLE_ITALIC, q); }
                if st.underline { let _ = t.SetUnderline(true, q); }
                if st.strike { let _ = t.SetStrikethrough(true, q); }
                if let Some(z) = st.size { let _ = t.SetFontSize(z, q); }
                if st.code { let _ = t.SetFontFamilyName(windows::core::w!("Consolas"), q); }
                if let Some(b) = st.color.or(st.link.then_some(c.accent)).and_then(|c| g.brush(c).ok()) { let _ = t.SetDrawingEffect(&b, q); }
                a = b;
            }
        }
        l.h = measure(&t).1.max(z * self.line);
        l.layout = Some(t);
    }

    /// The place in the text under a point of the page.
    pub fn hit(&self, x: f32, y: f32) -> Pos {
        // the nearest block, and in a table the nearest cell
        let far = |l: &Line| { let a = l.area; ((a.y - y).max(y - a.y - a.h).max(0.), (a.x - x).max(x - a.x - a.w).max(0.), (l.y - y).max(y - l.y - l.h).max(0.)) };
        let Some(p) = (0..self.lines.len()).min_by(|&a, &b| far(&self.lines[a]).partial_cmp(&far(&self.lines[b])).unwrap()) else { return Pos::default() };
        let l = &self.lines[p];
        let (mut tr, mut ins, mut m) = Default::default();
        if let Some(t) = &l.layout { unsafe { let _ = t.HitTestPoint(x - l.x, (y - l.y).clamp(0., l.h - 1.), &mut tr, &mut ins, &mut m); } }
        let m: DWRITE_HIT_TEST_METRICS = m;
        Pos { p, i: (m.textPosition as usize + if tr.as_bool() { m.length as usize } else { 0 }).min(self.doc.len(p)) }
    }
    pub fn rtl(&self, p: usize) -> bool { self.lines[p].rtl }
    /// The place in paragraph `p` nearest to a point.
    pub fn hit_in(&self, p: usize, x: f32, y: f32) -> Pos {
        let l = &self.lines[p];
        let (mut tr, mut ins, mut m) = Default::default();
        if let Some(t) = &l.layout { unsafe { let _ = t.HitTestPoint(x - l.x, (y - l.y).clamp(0., l.h - 1.), &mut tr, &mut ins, &mut m); } }
        let m: DWRITE_HIT_TEST_METRICS = m;
        Pos { p, i: (m.textPosition as usize + if tr.as_bool() { m.length as usize } else { 0 }).min(self.doc.len(p)) }
    }
    /// One letter (with its marks) before or after the caret.
    pub fn step(&self, forward: bool) -> Pos {
        let Pos { p, i } = self.doc.caret;
        if forward && i >= self.doc.len(p) { return if p + 1 < self.doc.paras.len() { Pos { p: p + 1, i: 0 } } else { self.doc.caret } }
        if !forward && i == 0 { return if p > 0 { Pos { p: p - 1, i: self.doc.len(p - 1) } } else { self.doc.caret } }
        let (mut x, mut y, mut m) = (0., 0., DWRITE_HIT_TEST_METRICS::default());
        if let Some(t) = &self.lines[p].layout { unsafe { let _ = t.HitTestTextPosition(if forward { i } else { i - 1 } as u32, false, &mut x, &mut y, &mut m); } }
        Pos { p, i: if forward { (m.textPosition + m.length.max(1)) as usize } else { m.textPosition as usize }.min(self.doc.len(p)) }
    }
    /// Caret on the page: x, y, height.
    pub fn caret(&self) -> (f32, f32, f32) { self.place(self.doc.caret) }
    pub fn place(&self, Pos { p, i }: Pos) -> (f32, f32, f32) {
        let l = &self.lines[p];
        let (mut x, mut y, mut m) = (0., 0., DWRITE_HIT_TEST_METRICS::default());
        if let Some(t) = &l.layout { unsafe { let _ = t.HitTestTextPosition(i as u32, false, &mut x, &mut y, &mut m); } }
        (l.x + x, l.y + y, m.height.max(self.size * self.line))
    }
    /// Asks for the misspelled words of the paragraphs in the window that were not checked yet.
    pub fn spell(&mut self, by: &crate::spell::Speller, h: f32) {
        use std::sync::atomic::{AtomicU32, Ordering};
        static LAST: AtomicU32 = AtomicU32::new(0);
        for (l, p) in self.lines.iter_mut().zip(&self.doc.paras) {
            if l.asked != 0 || l.layout.is_none() || l.area.y > self.scroll + h || l.area.y + l.area.h < self.scroll { continue }
            l.asked = 1 + LAST.fetch_add(1, Ordering::Relaxed);
            l.letters = p.text.len() as u32;
            if p.kind != Kind::Pre && !p.text.is_empty() { by.line(l.asked, p.text.clone()); }
        }
    }
    /// Checks everything again.
    pub fn respell(&mut self) { for l in &mut self.lines { l.asked = 0; l.wrong = Default::default(); } }
    /// The misspelled word at `at`.
    pub fn wrong_at(&self, at: Pos) -> Option<(usize, usize)> { self.lines[at.p].wrong.iter().map(|k| (k.0 as usize, k.1 as usize)).find(|k| k.0 <= at.i && at.i <= k.1 && k.1 <= self.doc.paras[at.p].text.len()) }
    /// Runs a change of the text and forgets the layouts of what changed.
    pub fn edit(&mut self, f: impl FnOnce(&mut Doc)) {
        self.doc.history.change = (0, 0, 0);
        f(&mut self.doc);
        let (at, was, new) = self.doc.history.change;
        self.goal_x = None;
        if was + new == 0 { return }
        // words marked as wrong stay marked while one types elsewhere in the paragraph
        let kept = if (was, new) == (1, 1) && !self.lines[at].wrong.is_empty() {
            let (len, to) = (self.doc.paras[at].text.len() as i64, self.doc.caret.i as i64);
            let by = len - self.lines[at].letters as i64;
            self.lines[at].wrong.iter().filter_map(|&(a, b)| if (b as i64) < to - by.max(0) { Some((a, b)) } else if a as i64 + by > to { Some(((a as i64 + by) as u32, (b as i64 + by) as u32)) } else { None }).collect()
        } else { Default::default() };
        self.lines.splice(at..at + was, (0..new).map(|_| Line::default()));
        if new == 1 { self.lines[at].letters = self.doc.paras[at].text.len() as u32; self.lines[at].wrong = kept; }
        if let Some(f) = &mut self.file { f.dirty = self.doc.text_hash() != f.saved; f.size = letters(&self.doc); return }
        self.count = self.doc.count();
        self.touched = true;
    }
    /// Writes the note to its file. Another program may have changed that file meanwhile: then this text goes to a copy.
    pub fn save(&mut self, store: &mut crate::store::Store, ar: bool) -> Result<(), String> {
        if self.file.is_some() || !self.touched && self.mine.is_empty() { return Ok(()) }
        let mut n = self.note.clone();
        n["html"] = self.doc.to_html().into();
        n["text"] = self.doc.saved_text().into();
        if let Some(disk) = store.read_note(s(&n, "id")).map_err(|e| format!("{e:?}"))? {
            if disk["updated"].as_f64() != self.note["updated"].as_f64() && disk["html"] != self.note["html"] {
                n["id"] = crate::store::uid().into();
                self.mine.clear();
                n["title"] = format!("{} ({})", s(&n, "title"), t("copyOf", ar)).trim().into();
            } else {
                // what is not edited here stays as the file has it
                for k in ["title", "pinned", "color", "font", "icon", "cover", "paper", "pattern", "folder"] { if !self.mine.contains(&k) { n[k] = disk[k].clone(); } }
            }
        }
        if self.touched { n["updated"] = crate::store::now_ms().into(); }
        let r = store.save_note(&n).map_err(|e| format!("{e:?}"));
        self.failed = r.is_err();
        let r = r?;
        n["folder"] = r["folder"].clone(); n["path"] = r["path"].clone();
        if s(&n, "title") != self.title.str().trim() { self.title = Field::new(s(&n, "title")); }
        self.note = n;
        self.mine.clear();
        self.touched = false;
        Ok(())
    }
    /// Words and letters with the title, for the status bar.
    pub fn words(&self) -> (usize, usize) { let n = self.title.str(); (self.count.0 + n.split_whitespace().count(), self.count.1 + n.encode_utf16().count()) }
}

fn letters(d: &Doc) -> usize { d.paras.iter().map(|p| p.text.len() + 1).sum::<usize>() - 1 }

impl App {
    /// The text column (x, width) and the scroll bar's room.
    fn column(&self, q: R, scrolls: bool) -> (R, f32, f32) {
        let full = q.w - if scrolls { 12. } else { 0. };
        let a = r(if self.ar && scrolls { q.x + 12. } else { q.x }, q.y, full, q.h);
        let pw = full.min(980.);
        let pad = match self.g.size().0 { w if w <= 760. => 16., w if w <= 1000. => 28., _ => 48. };
        (a, a.x + (full - pw) / 2. + pad, pw - 2. * pad)
    }
    /// Heights above the text: cover, padding, icon row, title, details. Returns where the text starts, from the top of the page.
    fn head(&self, o: &Open) -> (f32, f32, f32, f32) {
        let w = self.g.size().0;
        let cover = if s(&o.note, "cover").is_empty() { 0. } else if w <= 760. { 150. } else { 200. };
        let pad = if w <= 760. { 16. } else if w <= 1000. { 22. } else { 28. };
        let row: f32 = match (s(&o.note, "icon").is_empty(), cover > 0.) { (false, false) => 69.6, _ => 30. };
        let title = cover + pad + row + 4.;
        let th = o.size * 1.75 * o.line + 8.;
        (cover, cover + pad + row, title, title + th + 2. + 24.4 + 18.)
    }
    /// The column of a text file: x, width.
    fn file_column(&self, q: R, scrolls: bool) -> (f32, f32) { let bar = if scrolls { 12. } else { 0. }; (q.x + 20. + if self.ar { bar } else { 0. }, (q.w - 40. - bar).max(40.)) }
    pub fn arrange_note(&self, o: &mut Open, q: R) {
        if o.file.is_some() {
            let scrolls = o.content_h > q.h;
            for scrolls in [scrolls, !scrolls] {
                let (x, w) = self.file_column(q, scrolls);
                o.arrange_file(&self.g, &self.c, x, 14., w, self.ar, q.h);
                o.content_h = (o.content_h + 40.).max(q.h);
                if (o.content_h > q.h) == scrolls { break }
            }
            return;
        }
        let c = self.c.on_paper(s(&o.note, "paper"));
        let top = self.head(o).3;
        let scrolls = o.content_h > q.h;
        for scrolls in [scrolls, !scrolls] {
            let (_, x, w) = self.column(q, scrolls);
            o.arrange(&self.g, &c, x, top, w, self.ar);
            // the text is at least half a window high
            o.content_h = (o.content_h.max(top + self.g.size().1 / 2.) + if self.g.size().0 <= 760. { 100. } else if self.g.size().0 <= 1000. { 110. } else { 120. }).max(q.h);
            if (o.content_h > q.h) == scrolls { break }
        }
    }

    /// Moves a long line of a text file so that its caret can be seen.
    pub fn slide_file(&self, o: &mut Open, q: R) {
        if o.file.is_none() { return }
        let (x, w) = self.file_column(q, o.content_h > q.h);
        o.slide_to_caret(x, w);
        self.arrange_note(o, q);
    }
    pub fn paint_note(&self, o: &Open, q: R) {
        if o.file.is_some() {
            self.g.clip(q);
            let old = self.clip.replace(q);
            self.paint_text(o, &self.c, q, q.y - self.whole(o.scroll));
            self.g.unclip();
            self.clip.set(old);
            return self.scrollbar(q, o.scroll, o.content_h);
        }
        let (g, ar, note) = (&self.g, self.ar, &o.note);
        // one line or the caret: the head of the page stays as it is
        let head = self.part.get().is_none_or(|p| p.y < q.y - self.whole(o.scroll) + self.head(o).3);
        let paper = s(note, "paper");
        let c = self.c.on_paper(paper);
        let (a, x, w) = self.column(q, o.content_h > q.h);
        g.clip(q);
        self.clip.set(q);
        if let Some(k) = crate::svg::color(paper) { g.fill(q, k); }
        pattern(g, s(note, "pattern"), q, self.whole(o.scroll));
        let oy = q.y - self.whole(o.scroll); // page to window
        let (ch, row, ty, _) = self.head(o);
        if ch > 0. && oy + ch > q.y { self.paint_cover(o, r(a.x, oy, a.w, ch)); }
        let col = r(x, oy, w, 0.);
        if head {

        // icon, and the buttons that appear while the mouse is on the page
        let icon = s(note, "icon");
        let mut bx = 0.;
        if !icon.is_empty() {
            let iw = 56. * 1.373 + 8.;
            let b = self.at(col, 0., row - 69.6, iw, 69.6);
            if self.hot(b, Act::Icons(Target::Note)) { g.fill_round(b, 8., c.hover); }
            g.emoji(icon, 56., b);
            bx = iw + 6.;
        }
        let seen = self.mouse.get().1 > oy + ch && q.has(self.mouse.get());
        let k = self.motion.ease("addbar", seen as u8 as f32, 150.);
        if k > 0. {
            for (name, img, show) in [("addIcon", "", icon.is_empty()), ("addCover", "image", ch == 0.), ("paper", "paint_brush", true)] {
                if !show { continue }
                let label = if img.is_empty() { format!("☺ {}", t(name, ar)) } else { t(name, ar).to_string() };
                let i = if img.is_empty() { 0. } else { 20. };
                let bw = g.width(&label, 13., 400) + 16. + i;
                let b = self.at(col, bx, row - 28., bw, 28.);
                let hot = self.hot(b, match name { "addIcon" => Act::Icons(Target::Note), "addCover" => Act::Covers(Target::Note), _ => Act::Paper });
                if hot { g.fill_round(b, 4., fade(c.hover, k)); }
                let ink = fade(if hot { c.text2 } else { c.text3 }, k);
                if !img.is_empty() { g.icon(img, self.at(b, 8., 7., 14., 14.), ink); }
                g.text(&label, Face::Ui, 13., 400, ink, self.at(b, 8. + i, 0., bw - 14. - i, 28.), self.start());
                bx += bw + 4.;
            }
        }
        let th = o.size * 1.75 * o.line + 8.;
        self.paint_field(r(x, oy + ty, w, th), &o.title, Focus::Title, t("title", ar), (Face::Note, o.size * 1.75, 700), c.text, c.text3);
        // details
        let my = ty + th + 2.;
        let when = format!("{} {}", t("edited", ar), date(note["updated"].as_f64().unwrap_or(0.), true, ar));
        let mut mx = g.width(&when, 12., 400) + 1.;
        g.text(&when, Face::Ui, 12., 400, c.text3, self.at(col, 0., my, mx, 24.4), self.start());
        let chip = |mx: &mut f32, img: &'static str, s: &str| {
            let cw = g.width(s, 12., 400) + 32.;
            let b = self.at(col, *mx + 11., my, cw, 24.4);
            let hot = img == "folder" && self.hot(b, Act::MoveMenu(vec![o.text("id").into()]));
            g.fill_round(b, 10., c.hover);
            if hot { g.fill_round(b, 10., c.hover); }
            g.icon(img, self.at(b, 8., 6.2, 12., 12.), c.text3);
            g.text(s, Face::Ui, 12., 400, c.text3, self.at(b, 24., 0., cw - 31., 24.4), self.start());
            *mx += 12. + cw;
        };
        chip(&mut mx, "folder", if s(note, "folder").is_empty() { t("noFolder", ar) } else { s(note, "folder") });
        if note["pinned"] == true { chip(&mut mx, "pin", t("pinned", ar)); }

        }
        self.paint_text(o, &c, q, oy);
        g.unclip();
        self.clip.set(R { x: 0., y: 0., w: 1e5, h: 1e5 });
        self.scrollbar(q, o.scroll, o.content_h);
    }

    fn paint_cover(&self, o: &Open, b: R) {
        let (g, ar) = (&self.g, self.ar);
        let art = o.text("cover");
        g.moving.set(self.moving_cover.is_some());
        cover(g, &self.store, self.moving_cover.as_deref().unwrap_or(art), b);
        g.moving.set(false);
        let moving = self.moving_cover.is_some();
        let hot = self.hot(b, if moving { Act::CoverDrag } else { Act::Held });
        if !hot && !moving { return }
        let picture = !art.starts_with("gradient:") && !art.starts_with("art:");
        let all: Vec<(&str, Act, bool)> = if moving { vec![(t("savePosition", ar), Act::CoverSave, true), (t("cancel", ar), Act::CoverCancel, false)] } else {
            let mut v = vec![(t("changeCover", ar), Act::Covers(Target::Note), false), (t("removeCover", ar), Act::SetCover(Target::Note, String::new()), false)];
            if picture { v.insert(0, (t("reposition", ar), Act::CoverMove, false)); }
            v
        };
        let widths: Vec<f32> = all.iter().map(|x| self.button_w(x.0, "", true)).collect();
        let mut x = b.w - 16. - widths.iter().sum::<f32>() - 6. * (widths.len() as f32 - 1.);
        for ((label, act, main), w) in all.into_iter().zip(widths) {
            let k = self.at(b, x, b.h - 40., w, 28.);
            let hot = self.hot(k, act);
            g.fill_round(k, 4., if main { self.c.accent } else { rgba(0xffffff, if hot { 1. } else { 0.85 }) });
            g.text(label, Face::Ui, 12.5, 400, if main { self.c.accent_text } else { crate::gfx::rgb(0x1a1a1a) }, k, Align::Center);
            x += w + 6.;
        }
        if moving {
            let s = t("dragToReposition", ar);
            let w = g.width(s, 13., 400) + 28.;
            let k = r(b.x + (b.w - w) / 2., b.y + b.h / 2. - 15., w, 30.);
            g.fill_round(k, 15., rgba(0, 0.55));
            g.text(s, Face::Ui, 13., 400, [1.; 4], k, Align::Center);
        }
    }
    /// The cover while the mouse moves it by `dx`, `dy`.
    pub fn drag_cover(&mut self, dx: f32, dy: f32) {
        let (Some(c), Some(i)) = (self.moving_cover.clone(), self.active) else { return };
        let (base, at) = c.split_once("#p=").unwrap_or((&c, "50,50"));
        let (x, y) = at.split_once(',').map_or((50., 50.), |(x, y)| (x.parse().unwrap_or(50f32), y.parse().unwrap_or(50f32)));
        let Some((pw, ph)) = asset(&self.store, base).and_then(|p| self.g.picture_size(&p)) else { return };
        let (a, _, _) = self.column(self.view(), self.tabs[i].content_h > self.view().h);
        let h = self.head(&self.tabs[i]).0;
        let k = (a.w / pw).max(h / ph);
        let go = |at: f32, d: f32, over: f32| if over > 0.5 { (at - d / over * 100.).clamp(0., 100.) } else { at };
        self.moving_cover = Some(format!("{base}#p={:.2},{:.2}", go(x, dx, pw * k - a.w), go(y, dy, ph * k - h)));
        self.redraw();
    }

    fn paint_text(&self, o: &Open, c: &Theme, q: R, oy: f32) {
        let g = &self.g;
        let em = o.size;
        // letters may reach a little out of their line
        let q = self.part.get().map_or(q, |p| r(p.x, p.y - em / 2., p.w, p.h + em).and(q));
        let (a, z) = o.doc.selection();
        let shift = |b: R| R { y: b.y + oy, ..b };
        if o.file.is_none() && o.doc.paras.len() == 1 && o.doc.paras[0].text.is_empty() {
            let l = &o.lines[0];
            g.text(t("body", self.ar), Face::Note, em, 400, c.text3, r(l.x, l.y + oy, l.w, l.h), self.start());
        }
        for (i, l) in o.lines.iter().enumerate() {
            let area = shift(l.area);
            if area.y > q.y + q.h || area.y + area.h < q.y { continue }
            let p = &o.doc.paras[i];
            // a mark at the side where the line starts
            let mark = |d: f32, w: f32| if l.rtl { area.x + area.w - d - w } else { area.x + d };
            let (tx, ty) = (l.x, l.y + oy);
            let mut ink = c.text;
            if let Some(k) = p.cell {
                let first = i == 0 || o.doc.paras[i - 1].cell != p.cell;
                if first {
                    if k.row == 0 && o.doc.tables[k.table as usize].header { g.fill(area, c.hover); }
                    // shared lines are drawn once
                    let (x, y) = (area.x - 0.5, area.y - 0.5);
                    g.fill(r(x, y, area.w + 1., 1.), c.stroke_strong);
                    g.fill(r(x, y + 1., 1., area.h - 1.), c.stroke_strong);
                    if if self.ar { k.col == 0 } else { k.col + 1 == o.doc.tables[k.table as usize].cols } { g.fill(r(x + area.w, y + 1., 1., area.h - 1.), c.stroke_strong); }
                    if !o.doc.paras[i..].iter().any(|p| p.cell.is_some_and(|n| n.table == k.table && n.row > k.row)) { g.fill(r(x, y + area.h, area.w + 1., 1.), c.stroke_strong); }
                }
            }
            match p.kind {
                Kind::Check(on) => {
                    let b = r(mark(0., 1.05 * em), area.y + 0.32 * em, 1.05 * em, 1.05 * em);
                    self.hot(b, Act::Check(i));
                    if on {
                        ink = c.text3;
                        g.fill_round(b, 4., c.accent);
                        let k = b.w * 0.8 / 16.;
                        let at = |x: f32, y: f32| (b.x + b.w * 0.1 + x * k, b.y + b.h * 0.1 + y * k);
                        for (m, n) in [(at(3., 8.5), at(6., 11.5)), (at(6., 11.5), at(13., 4.5))] { g.line(m, n, 2.2 * k, [1.; 4]); }
                    } else { g.border(b, 4., 1.5, c.text2); }
                }
                Kind::Bullet => { let d = em * 0.36; g.circle(if l.rtl { area.x + area.w + em * 0.9 } else { area.x - em * 0.72 }, area.y + em * o.line / 2. + em * 0.06, d / 2., c.text) }
                Kind::Number => {
                    let n = if l.rtl { format!("\u{200f}{}.\u{200f}", l.number) } else { format!("\u{200e}{}.\u{200e}", l.number) };
                    let b = r(if l.rtl { area.x + area.w + 0.28 * em } else { area.x - 3.28 * em }, area.y, 3. * em, em * o.line);
                    g.text(&n, Face::Note, em, o.weight, c.text, b, if l.rtl { Align::Left } else { Align::Right });
                }
                Kind::Quote => { ink = c.text2; g.fill(r(mark(0., 3.), area.y, 3., area.h), c.accent); }
                Kind::Callout(n) => {
                    g.fill_round(area, 8., c.hover);
                    let b = r(mark(0.8 * em, em * 1.58), area.y + 0.55 * em * 1.15, em * 1.58, em * 1.15 * o.line);
                    self.hot(b, Act::Icons(Target::Callout(i)));
                    g.emoji(&o.doc.icons[n as usize], em * 1.15, b);
                }
                Kind::Pre => g.fill_round(area, 8., c.hover),
                Kind::Rule => g.fill(area, c.stroke_strong),
                Kind::Image(n) => if let Some(f) = asset(&self.store, &o.doc.images[n as usize].src) {
                    if g.clip_round(area, [6.; 4]).is_ok() { g.picture(&f, area, 0.5, 0.5); g.unclip_round(); }
                    if (a != z || self.focus == Focus::Body) && i >= a.p && i <= z.p { g.border(R { x: area.x - 2., y: area.y - 2., w: area.w + 4., h: area.h + 4. }, 8., 2., c.accent); }
                },
                _ => {}
            }
            let Some(layout) = &l.layout else { continue };
            let boxes = |from: usize, len: usize, f: &dyn Fn(R)| boxes(layout, from, len, tx, ty).into_iter().for_each(f);
            // highlights are as high as the letters
            let mut k = 0;
            while k < p.style.len() {
                let id = p.style[k];
                let e = p.style[k..].iter().position(|x| *x != id).map_or(p.style.len(), |n| k + n);
                if let Some(back) = o.doc.styles[id as usize].back {
                    let h = g.content(Face::Note, em * Open::scale(p.kind));
                    boxes(k, e - k, &|b| g.fill(r(b.x, b.y + (b.h - h) / 2., b.w, h), back));
                }
                k = e;
            }
            if let Some(f) = &self.finding {
                let h = g.content(Face::Note, em * Open::scale(p.kind));
                for (n, (x, y)) in f.all.iter().enumerate().skip(f.all.partition_point(|x| x.0.p < i)).take_while(|x| x.1.0.p == i) { boxes(x.i, y.i - x.i, &|b| g.fill(r(b.x, b.y + (b.h - h) / 2., b.w, h), if n == f.at { rgba(0xff8c00, 0.8) } else { rgba(0xffc800, 0.45) })); }
            }
            if a != z && i >= a.p && i <= z.p {
                let (from, to) = (if i == a.p { a.i } else { 0 }, if i == z.p { z.i } else { p.text.len() });
                boxes(from, to - from, &|b| g.fill(r(b.x, b.y, b.w.max(4.), b.h), c.sel));
            }
            g.text_at(layout, tx, ty, ink);
            // the word one is typing is not wrong yet
            for &(from, to) in l.wrong.iter().filter(|k| k.1 as usize <= p.text.len() && !(a == z && self.focus == Focus::Body && a.p == i && a.i == k.1 as usize)) {
                let h = g.content(Face::Note, em * Open::scale(p.kind));
                boxes(from as usize, (to - from) as usize, &|b| {
                    let (y, mut x, mut up) = ((b.y + (b.h + h) / 2. - 2.).round(), b.x, false);
                    while x < b.x + b.w - 0.5 { let e = (x + 2.).min(b.x + b.w); g.line((x, y + up as u8 as f32 * 2.), (e, y + !up as u8 as f32 * 2.), 1., rgba(0xe81123, 1.)); x = e; up = !up; }
                });
            }
        }
        if self.caret_on && self.focus == Focus::Body {
            let (x, y, h) = o.caret();
            let letters = g.content(Face::Note, em * Open::scale(o.doc.paras[o.doc.caret.p].kind));
            if !matches!(o.doc.paras[o.doc.caret.p].kind, Kind::Image(_) | Kind::Rule) { g.fill(r(x.round() - if o.lines[o.doc.caret.p].rtl { 1. } else { 0. }, y + oy + (h - letters) / 2., 1., letters), c.accent); }
        }
    }
}
