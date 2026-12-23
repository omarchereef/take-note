use crate::doc::{direction, Doc, Kind, Pos};
use crate::store;
use serde_json::Value;
use std::{cell::RefCell, path::PathBuf};
use windows::{
    core::{w, Result, HSTRING, PCWSTR},
    Win32::{
        Foundation::*,
        Graphics::{Direct2D::{Common::*, *}, DirectWrite::*, Dwm::*, Gdi::{BeginPaint, EndPaint, InvalidateRect, PAINTSTRUCT}},
        System::{DataExchange::*, LibraryLoader::GetModuleHandleW, Memory::*, Ole::CF_UNICODETEXT},
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};
use windows_numerics::Vector2;

const SIDE: f32 = 240.0;
const TOP: f32 = 48.0;
const CARD: (f32, f32) = (230.0, 150.0);
const GAP: f32 = 14.0;

struct Note { id: String, title: String, preview: String, folder: String, icon: String }
struct Line { layout: Option<IDWriteTextLayout>, h: f32, rtl: bool }
struct Open { title: String, doc: Doc, lines: Vec<Line>, width: f32, goal_x: Option<f32> }

struct App {
    hwnd: HWND, d2d: ID2D1Factory, dw: IDWriteFactory, target: Option<ID2D1HwndRenderTarget>, brush: Option<ID2D1SolidColorBrush>,
    text: IDWriteTextFormat, small: IDWriteTextFormat, bold: IDWriteTextFormat, title: IDWriteTextFormat, h2: IDWriteTextFormat,
    notes: Vec<Note>, folders: Vec<(String, usize)>, folder: Option<String>, root: PathBuf,
    open: Option<Open>, scroll: f32, content_h: f32, dark: bool, ar: bool, caret_on: bool, dragging: bool, high: u16, painted: bool,
}
thread_local!(static APP: RefCell<Option<App>> = const { RefCell::new(None) });

fn rgb(c: u32) -> D2D1_COLOR_F { D2D1_COLOR_F { r: (c >> 16 & 255) as f32 / 255., g: (c >> 8 & 255) as f32 / 255., b: (c & 255) as f32 / 255., a: 1. } }
fn rect(x: f32, y: f32, w: f32, h: f32) -> D2D_RECT_F { D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h } }
fn wide(s: &str) -> Vec<u16> { s.encode_utf16().collect() }

impl App {
    fn new(hwnd: HWND) -> Result<App> {
        unsafe {
            let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let f = |size: f32, weight| -> Result<IDWriteTextFormat> {
                let f = dw.CreateTextFormat(w!("Segoe UI"), None, weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, w!("ar"))?;
                Ok(f)
            };
            let cfg = PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("TakeNote").join("settings.json");
            let s = std::fs::read(cfg).ok().and_then(|b| store::parse_json(&b).ok()).unwrap_or_default();
            let root = s["notesDir"].as_str().filter(|d| !d.is_empty()).map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default()).join("Documents").join("TakeNote"));
            let dark = s["theme"] == "dark";
            let on = windows::core::BOOL(dark as i32);
            let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &on as *const _ as _, 4);
            let mut a = App {
                hwnd, text: f(16., DWRITE_FONT_WEIGHT_NORMAL)?, small: f(13., DWRITE_FONT_WEIGHT_NORMAL)?, bold: f(15., DWRITE_FONT_WEIGHT_SEMI_BOLD)?,
                title: f(28., DWRITE_FONT_WEIGHT_BOLD)?, h2: f(21., DWRITE_FONT_WEIGHT_SEMI_BOLD)?, d2d, dw, target: None, brush: None,
                notes: vec![], folders: vec![], folder: None, root, open: None, scroll: 0., content_h: 0., dark, ar: s["uiLanguage"] == "ar",
                caret_on: true, dragging: false, high: 0, painted: false,
            };
            a.scan();
            Ok(a)
        }
    }

    /// Reads titles and previews only; a note's text is loaded when it is opened.
    fn scan(&mut self) {
        let mut files = vec![];
        for e in std::fs::read_dir(&self.root).into_iter().flatten().flatten() {
            let (p, name) = (e.path(), e.file_name().to_string_lossy().into_owned());
            if p.is_dir() && !name.starts_with('.') {
                let inside: Vec<_> = std::fs::read_dir(&p).into_iter().flatten().flatten().map(|f| (f.path(), name.clone())).filter(|f| is_note(&f.0)).collect();
                self.folders.push((name, inside.len()));
                files.extend(inside);
            } else if is_note(&p) { files.push((p, String::new())); }
        }
        let mut found: Vec<(f64, Note)> = files.into_iter().filter_map(|(p, folder)| {
            let n = store::parse_json(&std::fs::read(&p).ok()?).ok()?;
            let t = |k: &str| n[k].as_str().unwrap_or("");
            Some((n["updated"].as_f64().unwrap_or(0.), Note { id: p.to_string_lossy().into_owned(), title: t("title").into(), preview: t("text").chars().take(120).collect::<String>().replace('\n', " · "), folder, icon: t("icon").into() }))
        }).collect();
        found.sort_by(|a, b| b.0.total_cmp(&a.0));
        self.notes = found.into_iter().map(|n| n.1).collect();
        self.folders.sort();
    }
    fn shown(&self) -> Vec<usize> { (0..self.notes.len()).filter(|&i| self.folder.as_ref().is_none_or(|f| *f == self.notes[i].folder)).collect() }

    fn open(&mut self, i: usize) {
        let n: Value = std::fs::read(&self.notes[i].id).ok().and_then(|b| store::parse_json(&b).ok()).unwrap_or_default();
        let doc = Doc::from_html(n["html"].as_str().unwrap_or(""));
        let lines = doc.paras.iter().map(|_| Line { layout: None, h: 26., rtl: false }).collect();
        self.open = Some(Open { title: self.notes[i].title.clone(), doc, lines, width: 0., goal_x: None });
        self.scroll = 0.;
        self.redraw();
    }
    fn redraw(&self) { unsafe { let _ = InvalidateRect(Some(self.hwnd), None, false); } }

    fn size(&self) -> (f32, f32) {
        let mut r = RECT::default();
        let dpi = unsafe { let _ = GetClientRect(self.hwnd, &mut r); GetDpiForWindow(self.hwnd) }.max(96) as f32 / 96.;
        (r.right as f32 / dpi, r.bottom as f32 / dpi)
    }
    fn page(&self) -> (f32, f32) { let (w, _) = self.size(); let pw = (w - 80.).clamp(200., 860.); ((w - pw) / 2., pw) }

    fn layout(&self, s: &[u16], f: &IDWriteTextFormat, w: f32, rtl: bool) -> Result<IDWriteTextLayout> {
        unsafe {
            let l = self.dw.CreateTextLayout(s, f, w.max(1.), 1e6)?;
            l.SetReadingDirection(if rtl { DWRITE_READING_DIRECTION_RIGHT_TO_LEFT } else { DWRITE_READING_DIRECTION_LEFT_TO_RIGHT })?;
            Ok(l)
        }
    }

    /// Lays out changed paragraphs; everything else keeps its layout.
    fn arrange(&mut self) -> Result<()> {
        let (_, w) = self.page();
        let Some(mut o) = self.open.take() else { return Ok(()) };
        if o.width != w { o.width = w; o.lines.iter_mut().for_each(|l| l.layout = None); }
        let mut before = self.ar;
        for (p, l) in o.doc.paras.iter().zip(o.lines.iter_mut()) {
            // digits or emoji alone follow the paragraph above
            let rtl = direction(&p.text).unwrap_or(before);
            before = rtl;
            if l.layout.is_none() || l.rtl != rtl {
                l.rtl = rtl;
                let f = match p.kind { Kind::H1 => &self.title, Kind::H2 => &self.h2, _ => &self.text };
                let t = self.layout(&p.text, f, w - indent(p.kind), rtl)?;
                let mut m = DWRITE_TEXT_METRICS::default();
                unsafe { t.GetMetrics(&mut m)?; }
                l.h = m.height.max(20.) + 8.;
                l.layout = Some(t);
            }
        }
        self.content_h = 90. + o.lines.iter().map(|l| l.h).sum::<f32>() + 200.;
        self.open = Some(o);
        Ok(())
    }

    fn paint(&mut self) -> Result<()> {
        self.arrange()?;
        unsafe {
            if self.target.is_none() {
                let mut r = RECT::default();
                GetClientRect(self.hwnd, &mut r)?;
                let dpi = GetDpiForWindow(self.hwnd) as f32;
                let t = self.d2d.CreateHwndRenderTarget(
                    &D2D1_RENDER_TARGET_PROPERTIES { dpiX: dpi, dpiY: dpi, ..Default::default() },
                    &D2D1_HWND_RENDER_TARGET_PROPERTIES { hwnd: self.hwnd, pixelSize: D2D_SIZE_U { width: r.right as u32, height: r.bottom as u32 }, presentOptions: D2D1_PRESENT_OPTIONS_NONE },
                )?;
                self.brush = Some(t.CreateSolidColorBrush(&rgb(0), None)?);
                self.target = Some(t);
            }
            let (t, b) = (self.target.clone().unwrap(), self.brush.clone().unwrap());
            t.BeginDraw();
            let c = if self.dark { [0x272727, 0x202020, 0xffffff, 0xa8a8a8, 0x333333, 0x60cdff] } else { [0xfbfbfb, 0xf3f3f3, 0x1a1a1a, 0x707070, 0xffffff, 0x005fb8] };
            t.Clear(Some(&rgb(c[0])));
            if self.open.is_some() { self.paint_note(&t, &b, c)?; } else { self.paint_library(&t, &b, c)?; }
            if t.EndDraw(None, None).is_err() { self.target = None; self.redraw(); }
            if !self.painted { self.painted = true; let _ = SetWindowTextW(self.hwnd, w!("TakeNote - ready")); }
        }
        Ok(())
    }
    unsafe fn put(&self, t: &ID2D1HwndRenderTarget, b: &ID2D1SolidColorBrush, s: &str, f: &IDWriteTextFormat, r: D2D_RECT_F, color: u32) -> Result<()> {
        let u = wide(s);
        let l = self.layout(&u, f, r.right - r.left, direction(&u).unwrap_or(self.ar))?;
        l.SetMaxHeight(r.bottom - r.top)?;
        b.SetColor(&rgb(color));
        t.DrawTextLayout(Vector2 { X: r.left, Y: r.top }, &l, b, D2D1_DRAW_TEXT_OPTIONS_CLIP | D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT);
        Ok(())
    }
    fn columns(&self) -> usize { (((self.size().0 - SIDE - 2. * 28. + GAP) / (CARD.0 + GAP)) as usize).max(1) }

    unsafe fn paint_library(&mut self, t: &ID2D1HwndRenderTarget, b: &ID2D1SolidColorBrush, c: [u32; 6]) -> Result<()> {
        let (w, h) = self.size();
        let x0 = if self.ar { 28. } else { SIDE + 28. };
        let shown = self.shown();
        let cols = self.columns();
        self.content_h = 90. + shown.len().div_ceil(cols) as f32 * (CARD.1 + GAP);
        for (n, &i) in shown.iter().enumerate() {
            let (col, row) = (if self.ar { cols - 1 - n % cols } else { n % cols }, n / cols);
            let (x, y) = (x0 + col as f32 * (CARD.0 + GAP), 84. + row as f32 * (CARD.1 + GAP) - self.scroll);
            if y > h || y + CARD.1 < 0. { continue }
            let r = D2D1_ROUNDED_RECT { rect: rect(x, y, CARD.0, CARD.1), radiusX: 8., radiusY: 8. };
            b.SetColor(&rgb(c[4])); t.FillRoundedRectangle(&r, b);
            b.SetColor(&rgb(if self.dark { 0x3d3d3d } else { 0xe5e5e5 })); t.DrawRoundedRectangle(&r, b, 1., None);
            let note = &self.notes[i];
            let title = format!("{} {}", note.icon, note.title);
            self.put(t, b, title.trim(), &self.bold, rect(x + 14., y + 12., CARD.0 - 28., 22.), c[2])?;
            self.put(t, b, &note.preview, &self.small, rect(x + 14., y + 40., CARD.0 - 28., 72.), c[3])?;
            self.put(t, b, &note.folder, &self.small, rect(x + 14., y + CARD.1 - 28., CARD.0 - 28., 20.), c[5])?;
        }
        b.SetColor(&rgb(c[0])); t.FillRectangle(&rect(x0 - 28., 0., w - SIDE, 76.), b);
        let head = self.folder.clone().unwrap_or(if self.ar { "كل الملاحظات" } else { "All notes" }.into());
        self.put(t, b, &head, &self.title, rect(x0, 22., w - SIDE - 56., 44.), c[2])?;
        let sx = if self.ar { w - SIDE } else { 0. };
        b.SetColor(&rgb(c[1])); t.FillRectangle(&rect(sx, 0., SIDE, h), b);
        for (n, (name, count)) in std::iter::once((None, self.notes.len())).chain(self.folders.iter().map(|f| (Some(f.0.clone()), f.1))).enumerate() {
            let y = 20. + n as f32 * 40.;
            if self.folder == name {
                b.SetColor(&rgb(if self.dark { 0x333333 } else { 0xe6e6e6 }));
                t.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rect(sx + 6., y, SIDE - 12., 36.), radiusX: 5., radiusY: 5. }, b);
            }
            let label = name.unwrap_or(if self.ar { "كل الملاحظات" } else { "All notes" }.into());
            self.put(t, b, &format!("{label}  ({count})"), &self.bold, rect(sx + 18., y + 7., SIDE - 36., 24.), c[2])?;
        }
        Ok(())
    }

    unsafe fn paint_note(&mut self, t: &ID2D1HwndRenderTarget, b: &ID2D1SolidColorBrush, c: [u32; 6]) -> Result<()> {
        let (x, w) = self.page();
        let h = self.size().1;
        let o = self.open.as_ref().unwrap();
        self.put(t, b, &o.title, &self.title, rect(x, TOP - self.scroll + 10., w, 44.), c[2])?;
        let (a, z) = o.doc.selection();
        let mut y = TOP + 66. - self.scroll;
        for (p, l) in o.lines.iter().enumerate() {
            if y + l.h > 0. && y < h {
                let Some(layout) = &l.layout else { continue };
                let para = &o.doc.paras[p];
                let tx = x + if l.rtl { 0. } else { indent(para.kind) };
                if a != z && p >= a.p && p <= z.p {
                    let (from, to) = (if p == a.p { a.i } else { 0 }, if p == z.p { z.i } else { para.text.len() });
                    let mut m = [DWRITE_HIT_TEST_METRICS::default(); 32];
                    let mut n = 0;
                    if layout.HitTestTextRange(from as u32, (to - from) as u32, tx, y, Some(&mut m), &mut n).is_ok() {
                        b.SetColor(&rgb(if self.dark { 0x26566b } else { 0xb3d7f5 }));
                        for q in &m[..n as usize] { t.FillRectangle(&rect(q.left, q.top, q.width.max(4.), q.height), b); }
                    }
                }
                let mark = if l.rtl { x + w - 20. } else { x };
                match para.kind {
                    Kind::Check(on) => {
                        let r = D2D1_ROUNDED_RECT { rect: rect(mark + 2., y + 3., 16., 16.), radiusX: 3., radiusY: 3. };
                        b.SetColor(&rgb(if on { c[5] } else { c[3] }));
                        if on {
                            t.FillRoundedRectangle(&r, b); b.SetColor(&rgb(c[0]));
                            t.DrawLine(Vector2 { X: mark + 6., Y: y + 11. }, Vector2 { X: mark + 9., Y: y + 14. }, b, 1.6, None);
                            t.DrawLine(Vector2 { X: mark + 9., Y: y + 14. }, Vector2 { X: mark + 14., Y: y + 8. }, b, 1.6, None);
                        } else { t.DrawRoundedRectangle(&r, b, 1.2, None) }
                    }
                    Kind::Bullet => { b.SetColor(&rgb(c[2])); t.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: mark + 10., Y: y + 12. }, radiusX: 2.5, radiusY: 2.5 }, b) }
                    Kind::Quote => { b.SetColor(&rgb(c[5])); t.FillRectangle(&rect(if l.rtl { x + w - 3. } else { x }, y, 3., l.h - 6.), b) }
                    _ => {}
                }
                b.SetColor(&rgb(c[2]));
                t.DrawTextLayout(Vector2 { X: tx, Y: y }, layout, b, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT);
                if p == o.doc.caret.p && self.caret_on {
                    let (mut cx, mut cy, mut m) = (0., 0., DWRITE_HIT_TEST_METRICS::default());
                    layout.HitTestTextPosition(o.doc.caret.i as u32, false, &mut cx, &mut cy, &mut m)?;
                    t.FillRectangle(&rect((tx + cx - 0.75).min(x + w - 1.5), y + cy, 1.5, m.height.max(20.)), b);
                }
            }
            y += l.h;
        }
        b.SetColor(&rgb(c[1])); t.FillRectangle(&rect(0., 0., self.size().0, TOP - 4.), b);
        let (sw, _) = self.size();
        self.put(t, b, if self.ar { "→  الملاحظات" } else { "←  Notes" }, &self.bold, rect(16., 11., sw - 32., 24.), c[2])
    }

    fn at(&self, x: f32, y: f32) -> Pos {
        let (px, _) = self.page();
        let o = self.open.as_ref().unwrap();
        let mut top = TOP + 66. - self.scroll;
        for (p, l) in o.lines.iter().enumerate() {
            if y < top + l.h || p + 1 == o.lines.len() {
                let (mut tr, mut ins, mut m) = Default::default();
                let tx = px + if l.rtl { 0. } else { indent(o.doc.paras[p].kind) };
                if let Some(t) = &l.layout { unsafe { let _ = t.HitTestPoint(x - tx, (y - top).max(0.), &mut tr, &mut ins, &mut m); } }
                let m: DWRITE_HIT_TEST_METRICS = m;
                return Pos { p, i: (m.textPosition as usize + if tr.as_bool() { m.length as usize } else { 0 }).min(o.doc.len(p)) };
            }
            top += l.h;
        }
        Pos::default()
    }
    /// One letter (with its marks) before or after the caret.
    fn step(&self, forward: bool) -> Pos {
        let o = self.open.as_ref().unwrap();
        let Pos { p, i } = o.doc.caret;
        if forward && i >= o.doc.len(p) { return if p + 1 < o.doc.paras.len() { Pos { p: p + 1, i: 0 } } else { o.doc.caret } }
        if !forward && i == 0 { return if p > 0 { Pos { p: p - 1, i: o.doc.len(p - 1) } } else { o.doc.caret } }
        let (mut x, mut y, mut m) = (0., 0., DWRITE_HIT_TEST_METRICS::default());
        if let Some(t) = &o.lines[p].layout { unsafe { let _ = t.HitTestTextPosition(if forward { i } else { i - 1 } as u32, false, &mut x, &mut y, &mut m); } }
        Pos { p, i: if forward { (m.textPosition + m.length.max(1)) as usize } else { m.textPosition as usize }.min(o.doc.len(p)) }
    }
    fn caret_xy(&self) -> (f32, f32, f32) {
        let (px, _) = self.page();
        let o = self.open.as_ref().unwrap();
        let Pos { p, i } = o.doc.caret;
        let top = TOP + 66. - self.scroll + o.lines[..p].iter().map(|l| l.h).sum::<f32>();
        let (mut x, mut y, mut m) = (0., 0., DWRITE_HIT_TEST_METRICS::default());
        let l = &o.lines[p];
        if let Some(t) = &l.layout { unsafe { let _ = t.HitTestTextPosition(i as u32, false, &mut x, &mut y, &mut m); } }
        (px + x + if l.rtl { 0. } else { indent(o.doc.paras[p].kind) }, top + y, m.height.max(20.))
    }
    /// After an edit: paragraphs before and after the changed ones keep their layouts.
    fn changed(&mut self, first: usize, old_len: usize) {
        let o = self.open.as_mut().unwrap();
        let (new_len, last) = (o.doc.paras.len(), o.doc.caret.p);
        let fresh = |_| Line { layout: None, h: 26., rtl: false };
        let end = (last + 1 + old_len).saturating_sub(new_len).clamp(first + 1, old_len);
        o.lines.splice(first..end, (first..=last).map(fresh));
        o.lines.resize_with(new_len, || fresh(0));
        o.goal_x = None;
        self.reveal();
    }
    fn reveal(&mut self) {
        let _ = self.arrange();
        let h = self.size().1;
        let (_, y, ch) = self.caret_xy();
        if y < TOP + 10. { self.scroll = (self.scroll - (TOP + 10. - y)).max(0.) } else if y + ch > h - 20. { self.scroll += y + ch - h + 20. }
        self.caret_on = true;
        unsafe { SetTimer(Some(self.hwnd), 1, GetCaretBlinkTime().clamp(200, 2000), None); }
        self.redraw();
    }
    fn type_text(&mut self, s: &str) {
        let Some(o) = self.open.as_mut() else { return };
        let n = o.doc.paras.len();
        let first = o.doc.insert(s);
        self.changed(first, n);
    }
    fn go(&mut self, to: Pos, keep: bool) {
        let o = self.open.as_mut().unwrap();
        o.doc.caret = to;
        if !keep { o.doc.anchor = to; }
        self.reveal();
    }
    fn key(&mut self, vk: VIRTUAL_KEY) {
        let down = |k: VIRTUAL_KEY| unsafe { GetKeyState(k.0 as i32) < 0 };
        let (ctrl, shift) = (down(VK_CONTROL), down(VK_SHIFT));
        if self.open.is_none() { return }
        if vk == VK_ESCAPE { self.open = None; self.scroll = 0.; unsafe { let _ = KillTimer(Some(self.hwnd), 1); } return self.redraw(); }
        let o = self.open.as_ref().unwrap();
        let caret = o.doc.caret;
        let rtl = o.lines[caret.p].rtl;
        match vk {
            VK_LEFT | VK_RIGHT => { let to = self.step((vk == VK_RIGHT) != rtl); self.go(to, shift) }
            VK_UP | VK_DOWN => {
                let (x, y, h) = self.caret_xy();
                let x = o.goal_x.unwrap_or(x);
                let to = self.at(x, if vk == VK_UP { y - 12. } else { y + h + 12. });
                self.go(to, shift);
                self.open.as_mut().unwrap().goal_x = Some(x);
            }
            VK_HOME => self.go(Pos { p: caret.p, i: 0 }, shift),
            VK_END => { let i = o.doc.len(caret.p); self.go(Pos { p: caret.p, i }, shift) }
            VK_BACK | VK_DELETE => {
                if o.doc.caret == o.doc.anchor { let to = self.step(vk == VK_DELETE); self.open.as_mut().unwrap().doc.anchor = to; }
                self.type_text("")
            }
            VK_A if ctrl => {
                let o = self.open.as_mut().unwrap();
                o.doc.anchor = Pos::default();
                let p = o.doc.paras.len() - 1;
                o.doc.caret = Pos { p, i: o.doc.len(p) };
                self.redraw()
            }
            VK_C | VK_X if ctrl => { set_clipboard(self.hwnd, &o.doc.selected_text()); if vk == VK_X { self.type_text("") } }
            VK_V if ctrl => if let Some(s) = clipboard(self.hwnd) { self.type_text(&s) },
            _ => {}
        }
    }
    fn click(&mut self, x: f32, y: f32) {
        let (w, _) = self.size();
        if self.open.is_some() {
            if y < TOP { self.open = None; self.scroll = 0.; unsafe { let _ = KillTimer(Some(self.hwnd), 1); } return self.redraw(); }
            let to = self.at(x, y);
            let (px, pw) = self.page();
            let o = self.open.as_mut().unwrap();
            let rtl = o.lines[to.p].rtl;
            if let Kind::Check(on) = o.doc.paras[to.p].kind {
                if (rtl && x > px + pw - 24.) || (!rtl && x < px + 24.) { o.doc.paras[to.p].kind = Kind::Check(!on); return self.redraw() }
            }
            self.dragging = true;
            unsafe { SetCapture(self.hwnd); }
            return self.go(to, false);
        }
        let side = if self.ar { x > w - SIDE } else { x < SIDE };
        if side {
            let n = ((y - 20.) / 40.) as usize;
            if n <= self.folders.len() { self.folder = n.checked_sub(1).map(|i| self.folders[i].0.clone()); self.scroll = 0.; self.redraw(); }
            return;
        }
        let (cols, x0) = (self.columns(), if self.ar { 28. } else { SIDE + 28. });
        let (col, row) = (((x - x0) / (CARD.0 + GAP)) as usize, ((y - 84. + self.scroll) / (CARD.1 + GAP)).max(0.) as usize);
        if col < cols && x >= x0 {
            let n = row * cols + if self.ar { cols - 1 - col } else { col };
            if let Some(&i) = self.shown().get(n) { self.open(i); }
        }
    }
}

fn indent(k: Kind) -> f32 { match k { Kind::Check(_) | Kind::Bullet => 28., Kind::Quote => 16., _ => 0. } }
fn is_note(p: &std::path::Path) -> bool { p.extension().is_some_and(|e| e == "tnote") }

fn clipboard(h: HWND) -> Option<String> {
    unsafe {
        OpenClipboard(Some(h)).ok()?;
        let s = GetClipboardData(CF_UNICODETEXT.0 as u32).ok().and_then(|d| {
            let g = HGLOBAL(d.0);
            let p = GlobalLock(g) as *const u16;
            let s = (!p.is_null()).then(|| PCWSTR(p).to_string().ok()).flatten();
            let _ = GlobalUnlock(g);
            s
        });
        let _ = CloseClipboard();
        s
    }
}
fn set_clipboard(h: HWND, s: &str) {
    let u: Vec<u16> = s.encode_utf16().chain([0]).collect();
    unsafe {
        if s.is_empty() || OpenClipboard(Some(h)).is_err() { return }
        let _ = EmptyClipboard();
        if let Ok(g) = GlobalAlloc(GMEM_MOVEABLE, u.len() * 2) {
            std::ptr::copy_nonoverlapping(u.as_ptr(), GlobalLock(g) as *mut u16, u.len());
            let _ = GlobalUnlock(g);
            let _ = SetClipboardData(CF_UNICODETEXT.0 as u32, Some(HANDLE(g.0)));
        }
        let _ = CloseClipboard();
    }
}

fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> { APP.with(|a| a.try_borrow_mut().ok()?.as_mut().map(f)) }

extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let xy = |a: &App| { let d = unsafe { GetDpiForWindow(a.hwnd) } as f32 / 96.; ((lp.0 & 0xffff) as i16 as f32 / d, (lp.0 >> 16 & 0xffff) as i16 as f32 / d) };
    unsafe {
        match m {
            WM_PAINT => { let mut ps = PAINTSTRUCT::default(); BeginPaint(h, &mut ps); with(|a| a.paint()); let _ = EndPaint(h, &ps); }
            WM_ERASEBKGND => return LRESULT(1),
            WM_SIZE => { with(|a| { if let Some(t) = &a.target { let _ = t.Resize(&D2D_SIZE_U { width: lp.0 as u32 & 0xffff, height: lp.0 as u32 >> 16 }); } a.redraw() }); }
            WM_DPICHANGED => {
                let r = &*(lp.0 as *const RECT);
                with(|a| a.target = None);
                let _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER);
            }
            WM_MOUSEWHEEL => { with(|a| { let v = a.size().1; a.scroll = (a.scroll - (wp.0 >> 16) as i16 as f32 * 0.8).clamp(0., (a.content_h - v).max(0.)); a.redraw() }); }
            WM_LBUTTONDOWN => { with(|a| { let (x, y) = xy(a); a.click(x, y) }); }
            WM_MOUSEMOVE => { with(|a| if a.dragging && a.open.is_some() { let (x, y) = xy(a); let to = a.at(x, y); a.go(to, true) }); }
            WM_LBUTTONUP => { with(|a| a.dragging = false); let _ = ReleaseCapture(); }
            WM_KEYDOWN => { with(|a| a.key(VIRTUAL_KEY(wp.0 as u16))); }
            WM_CHAR => {
                let c = wp.0 as u16;
                with(|a| match c {
                    0xD800..=0xDBFF => a.high = c,
                    0xDC00..=0xDFFF => { let s = String::from_utf16_lossy(&[a.high, c]); a.type_text(&s) }
                    13 => a.type_text("\n"),
                    c if c >= 32 && c != 127 => a.type_text(&String::from_utf16_lossy(&[c])),
                    _ => {}
                });
            }
            WM_TIMER => { with(|a| { a.caret_on = !a.caret_on; a.redraw() }); }
            WM_KILLFOCUS => { with(|a| { let _ = KillTimer(Some(h), 1); a.caret_on = false; a.redraw() }); }
            WM_DESTROY => PostQuitMessage(0),
            _ => return DefWindowProcW(h, m, wp, lp),
        }
    }
    LRESULT(0)
}

pub fn run() -> Result<()> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let inst = GetModuleHandleW(None)?;
        let wc = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst.into(), hCursor: LoadCursorW(None, IDC_ARROW)?, lpszClassName: w!("TakeNoteNative"), ..Default::default() };
        RegisterClassW(&wc);
        let h = CreateWindowExW(WINDOW_EX_STYLE(0), wc.lpszClassName, w!("TakeNote"), WS_OVERLAPPEDWINDOW, 0, 0, 1000, 700, None, None, Some(inst.into()), None)?;
        let mut a = App::new(h)?;
        // --open "<title>"
        let args: Vec<String> = std::env::args().collect();
        if let Some(t) = args.iter().position(|x| x == "--open").and_then(|i| args.get(i + 1)) {
            if let Some(i) = a.notes.iter().position(|n| n.title == *t) { a.open(i); }
        }
        APP.with(|x| *x.borrow_mut() = Some(a));
        let _ = ShowWindow(h, SW_SHOWNORMAL);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() { let _ = TranslateMessage(&m); DispatchMessageW(&m); }
        let _ = HSTRING::new();
    }
    Ok(())
}
