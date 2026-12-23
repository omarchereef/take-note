//! Changes to the text: undo, formatting, blocks, lists and tables.
use crate::doc::{Cell, Doc, Image, Kind, Para, Pos, Style, Table};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mark { Bold, Italic, Underline, Strike, Color(Option<[f32; 4]>), Back(Option<[f32; 4]>) }
/// Changes of a table, seen from the cell that holds the caret.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Op { RowAbove, RowBelow, ColBefore, ColAfter, DelRow, DelCol, DelTable, Header }

/// One undo step: `new` paragraphs from `at` on stand where `old` stood.
struct Step { at: usize, new: usize, old: Vec<Para>, tables: Vec<Table>, caret: Pos, anchor: Pos }
#[derive(Default)]
pub struct History {
    undo: Vec<Step>, redo: Vec<Step>,
    /// where the last typed letter ended, and whether it was a space: letters typed on from there join its step
    typed: Option<(Pos, bool)>,
    deep: bool,
    /// the last change: first paragraph, how many it held, how many it holds
    pub change: (usize, usize, usize),
}
/// Steps that can be taken back.
const STEPS: usize = 300;

impl Kind {
    pub fn list(self) -> bool { matches!(self, Kind::Check(_) | Kind::Bullet | Kind::Number) }
    pub fn like(self, k: Kind) -> bool { std::mem::discriminant(&self) == std::mem::discriminant(&k) }
    /// A picture or a rule: no words inside.
    pub fn solid(self) -> bool { matches!(self, Kind::Rule | Kind::Image(_)) }
}
impl Style {
    fn has(&self, m: Mark) -> bool {
        match m { Mark::Bold => self.bold, Mark::Italic => self.italic, Mark::Underline => self.underline, Mark::Strike => self.strike, Mark::Color(c) => self.color == c, Mark::Back(c) => self.back == c }
    }
    fn set(&mut self, m: Mark, on: bool) {
        match m { Mark::Bold => self.bold = on, Mark::Italic => self.italic = on, Mark::Underline => self.underline = on, Mark::Strike => self.strike = on, Mark::Color(c) => self.color = c, Mark::Back(c) => self.back = c }
    }
}
fn blank(kind: Kind, cell: Option<Cell>, block: usize) -> Para { Para { text: vec![], style: vec![], kind, level: 0, first: false, forced: None, cell, block, from: None, clean: false } }
/// What a letter belongs to when the caret jumps over words: space, sign, word.
fn sort(c: u16) -> u8 { match char::from_u32(c as u32) { Some(c) if c.is_whitespace() => 0, Some(c) if c.is_alphanumeric() || c == '_' || matches!(c as u32, 0x300..=0x36F | 0x610..=0x61A | 0x64B..=0x65F | 0x670) => 2, None => 2, _ => 1 } }

impl Doc {
    // ---------- undo ----------
    /// Runs `f`, which changes only the paragraphs `a..=b`, as one step.
    fn edit(&mut self, a: usize, b: usize, f: impl FnOnce(&mut Doc)) {
        if self.history.deep { return f(self) }
        let step = Step { at: a, new: 0, old: self.paras[a..=b].to_vec(), tables: self.tables.clone(), caret: self.caret, anchor: self.anchor };
        let count = self.paras.len();
        self.history.deep = true;
        f(self);
        self.ending();
        self.history.deep = false;
        let (was, new) = (step.old.len(), step.old.len() + self.paras.len() - count);
        self.history.undo.push(Step { new, ..step });
        if self.history.undo.len() > STEPS { self.history.undo.remove(0); }
        self.history.redo.clear();
        self.history.typed = None;
        self.history.change = (a, was, new);
    }
    /// There is always a line to type in after the last block.
    fn ending(&mut self) {
        if self.paras.last().is_none_or(|p| p.cell.is_some() || matches!(p.kind, Kind::Rule | Kind::Pre | Kind::Quote | Kind::Callout(_))) { self.paras.push(blank(Kind::Text, None, usize::MAX)); }
    }
    /// Takes the last step back, or with `redo` forward again. False when there is none.
    pub fn undo(&mut self, redo: bool) -> bool {
        let h = &mut self.history;
        let Some(s) = (if redo { &mut h.redo } else { &mut h.undo }).pop() else { return false };
        let len = s.old.len();
        let old: Vec<Para> = self.paras.splice(s.at..s.at + s.new, s.old).collect();
        let back = Step { at: s.at, new: len, old, tables: std::mem::replace(&mut self.tables, s.tables), caret: self.caret, anchor: self.anchor };
        (if redo { &mut h.undo } else { &mut h.redo }).push(back);
        h.typed = None;
        h.change = (s.at, s.new, len);
        (self.caret, self.anchor, self.pending) = (s.caret, s.anchor, None);
        true
    }
    pub fn can_undo(&self, redo: bool) -> bool { !(if redo { &self.history.redo } else { &self.history.undo }).is_empty() }

    // ---------- typing ----------
    /// Puts text in place of the selection. Letters typed one after the other are one step for each word.
    pub fn type_in(&mut self, s: &str) {
        let (a, b) = self.selection();
        let plain = a == b && !s.is_empty() && !s.contains('\n');
        let space = s.chars().all(char::is_whitespace);
        if plain && self.history.typed.is_some_and(|(p, after_space)| p == a && (space || !after_space)) {
            self.insert(s);
            self.history.redo.clear();
            self.history.change = (a.p, 1, 1);
        } else { self.edit(a.p, b.p, |d| { d.insert(s); }); }
        self.history.typed = plain.then_some((self.caret, space));
    }
    /// A break inside the paragraph (Shift+Enter).
    fn soft(&mut self) {
        self.delete_selection();
        let Pos { p, i } = self.caret;
        let q = &mut self.paras[p];
        if q.kind.solid() { return }
        q.text.insert(i, 10); q.style.insert(i, 0); q.clean = false;
        self.caret.i += 1; self.anchor = self.caret;
    }
    pub fn enter(&mut self, shift: bool) {
        let (a, b) = self.selection();
        let (kind, cell, len) = (self.paras[a.p].kind, self.paras[a.p].cell, self.len(a.p));
        if shift { return self.edit(a.p, b.p, |d| d.soft()) }
        if a == b {
            // an empty item ends its list
            if kind.list() && len == 0 { return self.indent(-1) }
            if kind == Kind::Quote && len == 0 { return self.set_kind(Kind::Text) }
            if kind == Kind::Pre && cell.is_none() && a.i == len && self.paras[a.p].text.last() == Some(&10) {
                return self.edit(a.p, a.p, |d| {
                    let q = &mut d.paras[a.p];
                    q.text.pop(); q.style.pop(); q.clean = false;
                    let block = q.block;
                    d.paras.insert(a.p + 1, blank(Kind::Text, None, block));
                    d.go(a.p + 1, 0);
                });
            }
            // a line under or above a picture
            if kind.solid() {
                let at = if a.i == 0 && kind == Kind::Rule { a.p } else { a.p + 1 };
                return self.edit(a.p, a.p, |d| { let q = blank(Kind::Text, cell, d.paras[a.p].block); d.paras.insert(at, q); d.go(a.p + 1, 0); });
            }
        }
        // only the end of a heading goes on as plain text
        let heading = a.p == b.p && matches!(kind, Kind::H1 | Kind::H2 | Kind::H3) && a.i < len && b.i < len && a.i > 0;
        self.edit(a.p, b.p, |d| {
            if cell.is_some() && !kind.list() { return d.soft() }
            d.insert("\n");
            if heading { let p = d.caret.p; d.paras[p].kind = kind; }
        });
    }
    /// Backspace, or with `forward` Delete. `to` is where the letter beside the caret starts or ends.
    pub fn erase(&mut self, forward: bool, to: Pos) {
        let (a, b) = self.selection();
        if a != b { return self.edit(a.p, b.p, |d| { d.delete_selection(); }) }
        let Pos { p, i } = a;
        if self.paras[p].kind.solid() { return self.edit(p, p, |d| { let q = &mut d.paras[p]; (q.kind, q.from, q.clean) = (Kind::Text, None, false); d.go(p, 0); }) }
        if to.p == p {
            if to == a { if !forward { self.plainer(p); } return }
            let go_on = self.history.typed.is_some_and(|(q, _)| q == a);
            self.anchor = to;
            if go_on { self.delete_selection(); self.history.redo.clear(); self.history.change = (p, 1, 1); } else { self.edit(p, p, |d| { d.delete_selection(); }); }
            // the caret may have been put back by the selection's start
            self.history.typed = Some((self.caret, false));
            return;
        }
        if !forward && self.plainer(p) { return }
        let (x, y) = (p.min(to.p), p.max(to.p)); // two neighbours
        if self.paras[x].cell != self.paras[y].cell {
            // a table is not opened from outside: the caret goes in, an empty line beside it goes away
            if self.paras[p].cell.is_none() && self.len(p) == 0 && self.paras.len() > p + 1 && !forward { return self.edit(p, p, |d| { d.paras.remove(p); let i = d.len(to.p); d.go(to.p, i); }) }
            if self.paras[p].cell.is_none() { self.caret = to; self.anchor = to; }
            return;
        }
        if self.paras[to.p].kind.solid() {
            return self.edit(x, y, |d| { d.paras.remove(to.p); d.go(if forward { p } else { p - 1 }, i); });
        }
        if self.paras[x].text.is_empty() && x + 1 == y { return self.edit(x, y, |d| { d.paras.remove(x); d.go(x, 0); }) }
        self.anchor = to;
        self.edit(x, y, |d| { d.delete_selection(); });
    }
    /// Backspace at the start of a block that is not plain text makes it plain.
    fn plainer(&mut self, p: usize) -> bool {
        let k = self.paras[p].kind;
        if k == Kind::Text || k.solid() { return false }
        if k.list() { self.indent(-1) } else { self.set_kind(Kind::Text) }
        true
    }
    fn go(&mut self, p: usize, i: usize) { self.caret = Pos { p, i }; self.anchor = self.caret; }

    // ---------- looks ----------
    pub fn style_id(&mut self, s: Style) -> u16 { self.styles.iter().position(|x| *x == s).unwrap_or_else(|| { self.styles.push(s); self.styles.len() - 1 }) as u16 }
    /// The style of the next typed letter.
    pub fn style_now(&self) -> &Style { match self.pending { Some(k) => &self.styles[k as usize], None => self.style_at(self.selection().0.max(Pos { i: self.selection().0.i + (self.caret != self.anchor) as usize, ..self.selection().0 })) } }
    /// Gives the selection a look, or takes it away when all of it has it already.
    pub fn mark(&mut self, m: Mark) {
        let (a, b) = self.selection();
        if a == b {
            let mut s = self.style_now().clone();
            let on = !s.has(m);
            s.set(m, on);
            self.pending = Some(self.style_id(s));
            return;
        }
        let part = |d: &Doc, p: usize| (if p == a.p { a.i } else { 0 }, if p == b.p { b.i } else { d.len(p) });
        let on = !(a.p..=b.p).all(|p| { let (x, y) = part(self, p); self.paras[p].style[x..y].iter().all(|k| self.styles[*k as usize].has(m)) });
        self.edit(a.p, b.p, |d| {
            let mut to = std::collections::HashMap::new();
            for p in a.p..=b.p {
                let (x, y) = part(d, p);
                for i in x..y {
                    let k = d.paras[p].style[i];
                    let n = *to.entry(k).or_insert_with(|| { let mut s = d.styles[k as usize].clone(); s.set(m, on); d.style_id(s) });
                    d.paras[p].style[i] = n;
                }
                if x < y { d.paras[p].clean = false; }
            }
        });
    }
    /// Direction of the chosen paragraphs: None follows their first letter.
    pub fn set_dir(&mut self, rtl: Option<bool>) {
        let (a, b) = self.selection();
        self.edit(a.p, b.p, |d| for q in &mut d.paras[a.p..=b.p] { (q.forced, q.from, q.clean) = (rtl, None, false); });
    }

    // ---------- blocks ----------
    pub fn set_kind(&mut self, k: Kind) {
        let (a, b) = self.selection();
        self.edit(a.p, b.p, |d| for p in a.p..=b.p {
            let joins = p > 0 && d.paras[p - 1].kind.like(k) && d.paras[p - 1].cell == d.paras[p].cell;
            let q = &mut d.paras[p];
            if q.kind.solid() { continue }
            if !k.list() { q.level = 0; }
            if k == Kind::Pre { q.forced = Some(false); } else if q.kind == Kind::Pre { q.forced = None; }
            (q.kind, q.first, q.from, q.clean) = (k, k.list() && !joins, None, false);
        });
        // a list that follows joins the new items
    }
    /// Ticks or clears a list item, as a step of its own.
    pub fn tick(&mut self, p: usize) { self.edit(p, p, |d| d.toggle(p)); }
    /// Turns the chosen paragraphs into a list, or back into text when they are that list.
    pub fn list(&mut self, k: Kind) {
        let (a, b) = self.selection();
        let all = self.paras[a.p..=b.p].iter().all(|q| q.kind.like(k));
        self.set_kind(if all { Kind::Text } else { k });
    }
    /// Moves list items one level in or out. Out of the first level they become text.
    pub fn indent(&mut self, by: i8) {
        let (a, b) = self.selection();
        if !self.paras[a.p..=b.p].iter().any(|q| q.kind.list()) { return }
        self.edit(a.p, b.p, |d| for p in a.p..=b.p {
            let most = if p > 0 && d.paras[p - 1].kind.list() && d.paras[p - 1].cell == d.paras[p].cell { d.paras[p - 1].level + 1 } else { 0 };
            let q = &mut d.paras[p];
            if !q.kind.list() { continue }
            (q.from, q.clean, q.first) = (None, false, false);
            if by < 0 { if q.level == 0 { q.kind = Kind::Text; } else { q.level -= 1; } } else { q.level = (q.level + 1).min(most).min(8); }
        });
    }
    pub fn callout(&mut self) {
        self.icons.push("💡".into());
        self.set_kind(Kind::Callout(self.icons.len() as u16 - 1));
    }
    pub fn set_icon(&mut self, p: usize, icon: &str) {
        self.icons.push(if icon.is_empty() { "💡" } else { icon }.into());
        let k = Kind::Callout(self.icons.len() as u16 - 1);
        self.edit(p, p, |d| { let q = &mut d.paras[p]; (q.kind, q.from, q.clean) = (k, None, false); });
    }
    /// Puts paragraphs at the caret: in place of an empty line, or between the halves of this one.
    fn put(&mut self, new: Vec<Para>) {
        self.delete_selection();
        let Pos { p, i } = self.caret;
        let n = new.len();
        let (len, solid) = (self.len(p), self.paras[p].kind.solid());
        let (at, cut) = if solid || (i == len && len > 0) { (p + 1, 0) } else if len == 0 { (p, 1) } else if i == 0 { (p, 0) } else {
            let q = &mut self.paras[p];
            q.clean = false;
            let tail = Para { text: q.text.split_off(i), style: q.style.split_off(i), first: false, from: None, ..q.clone() };
            self.paras.insert(p + 1, tail);
            (p + 1, 0)
        };
        let block = self.paras[p].block;
        self.paras.splice(at..at + cut, new.into_iter().map(|mut q| { q.block = block; q.from = None; q.clean = false; q }));
        self.ending();
        let last = at + n - 1;
        let i = self.len(last);
        self.go(last, i);
    }
    /// A line to go on typing after what was put in.
    fn after(&mut self, cell: Option<Cell>) {
        let p = self.caret.p + 1;
        if self.paras.get(p).is_none_or(|q| q.cell != cell || q.kind.solid()) { let q = blank(Kind::Text, cell, self.paras[p - 1].block); self.paras.insert(p, q); }
        self.go(p, 0);
    }
    pub fn insert_rule(&mut self) {
        let (a, b) = self.selection();
        if self.paras[a.p].cell.is_some() { return }
        self.edit(a.p, b.p, |d| { d.put(vec![blank(Kind::Rule, None, 0)]); d.after_empty(); });
    }
    /// After a rule and a picture TakeNote starts a fresh line, also when text follows.
    fn after_empty(&mut self) {
        let p = self.caret.p;
        let next = self.paras.get(p + 1).is_some_and(|q| q.kind == Kind::Text && q.text.is_empty() && q.cell == self.paras[p].cell);
        if !next { let q = blank(Kind::Text, self.paras[p].cell, self.paras[p].block); self.paras.insert(p + 1, q); }
        self.after(self.paras[p].cell);
    }
    pub fn insert_table(&mut self, rows: u16, cols: u16) {
        let (a, b) = self.selection();
        if self.paras[a.p].cell.is_some() { return }
        self.edit(a.p, b.p, |d| {
            d.tables.push(Table { cols, header: true });
            let table = d.tables.len() as u16 - 1;
            let cells = (0..rows).flat_map(|row| (0..cols).map(move |col| blank(Kind::Text, Some(Cell { table, row, col }), 0))).collect();
            d.put(cells);
            let first = d.caret.p + 1 - rows as usize * cols as usize;
            d.after(None);
            d.go(first, 0);
        });
    }
    pub fn insert_images(&mut self, new: Vec<Image>) {
        if new.is_empty() { return }
        let (a, b) = self.selection();
        self.edit(a.p, b.p, |d| {
            let cell = d.paras[a.p].cell;
            let from = d.images.len();
            d.images.extend(new);
            d.put((from..d.images.len()).map(|n| blank(Kind::Image(n as u16), cell, 0)).collect());
            d.after_empty();
        });
    }
    /// Another look of the same picture (size, redrawn sketch).
    pub fn set_image(&mut self, p: usize, img: Image) {
        self.images.push(img);
        let k = Kind::Image(self.images.len() as u16 - 1);
        self.edit(p, p, |d| { let q = &mut d.paras[p]; (q.kind, q.from, q.clean) = (k, None, false); });
    }
    /// Copies another page in: a single line joins the text, more become their own paragraphs.
    pub fn insert_doc(&mut self, mut o: Doc) {
        // the line that is only offered at the end does not belong to the page
        while o.paras.len() > 1 && o.paras.last().is_some_and(|p| p.text.is_empty() && p.kind == Kind::Text && p.cell.is_none()) { o.paras.pop(); }
        let (a, b) = self.selection();
        let here = self.paras[a.p].cell;
        let map: Vec<u16> = o.styles.drain(..).map(|s| self.style_id(s)).collect();
        for p in &mut o.paras { for k in &mut p.style { *k = map[*k as usize]; } }
        if o.paras.len() == 1 && o.paras[0].cell.is_none() && !o.paras[0].kind.solid() || here.is_some() {
            return self.edit(a.p, b.p, |d| {
                d.delete_selection();
                for (n, p) in o.paras.iter().enumerate() {
                    if n > 0 { d.soft(); }
                    let Pos { p: q, i } = d.caret;
                    let q = &mut d.paras[q];
                    if q.kind.solid() { continue }
                    q.clean = false;
                    q.text.splice(i..i, p.text.iter().copied()); q.style.splice(i..i, p.style.iter().copied());
                    d.caret.i += p.text.len(); d.anchor = d.caret;
                }
            });
        }
        self.edit(a.p, b.p, |d| {
            let (tables, images, icons) = (d.tables.len() as u16, d.images.len() as u16, d.icons.len() as u16);
            d.tables.append(&mut o.tables); d.images.append(&mut o.images); d.icons.append(&mut o.icons);
            for p in &mut o.paras {
                if let Some(c) = &mut p.cell { c.table += tables; }
                match &mut p.kind { Kind::Image(n) => *n += images, Kind::Callout(n) => *n += icons, _ => {} }
            }
            d.put(o.paras);
        });
    }
    /// The selection as a page of its own.
    pub fn selected_html(&self) -> String {
        let (a, b) = self.selection();
        let own: Vec<Para> = (a.p..=b.p).map(|p| {
            let mut q = self.paras[p].clone();
            let (x, y) = (if p == a.p { a.i } else { 0 }, if p == b.p { b.i } else { q.text.len() });
            (q.text, q.style) = (q.text[x..y].to_vec(), q.style[x..y].to_vec());
            if a.p == b.p { q.kind = if q.kind.solid() { q.kind } else { Kind::Text }; q.cell = None; }
            q
        }).collect();
        let mut out = String::new();
        self.write(&own, &mut out);
        out
    }

    // ---------- tables ----------
    fn table_at(&self, p: usize) -> Option<(usize, usize)> {
        let t = self.paras[p].cell?.table;
        let own = |q: &Para| q.cell.is_some_and(|c| c.table == t);
        Some((self.paras[..p].iter().rposition(|q| !own(q)).map_or(0, |i| i + 1), self.paras[p..].iter().position(|q| !own(q)).map_or(self.paras.len(), |i| p + i)))
    }
    /// The next cell, or the one before with `back`. After the last cell a row is added.
    pub fn next_cell(&mut self, back: bool) {
        let Some((s, e)) = self.table_at(self.caret.p) else { return };
        let now = self.paras[self.caret.p].cell;
        let to = if back { (s..self.caret.p).rev().find(|&p| self.paras[p].cell != now) } else { match (self.caret.p..e).find(|&p| self.paras[p].cell != now) {
            // the last paragraph of that cell
            Some(p) => (p..e).take_while(|&q| self.paras[q].cell == self.paras[p].cell).last(),
            None => return self.table(Op::RowBelow, true),
        } };
        let p = to.unwrap_or(s);
        let i = self.len(p);
        self.go(p, i);
    }
    /// `next`: the caret goes to the first cell of a new row, not to the same column.
    pub fn table(&mut self, op: Op, next: bool) {
        let p = self.caret.p;
        let (Some((s, e)), Some(c)) = (self.table_at(p), self.paras[p].cell) else { return };
        self.edit(s, e - 1, |d| {
            let mut rows: Vec<Vec<Vec<Para>>> = vec![];
            for q in d.paras.splice(s..e, []) {
                let k = q.cell.unwrap();
                if k.row as usize >= rows.len() { rows.resize(k.row as usize + 1, vec![]); }
                let row = &mut rows[k.row as usize];
                if k.col as usize >= row.len() { row.resize(k.col as usize + 1, vec![]); }
                row[k.col as usize].push(q);
            }
            let (mut r, mut col) = (c.row as usize, c.col as usize);
            let wide = rows[r].len();
            match op {
                Op::RowAbove => rows.insert(r, vec![vec![]; wide]),
                Op::RowBelow => { r += 1; rows.insert(r, vec![vec![]; wide]); if next { col = 0; } }
                Op::ColBefore | Op::ColAfter => { let at = col + (op == Op::ColAfter) as usize; for row in &mut rows { row.insert(at.min(row.len()), vec![]); } col = at; }
                Op::DelRow => { rows.remove(r); r = r.min(rows.len().saturating_sub(1)); }
                Op::DelCol => { for row in &mut rows { if col < row.len() { row.remove(col); } } rows.retain(|r| !r.is_empty()); r = r.min(rows.len().saturating_sub(1)); }
                Op::DelTable => rows.clear(),
                Op::Header => {}
            }
            let t = &mut d.tables[c.table as usize];
            if op == Op::Header { t.header = !t.header; }
            t.cols = rows.iter().map(Vec::len).max().unwrap_or(0) as u16;
            if rows.is_empty() { d.paras.insert(s, blank(Kind::Text, None, usize::MAX)); return d.go(s, 0) }
            col = col.min(rows[r].len() - 1);
            let mut out = vec![];
            for (y, row) in rows.into_iter().enumerate() {
                for (x, cell) in row.into_iter().enumerate() {
                    if (y, x) == (r, col) { d.caret = Pos { p: s + out.len(), i: 0 }; d.anchor = d.caret; }
                    let k = Some(Cell { table: c.table, row: y as u16, col: x as u16 });
                    if cell.is_empty() { out.push(blank(Kind::Text, k, usize::MAX)); }
                    out.extend(cell.into_iter().map(|q| Para { cell: k, from: None, clean: false, ..q }));
                }
            }
            // one block, so that the table is written as one
            let block = out[0].block;
            for q in &mut out { q.block = block; }
            d.paras.splice(s..s, out);
        });
    }

    // ---------- finding ----------
    /// Every place that holds `q`, capital or small letters alike.
    pub fn find_all(&self, q: &str) -> Vec<(Pos, Pos)> {
        let low = |s: &[u16]| -> Vec<u16> { s.iter().map(|&c| char::from_u32(c as u32).and_then(|c| { let mut l = c.to_lowercase(); let a = l.next()?; (l.next().is_none() && (a as u32) < 0x10000).then_some(a as u32 as u16) }).unwrap_or(c)).collect() };
        let q = low(&q.encode_utf16().collect::<Vec<_>>());
        let mut out = vec![];
        if q.is_empty() { return out }
        for (p, one) in self.paras.iter().enumerate() {
            let t = low(&one.text);
            let mut i = 0;
            while i + q.len() <= t.len() { if t[i..].starts_with(&q) { out.push((Pos { p, i }, Pos { p, i: i + q.len() })); i += q.len(); } else { i += 1; } }
        }
        out
    }
    /// Puts `new` in all the places found, as one step.
    pub fn replace(&mut self, at: &[(Pos, Pos)], new: &str) {
        let (Some(a), Some(b)) = (at.first(), at.last()) else { return };
        self.edit(a.0.p, b.0.p, |d| for &(x, y) in at.iter().rev() { (d.anchor, d.caret) = (x, y); d.insert(new); });
    }
    /// The word around a place.
    pub fn word(&self, at: Pos) -> (Pos, Pos) {
        let t = &self.paras[at.p].text;
        if t.is_empty() { return (at, at) }
        let i = at.i.min(t.len() - 1);
        let k = sort(t[i]);
        (Pos { i: t[..i].iter().rposition(|c| sort(*c) != k).map_or(0, |i| i + 1), ..at }, Pos { i: t[i..].iter().position(|c| sort(*c) != k).map_or(t.len(), |n| i + n), ..at })
    }
    /// Where Ctrl and an arrow lead.
    pub fn jump(&self, forward: bool) -> Pos {
        let Pos { p, i } = self.caret;
        let t = &self.paras[p].text;
        if forward {
            if i >= t.len() { return if p + 1 < self.paras.len() { Pos { p: p + 1, i: 0 } } else { self.caret } }
            let end = self.word(self.caret).1.i;
            Pos { p, i: if sort(t[i]) == 0 { end } else { t[end..].iter().position(|c| sort(*c) != 0).map_or(t.len(), |n| end + n) } }
        } else {
            if i == 0 { return if p > 0 { Pos { p: p - 1, i: self.len(p - 1) } } else { self.caret } }
            let end = t[..i].iter().rposition(|c| sort(*c) != 0).map_or(0, |n| n + 1);
            if end == 0 { return Pos { p, i: 0 } }
            self.word(Pos { p, i: end - 1 }).0
        }
    }
}

/// Numbers of the ordered items, counted for each level on its own.
pub fn numbers(paras: &[Para]) -> Vec<usize> {
    let mut levels: Vec<(Kind, usize)> = vec![];
    let mut cell = None;
    paras.iter().map(|p| {
        if !p.kind.list() || p.cell != cell { levels.clear(); cell = p.cell; }
        if !p.kind.list() { return 0 }
        let l = p.level as usize;
        levels.truncate(l + 1);
        if levels.len() == l + 1 && (p.first || !levels[l].0.like(p.kind)) { levels.pop(); }
        while levels.len() < l + 1 { levels.push((p.kind, 0)); }
        levels[l].1 += 1;
        levels[l].1
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn all(d: &Doc) -> Vec<String> { d.paras.iter().map(|p| String::from_utf16_lossy(&p.text)).collect() }
    fn state(d: &Doc) -> Vec<String> { d.paras.iter().map(|p| format!("{} {:?} {} {:?} {:?} {}", String::from_utf16_lossy(&p.text), p.kind, p.level, p.cell, p.forced, p.style.iter().map(|k| format!("{:?}", d.styles[*k as usize])).collect::<String>())).collect() }
    fn select(d: &mut Doc, a: (usize, usize), b: (usize, usize)) { d.anchor = Pos { p: a.0, i: a.1 }; d.caret = Pos { p: b.0, i: b.1 }; }
    /// Saves, reads again and compares, without the empty lines at the end.
    fn survives(d: &Doc, what: &str) {
        let html = d.to_html();
        let look = |d: &Doc| {
            let mut v: Vec<String> = d.paras.iter().map(|p| {
                let kind = match p.kind { Kind::Callout(i) => format!("callout {}", d.icons[i as usize]), Kind::Image(i) => format!("image {}", d.images[i as usize].src), k => format!("{k:?}") };
                let cell = p.cell.map(|c| (c.row, c.col));
                format!("{kind} {} {cell:?} {:?} {} {}", p.level, p.forced, String::from_utf16_lossy(&p.text), p.style.iter().zip(&p.text).map(|(k, c)| if *c == 10 { String::new() } else { format!("{:?}", d.styles[*k as usize]) }).collect::<String>())
            }).collect();
            while v.last().is_some_and(|l| l.starts_with("Text 0 None") && l.trim_end().ends_with("None")) { v.pop(); }
            v
        };
        let (a, b) = (look(&Doc::from_html(&html)), look(d));
        assert_eq!(a, b, "{what}: {html}");
    }

    #[test]
    fn undo_and_redo() {
        let mut d = Doc::from_html("<p>one</p><p>two</p>");
        let start = state(&d);
        d.go(0, 3);
        for c in ["a", "b", " ", "c"] { d.type_in(c); }
        assert_eq!(all(&d), ["oneab c", "two"]);
        assert!(d.undo(false)); assert_eq!(all(&d), ["oneab ", "two"]);
        assert!(d.undo(false)); assert_eq!(state(&d), start);
        assert_eq!(d.to_html(), "<p>one</p><p>two</p>");
        assert!(!d.undo(false));
        assert!(d.undo(true) && d.undo(true) && !d.undo(true));
        assert_eq!((all(&d), d.caret), (vec!["oneab c".into(), "two".into()], Pos { p: 0, i: 7 }));
    }
    #[test]
    fn looks() {
        let mut d = Doc::from_html("<p>hello world</p>");
        select(&mut d, (0, 0), (0, 5));
        d.mark(Mark::Bold);
        assert_eq!(d.to_html(), "<p><b>hello</b> world</p>");
        select(&mut d, (0, 0), (0, 11));
        d.mark(Mark::Bold);
        assert_eq!(d.to_html(), "<p><b>hello world</b></p>");
        d.mark(Mark::Bold);
        assert_eq!(d.to_html(), "<p>hello world</p>");
        d.go(0, 11);
        d.mark(Mark::Italic);
        d.type_in("!"); d.type_in("?");
        assert_eq!(d.to_html(), "<p>hello world<i>!?</i></p>");
        select(&mut d, (0, 0), (0, 5));
        d.mark(Mark::Color(Some([1., 0., 0., 1.])));
        assert_eq!(d.to_html(), "<p><span style=\"color: rgb(255, 0, 0)\">hello</span> world<i>!?</i></p>");
    }
    #[test]
    fn blocks_and_lists() {
        let mut d = Doc::from_html("<p>a</p><p>b</p><p>c</p>");
        select(&mut d, (0, 0), (1, 1));
        d.list(Kind::Number);
        assert_eq!(d.to_html(), "<ol><li>a</li><li>b</li></ol><p>c</p>");
        d.go(2, 0); d.list(Kind::Number);
        assert_eq!(d.to_html(), "<ol><li>a</li><li>b</li><li>c</li></ol>");
        d.indent(1);
        assert_eq!(numbers(&d.paras), [1, 2, 1]);
        survives(&d, "nested");
        d.go(2, 1); d.enter(false); assert_eq!(d.paras[3].level, 1);
        d.enter(false); assert_eq!((d.paras[3].kind, d.paras[3].level), (Kind::Number, 0));
        assert_eq!(numbers(&d.paras), [1, 2, 1, 3]);
        d.enter(false); assert_eq!(d.paras[3].kind, Kind::Text);
        d.set_kind(Kind::H2); d.type_in("Head"); d.enter(false);
        assert_eq!(d.paras[4].kind, Kind::Text);
        d.go(3, 2); d.enter(false);
        assert_eq!((d.paras[4].kind, all(&d)[4].as_str()), (Kind::H2, "ad"));
        d.go(4, 0); d.erase(false, Pos { p: 3, i: 2 });
        assert_eq!(d.paras[4].kind, Kind::Text);
        d.go(4, 0); d.erase(false, Pos { p: 3, i: 2 });
        assert_eq!(all(&d)[3], "Head");
    }
    #[test]
    fn tables() {
        let mut d = Doc::from_html("<p>x</p>");
        d.go(0, 1);
        d.insert_table(2, 2);
        d.type_in("a"); d.next_cell(false); d.type_in("b"); d.next_cell(false); d.type_in("c"); d.next_cell(false); d.type_in("d"); d.next_cell(false); d.type_in("e");
        assert_eq!(d.to_html(), "<p>x</p><table class=\"tn-table\"><tbody><tr><td>a</td><td>b</td></tr><tr><td>c</td><td>d</td></tr><tr><td>e</td><td><br></td></tr></tbody></table>");
        d.go(1, 0); d.table(Op::ColAfter, false); d.type_in("n");
        assert_eq!(all(&d), ["x", "a", "n", "b", "c", "", "d", "e", "", "", ""]);
        d.table(Op::DelCol, false); d.table(Op::DelRow, false); d.table(Op::Header, false);
        assert_eq!(all(&d), ["x", "c", "d", "e", "", ""]);
        assert!(d.to_html().contains("no-header"));
        d.table(Op::DelTable, false);
        assert_eq!(d.to_html().replace("<p><br></p>", ""), "<p>x</p>");
        while d.undo(false) {}
        assert_eq!(d.to_html(), "<p>x</p>");
    }
    #[test]
    fn pages_pasted_in() {
        let mut d = Doc::from_html("<p>start end</p>");
        d.go(0, 6);
        d.insert_doc(Doc::from_html("<b>big</b> "));
        assert_eq!(d.to_html(), "<p>start <b>big</b> end</p>");
        d.go(0, 6);
        d.insert_doc(Doc::from_html("<h1>H</h1><ul><li>i</li></ul><table><tr><td>t</td></tr></table>"));
        assert_eq!(all(&d), ["start ", "H", "i", "t", "big end"]);
        survives(&d, "pasted");
        select(&mut d, (0, 2), (1, 1));
        assert_eq!(d.selected_html(), "<p>art </p><h1>H</h1>");
        d.go(4, 3); d.insert_rule();
        assert_eq!((d.caret, d.paras[5].kind), (Pos { p: 6, i: 0 }, Kind::Rule));
    }
    #[test]
    fn finding() {
        let mut d = Doc::from_html("<p>Cat cat</p><p>قطة CAT</p>");
        let f = d.find_all("cat");
        assert_eq!(f.len(), 3);
        d.replace(&f, "dog!");
        assert_eq!(all(&d), ["dog! dog!", "قطة dog!"]);
        d.undo(false);
        assert_eq!(d.word(Pos { p: 1, i: 1 }), (Pos { p: 1, i: 0 }, Pos { p: 1, i: 3 }));
        d.go(0, 0); assert_eq!(d.jump(true).i, 4);
        d.go(0, 7); assert_eq!(d.jump(false).i, 4);
    }
    #[test]
    fn random_changes_can_be_undone_and_saved() {
        const PAGE: &str = r##"<h1>عنوان</h1><p>one <b>two</b> three</p><ol><li>a</li><li>b<ul><li>in</li></ul></li><li>c</li></ol><hr><p><img src="tnasset://n/x.png"></p><blockquote>q</blockquote><blockquote class="callout" data-icon="🔥">hot<br>two</blockquote><table class="tn-table"><tbody><tr><td>h</td><td>i</td></tr><tr><td>j</td><td>k</td></tr></tbody></table><pre>x
z</pre><p>last</p>"##;
        let mut x = 99u32;
        let mut rnd = |n: usize| { x = x.wrapping_mul(1664525).wrapping_add(1013904223); (x >> 8) as usize % n.max(1) };
        for round in 0..4000 {
            let mut d = Doc::from_html(PAGE);
            let mut states = vec![state(&d)];
            let mut log = String::new();
            for _ in 0..1 + rnd(8) {
                let mut spot = |d: &Doc| { let p = rnd(d.paras.len()); Pos { p, i: rnd(d.len(p) + 1) } };
                d.caret = spot(&d);
                d.anchor = if round % 3 == 0 { spot(&d) } else { d.caret };
                let what = rnd(20);
                log += &format!("{what}@{:?}-{:?} ", d.anchor, d.caret);
                let n = d.history.undo.len();
                match what {
                    0 => d.type_in("w"), 1 => d.enter(false), 2 => d.enter(true),
                    3 | 4 => { let Pos { p, i } = d.caret; let to = if i > 0 { Pos { p, i: i - 1 } } else if p > 0 { Pos { p: p - 1, i: d.len(p - 1) } } else { d.caret }; d.erase(false, to) }
                    5 | 6 => { let Pos { p, i } = d.caret; let to = if i < d.len(p) { Pos { p, i: i + 1 } } else if p + 1 < d.paras.len() { Pos { p: p + 1, i: 0 } } else { d.caret }; d.erase(true, to) }
                    7 => d.mark(Mark::Bold), 8 => d.mark(Mark::Back(Some([1., 1., 0., 1.]))),
                    9 => d.list(Kind::Bullet), 10 => d.list(Kind::Check(false)), 11 => d.set_kind(Kind::H2), 12 => d.set_kind(Kind::Text), 13 => d.indent(1), 14 => d.indent(-1),
                    15 => d.table([Op::RowAbove, Op::RowBelow, Op::ColBefore, Op::ColAfter, Op::DelRow, Op::DelCol, Op::DelTable][rnd(7)], false),
                    16 => d.insert_table(2, 2), 17 => d.insert_rule(), 18 => d.insert_doc(Doc::from_html("<p>p1</p><ul><li>p2</li></ul>")), _ => d.set_dir(Some(true)),
                }
                assert!(d.paras.iter().all(|p| p.text.len() == p.style.len()), "{log}");
                assert!(d.caret.p < d.paras.len() && d.caret.i <= d.len(d.caret.p) && d.anchor.p < d.paras.len() && d.anchor.i <= d.len(d.anchor.p), "{log}");
                if d.history.undo.len() > n { states.push(state(&d)); } else { *states.last_mut().unwrap() = state(&d); }
            }
            let html = d.to_html();
            let words = |d: &Doc| { let mut v: Vec<String> = d.paras.iter().map(|p| format!("{} {}", match p.kind { Kind::Callout(_) => "callout".into(), Kind::Image(_) => "image".into(), k => format!("{k:?}") }, String::from_utf16_lossy(&p.text))).collect(); while v.last().is_some_and(|l| l == "Text ") { v.pop(); } v };
            assert_eq!(words(&Doc::from_html(&html)), words(&d), "round {round}: {log}\n{html}");
            let end = states.last().unwrap().clone();
            while d.undo(false) { states.pop(); assert_eq!(&state(&d), states.last().unwrap(), "round {round}: {log}"); }
            assert_eq!(d.to_html(), Doc::from_html(PAGE).to_html(), "round {round}: {log}");
            while d.undo(true) {}
            assert_eq!(state(&d), end, "round {round}: {log}");
        }
    }
}
