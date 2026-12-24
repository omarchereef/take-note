//! The window with the drawing pad.
use crate::{
    doc::{Image, Kind},
    gfx::{r, rgb, rgba, Face, R},
    look::{asset, t},
    over::Item,
    sketch::{Area, Pad, Tool},
    ui::{Act, App},
};
use std::cell::Cell;

const COLORS: [&str; 8] = ["#1a1a1a", "#e81123", "#ff8c00", "#ffb900", "#107c10", "#0078d4", "#5c2d91", "#ffffff"];
pub struct Board {
    pub pad: Pad, pub tool: Tool, pub color: String, pub own: String, pub size: f32, pub back: u8,
    /// the paragraph of the drawing that is changed, None for a new one
    pub edits: Option<usize>, drawn: bool,
    /// what changed since the picture on the screen was made
    pub fresh: Cell<Option<Area>>, pub slider: Cell<R>,
}
impl Board {
    fn mark(&self, a: Area) {
        if a.2 <= a.0 { return }
        self.fresh.set(Some(match self.fresh.get() { Some(b) => (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)), None => a }));
    }
}

impl App {
    /// The window, its bar's rows and the sheet to draw on.
    fn board_boxes(&self) -> (R, Vec<Vec<(u8, f32)>>, R) {
        let (w, h) = self.g.size();
        let (bw, bh) = (1200f32.min(w - 48.), 800f32.min(h - 48.));
        let q = r(((w - bw) / 2.).round(), ((h - bh) / 2.).round(), bw, bh);
        let (no, yes) = (self.button_w(t("cancel", self.ar), "", false), self.button_w(t("insert", self.ar), "", false));
        // tools, line, colours, line, width, its number, line, undo, redo, clear, line, paper, room, cancel, insert
        let all = [(0, 100.), (9, 13.), (1, 250.), (9, 13.), (2, 110.), (3, 22.), (9, 13.), (4, 32.), (5, 32.), (6, 32.), (9, 13.), (7, 134.), (8, 0.), (10, no), (11, yes)];
        let (mut rows, mut used) = (vec![vec![]], 0f32);
        for i in all {
            if used + i.1 > bw - 22. && used > 0. { rows.push(vec![]); used = 0.; }
            used += i.1 + 4.;
            rows.last_mut().unwrap().push(i);
        }
        let top = 16. + rows.len() as f32 * 36. - 4. + 2.;
        (q, rows, r(q.x + 1., q.y + top, q.w - 2., q.h - top - 1.))
    }
    fn sheet_points(&self) -> (usize, usize) { let (s, k) = (self.board_boxes().2, self.g.dpi()); ((s.w * k).round().max(1.) as usize, (s.h * k).round().max(1.) as usize) }
    pub fn open_board(&mut self, edits: Option<usize>) {
        let Some(i) = self.active else { return };
        let (w, h) = self.sheet_points();
        let mut ground = vec![];
        if let Some(Kind::Image(n)) = edits.map(|p| self.tabs[i].doc.paras[p].kind) {
            if let Some(f) = asset(&self.store, &self.tabs[i].doc.images[n as usize].src) {
                if let Some((pw, ph)) = self.g.picture_size(&f) {
                    let k = (w as f32 * 0.9 / pw).min(h as f32 * 0.9 / ph).min(1.);
                    let (iw, ih) = (((pw * k) as usize).clamp(1, w), ((ph * k) as usize).clamp(1, h));
                    if let Some(px) = self.g.points(&f, iw as u32, ih as u32) {
                        ground = vec![0; w * h * 4];
                        let (x, y) = ((w - iw) / 2, (h - ih) / 2);
                        for n in 0..ih { let a = ((y + n) * w + x) * 4; ground[a..a + iw * 4].copy_from_slice(&px[n * iw * 4..(n + 1) * iw * 4]); }
                    }
                }
            }
        }
        self.board = Some(Board { pad: Pad::new(w, h, ground), tool: Tool::Pen, color: COLORS[0].into(), own: "#0078d4".into(), size: 4., back: 0, edits, drawn: edits.is_some(), fresh: Cell::new(Some((0, 0, w, h))), slider: Cell::default() });
        self.redraw();
    }
    /// The sheet follows the size of the window.
    pub fn fit_board(&mut self) {
        if self.board.is_none() { return }
        let (w, h) = self.sheet_points();
        let b = self.board.as_mut().unwrap();
        if (b.pad.w, b.pad.h) != (w, h) { b.pad.resize(w, h); b.fresh.set(Some(b.pad.all())); }
    }
    fn board_point(&self, p: (f32, f32)) -> (f32, f32) { let (s, k) = (self.board_boxes().2, self.g.dpi()); ((p.0 - s.x) * k, (p.1 - s.y) * k) }
    /// The pressed mouse on the sheet: `step` 0 starts, 1 goes on, 2 ends a stroke.
    pub fn draw(&mut self, p: (f32, f32), step: u8) {
        let (at, k, hard) = (self.board_point(p), self.g.dpi(), self.pressure);
        let Some(b) = &mut self.board else { return };
        let a = match step {
            0 => { b.drawn = true; let c = crate::svg::color(&b.color).unwrap_or([0., 0., 0., 1.]); b.pad.down(b.tool, [c[0], c[1], c[2]], b.size * k, at, hard) }
            1 => b.pad.go(at, hard),
            _ => b.pad.up(),
        };
        b.mark(a);
        self.redraw_page();
    }
    pub fn board_size(&mut self, x: f32) {
        let ar = self.ar;
        let Some(b) = &mut self.board else { return };
        let q = b.slider.get();
        let k = ((x - q.x - 8.) / (q.w - 16.)).clamp(0., 1.);
        b.size = (1. + 39. * if ar { 1. - k } else { k }).round();
        self.redraw();
    }
    pub fn board_act(&mut self, act: Act) {
        let from = self.from;
        let Some(b) = &mut self.board else { return };
        match act {
            Act::SkTool(x) => b.tool = x,
            Act::SkColor(c) => { if !COLORS.contains(&c.as_str()) { b.own = c.clone(); } b.color = c; if b.tool == Tool::Eraser { b.tool = Tool::Pen; } }
            Act::SkUndo(redo) => { b.pad.undo(redo); b.mark(b.pad.all()); }
            Act::SkClear => { b.pad.clear(); b.mark(b.pad.all()); }
            Act::SkBack(n) => { b.back = n; b.mark(b.pad.all()); }
            Act::SkPapers => { let now = b.back; self.from = from; let m = ["bgNone", "bgWhite", "bgGrid"].into_iter().enumerate().map(|(i, k)| Item::check(t(k, self.ar), "", now == i as u8, Act::SkBack(i as u8))).collect(); self.menu(m); }
            Act::SkCancel => self.board = None,
            Act::SkInsert => self.keep_board(),
            _ => {}
        }
        self.redraw();
    }
    fn keep_board(&mut self) {
        let Some(b) = self.board.take() else { return };
        let k = self.g.dpi();
        let Some((w, h, px)) = b.pad.picture((16. * k).round() as usize, b.back, 24. * k).filter(|_| b.drawn) else { return };
        let Some(i) = self.active else { return };
        let file = std::env::temp_dir().join(format!("tn-{}.png", crate::store::uid()));
        let url = crate::gfx::write_png(&file, w as u32, h as u32, &px).map_err(|e| e.to_string()).and_then(|_| self.store.save_asset_file(self.tabs[i].text("id"), &file).map_err(|e| format!("{e:?}")));
        let _ = std::fs::remove_file(&file);
        match url {
            Ok(url) => {
                let img = Image::new(&url, &format!(" class=\"sketch\" data-sketch=\"1\" style=\"width: {}px;\"", (w as f32 / k).round().min(900.)));
                self.edit(|d| match b.edits { Some(p) => d.set_image(p, img), None => d.insert_images(vec![img]) });
            }
            Err(e) => self.toast(e, None),
        }
    }
    /// Only the sheet, which is all that changes while one draws.
    pub fn paint_sheet(&self, all: bool) {
        let Some(b) = &self.board else { return };
        let (g, s) = (&self.g, self.board_boxes().2);
        let Ok(()) = g.clip_round(s, [0., 0., 9., 9.]) else { return };
        let k = g.dpi();
        // while one draws, only the part around the pen; its edge falls between points of the picture, or it would show as a seam
        let a = b.fresh.take().filter(|_| !all);
        let part = a.map_or(s, |a| r(s.x + a.0 as f32 / k, s.y + a.1 as f32 / k, (a.2 - a.0) as f32 / k, (a.3 - a.1) as f32 / k).and(s));
        g.clip_sharp(part);
        g.fill(s, [1.; 4]);
        match b.back {
            2 => { let line = rgb(0xe6e9ef); let mut x = 0.; while x < s.w { g.fill(r(s.x + x, s.y, 1., s.h), line); x += 24.; } let mut y = 0.; while y < s.h { g.fill(r(s.x, s.y + y, s.w, 1.), line); y += 24.; } }
            // squares of grey stand for nothing
            0 => for y in ((part.y - s.y) / 200.) as usize..((part.y + part.h - s.y) / 200.) as usize + 1 { for x in ((part.x - s.x) / 200.) as usize..((part.x + part.w - s.x) / 200.) as usize + 1 {
                g.baked("squares", r(s.x + x as f32 * 200., s.y + y as f32 * 200., 200., 200.), Some([1.; 4]), |q| for i in 0..400 { if (i % 20 + i / 20) % 2 == 1 { g.fill(r(q.x + (i % 20) as f32 * 10., q.y + (i / 20) as f32 * 10., 10., 10.), rgb(0xf2f2f2)); } });
            } },
            _ => {}
        }
        // one point more on each side, for the points that lie across the edge
        let a = a.map_or(b.pad.used(), |a| (a.0.saturating_sub(2), a.1.saturating_sub(2), (a.2 + 2).min(b.pad.w), (a.3 + 2).min(b.pad.h)));
        if a.2 > a.0 && a.3 > a.1 { g.points_at(&b.pad.part(a), a.2 - a.0, a.3 - a.1, s.x + a.0 as f32 / k, s.y + a.1 as f32 / k); }
        g.unclip();
        g.unclip_round();
        self.hot(s, Act::SkDraw);
    }
    pub fn paint_board(&self, w: f32, h: f32) {
        let Some(b) = &self.board else { return };
        let (g, c, ar) = (&self.g, &self.c, self.ar);
        let all = r(0., 0., w, h);
        self.covers.borrow_mut().push(all);
        self.hot(all, Act::Held);
        g.fill(all, rgba(0, 0.3));
        let (q, rows, s) = self.board_boxes();
        g.shadow(q, 10., 32., 64., rgba(0, 0.18));
        g.fill_round(q, 10., c.layer2);
        g.border(q, 10., 1., c.stroke);
        g.fill(r(q.x + 1., s.y - 1., q.w - 2., 1.), c.stroke);
        for (n, row) in rows.iter().enumerate() {
            let y = 9. + n as f32 * 36.;
            let mut x = 11.;
            for &(kind, iw) in row {
                match kind {
                    0 => for (i, (icon, tool)) in [("inking_tool", Tool::Pen), ("highlight", Tool::Marker), ("eraser", Tool::Eraser)].into_iter().enumerate() { self.tool(self.at(q, x + i as f32 * 34., y, 32., 32.), icon, b.tool == tool, Act::SkTool(tool)); },
                    1 => {
                        for (i, k) in COLORS.into_iter().enumerate() {
                            let k2 = self.at(q, x + i as f32 * 28., y + 5., 22., 22.);
                            self.swatch(k2, k, Act::SkColor(k.into()));
                            if b.color == k { g.border(r(k2.x - 3., k2.y - 3., 28., 28.), 14., 2., c.accent); }
                        }
                        let k = self.at(q, x + 224., y + 3., 26., 26.);
                        self.hot(k, Act::SkOwn);
                        let i = k.inset(3.);
                        g.fill_round(i, 3., crate::svg::color(&b.own).unwrap_or(c.text));
                        g.border(i, 3., 1., c.stroke_strong);
                        if b.color == b.own && !COLORS.contains(&b.color.as_str()) { g.border(k, 5., 2., c.accent); }
                    }
                    2 => {
                        let k = self.at(q, x, y, iw, 32.);
                        b.slider.set(k);
                        let hot = self.hot(k, Act::SkSize);
                        let at = (b.size - 1.) / 39. * (iw - 16.);
                        g.fill_round(r(k.x, k.y + 14., k.w, 4.), 2., c.stroke_strong);
                        g.fill_round(self.at(k, 0., 14., at + 8., 4.), 2., c.accent);
                        let m = self.at(k, at, 8., 16., 16.);
                        g.circle(m.x + 8., m.y + 8., if hot { 8.5 } else { 7.5 }, c.accent);
                    }
                    3 => g.text(&format!("{}", b.size), Face::Ui, 12., 400, c.text2, self.at(q, x, y, iw, 32.), self.start()),
                    4 | 5 => self.tool(self.at(q, x, y, 32., 32.), if kind == 4 { "arrow_undo" } else { "arrow_redo" }, false, Act::SkUndo(kind == 5)),
                    6 => self.tool(self.at(q, x, y, 32., 32.), "delete", false, Act::SkClear),
                    7 => self.select_box(self.at(q, x, y + 1., iw, 30.), t(["bgNone", "bgWhite", "bgGrid"][b.back as usize], ar), Act::SkPapers),
                    8 => {}
                    9 => g.fill(self.at(q, x + 6., y + 6., 1., 20.), c.stroke_strong),
                    _ => {
                        // the two buttons stand at the end of their row
                        let after = if kind == 10 { row.iter().find(|k| k.0 == 11).map_or(0., |k| k.1 + 4.) } else { 0. };
                        self.button(self.at(q, q.w - 11. - after - iw, y, iw, 32.), t(if kind == 10 { "cancel" } else { "insert" }, ar), "", (kind == 11) as u8, if kind == 10 { Act::SkCancel } else { Act::SkInsert });
                    }
                }
                x += iw + 4.;
            }
        }
        self.paint_sheet(true);
    }
}
