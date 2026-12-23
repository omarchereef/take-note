//! The window: title bar with tabs, command bar, status bar, mouse and keyboard.
use crate::{
    doc::{direction, Kind, Pos},
    gfx::{fade, r, rgb, Align, Face, Gfx, R},
    library::s,
    look::{t, Theme, DARK, LIGHT},
    motion::{Glide, Motion},
    note::Open,
    store::Store,
};
use serde_json::Value;
use std::{cell::{Cell, RefCell}, collections::HashSet, path::PathBuf};
use windows::{
    core::{w, Result, HSTRING, PCWSTR},
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::{BeginPaint, EndPaint, InvalidateRect, ScreenToClient, PAINTSTRUCT}},
        System::{Com::{CoInitializeEx, COINIT_APARTMENTTHREADED}, DataExchange::*, LibraryLoader::GetModuleHandleW, Memory::*, Ole::CF_UNICODETEXT, Threading::{GetCurrentProcess, GetProcessTimes}},
        UI::{Controls::{MARGINS, WM_MOUSELEAVE}, HiDpi::*, Input::KeyboardAndMouse::*, Shell::ShellExecuteW, WindowsAndMessaging::*},
    },
};

const BAR: f32 = 40.;
const STATUS: f32 = 28.;
/// the timer that saves (1 is the caret's)
const SAVE: usize = 2;
const LOGO: &[u8] = include_bytes!("../../renderer/icon.png");

#[derive(Clone, PartialEq, Debug)]
pub enum Filter { All, Pinned, Folder(String), Group(String), Trash }
/// What a click does. `Inert`: a button of the full app that this trial only draws.
#[derive(Clone, PartialEq, Debug)]
pub enum Act { Home, Tab(usize), Close(usize), Nav(Filter), Fold(String), Show(&'static str), View(&'static str), Note(String), Check(usize), OpenDir, Min, Max, Quit, Thumb, Inert(&'static str) }

pub struct App {
    pub g: Gfx, pub store: Store, pub settings: Value, pub notes: Vec<Value>, pub trash: Vec<Value>, pub folders: Vec<String>, pub folder_meta: Value, pub groups: Vec<Value>,
    pub collapsed: HashSet<String>, pub filter: Filter, pub ar: bool, pub dark: bool, pub c: Theme,
    tabs: Vec<Open>, active: Option<usize>,
    pub scroll: Cell<f32>, pub content_h: Cell<f32>, pub view_h: Cell<f32>, pub clip: Cell<R>, pub mouse: Cell<(f32, f32)>,
    hits: RefCell<Vec<(R, Act)>>, hovered: Option<Act>, thumb: Cell<R>, grab: Option<(f32, f32)>,
    pub caret_on: bool, selecting: bool, high: u16, painted: bool,
    pub motion: Motion, glide: Option<Glide>,
    /// the part of the window that scrolls, whether something moves in it, whether it is painted alone, and whether the rest is out of date
    pub page: Cell<R>, pub page_busy: Cell<bool>, pub alone: Cell<bool>, stale: Cell<bool>,
}
thread_local!(static APP: RefCell<Option<App>> = const { RefCell::new(None) });

impl App {
    fn new(g: Gfx, store: Store) -> App {
        let settings = store.settings();
        let system_dark = || { let mut v = 1u32; let mut n = 4u32; unsafe { let _ = windows::Win32::System::Registry::RegGetValueW(windows::Win32::System::Registry::HKEY_CURRENT_USER, w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"), w!("AppsUseLightTheme"), windows::Win32::System::Registry::RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as _), Some(&mut n)); } v == 0 };
        let dark = match s(&settings, "theme") { "dark" => true, "light" => false, _ => system_dark() };
        let ar = match s(&settings, "uiLanguage") { "ar" => true, "en" => false, _ => (unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() } & 0x3ff) == 1 };
        let mut a = App {
            g, store, settings, notes: vec![], trash: vec![], folders: vec![], folder_meta: Value::Null, groups: vec![], collapsed: HashSet::new(), filter: Filter::All, ar, dark, c: if dark { DARK } else { LIGHT },
            tabs: vec![], active: None, scroll: Cell::new(0.), content_h: Cell::new(0.), view_h: Cell::new(0.), clip: Cell::new(r(0., 0., 1e5, 1e5)), mouse: Cell::new((-1., -1.)),
            hits: RefCell::default(), hovered: None, thumb: Cell::default(), grab: None, caret_on: true, selecting: false, high: 0, painted: false,
            motion: Motion::new(animated()), glide: None, page: Cell::default(), page_busy: Cell::default(), alone: Cell::default(), stale: Cell::new(true),
        };
        a.notes = a.store.list_notes().unwrap_or_default();
        a.trash = a.store.list_trash();
        a.folders = a.store.list_folders().unwrap_or_default();
        a.folder_meta = a.store.folder_meta();
        a.groups = a.store.groups().as_array().cloned().unwrap_or_default();
        a
    }
    fn redraw(&self) { self.stale.set(true); self.redraw_page(); }
    /// Paints again only what scrolls.
    fn redraw_page(&self) { unsafe { let _ = InvalidateRect(Some(self.g.hwnd), None, false); } }

    // ---------- helpers for drawing ----------
    /// A box placed from the start side of `a`: the left in English, the right in Arabic.
    pub fn at(&self, a: R, x: f32, y: f32, w: f32, h: f32) -> R { r(if self.ar { a.x + a.w - x - w } else { a.x + x }, a.y + y, w, h) }
    pub fn start(&self) -> Align { if self.ar { Align::Right } else { Align::Left } }
    /// Text that follows its own direction (dir="auto").
    pub fn own(&self, s: &str) -> Align { if direction(&s.encode_utf16().collect::<Vec<_>>()) == Some(true) { Align::Right } else { Align::Left } }
    /// Makes a box clickable. True while the mouse is on it.
    pub fn hot(&self, q: R, act: Act) -> bool {
        let k = self.clip.get();
        let (x, y) = (q.x.max(k.x), q.y.max(k.y));
        let q = r(x, y, (q.x + q.w).min(k.x + k.w) - x, (q.y + q.h).min(k.y + k.h) - y);
        self.hits.borrow_mut().push((q, act));
        q.has(self.mouse.get())
    }
    /// Points to the right, turned by `deg` clockwise.
    pub fn chevron(&self, q: R, deg: f32, c: crate::gfx::Color) {
        let (x, y, k) = (q.x + q.w / 2., q.y + q.h / 2., q.w * 0.25);
        let (sin, cos) = deg.to_radians().sin_cos();
        let p = [(-k / 2., -k), (k / 2., 0.), (-k / 2., k)].map(|(x, y): (f32, f32)| (x * cos - y * sin, x * sin + y * cos));
        for i in 0..2 { self.g.line((x + p[i].0, y + p[i].1), (x + p[i + 1].0, y + p[i + 1].1), 1.1, c); }
    }
    /// A distance in whole pixels of the screen: text and pictures stay sharp while they scroll.
    pub fn whole(&self, y: f32) -> f32 { let k = self.g.dpi(); (y * k).round() / k }
    pub fn scrollbar(&self, q: R, scroll: f32, content: f32) {
        if content <= q.h { return self.thumb.set(R::default()) }
        let h = (q.h * q.h / content).max(24.);
        let b = r(if self.ar { q.x } else { q.x + q.w - 12. }, q.y + (q.h - h) * scroll / (content - q.h), 12., h);
        let hot = self.hot(b, Act::Thumb) || self.grab.is_some();
        self.thumb.set(b);
        let i = b.inset(if hot { 3. } else { 4. });
        self.g.fill_round(i, i.w / 2., [0.502, 0.502, 0.502, if hot { 0.6 } else { 0.35 }]);
    }

    // ---------- frame ----------
    fn bars(&self) -> (Vec<Vec<(usize, f32)>>, f32) {
        // groups of the command bar and their widths, wrapped like CSS flex-wrap
        let w = self.g.size().0 - 16.;
        let menu = |k: &str| (self.g.width(t(k, self.ar), 13., 400) + 20.).max(32.);
        let sep = if self.g.size().0 <= 1180. { 5. } else { 13. };
        let support = if self.g.size().0 <= 1400. { 36. } else { 42. + self.g.width(t("support", self.ar), 13., 600) };
        let items: Vec<(usize, f32)> = if self.active.is_none() { vec![(0, menu("file") + menu("view") + 2.), (9, 0.), (10, support + 34.)] } else {
            let font = if self.g.size().0 <= 1180. { 120. } else { 150. };
            vec![(0, menu("file") + menu("edit") + menu("view") + 4.), (1, sep), (2, font + 168.), (1, sep), (3, 202.), (1, sep), (4, 134.), (1, sep), (5, 100.), (1, sep), (6, 100.), (9, 0.), (10, support + 102.)]
        };
        let mut lines: Vec<Vec<(usize, f32)>> = vec![vec![]];
        let mut used = 0.;
        for i in items {
            if used + i.1 > w && !lines.last().unwrap().is_empty() { lines.push(vec![]); used = 0.; }
            used += i.1 + 2.;
            lines.last_mut().unwrap().push(i);
        }
        let h = lines.len() as f32 * 34. - 2. + 12.;
        (lines, h)
    }
    fn view(&self) -> R {
        let (w, h) = self.g.size();
        let top = BAR + self.bars().1;
        let foot = if self.settings["showStatusBar"] == false { 0. } else { STATUS };
        r(0., top, w, (h - top - foot).max(1.))
    }
    fn stop(&mut self) { if self.glide.take().is_some() { self.g.unbake("card "); } }
    pub fn gliding(&self) -> bool { self.glide.is_some() }
    fn paint(&mut self) {
        let fresh = self.g.fresh();
        if self.g.begin().is_err() { return }
        self.motion.busy.set(false); self.page_busy.set(false);
        if let Some(mut m) = self.glide.take() {
            let next = m.step(self.scroll_now());
            self.set_scroll(next.unwrap_or(m.to));
            if next.is_some() { self.glide = Some(m); } else { self.g.unbake("card "); }
        }
        let v = self.view();
        if let Some(i) = self.active {
            let mut o = self.tabs.swap_remove(i);
            self.arrange_note(&mut o, v);
            o.scroll = o.scroll.clamp(0., (o.content_h - v.h).max(0.));
            self.tabs.push(o);
            let n = self.tabs.len() - 1;
            self.tabs.swap(i, n);
        }
        let (w, h) = self.g.size();
        let alone = !self.stale.replace(false) && !fresh;
        self.alone.set(alone);
        let page = self.page.get();
        if alone { self.hits.borrow_mut().retain(|k| !page.holds(k.0)); self.g.fill(page, self.c.layer); }
        else { self.hits.borrow_mut().clear(); self.g.fill(r(0., 0., w, h), self.c.layer); }
        self.scroll.set(self.scroll.get().clamp(0., (self.content_h.get() - self.view_h.get()).max(0.)));
        match self.active { Some(i) => { self.page.set(v); self.paint_note(&self.tabs[i], v); self.page_busy.set(self.motion.busy.replace(false)); } None => self.paint_library(v) }
        if !alone { self.paint_title(w); self.paint_commands(w); }
        if v.y + v.h < h && !alone { self.paint_status(r(0., h - STATUS, w, STATUS)); }
        if !self.g.end() { self.lost(); return self.redraw(); }
        // one frame for each refresh of the screen, no more
        let around = self.motion.busy.get();
        if around || self.page_busy.get() || self.gliding() {
            unsafe { let _ = DwmFlush(); }
            if around { self.redraw(); } else { self.redraw_page(); }
        }
        if !self.painted { self.painted = true; unsafe { let _ = SetWindowTextW(self.g.hwnd, w!("TakeNote - ready")); } }
    }
    fn lost(&mut self) { self.g.reset(); for o in &mut self.tabs { o.drop_layouts(); } }

    fn paint_title(&self, w: f32) {
        let (g, c, ar) = (&self.g, &self.c, self.ar);
        g.fill(r(0., 0., w, BAR), c.bg);
        g.embedded("logo", LOGO, r(13., 11., 18., 18.));
        // tabs are placed left to right in both languages
        let tab = |x: f32, w: f32, on: bool, act: Act| {
            let b = r(x, 6., w, 34.);
            let hot = self.hot(b, act.clone());
            if on {
                g.clip(r(x - 2., 0., w + 4., 40.));
                g.fill_round(r(x - 1., 5., w + 2., 50.), 9., c.stroke);
                g.fill_round(r(x, 6., w, 50.), 8., c.layer);
                g.unclip();
            }
            let k = self.motion.ease(&format!("tab {act:?}"), (hot && !on) as u8 as f32, 120.);
            if k > 0. && !on { g.clip(b); g.fill_round(r(x, 6., w, 50.), 8., fade(c.hover, k)); g.unclip(); }
            if on { c.text } else { c.text2 }
        };
        let faded = |k: [f32; 4]| [k[0], k[1], k[2], 0.85];
        let home = t("notes", ar);
        let tw = g.width(home, 12.5, 400);
        let ink = tab(44., tw + 52., self.active.is_none(), Act::Home);
        g.icon("notebook", r(58., 15., 16., 16.), faded(ink));
        g.text(home, Face::Ui, 12.5, 400, ink, r(82., 15., tw + 2., 16.), Align::Left);
        let mut x = 44. + tw + 52.;
        let titles: Vec<&str> = self.tabs.iter().map(|o| { let n = s(&o.note, "title"); if n.is_empty() { t("untitled", ar) } else { n } }).collect();
        if !titles.is_empty() {
            // as wide as their titles together, shared equally
            let sum: f32 = titles.iter().map(|n| (g.width(n, 12.5, 400) + 74.).min(220.)).sum();
            let room = (w - 140. - 44. - x - 2. * titles.len() as f32).max(60.);
            let each = (sum.min(room) / titles.len() as f32).clamp(60., 220.);
            for (i, title) in titles.iter().enumerate() {
                x += 2.;
                let ink = tab(x, each, self.active == Some(i), Act::Tab(i));
                g.icon("note", r(x + 12., 15., 16., 16.), faded(ink));
                g.text(title, Face::Ui, 12.5, 400, ink, r(x + 36., 15., each - 73., 16.), self.own(title));
                let b = r(x + each - 30., 11., 24., 24.);
                if self.hot(b, Act::Close(i)) { g.fill_round(b, 4., c.hover); }
                g.icon("dismiss", b.inset(6.), [ink[0], ink[1], ink[2], 0.8]);
                x += each;
            }
        }
        let b = r(x + 4., 6., 36., 32.);
        if self.hot(b, Act::Inert("new")) { g.fill_round(b, 6., c.hover); }
        g.icon("add", r(b.x + 10., 14., 16., 16.), c.text);
        // window buttons
        for (i, act) in [Act::Min, Act::Max, Act::Quit].into_iter().enumerate() {
            let b = r(w - 138. + i as f32 * 46., 0., 46., 32.);
            let hot = self.hot(b, act.clone());
            if hot { g.fill(b, if act == Act::Quit { rgb(0xc42b1c) } else { c.hover }); }
            let ink = if hot && act == Act::Quit { [1.; 4] } else { c.text };
            let (x, y) = (b.x + 18., 11.);
            match act {
                Act::Min => g.fill(r(x, y + 5., 10., 1.), ink),
                Act::Max if unsafe { IsZoomed(g.hwnd) }.as_bool() => { g.border(r(x, y + 2., 8., 8.), 1.5, 1., ink); g.line((x + 2.5, y + 0.5), (x + 9.5, y + 0.5), 1., ink); g.line((x + 9.5, y + 0.5), (x + 9.5, y + 7.5), 1., ink); }
                Act::Max => g.border(r(x, y, 10., 10.), 1.5, 1., ink),
                _ => { g.line((x, y), (x + 10., y + 10.), 1., ink); g.line((x + 10., y), (x, y + 10.), 1., ink); }
            }
        }
    }

    fn paint_commands(&self, w: f32) {
        let (g, c, ar) = (&self.g, &self.c, self.ar);
        let (lines, h) = self.bars();
        let bar = r(0., BAR, w, h);
        g.fill(bar, c.layer);
        g.fill(r(0., BAR, w, 1.), c.stroke);
        g.fill(r(0., BAR + h - 1., w, 1.), c.stroke);
        let button = |x: f32, y: f32, icon: &'static str, on: bool| {
            let b = self.at(bar, x, y, 32., 32.);
            let hot = self.hot(b, Act::Inert(icon));
            if on { g.fill_round(b, 4., c.accent_soft); } else if hot { g.fill_round(b, 4., c.hover); }
            g.icon(icon, b.inset(8.), if on { c.accent } else { c.text });
            b
        };
        for (n, line) in lines.iter().enumerate() {
            let y = 6. + n as f32 * 34.;
            let mut x = 8.;
            for &(kind, iw) in line {
                match kind {
                    0 => { let mut mx = x; for k in ["file", "edit", "view"] {
                        if k == "edit" && self.active.is_none() { continue }
                        let mw = (g.width(t(k, ar), 13., 400) + 20.).max(32.);
                        let b = self.at(bar, mx, y, mw, 32.);
                        if self.hot(b, Act::Inert(k)) { g.fill_round(b, 4., c.hover); }
                        g.text(t(k, ar), Face::Ui, 13., 400, c.text, b, Align::Center);
                        mx += mw + 2.;
                    } }
                    1 => g.fill(self.at(bar, x + (iw - 1.) / 2., y + 6., 1., 20.), c.stroke_strong),
                    2 => {
                        let Some(o) = self.active.map(|i| &self.tabs[i]) else { continue };
                        let font = o.font(&self.settings);
                        let pick = |k: &str, d: &str| o.note["font"][k].as_f64().or(self.settings[d].as_f64()).unwrap_or(400.);
                        let weight = t(&format!("w{}", pick("weight", "fontWeight")), ar);
                        let mut sx = x;
                        for (label, sw, id) in [(if font == "TN Plex Arabic" { t("plex", ar).to_string() } else { font }, iw - 168., "font"), (weight.to_string(), 100., "weight"), (pick("size", "fontSize").to_string(), 64., "size")] {
                            let b = self.at(bar, sx, y + 1., sw, 30.);
                            self.hot(b, Act::Inert(id));
                            g.fill_round(b, 4., c.layer2);
                            g.border(b, 4., 1., c.stroke);
                            g.fill(r(b.x + 3., b.y + 29., b.w - 6., 1.), c.stroke_strong);
                            // long names are cut at the arrow, on the end side
                            let q = self.at(b, 11., 0., sw - 32., 30.);
                            g.clip(q);
                            let fw = g.width(&label, 13., 400) + 2.;
                            g.text(&label, Face::Ui, 13., 400, c.text, self.at(b, 11., 0., fw.max(q.w), 30.), self.start());
                            g.unclip();
                            let a = self.at(b, sw - 17., 11., 10., 8.);
                            let (ax, ay) = (a.x, a.y);
                            g.line((ax + 1.5, ay + 2.2), (ax + 5., ay + 5.7), 1.8, c.text); g.line((ax + 5., ay + 5.7), (ax + 8.5, ay + 2.2), 1.8, c.text);
                            sx += sw + 2.;
                        }
                    }
                    3 => for (i, k) in ["text_bold", "text_italic", "text_underline", "text_strikethrough", "color", "highlight"].into_iter().enumerate() {
                        let on = self.active.is_some_and(|a| { let o = &self.tabs[a]; let st = o.doc.style_at(o.doc.caret); match i { 0 => st.bold || matches!(o.doc.paras[o.doc.caret.p].kind, Kind::H1 | Kind::H2 | Kind::H3), 1 => st.italic, 2 => st.underline, 3 => st.strike, _ => false } });
                        let b = button(x + i as f32 * 34., y, k, on);
                        if i > 3 { g.fill_round(r(b.x + 8., b.y + 25., 16., 3.), 1.5, if i == 4 { rgb(0xe81123) } else { rgb(0xffeb00) }); }
                    },
                    4..=6 => {
                        let set: &[&'static str] = match kind { 4 => &["text_font_size", "text_bullet_list_ltr", "text_number_list_ltr", "task_list_ltr"], 5 => &["text_paragraph_direction", "text_paragraph_direction_left", "text_paragraph_direction_right"], _ => &["image", "inking_tool", "paint_brush"] };
                        for (i, k) in set.iter().enumerate() { button(x + i as f32 * 34., y, k, kind == 5 && i == 0); }
                    }
                    10 => {
                        let mut x = w - 8. - iw;
                        if self.active.is_some() { button(x, y, "search", false); button(x + 34., y, "pin", false); x += 68.; }
                        let sw = iw - 34. - if self.active.is_some() { 68. } else { 0. };
                        let b = self.at(bar, x, y, sw, 32.);
                        if self.hot(b, Act::Inert("support")) { g.fill_round(b, 4., crate::gfx::rgba(0xe8557a, 0.1)); }
                        g.icon("heart_filled", self.at(b, 10., 8., 16., 16.), rgb(0xe8557a));
                        if sw > 36. { g.text(t("support", ar), Face::Ui, 13., 600, rgb(0xe8557a), self.at(b, 32., 0., sw - 41., 32.), self.start()); }
                        button(x + sw + 2., y, "settings", false);
                    }
                    _ => {}
                }
                x += iw + 2.;
            }
        }
    }

    fn paint_status(&self, q: R) {
        let (g, c, ar) = (&self.g, &self.c, self.ar);
        g.fill(q, c.layer);
        g.fill(r(q.x, q.y, q.w, 1.), c.stroke);
        let put = |x: &mut f32, s: &str| { let w = g.width(s, 12., 400); g.text(s, Face::Ui, 12., 400, c.text2, self.at(q, *x, 1., w + 1., 27.), self.start()); *x += w + 18.; };
        let mut x = 14.;
        let Some(o) = self.active.map(|i| &self.tabs[i]) else { return put(&mut x, &format!("{} {}", self.notes.len(), t("notes", ar))) };
        let (words, chars) = o.words();
        put(&mut x, &format!("{words} {}", t("words", ar)));
        put(&mut x, &format!("{chars} {}", t("chars", ar)));
        let right = [t(if o.failed { "saveError" } else if o.touched { "saving" } else { "saved" }, ar), if ar { "\u{200e}100%\u{200e}" } else { "Auto" }, if ar { "Auto" } else { "100%" }];
        let mut x = q.w - 14. - right.iter().map(|s| g.width(s, 12., 400) + 18.).sum::<f32>();
        for s in right { put(&mut x, s); }
    }

    // ---------- actions ----------
    fn open_note(&mut self, id: &str) {
        if let Some(i) = self.tabs.iter().position(|o| s(&o.note, "id") == id) { self.activate(Some(i)); return }
        let Ok(Some(n)) = self.store.read_note(id) else { return };
        let o = Open::new(n, &self.settings, &self.g, &self.store);
        self.tabs.push(o);
        self.activate(Some(self.tabs.len() - 1));
    }
    fn activate(&mut self, i: Option<usize>) {
        self.stop();
        self.save_all();
        self.active = i;
        self.caret_on = i.is_some();
        unsafe {
            if let Some(i) = i {
                let f = self.tabs[i].font(&self.settings);
                if self.g.note.as_ref().is_none_or(|n| n.to_string() != f) { self.g.set_note_font(&f); self.tabs[i].drop_layouts(); }
                SetTimer(Some(self.g.hwnd), 1, GetCaretBlinkTime().clamp(200, 2000), None);
            } else { let _ = KillTimer(Some(self.g.hwnd), 1); }
        }
        self.redraw();
    }
    fn run(&mut self, act: Act) {
        let h = self.g.hwnd;
        match act {
            Act::Home => self.activate(None),
            Act::Tab(i) => self.activate(Some(i)),
            Act::Close(i) => { if self.tabs[i].touched && !self.save_all() && !self.lose() { return self.redraw() } self.tabs.remove(i); let next = self.active.and_then(|a| if a > i { Some(a - 1) } else if a < i { Some(a) } else if self.tabs.is_empty() { None } else { Some(i.min(self.tabs.len() - 1)) }); self.activate(next); }
            Act::Nav(f) => { self.stop(); self.filter = f; self.scroll.set(0.); }
            Act::Fold(g) => if !self.collapsed.remove(&g) { self.collapsed.insert(g); },
            // kept in memory only: this trial does not write settings
            Act::Show(v) => self.settings["libraryShow"] = v.into(),
            Act::View(v) => self.settings["libraryView"] = v.into(),
            Act::Note(id) => if self.filter != Filter::Trash { self.open_note(&id) },
            Act::Check(i) => { let o = &mut self.tabs[self.active.unwrap()]; o.doc.toggle(i); o.drop_layouts(); o.touched = true; self.save_soon(); }
            Act::OpenDir => unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(self.store.root()), None, None, SW_SHOWNORMAL); },
            Act::Min => unsafe { let _ = ShowWindow(h, SW_MINIMIZE); },
            Act::Max => unsafe { let _ = ShowWindow(h, if IsZoomed(h).as_bool() { SW_RESTORE } else { SW_MAXIMIZE }); },
            Act::Quit => unsafe { let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)); },
            Act::Thumb => self.grab = Some((self.mouse.get().1, self.scroll_now())),
            Act::Inert(_) => {}
        }
        self.redraw();
    }
    /// Asks before changes that cannot be saved are given up.
    fn lose(&self) -> bool { unsafe { MessageBoxW(Some(self.g.hwnd), &HSTRING::from(t("closeAnyway", self.ar)), w!("TakeNote"), MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2) == IDYES } }
    fn scroll_now(&self) -> f32 { self.active.map_or(self.scroll.get(), |i| self.tabs[i].scroll) }
    /// Height of the part that scrolls.
    fn window(&self) -> f32 { if self.active.is_some() { self.view().h } else { self.view_h.get() } }
    fn scroll_max(&self) -> f32 { (self.active.map_or(self.content_h.get(), |i| self.tabs[i].content_h) - self.window()).max(0.) }
    fn set_scroll(&mut self, y: f32) {
        let y = y.clamp(0., self.scroll_max());
        match self.active { Some(i) => self.tabs[i].scroll = y, None => self.scroll.set(y) }
    }
    fn scroll_to(&mut self, y: f32) { self.stop(); self.set_scroll(y); self.redraw(); }
    /// Moves by `dy` smoothly. Steps that follow each other add up.
    fn scroll_by(&mut self, dy: f32) {
        let to = (self.glide.map_or(self.scroll_now(), |g| g.to) + dy).clamp(0., self.scroll_max());
        if self.motion.off { return self.scroll_to(to) }
        match &mut self.glide { Some(g) => g.to = to, None => self.glide = Some(Glide::new(to)) }
        self.redraw_page();
    }
    fn under(&self, p: (f32, f32)) -> Option<Act> { self.hits.borrow().iter().rev().find(|h| h.0.has(p)).map(|h| h.1.clone()) }

    fn down(&mut self, p: (f32, f32)) {
        self.mouse.set(p);
        unsafe { SetCapture(self.g.hwnd); }
        if let Some(a) = self.under(p) { return self.run(a) }
        let v = self.view();
        if let (Some(i), true) = (self.active, v.has(p)) {
            let to = self.tabs[i].hit(p.0, p.1 - v.y + self.tabs[i].scroll);
            self.selecting = true;
            self.go(to, unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0);
        }
    }
    fn moved(&mut self, p: (f32, f32)) {
        self.mouse.set(p);
        let v = self.view();
        if let Some((y, from)) = self.grab {
            let content = self.active.map_or(self.content_h.get(), |i| self.tabs[i].content_h);
            return self.scroll_to(from + (p.1 - y) * (content - self.window()) / (self.window() - self.thumb.get().h).max(1.));
        }
        if let (true, Some(i)) = (self.selecting, self.active) {
            let to = self.tabs[i].hit(p.0, p.1 - v.y + self.tabs[i].scroll);
            if to != self.tabs[i].doc.caret { self.go(to, true); }
            return;
        }
        let now = self.under(p).or(v.has(p).then_some(Act::Inert("page")));
        if now != self.hovered { self.hovered = now; self.redraw(); }
    }
    fn up(&mut self) { self.selecting = false; if self.grab.take().is_some() { self.redraw(); } unsafe { let _ = ReleaseCapture(); } }

    // ---------- typing ----------
    fn go(&mut self, to: Pos, keep: bool) {
        let Some(i) = self.active else { return };
        let d = &mut self.tabs[i].doc;
        d.caret = to;
        if !keep { d.anchor = to; }
        self.reveal();
    }
    fn reveal(&mut self) {
        let Some(i) = self.active else { return };
        self.stop();
        let v = self.view();
        let mut o = self.tabs.remove(i);
        self.arrange_note(&mut o, v);
        let (_, y, h) = o.caret();
        if y < o.scroll + 8. { o.scroll = (y - 8.).max(0.) } else if y + h > o.scroll + v.h - 8. { o.scroll = y + h - v.h + 8. }
        self.tabs.insert(i, o);
        self.caret_on = true;
        unsafe { SetTimer(Some(self.g.hwnd), 1, GetCaretBlinkTime().clamp(200, 2000), None); }
        self.redraw();
    }
    fn type_text(&mut self, text: &str) { if let Some(i) = self.active { self.tabs[i].type_text(text); self.save_soon(); self.reveal(); } }

    // ---------- saving ----------
    /// Saves once nothing changed for 0.7 s.
    fn save_soon(&self) { unsafe { SetTimer(Some(self.g.hwnd), SAVE, 700, None); } }
    /// Saves every changed note now. False when a file could not be written.
    fn save_all(&mut self) -> bool {
        unsafe { let _ = KillTimer(Some(self.g.hwnd), SAVE); }
        let (mut ok, mut any) = (true, false);
        for o in &mut self.tabs {
            if !o.touched { continue }
            any = true;
            if o.save(&mut self.store, self.ar).is_err() { ok = false; }
        }
        if any { self.notes = self.store.list_notes().unwrap_or_default(); self.redraw(); }
        // a file held by another program is free again soon
        if !ok { unsafe { SetTimer(Some(self.g.hwnd), SAVE, 5000, None); } }
        ok
    }
    fn key(&mut self, vk: VIRTUAL_KEY) {
        let held = |k: VIRTUAL_KEY| unsafe { GetKeyState(k.0 as i32) < 0 };
        let (ctrl, shift) = (held(VK_CONTROL), held(VK_SHIFT));
        let page = self.window() - 40.;
        let Some(n) = self.active else {
            match vk { VK_NEXT => self.scroll_by(page), VK_PRIOR => self.scroll_by(-page), VK_HOME => self.scroll_to(0.), VK_END => self.scroll_to(1e9), _ => {} }
            return;
        };
        if ctrl && vk == VK_W { return self.run(Act::Close(n)) }
        let o = &mut self.tabs[n];
        let caret = o.doc.caret;
        match vk {
            VK_LEFT | VK_RIGHT => { let rtl = o.doc.paras[caret.p].forced.or(direction(&o.doc.paras[caret.p].text)).unwrap_or(self.ar); let to = o.step((vk == VK_RIGHT) != rtl); self.go(to, shift) }
            VK_UP | VK_DOWN | VK_PRIOR | VK_NEXT => {
                let (x, y, h) = o.caret();
                let x = o.goal_x.unwrap_or(x);
                let to = o.hit(x, match vk { VK_UP => y - 12., VK_DOWN => y + h + 12., VK_PRIOR => y - page, _ => y + page });
                self.go(to, shift);
                self.tabs[n].goal_x = Some(x);
            }
            VK_HOME => self.go(if ctrl { Pos::default() } else { Pos { i: 0, ..caret } }, shift),
            VK_END => { let p = if ctrl { o.doc.paras.len() - 1 } else { caret.p }; let i = o.doc.len(p); self.go(Pos { p, i }, shift) }
            VK_BACK | VK_DELETE => {
                if o.doc.caret == o.doc.anchor {
                    let to = o.step(vk == VK_DELETE);
                    // a cell keeps its place in the table
                    if o.doc.paras[to.p].cell != o.doc.paras[caret.p].cell { return }
                    o.doc.anchor = to;
                }
                self.type_text("")
            }
            VK_A if ctrl => { o.doc.anchor = Pos::default(); let p = o.doc.paras.len() - 1; o.doc.caret = Pos { p, i: o.doc.len(p) }; self.redraw() }
            VK_C | VK_X if ctrl => { set_clipboard(self.g.hwnd, &o.doc.selected_text()); if vk == VK_X { self.type_text("") } }
            VK_V if ctrl => if let Some(s) = clipboard(self.g.hwnd) { self.type_text(&s) },
            _ => {}
        }
    }
}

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

/// "Show animations in Windows"
fn animated() -> bool {
    let mut on = windows::core::BOOL(1);
    unsafe { let _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut on as *mut _ as _), Default::default()); }
    on.as_bool()
}
fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> { APP.with(|a| a.try_borrow_mut().ok()?.as_mut().map(f)) }

extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let word = |n: isize| ((n & 0xffff) as i16 as f32, (n >> 16 & 0xffff) as i16 as f32);
    unsafe {
        let dpi = GetDpiForWindow(h).max(96) as f32 / 96.;
        let xy = { let (x, y) = word(lp.0); (x / dpi, y / dpi) };
        match m {
            // the page draws its own title bar: only the invisible resize borders stay
            WM_NCCALCSIZE if wp.0 != 0 => {
                let p = &mut *(lp.0 as *mut NCCALCSIZE_PARAMS);
                let top = p.rgrc[0].top;
                DefWindowProcW(h, m, wp, lp);
                let d = GetDpiForWindow(h);
                p.rgrc[0].top = top + if IsZoomed(h).as_bool() { GetSystemMetricsForDpi(SM_CYSIZEFRAME, d) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, d) } else { 0 };
            }
            WM_NCHITTEST => {
                let hit = DefWindowProcW(h, m, wp, lp);
                if hit.0 != HTCLIENT as isize { return hit }
                let mut p = POINT { x: word(lp.0).0 as i32, y: word(lp.0).1 as i32 };
                let _ = ScreenToClient(h, &mut p);
                let q = (p.x as f32 / dpi, p.y as f32 / dpi);
                if q.1 < 4. && !IsZoomed(h).as_bool() { return LRESULT(HTTOP as isize) }
                if q.1 < BAR && with(|a| a.under(q).is_none()).unwrap_or(false) { return LRESULT(HTCAPTION as isize) }
                return hit;
            }
            WM_PAINT => { let mut ps = PAINTSTRUCT::default(); BeginPaint(h, &mut ps); with(|a| a.paint()); let _ = EndPaint(h, &ps); }
            WM_ERASEBKGND => return LRESULT(1),
            WM_SIZE => { with(|a| { a.g.resize(lp.0 as u32 & 0xffff, lp.0 as u32 >> 16); a.redraw() }); }
            WM_DPICHANGED => {
                let r = &*(lp.0 as *const RECT);
                with(|a| a.lost());
                let _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER);
            }
            WM_GETMINMAXINFO => { let i = &mut *(lp.0 as *mut MINMAXINFO); i.ptMinTrackSize = POINT { x: (520. * dpi) as i32, y: (360. * dpi) as i32 }; }
            WM_MOUSEWHEEL => { with(|a| { a.scroll_by((wp.0 >> 16) as i16 as f32 * -100. / 120.) }); }
            WM_LBUTTONDOWN => { with(|a| a.down(xy)); }
            WM_MOUSEMOVE => {
                let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 });
                with(|a| a.moved(xy));
            }
            WM_MOUSELEAVE => { with(|a| a.moved((-1., -1.))); }
            WM_LBUTTONUP => { with(|a| a.up()); }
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
            WM_TIMER if wp.0 == SAVE => { with(|a| a.save_all()); }
            WM_TIMER => { with(|a| { a.caret_on = !a.caret_on; a.redraw_page() }); }
            WM_SETFOCUS => { with(|a| if a.active.is_some() { a.activate(a.active) }); }
            WM_KILLFOCUS => { with(|a| { let _ = KillTimer(Some(h), 1); a.caret_on = false; a.redraw() }); }
            WM_CLOSE => if with(|a| a.save_all() || a.lose()).unwrap_or(true) { let _ = DestroyWindow(h); },
            // Windows is shutting down
            WM_QUERYENDSESSION => { with(|a| a.save_all()); return LRESULT(1) }
            WM_DESTROY => PostQuitMessage(0),
            _ => return DefWindowProcW(h, m, wp, lp),
        }
    }
    LRESULT(0)
}

pub fn run() -> Result<()> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let dir = |v: &str| PathBuf::from(std::env::var_os(v).unwrap_or_default());
        let store = Store::open(&dir("APPDATA").join("TakeNote"), &dir("USERPROFILE").join("Documents")).map_err(|e| windows::core::Error::new(E_FAIL, format!("{e:?}")))?;
        let inst = GetModuleHandleW(None)?;
        let wc = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst.into(), hCursor: LoadCursorW(None, IDC_ARROW)?, lpszClassName: w!("TakeNoteNative"), ..Default::default() };
        RegisterClassW(&wc);
        let b = store.settings()["windowBounds"].clone();
        let n = |k: &str, d: i32| b[k].as_f64().map_or(d, |v| v as i32);
        let h = CreateWindowExW(WINDOW_EX_STYLE(0), wc.lpszClassName, w!("TakeNote"), WS_OVERLAPPEDWINDOW, n("x", CW_USEDEFAULT), n("y", CW_USEDEFAULT), n("width", 1180), n("height", 780), None, None, Some(inst.into()), None)?;
        // the saved size is what one sees: Windows adds invisible borders for resizing around it
        if b.is_object() {
            let d = GetDpiForWindow(h);
            let k = d as f32 / 96.;
            let e = GetSystemMetricsForDpi(SM_CXSIZEFRAME, d) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, d);
            let _ = SetWindowPos(h, None, n("x", 0) - e, n("y", 0), (n("width", 1180) as f32 * k) as i32 + 2 * e, (n("height", 780) as f32 * k) as i32 + e, SWP_NOZORDER | SWP_NOACTIVATE);
        }
        let a = App::new(Gfx::new(h)?, store);
        let on = windows::core::BOOL(a.dark as i32);
        let _ = DwmSetWindowAttribute(h, DWMWA_USE_IMMERSIVE_DARK_MODE, &on as *const _ as _, 4);
        // a frame of one pixel keeps the shadow and the round corners of Windows 11
        let _ = DwmExtendFrameIntoClientArea(h, &MARGINS { cxLeftWidth: 0, cxRightWidth: 0, cyTopHeight: 1, cyBottomHeight: 0 });
        APP.with(|x| *x.borrow_mut() = Some(a));
        // --open <note id> [scroll], --view list, --scroll <y>
        let args: Vec<String> = std::env::args().collect();
        let arg = |k: &str| args.iter().position(|x| x == k).and_then(|i| args.get(i + 1)).cloned();
        with(|a| {
            if let Some(id) = arg("--open") { for id in id.split(',') { a.open_note(id); } }
            if arg("--view").is_some() { a.settings["libraryView"] = "list".into(); }
        });
        let _ = SetWindowPos(h, None, 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER);
        let _ = ShowWindow(h, SW_SHOWNORMAL);
        if let Some(y) = arg("--scroll").and_then(|y| y.parse().ok()) { with(|a| { a.paint(); a.scroll_to(y); }); }
        // --paint-test: prints what a frame costs while the library scrolls
        if args.iter().any(|a| a == "--paint-test") {
            with(|a| {
                let cpu = || { let (mut c, mut e, mut k, mut u) = Default::default(); let _ = GetProcessTimes(GetCurrentProcess(), &mut c, &mut e, &mut k, &mut u); (k.dwLowDateTime as f64 + u.dwLowDateTime as f64) / 1e4 };
                for (name, step) in [("still", 0.), ("scroll", 7.), ("scroll fast", 60.)] {
                    a.set_scroll(0.); a.paint(); a.paint();
                    let (t, c) = (std::time::Instant::now(), cpu());
                    for _ in 0..100 { if step > 0. { a.glide = Some(Glide::new(a.scroll_now() + step * 12.)); a.stale.set(false); } else { a.stale.set(true); } a.paint(); }
                    println!("{name}: {:.2} ms a frame, {:.2} ms of CPU", t.elapsed().as_secs_f64() * 10., (cpu() - c) / 100.);
                }
            });
            return Ok(());
        }
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() { let _ = TranslateMessage(&m); DispatchMessageW(&m); }
    }
    Ok(())
}
