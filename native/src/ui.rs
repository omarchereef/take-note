//! The window: title bar with tabs, command bar, status bar, mouse and keyboard.
use crate::{
    doc::{direction, Kind, Pos},
    acts::{ask, Job, JOB},
    edit::{Mark, Op},
    field::Field,
    gfx::{fade, r, rgb, Align, Face, Gfx, R},
    library::s,
    look::{t, Theme, DARK, LIGHT},
    pages::{self, CHANGED},
    motion::{Glide, Motion},
    note::Open,
    over::{Dialog, Finding, From, Pop, Popup, Spot, Target, Toast},
    sketch::Tool,
    store::Store,
};
use serde_json::Value;
use std::{cell::{Cell, RefCell}, collections::HashSet, path::PathBuf};
use windows::{
    core::{w, Result, HSTRING, PCWSTR},
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::{BeginPaint, EndPaint, InvalidateRect, ScreenToClient, PAINTSTRUCT}},
        System::{DataExchange::*, LibraryLoader::GetModuleHandleW, Memory::*, Ole::{OleInitialize, CF_UNICODETEXT}, Threading::{GetCurrentProcess, GetProcessTimes}},
        UI::{Controls::{MARGINS, WM_MOUSELEAVE}, HiDpi::*, Input::{KeyboardAndMouse::*, Pointer::*}, Shell::{SetCurrentProcessExplicitAppUserModelID, ShellExecuteW}, WindowsAndMessaging::*},
    },
};

const BAR: f32 = 40.;
const STATUS: f32 = 28.;
/// the timer that saves (1 is the caret's)
const SAVE: usize = 2;
/// timers of the message at the bottom and of the button names
const TOAST: usize = 3;
const TIP: usize = 4;
pub const LOGO: &[u8] = include_bytes!("../../renderer/icon.png");

#[derive(Clone, PartialEq, Debug)]
pub enum Filter { All, Pinned, Folder(String), Group(String), Trash }
/// What takes the letters that are typed.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Focus { Body, Title, Search, Dialog, Find, Replace }
/// What a click or a key does. `Held` does nothing but keeps the click from what lies below.
#[derive(Clone, PartialEq, Debug)]
pub enum Act {
    Home, Tab(usize), Close(usize), CloseOthers(usize), Nav(Filter), Card(String), Fold(String), Show(&'static str), View(&'static str), Note(String), Check(usize), OpenDir, Min, Max, Quit, Thumb, Inert(&'static str), Held, Focus(Focus),
    // windows over the page
    Dismiss, Answer(usize), CloseDialog, FileMenu, EditMenu, ViewMenu, HeadingMenu, SortMenu, FontMenu, WeightMenu, SizeMenu, MoveMenu(Vec<String>), GroupMenu(Vec<String>), Palette(bool), Icons(Target), Covers(Target), Paper, Support, Url(&'static str),
    // notes and folders
    New, NewIn(String), Pin(Vec<String>, bool), Paint(String, &'static str), Move(Vec<String>, String), AskMove(Vec<String>), MoveNew(Vec<String>), Duplicate(String), Restore(Vec<String>), Trash(Vec<String>), AskForever(Vec<String>), Forever(Vec<String>), AskEmpty, Empty,
    BulkDelete, DropBoth(Vec<String>, Vec<String>), AskDropFolders(Vec<String>), DropFolders(Vec<String>), AskFolder(String), MakeFolder(String), AskFolderName(String), RenameFolder(String), AskGroup, MakeGroup, AskGroupFor(Vec<String>), GroupNew(Vec<String>), SetGroup(Vec<String>, String),
    AskGroupName(String), RenameGroup(String), AskDropGroup(String), DropGroup(String), SetIcon(Target, &'static str), SetCover(Target, String), OwnCover(Target), CoverMove, CoverDrag, CoverSave, CoverCancel, Sort(&'static str), Flip(&'static str), Select(String), Unselect, Reveal(String), RevealFolder(String),
    Settings, Choose(&'static str), Set(&'static str, Value), PickDir, UseDir(String, bool), Update, UpdateNow, Correct(usize, usize, usize, String), Learn(String), NewText, NewTab, OpenFile, SaveFile(usize, bool, bool), Forget(usize), RevealFile(String),
    Sketch, EditSketch(usize), SkTool(Tool), SkColor(String), SkOwn, SkSize, SkDraw, SkUndo(bool), SkClear, SkBack(u8), SkPapers, SkCancel, SkInsert,
    Save, SaveTnote(String, String), SaveTxt,
    // the text
    Undo(bool), All, Cut, Copy, Paste(bool), Date, Dir(Option<bool>), Mark(Mark), Ink(&'static str), Marker(&'static str), Kind(Kind), List(Kind), Table(Op), NewTable, Rule, Callout, Images, ImageSize(f32), ImageDelete, Slash(usize), Font(String), Weight(u16), Size(u16), SetPaper(&'static str), SetPattern(&'static str), OwnPaper, Zoom(i8),
    Find(bool), FindGo(bool), FindMore, FindClose, ReplaceOne, ReplaceAll,
}
/// What the pressed mouse moves.
enum Drag { None, Thumb(f32, f32), Text, Field(Focus), Cover((f32, f32)), Tab, Draw, Size }

pub struct App {
    pub g: Gfx, pub store: Store, pub settings: Value, pub notes: Vec<Value>, pub trash: Vec<Value>, pub folders: Vec<String>, pub folder_meta: Value, pub groups: Vec<Value>,
    pub collapsed: HashSet<String>, pub filter: Filter, pub ar: bool, pub dark: bool, pub c: Theme,
    pub tabs: Vec<Open>, pub active: Option<usize>,
    pub scroll: Cell<f32>, pub content_h: Cell<f32>, pub view_h: Cell<f32>, pub clip: Cell<R>, pub mouse: Cell<(f32, f32)>,
    hits: RefCell<Vec<(R, Act)>>, hovered: Option<Act>, thumb: Cell<R>, drag: Drag,
    /// the button that is held down: its box, what it does, where the mouse was
    pressed: Option<(R, Act, (f32, f32))>, clicks: (u32, u32, (f32, f32)), combo: Option<bool>, pub carried: Option<String>,
    // windows over the page
    pub popup: Option<Popup>, pub dialog: Option<Dialog>, pub toast: Option<Toast>, pub tip: Option<(R, &'static str)>, pub finding: Option<Finding>, pub last_find: Field, pub slash: Option<(Pos, usize, u32)>, pub covers: RefCell<Vec<R>>, pub from: From, pub ids: u32, pub answer: String, pub job: Option<Job>,
    // fields and what is chosen
    pub focus: Focus, pub search: Field, pub spots: RefCell<Vec<Spot>>, pub sel: Vec<String>, pub last_sel: Option<String>, pub bulk_id: u32, pub ink: &'static str, pub marker: &'static str, pub moving_cover: Option<String>,
    // the settings page, the tab under it, where the library stood; what the session file holds; the turn of the folder watcher
    pub speller: Option<crate::spell::Speller>, pub release: Option<crate::update::Release>, pub installer: Option<PathBuf>, pub asked_update: bool,
    pub drop_hint: bool, pub pressure: f32,
    pub board: Option<crate::board::Board>, pub in_settings: bool, pub back: Option<usize>, pub lib_scroll: f32, pub session: Value, pub watcher: std::sync::Arc<std::sync::atomic::AtomicU32>,
    pub caret_on: bool, high: u16, painted: bool,
    pub motion: Motion, glide: Option<Glide>,
    /// the part of the window that scrolls, whether something moves in it, whether it is painted alone, and whether the rest is out of date
    pub page: Cell<R>, pub page_busy: Cell<bool>, pub alone: Cell<bool>, stale: Cell<bool>,
    /// all of the page is out of date, or only a box of it; whether the status bar is too; the box that is painted right now
    page_due: Cell<bool>, part_due: Cell<Option<R>>, foot_due: Cell<bool>, pub part: Cell<Option<R>>,
}
thread_local!(static APP: RefCell<Option<App>> = const { RefCell::new(None) });

impl App {
    fn new(g: Gfx, store: Store) -> App {
        let settings = store.settings();
        let (dark, ar) = (pages::is_dark(&settings), pages::is_arabic(&settings));
        let mut a = App {
            g, store, settings, notes: vec![], trash: vec![], folders: vec![], folder_meta: Value::Null, groups: vec![], collapsed: HashSet::new(), filter: Filter::All, ar, dark, c: if dark { DARK } else { LIGHT },
            tabs: vec![], active: None, scroll: Cell::new(0.), content_h: Cell::new(0.), view_h: Cell::new(0.), clip: Cell::new(r(0., 0., 1e5, 1e5)), mouse: Cell::new((-1., -1.)),
            hits: RefCell::default(), hovered: None, thumb: Cell::default(), drag: Drag::None, pressed: None, clicks: (0, 0, (0., 0.)), combo: None, carried: None,
            popup: None, dialog: None, toast: None, tip: None, finding: None, last_find: Field::default(), slash: None, covers: RefCell::default(), from: From::Point(0., 0.), ids: 0, answer: String::new(), job: None,
            focus: Focus::Body, search: Field::default(), spots: RefCell::default(), sel: vec![], last_sel: None, bulk_id: 0, ink: "#e81123", marker: "#fff100", moving_cover: None, board: None, drop_hint: false, pressure: 0.5, speller: None, release: None, installer: None, asked_update: false, in_settings: false, back: None, lib_scroll: 0., session: Value::Null, watcher: Default::default(), caret_on: true, high: 0, painted: false,
            motion: Motion::new(animated()), glide: None, page: Cell::default(), page_busy: Cell::default(), alone: Cell::default(), page_due: Cell::default(), part_due: Cell::default(), foot_due: Cell::default(), part: Cell::default(), stale: Cell::new(true),
        };
        a.notes = a.store.list_notes().unwrap_or_default();
        a.trash = a.store.list_trash();
        a.folders = a.store.list_folders().unwrap_or_default();
        a.folder_meta = a.store.folder_meta();
        a.groups = a.store.groups().as_array().cloned().unwrap_or_default();
        a
    }
    pub fn redraw(&self) { self.stale.set(true); self.redraw_page(); }
    /// Paints again only what scrolls.
    pub fn redraw_page(&self) { self.page_due.set(true); self.ask_paint(); }
    /// Paints again only this box of the page.
    fn redraw_in(&self, q: R) { self.part_due.set(Some(self.part_due.get().map_or(q, |p| if p.w <= 0. { q } else if q.w <= 0. { p } else { p.or(q) }))); self.ask_paint(); }
    fn ask_paint(&self) { unsafe { let _ = InvalidateRect(Some(self.g.hwnd), None, false); } }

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
        let hot = self.hot(b, Act::Thumb) || matches!(self.drag, Drag::Thumb(..));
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
        let items = if self.is_file() { let f = if self.g.size().0 <= 1180. { 120. } else { 150. }; vec![items[0], (1, sep), (2, f + 168.), (1, sep), (5, 100.), (9, 0.), (10, support + 68.)] } else { items };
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
    pub fn view(&self) -> R {
        let (w, h) = self.g.size();
        let top = BAR + self.bars().1;
        let foot = if self.settings["showStatusBar"] == false { 0. } else { STATUS };
        r(0., top, w, (h - top - foot).max(1.))
    }
    pub fn stop(&mut self) { if self.glide.take().is_some() { self.g.unbake("card "); } }
    pub fn gliding(&self) -> bool { self.glide.is_some() }
    /// Something lies over the page.
    fn covered(&self) -> bool { !self.covers.borrow().is_empty() || self.popup.is_some() || self.dialog.is_some() || self.board.is_some() || self.toast.is_some() || self.tip.is_some() || self.finding.is_some() || self.slash.is_some() || !self.sel.is_empty() || self.carried.is_some() || self.drop_hint }
    /// One line of the open note, or the caret. What can be clicked stays where it is.
    fn paint_part(&mut self, i: usize, p: R, foot: bool) {
        if self.g.begin(true).is_err() { return }
        let (v, hits) = (self.view(), self.hits.take());
        self.part.set(Some(p));
        self.g.clip(p);
        self.g.fill(p, self.c.layer);
        self.paint_note(&self.tabs[i], v);
        self.g.unclip();
        self.part.set(None);
        let (w, h) = self.g.size();
        if foot && v.y + v.h < h { self.paint_status(r(0., h - STATUS, w, STATUS)); }
        self.hits.replace(hits);
        if !self.g.end() { self.lost(); self.redraw(); }
    }
    /// The place of the caret in the window.
    fn caret_box(&self, i: usize) -> R { let (o, v) = (&self.tabs[i], self.view()); let (x, y, h) = o.caret(); r(x - 3., y + v.y - self.whole(o.scroll) - 1., 7., h + 2.).and(v) }
    /// Typing: when only one line changed and nothing moved, only that line is painted again.
    fn lightly(&mut self, f: impl FnOnce(&mut App)) {
        let look = |a: &App| a.active.filter(|_| a.focus == Focus::Body && !a.covered() && a.glide.is_none()).map(|i| {
            let o = &a.tabs[i];
            let c = o.doc.caret;
            (i, c.p, o.doc.anchor == c, o.lines[c.p].area, o.doc.paras.len(), o.scroll, o.content_h, o.failed, o.file.as_ref().map(|f| (f.dirty, f.side)))
        });
        let (was, due) = (look(self), (self.stale.get(), self.page_due.get()));
        f(self);
        let Some(k) = was.filter(|k| k.2 && look(self).as_ref() == Some(k)) else { return };
        // a cell or a frame is taller than its line, and gets its border back only as a whole
        if self.tabs[k.0].doc.paras[k.1].cell.is_some() { return }
        self.stale.set(due.0); self.page_due.set(due.1);
        let v = self.view();
        self.foot_due.set(true);
        let q = R { y: k.3.y + v.y - self.whole(k.5) - 3., h: k.3.h + 6., ..v };
        self.redraw_in(q.and(v));
    }
    fn paint(&mut self) {
        let fresh = self.g.fresh();
        let part = self.part_due.take();
        let whole = self.page_due.replace(false) || self.stale.get() || fresh || self.glide.is_some() || self.covered();
        let foot = self.foot_due.replace(false);
        if let (Some(p), Some(i), false, true) = (part, self.active, whole, self.board.is_none()) { return self.paint_part(i, p, foot) }
        if self.g.begin(false).is_err() { return }
        // while one draws, nothing but the sheet changes
        if self.board.is_some() && !fresh && !self.stale.get() && self.popup.is_none() {
            self.hits.borrow_mut().retain(|k| k.1 != Act::SkDraw);
            self.paint_sheet(false);
            if !self.g.end() { self.lost(); self.redraw(); }
            return;
        }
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
        // what lies over the page needs all of it painted again
        let over = self.covered();
        let alone = !self.stale.replace(false) && !fresh && !over;
        // the mouse is not over the page where something else is
        let mouse = self.mouse.get();
        if self.popup.is_some() || self.dialog.is_some() || self.board.is_some() || self.covers.borrow().iter().any(|q| q.has(mouse)) { self.mouse.set((-1., -1.)); }
        self.alone.set(alone);
        let page = self.page.get();
        if alone { self.hits.borrow_mut().retain(|k| !page.holds(k.0)); self.g.fill(page, self.c.layer); }
        else { self.hits.borrow_mut().clear(); self.g.fill(r(0., 0., w, h), self.c.layer); }
        self.scroll.set(self.scroll.get().clamp(0., (self.content_h.get() - self.view_h.get()).max(0.)));
        if self.active.is_none() && self.in_settings { self.paint_settings(v) } else { match self.active { Some(i) => { self.page.set(v); self.paint_note(&self.tabs[i], v); self.page_busy.set(self.motion.busy.replace(false)); } None => self.paint_library(v) } }
        if !alone { self.paint_title(w); self.paint_commands(w); }
        if v.y + v.h < h && !alone { self.paint_status(r(0., h - STATUS, w, STATUS)); }
        self.mouse.set(mouse);
        self.paint_over(v);
        if self.drop_hint { let q = r(8., 8., w - 16., h - 16.); self.g.fill_round(q, 10., self.c.accent_soft); self.g.dashes(q, 10., 2., self.c.accent); }
        if let Some(id) = &self.carried { if let Some(n) = self.notes.iter().find(|n| s(n, "id") == id) {
            let name = self.display_title(n);
            let b = r(mouse.0 + 12., mouse.1 + 8., self.g.width(&name, 13., 600).min(220.) + 25., 34.);
            self.g.shadow(b, 6., 8., 16., self.c.shadow);
            self.g.fill_round(b, 6., self.c.layer2);
            self.g.border(b, 6., 1., self.c.stroke_strong);
            self.g.text(&name, Face::Ui, 13., 600, self.c.text, b.inset(12.).high(b), self.own(&name));
        } }
        if !self.g.end() { self.lost(); return self.redraw(); }
        unsafe { SetTimer(Some(self.g.hwnd), REST, 3000, None); }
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
        let ink = tab(44., tw + 52., self.active.is_none() && !self.in_settings, Act::Home);
        g.icon("notebook", r(58., 15., 16., 16.), faded(ink));
        g.text(home, Face::Ui, 12.5, 400, ink, r(82., 15., tw + 2., 16.), Align::Left);
        let mut x = 44. + tw + 52.;
        let titles: Vec<String> = self.tabs.iter().map(|o| { o.name(ar) }).collect();
        if !titles.is_empty() {
            // as wide as their titles together, shared equally
            let sum: f32 = titles.iter().map(|n| (g.width(n, 12.5, 400) + 74.).min(220.)).sum();
            let room = (w - 140. - 44. - x - 2. * titles.len() as f32).max(60.);
            let each = (sum.min(room) / titles.len() as f32).clamp(60., 220.);
            for (i, title) in titles.iter().enumerate() {
                x += 2.;
                let ink = tab(x, each, self.active == Some(i), Act::Tab(i));
                let file = self.tabs[i].file.as_ref();
                g.icon(if file.is_some() { "document_text" } else { "note" }, r(x + 12., 15., 16., 16.), faded(ink));
                g.text(title, Face::Ui, 12.5, 400, ink, r(x + 36., 15., each - 73., 16.), self.own(title));
                let b = r(x + each - 30., 11., 24., 24.);
                let hot = self.hot(b, Act::Close(i));
                // a dot instead of the cross while the file is not saved
                if file.is_some_and(|f| f.dirty) && !hot && !r(x, 6., each, 34.).has(self.mouse.get()) { g.circle(b.x + 12., b.y + 12., 4., c.text2); } else {
                    if hot { g.fill_round(b, 4., c.hover); }
                    g.icon("dismiss", b.inset(6.), [ink[0], ink[1], ink[2], 0.8]);
                }
                x += each;
            }
        }
        let b = r(x + 4., 6., 36., 32.);
        if self.hot(b, Act::NewTab) { g.fill_round(b, 6., c.hover); }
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
        let button = |x: f32, y: f32, icon: &'static str, on: bool, act: Act| {
            let b = self.at(bar, x, y, 32., 32.);
            let hot = self.hot(b, act);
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
                        if self.hot(b, match k { "file" => Act::FileMenu, "edit" => Act::EditMenu, _ => Act::ViewMenu }) { g.fill_round(b, 4., c.hover); }
                        g.text(t(k, ar), Face::Ui, 13., 400, c.text, b, Align::Center);
                        mx += mw + 2.;
                    } }
                    1 => g.fill(self.at(bar, x + (iw - 1.) / 2., y + 6., 1., 20.), c.stroke_strong),
                    2 => {
                        let Some(o) = self.active.map(|i| &self.tabs[i]) else { continue };
                        let font = o.font(&self.settings);
                        let pick = |k: &str, d: &str| o.pick(&self.settings, k, d, 400.);
                        let weight = t(&format!("w{}", pick("weight", "fontWeight")), ar);
                        let mut sx = x;
                        for (label, sw, id) in [(if font == "TN Plex Arabic" { t("plex", ar).to_string() } else { font }, iw - 168., Act::FontMenu), (weight.to_string(), 100., Act::WeightMenu), (pick("size", "fontSize").to_string(), 64., Act::SizeMenu)] {
                            let b = self.at(bar, sx, y + 1., sw, 30.);
                            self.select_box(b, &label, id);
                            sx += sw + 2.;
                        }
                    }
                    3 => {
                        let Some(o) = self.active.map(|i| &self.tabs[i]) else { continue };
                        let st = o.doc.style_now();
                        let heading = matches!(o.doc.paras[o.doc.caret.p].kind, Kind::H1 | Kind::H2 | Kind::H3);
                        for (i, (k, on, act)) in [("text_bold", st.bold || heading, Act::Mark(Mark::Bold)), ("text_italic", st.italic, Act::Mark(Mark::Italic)), ("text_underline", st.underline, Act::Mark(Mark::Underline)), ("text_strikethrough", st.strike, Act::Mark(Mark::Strike)), ("color", false, Act::Palette(false)), ("highlight", false, Act::Palette(true))].into_iter().enumerate() {
                            let b = button(x + i as f32 * 34., y, k, on && self.focus == Focus::Body, act);
                            if i > 3 { g.fill_round(r(b.x + 8., b.y + 25., 16., 3.), 1.5, crate::svg::color(if i == 4 { self.ink } else { self.marker }).unwrap_or(c.text)); }
                        }
                    }
                    4..=6 => {
                        let Some(o) = self.active.map(|i| &self.tabs[i]) else { continue };
                        let p = &o.doc.paras[o.doc.caret.p];
                        let set = match kind {
                            4 => vec![("text_font_size", false, Act::HeadingMenu), ("text_bullet_list_ltr", p.kind == Kind::Bullet, Act::List(Kind::Bullet)), ("text_number_list_ltr", p.kind == Kind::Number, Act::List(Kind::Number)), ("task_list_ltr", matches!(p.kind, Kind::Check(_)), Act::List(Kind::Check(false)))],
                            5 => vec![("text_paragraph_direction", o.dir().is_none(), Act::Dir(None)), ("text_paragraph_direction_left", o.dir() == Some(true), Act::Dir(Some(true))), ("text_paragraph_direction_right", o.dir() == Some(false), Act::Dir(Some(false)))],
                            _ => vec![("image", false, Act::Images), ("inking_tool", false, Act::Sketch), ("paint_brush", false, Act::Paper)],
                        };
                        for (i, (k, on, act)) in set.into_iter().enumerate() { button(x + i as f32 * 34., y, k, on, act); }
                    }
                    10 => {
                        let mut x = w - 8. - iw;
                        if let Some(o) = self.active.map(|i| &self.tabs[i]) { let on = o.note["pinned"] == true; button(x, y, "search", false, Act::Find(false)); x += 34.; if o.file.is_none() { button(x, y, "pin", on, Act::Pin(vec![o.text("id").into()], !on)); x += 34.; } }
                        let sw = iw - 34. - if self.is_file() { 34. } else if self.active.is_some() { 68. } else { 0. };
                        let b = self.at(bar, x, y, sw, 32.);
                        if self.hot(b, Act::Support) { g.fill_round(b, 4., crate::gfx::rgba(0xe8557a, 0.1)); }
                        g.icon("heart_filled", self.at(b, 10., 8., 16., 16.), rgb(0xe8557a));
                        if sw > 36. { g.text(t("support", ar), Face::Ui, 13., 600, rgb(0xe8557a), self.at(b, 32., 0., sw - 41., 32.), self.start()); }
                        button(x + sw + 2., y, "settings", self.in_settings, Act::Settings);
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
        let Some(o) = self.active.map(|i| &self.tabs[i]) else { if !self.in_settings { put(&mut x, &format!("{} {}", self.notes.len(), t("notes", ar))); } return };
        if let Some(f) = &o.file {
            let (l, k) = self.caret_line(o);
            put(&mut x, &format!("{} {l}, {} {k}", t("ln", ar), t("col", ar)));
            put(&mut x, &format!("{} {}", f.size, t("chars", ar)));
        } else {
            let (words, chars) = o.words();
            put(&mut x, &format!("{words} {}", t("words", ar)));
            put(&mut x, &format!("{chars} {}", t("chars", ar)));
        }
        let (zoom, dir) = (format!("\u{200e}{}%\u{200e}", (o.zoom * 100.).round()), match o.dir() { None => "Auto", Some(true) => "RTL", _ => "LTR" });
        let mut right = vec![dir.to_string(), zoom];
        if ar { right.reverse(); }
        match &o.file { Some(f) => right.extend([if f.eol == "LF" { "Unix (LF)" } else { "Windows (CRLF)" }.into(), f.encoding.clone()]), None => right.insert(0, t(if o.failed { "saveError" } else if o.touched { "saving" } else { "saved" }, ar).into()) }
        let mut x = q.w - 14. - right.iter().map(|s| g.width(s, 12., 400) + 18.).sum::<f32>();
        for s in &right { put(&mut x, s); }
    }

    // ---------- actions ----------
    pub fn open_note(&mut self, id: &str) {
        if let Some(i) = self.tabs.iter().position(|o| s(&o.note, "id") == id) { self.activate(Some(i)); return }
        let Ok(Some(n)) = self.store.read_note(id) else { return };
        let o = Open::new(n, &self.settings, &self.g, &self.store);
        self.tabs.push(o);
        self.activate(Some(self.tabs.len() - 1));
    }
    pub fn activate(&mut self, i: Option<usize>) {
        self.stop();
        self.save_all();
        if self.active != i { self.finding = None; self.moving_cover = None; }
        self.slash = None;
        // what is not on the screen needs no layouts
        if let Some(k) = self.active.filter(|k| Some(*k) != i && *k < self.tabs.len()) { self.tabs[k].drop_layouts(); }
        if self.in_settings { self.in_settings = false; self.scroll.set(self.lib_scroll); }
        self.active = i;
        self.sel.clear();
        if self.painted { self.save_soon(); }
        if let Some(i) = i { self.use_font(); let o = &self.tabs[i]; self.set_focus(if o.empty() { Focus::Title } else { Focus::Body }); } else { self.set_focus(Focus::Body); self.refresh(); }
        self.redraw();
    }
    /// Loads the font of the open note.
    pub fn use_font(&mut self) {
        let Some(i) = self.active else { return };
        let f = self.tabs[i].font(&self.settings);
        if self.g.note.as_ref().is_none_or(|n| n.to_string() != f) { self.g.set_note_font(&f); self.tabs[i].drop_layouts(); }
    }
    pub fn set_focus(&mut self, who: Focus) {
        self.focus = who;
        self.blink();
        if who != Focus::Body { self.slash = None; }
        self.redraw();
    }
    /// Starts the caret anew: it is seen while one types.
    fn blink(&mut self) {
        self.caret_on = true;
        unsafe { if self.focus != Focus::Body || self.active.is_some() { SetTimer(Some(self.g.hwnd), 1, GetCaretBlinkTime().clamp(200, 2000), None); } else { let _ = KillTimer(Some(self.g.hwnd), 1); } }
    }
    /// Closes a tab without a question.
    pub fn drop_tab(&mut self, i: usize) {
        self.tabs.remove(i);
        self.save_soon();
        self.back = None;
        let next = self.active.and_then(|a| if a > i { Some(a - 1) } else if a < i { Some(a) } else if self.tabs.is_empty() { None } else { Some(i.min(self.tabs.len() - 1)) });
        if self.active == Some(i) || next.is_none() { self.active = None; self.activate(next); } else { self.active = next; }
    }
    pub fn run(&mut self, act: Act) {
        // the button of a message is used once
        if self.toast.as_ref().is_some_and(|x| x.act.as_ref().is_some_and(|a| a.1 == act)) { self.toast = None; }
        let h = self.g.hwnd;
        match act {
            Act::Home => self.activate(None),
            Act::Tab(i) if self.in_settings && self.back == Some(i) => self.show_settings(),
            Act::Tab(i) => self.activate(Some(i)),
            Act::Close(i) => {
                if !self.may_close(i) { return self.redraw() }
                if self.tabs[i].touched && !self.save_all() && !self.lose() { return self.redraw() }
                // a new note that stayed empty is not kept
                if self.tabs[i].empty() { let id = s(&self.tabs[i].note, "id").to_string(); let _ = self.store.delete_forever(&id); }
                self.drop_tab(i);
            }
            Act::Nav(f) => { self.stop(); self.sel.clear(); self.filter = f; self.scroll.set(0.); }
            Act::Card(f) => return self.run(Act::Nav(Filter::Folder(f))),
            Act::Fold(g) => if !self.collapsed.remove(&g) { self.collapsed.insert(g); },
            Act::Show(v) => self.setting("libraryShow", v.into()),
            Act::View(v) => self.setting("libraryView", v.into()),
            Act::Note(id) => if self.filter != Filter::Trash { self.open_note(&id) },
            Act::Check(i) => self.edit(|d| d.tick(i)),
            Act::OpenDir => unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(self.store.root()), None, None, SW_SHOWNORMAL); },
            Act::Min => unsafe { let _ = ShowWindow(h, SW_MINIMIZE); },
            Act::Max => unsafe { let _ = ShowWindow(h, if IsZoomed(h).as_bool() { SW_RESTORE } else { SW_MAXIMIZE }); },
            Act::Quit => unsafe { let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)); },
            act => self.act(act),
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
    pub fn scroll_to(&mut self, y: f32) { self.stop(); self.set_scroll(y); self.redraw(); }
    /// Moves by `dy` smoothly. Steps that follow each other add up.
    fn scroll_by(&mut self, dy: f32) {
        let to = (self.glide.map_or(self.scroll_now(), |g| g.to) + dy).clamp(0., self.scroll_max());
        if self.motion.off { return self.scroll_to(to) }
        match &mut self.glide { Some(g) => g.to = to, None => self.glide = Some(Glide::new(to)) }
        self.redraw_page();
    }
    fn under(&self, p: (f32, f32)) -> Option<(R, Act)> { self.hits.borrow().iter().rev().find(|h| h.0.has(p)).cloned() }

    /// Place of the mouse in the open text.
    pub fn text_under(&self, p: (f32, f32)) -> Option<Pos> { let v = self.view(); self.active.map(|i| self.tabs[i].hit(p.0, p.1 - v.y + self.tabs[i].scroll)) }
    fn field_under(&self, who: Focus, p: (f32, f32)) -> usize {
        let spots = self.spots.borrow();
        let Some(k) = spots.iter().find(|k| k.who == who) else { return 0 };
        let (mut tr, mut ins, mut m) = Default::default();
        unsafe { let _ = k.layout.HitTestPoint(p.0 - k.x, 1., &mut tr, &mut ins, &mut m); }
        let m: windows::Win32::Graphics::DirectWrite::DWRITE_HIT_TEST_METRICS = m;
        m.textPosition as usize + if tr.as_bool() { m.length as usize } else { 0 }
    }
    fn down(&mut self, p: (f32, f32)) {
        self.mouse.set(p);
        self.hide_tip();
        unsafe { SetCapture(self.g.hwnd); }
        let now = unsafe { GetMessageTime() } as u32;
        let (n, at, q) = self.clicks;
        let again = now.wrapping_sub(at) <= unsafe { GetDoubleClickTime() } && (p.0 - q.0).abs() < 4. && (p.1 - q.1).abs() < 4.;
        self.clicks = (if again { n % 3 + 1 } else { 1 }, now, p);
        let shift = held(VK_SHIFT);
        if let Some((q, a)) = self.under(p) {
            match a {
                Act::Thumb => self.drag = Drag::Thumb(p.1, self.scroll_now()),
                Act::Focus(who) => {
                    let to = self.field_under(who, p);
                    self.set_focus(who);
                    let n = self.clicks.0;
                    if let Some(f) = self.field(who) { if n > 1 { f.all(); } else { f.go(to, shift); } }
                    self.drag = Drag::Field(who);
                }
                Act::CoverDrag => self.drag = Drag::Cover(p),
                Act::SkDraw => { self.drag = Drag::Draw; self.draw(p, 0); }
                Act::SkSize => { self.drag = Drag::Size; self.board_size(p.0); }
                Act::Dismiss => { self.close_popup(); self.redraw(); }
                Act::Slash(_) => self.run(a),
                Act::Held => {}
                _ => { if self.focus == Focus::Search && self.popup.is_none() { self.set_focus(Focus::Body); } self.pressed = Some((q, a, p)); }
            }
            return;
        }
        self.slash = None;
        if !self.view().has(p) { return }
        let Some(to) = self.text_under(p) else { if self.focus != Focus::Body { self.set_focus(Focus::Body); } self.sel.clear(); return self.redraw() };
        self.set_focus(Focus::Body);
        let d = &self.tabs[self.active.unwrap()].doc;
        let (a, b) = match self.clicks.0 { 2 => d.word(to), 3 => (Pos { p: to.p, i: 0 }, Pos { p: to.p, i: d.len(to.p) }), _ => (to, to) };
        if let (2, Kind::Image(n)) = (self.clicks.0, d.paras[to.p].kind) { if d.images[n as usize].tag.contains("data-sketch") { return self.open_board(Some(to.p)) } }
        if self.clicks.0 > 1 { self.go(a, false); self.go(b, true); } else { self.go(to, shift); }
        self.drag = Drag::Text;
    }
    fn moved(&mut self, p: (f32, f32)) {
        self.mouse.set(p);
        match self.drag {
            Drag::Thumb(y, from) => {
                let content = self.active.map_or(self.content_h.get(), |i| self.tabs[i].content_h);
                return self.scroll_to(from + (p.1 - y) * (content - self.window()) / (self.window() - self.thumb.get().h).max(1.));
            }
            Drag::Text => { if let Some(to) = self.text_under(p) { if to != self.tabs[self.active.unwrap()].doc.caret { self.go(to, true); } } return }
            Drag::Field(who) => { let to = self.field_under(who, p); if let Some(f) = self.field(who) { f.go(to, true); } return self.redraw() }
            Drag::Draw => return self.draw(p, 1),
            Drag::Size => return self.board_size(p.0),
            Drag::Cover(from) => { self.drag = Drag::Cover(p); return self.drag_cover(p.0 - from.0, p.1 - from.1) }
            Drag::Tab => {
                // the tab goes along with the mouse
                if let (Some((_, Act::Tab(i), _)), Some((q, Act::Tab(j) | Act::Close(j)))) = (self.pressed.clone(), self.under(p)) {
                    let half = p.0 > q.x + q.w / 2.;
                    if i != j && (j > i) == half | (j < i && !half) {
                        let o = self.tabs.remove(i);
                        self.tabs.insert(j, o);
                        self.active = self.active.map(|a| if a == i { j } else if i < a && a <= j { a - 1 } else if j <= a && a < i { a + 1 } else { a });
                        self.pressed.as_mut().unwrap().1 = Act::Tab(j);
                    }
                    self.redraw();
                }
                return;
            }
            Drag::None => {}
        }
        if self.carried.is_some() { return self.redraw() }
        if let Some((_, a, from)) = &self.pressed { if (p.0 - from.0).abs() + (p.1 - from.1).abs() > 6. { match a {
            Act::Tab(_) if self.tabs.len() > 1 => { self.drag = Drag::Tab; return }
            Act::Note(id) if self.filter != Filter::Trash => { self.carried = Some(id.clone()); return self.redraw() }
            _ => {}
        } } }
        let hit = self.under(p);
        let now = hit.as_ref().map(|h| h.1.clone()).or(self.view().has(p).then_some(Act::Inert("page")));
        if now != self.hovered {
            self.hide_tip();
            if now.as_ref().and_then(tip_of).is_some() && self.popup.is_none() { unsafe { SetTimer(Some(self.g.hwnd), TIP, 550, None); } }
            self.hovered = now;
            self.redraw();
        }
    }
    fn hide_tip(&mut self) { unsafe { let _ = KillTimer(Some(self.g.hwnd), TIP); } if self.tip.take().is_some() { self.redraw(); } }
    fn show_tip(&mut self) {
        unsafe { let _ = KillTimer(Some(self.g.hwnd), TIP); }
        if let Some((q, a)) = self.under(self.mouse.get()) { if let Some(k) = tip_of(&a) { self.tip = Some((q, k)); self.redraw(); } }
    }
    pub fn close_popup(&mut self) { if let Some(p) = self.popup.take() { if matches!(p.what, Pop::Covers(_)) { self.g.unbake("pick "); } } }
    fn up(&mut self, p: (f32, f32)) {
        unsafe { let _ = ReleaseCapture(); }
        let drag = std::mem::replace(&mut self.drag, Drag::None);
        let pressed = self.pressed.take();
        if let Some(id) = self.carried.take() {
            let to = match self.under(p) { Some((_, Act::Nav(Filter::Folder(f)) | Act::Card(f))) => Some(f), Some((_, Act::Nav(Filter::All))) => Some(String::new()), _ => None };
            if let Some(f) = to {
                let many: Vec<String> = self.sel.iter().filter_map(|k| k.strip_prefix("n:")).map(String::from).collect();
                let ids = if many.contains(&id) { many } else { vec![id] };
                self.act(Act::Move(ids, f));
            }
            return self.redraw();
        }
        if matches!(drag, Drag::Draw) { return self.draw(p, 2) }
        if matches!(drag, Drag::Thumb(..) | Drag::Tab) { return self.redraw() }
        let (Some((q, a, _)), Some((_, b))) = (pressed, self.under(p)) else { return };
        if a == b { self.press(q, a); }
    }
    /// A finished click on a button.
    fn press(&mut self, q: R, a: Act) {
        let (ctrl, shift) = (held(VK_CONTROL), held(VK_SHIFT));
        self.from = self.popup.as_ref().map_or(From::Box(q), |p| p.from);
        self.close_popup();
        match &a {
            Act::Note(id) if ctrl || shift || !self.sel.is_empty() => { self.select(format!("n:{id}"), shift); self.redraw() }
            Act::Card(f) if ctrl || shift || !self.sel.is_empty() => { self.select(format!("f:{f}"), shift); self.redraw() }
            Act::Select(k) if shift => { self.select(k.clone(), true); self.redraw() }
            Act::MoveMenu(_) | Act::GroupMenu(_) if !self.sel.is_empty() && self.active.is_none() => { self.from = From::Point(q.x, q.y - 8.); self.run(a) }
            Act::Note(id) if self.filter == Filter::Trash && self.clicks.0 == 2 => self.run(Act::Restore(vec![id.clone()])),
            _ => self.run(a),
        }
    }
    fn right(&mut self, p: (f32, f32)) {
        self.mouse.set(p);
        self.hide_tip();
        if self.dialog.is_some() || self.board.is_some() { return }
        if self.popup.is_some() { self.close_popup(); self.redraw(); return }
        self.from = From::Point(p.0, p.1);
        let hit = self.under(p).map(|h| h.1);
        let v = self.view();
        if hit.is_none() {
            if !v.has(p) { return }
            if let (Some(to), Some(i)) = (self.text_under(p), self.active) {
                // a click inside the selection keeps it
                let (a, b) = self.tabs[i].doc.selection();
                self.set_focus(Focus::Body);
                if a == b || to < a || to > b { self.go(to, false); }
            }
        }
        self.context(hit);
        self.redraw();
    }
    fn cursor(&self) -> PCWSTR {
        let p = self.mouse.get();
        match self.under(p) { Some((_, Act::Focus(_))) => IDC_IBEAM, Some((_, Act::CoverDrag)) => IDC_SIZEALL, Some((_, Act::SkDraw)) => IDC_CROSS, None if self.active.is_some() && self.view().has(p) => IDC_IBEAM, _ => IDC_ARROW }
    }

    // ---------- typing ----------
    fn go(&mut self, to: Pos, keep: bool) {
        let Some(i) = self.active else { return };
        self.slash = None;
        let d = &mut self.tabs[i].doc;
        d.pending = None;
        d.caret = to;
        if !keep { d.anchor = to; }
        self.reveal();
    }
    pub fn reveal(&mut self) {
        let Some(i) = self.active else { return };
        self.stop();
        let v = self.view();
        let mut o = self.tabs.remove(i);
        self.arrange_note(&mut o, v);
        self.slide_file(&mut o, v);
        let (_, y, h) = o.caret();
        if y < o.scroll + 8. { o.scroll = (y - 8.).max(0.) } else if y + h > o.scroll + v.h - 8. { o.scroll = y + h - v.h + 8. }
        self.tabs.insert(i, o);
        self.blink();
        self.redraw();
    }

    // ---------- saving ----------
    /// Saves once nothing changed for 0.7 s.
    pub fn save_soon(&self) { unsafe { SetTimer(Some(self.g.hwnd), SAVE, 700, None); } }
    /// Saves every changed note now. False when a file could not be written.
    pub fn save_all(&mut self) -> bool {
        unsafe { let _ = KillTimer(Some(self.g.hwnd), SAVE); }
        let (mut ok, mut any) = (true, false);
        for o in &mut self.tabs {
            if !o.touched { continue }
            any = true;
            if o.save(&mut self.store, self.ar).is_err() { ok = false; }
        }
        if any {
            // the list is read when the library is shown again
            if self.active.is_none() { self.notes = self.store.list_notes().unwrap_or_default(); self.redraw(); } else if ok && !self.covered() { self.foot_due.set(true); self.redraw_in(R::default()); } else { self.redraw(); }
        }
        // a file held by another program is free again soon
        if !ok { unsafe { SetTimer(Some(self.g.hwnd), SAVE, 5000, None); } }
        ok
    }
    /// Keys of a field. True when the key was one.
    fn field_key(&mut self, vk: VIRTUAL_KEY, ctrl: bool, shift: bool) -> bool {
        let (who, ar) = (self.focus, self.ar);
        let Some(f) = self.field(who) else { return false };
        match vk {
            VK_LEFT | VK_RIGHT => { let rtl = direction(&f.text).unwrap_or(ar); let to = f.step((vk == VK_RIGHT) != rtl, ctrl); let (a, b) = f.sel(); f.go(if a != b && !shift { if (vk == VK_RIGHT) != rtl { b } else { a } } else { to }, shift); }
            VK_HOME => f.go(0, shift),
            VK_END => f.go(usize::MAX, shift),
            VK_BACK | VK_DELETE => { f.erase(vk == VK_DELETE, ctrl); self.field_changed(); return true }
            VK_RETURN => match who {
                Focus::Title => self.set_focus(Focus::Body),
                Focus::Dialog => { let i = self.dialog.as_ref().and_then(|d| d.buttons.iter().position(|b| b.2)); self.answer(i) }
                Focus::Find => self.run(Act::FindGo(!shift)),
                Focus::Replace => self.run(Act::ReplaceOne),
                _ => {}
            },
            VK_DOWN if who == Focus::Title => self.set_focus(Focus::Body),
            VK_TAB if who == Focus::Title => self.set_focus(Focus::Body),
            VK_TAB if who == Focus::Find && self.finding.as_ref().is_some_and(|f| f.more) => self.set_focus(Focus::Replace),
            VK_TAB if who == Focus::Replace => self.set_focus(Focus::Find),
            VK_ESCAPE if who == Focus::Search => { self.search = Field::default(); self.set_focus(Focus::Body); }
            _ => return false,
        }
        self.blink();
        self.redraw();
        true
    }
    /// The keys of the menus.
    fn shortcut_of(&self, vk: VIRTUAL_KEY, ctrl: bool, shift: bool) -> Option<Act> {
        let open = self.active;
        if !ctrl { return match vk { VK_F5 if open.is_some() => Some(Act::Date), VK_F3 if open.is_some() => Some(Act::FindGo(!shift)), _ => None } }
        Some(match vk {
            VK_N => if shift { Act::NewText } else { Act::New }, VK_T => Act::NewTab, VK_O => Act::OpenFile, VK_OEM_COMMA => Act::Settings,
            VK_S if shift && self.is_file() => Act::SaveFile(open?, true, false),
            VK_S if shift => { let o = &self.tabs[open?]; Act::SaveTnote(o.text("id").into(), o.name(self.ar)) }
            VK_S if open.is_some() => Act::Save,
            VK_W => Act::Close(open?), VK_F => Act::Find(false), VK_H if open.is_some() => Act::Find(true),
            VK_OEM_PLUS | VK_ADD => Act::Zoom(1), VK_OEM_MINUS | VK_SUBTRACT => Act::Zoom(-1), VK_0 | VK_NUMPAD0 => Act::Zoom(0),
            VK_TAB => { let n = self.tabs.len() + 1; let i = (open.map_or(0, |i| i + 1) + if shift { n - 1 } else { 1 }) % n; if i == 0 { Act::Home } else { Act::Tab(i - 1) } }
            VK_Z => Act::Undo(shift), VK_Y => Act::Undo(true), VK_A => Act::All, VK_C | VK_INSERT => Act::Copy, VK_X => Act::Cut, VK_V => Act::Paste(shift),
            VK_B if open.is_some() => Act::Mark(Mark::Bold), VK_I if open.is_some() => Act::Mark(Mark::Italic), VK_U if open.is_some() => Act::Mark(Mark::Underline),
            VK_7 if shift && open.is_some() => Act::List(Kind::Number), VK_8 if shift && open.is_some() => Act::List(Kind::Bullet), VK_9 if shift && open.is_some() => Act::List(Kind::Check(false)),
            _ => return None,
        })
    }
    fn popup_key(&mut self, vk: VIRTUAL_KEY) {
        let Some(p) = &mut self.popup else { return };
        let Pop::Menu(items) = &p.what else { if vk == VK_ESCAPE { self.close_popup(); self.redraw(); } return };
        let can = |i: usize| matches!(items[i], crate::over::Item::Do { .. });
        let n = items.len();
        match vk {
            VK_ESCAPE => self.close_popup(),
            VK_DOWN | VK_UP => {
                let mut i = p.pick.unwrap_or(if vk == VK_DOWN { n - 1 } else { 0 });
                loop { i = if vk == VK_DOWN { (i + 1) % n } else { (i + n - 1) % n }; if can(i) { break } }
                p.pick = Some(i);
                let y = i as f32 * 32.;
                p.scroll = p.scroll.clamp((y - 400.).max(0.), y).min(p.most.get());
            }
            VK_RETURN => if let Some(crate::over::Item::Do { act, .. }) = p.pick.map(|i| &items[i]) { let a = act.clone(); self.from = p.from; self.close_popup(); self.run(a); },
            _ => {}
        }
        self.redraw();
    }
    fn key(&mut self, vk: VIRTUAL_KEY, code: u32) {
        // with Alt the key writes a sign of the keyboard (AltGr)
        let alt = held(VK_MENU);
        let (ctrl, shift) = (held(VK_CONTROL) && !alt, held(VK_SHIFT));
        self.combo = if vk == VK_SHIFT && ctrl { Some(code == 0x36) } else if vk == VK_CONTROL { self.combo } else { None };
        self.hide_tip();
        if self.popup.is_some() { return self.popup_key(vk) }
        if self.board.is_some() {
            return match vk { VK_ESCAPE => self.run(Act::SkCancel), VK_Z if ctrl => self.run(Act::SkUndo(shift)), VK_Y if ctrl => self.run(Act::SkUndo(true)), _ => {} };
        }
        if self.dialog.is_some() {
            if vk == VK_ESCAPE { self.answer(None); return self.redraw() }
            if self.focus != Focus::Dialog { if vk == VK_RETURN { let i = self.dialog.as_ref().and_then(|d| d.buttons.iter().position(|b| b.2)); self.answer(i); self.redraw(); } return }
            if !self.field_key(vk, ctrl, shift) && ctrl { if let Some(a @ (Act::Undo(_) | Act::All | Act::Copy | Act::Cut | Act::Paste(_))) = self.shortcut_of(vk, ctrl, shift) { self.run(a); } }
            return;
        }
        if self.moving_cover.is_some() && matches!(vk, VK_ESCAPE | VK_RETURN) { return self.run(if vk == VK_RETURN { Act::CoverSave } else { Act::CoverCancel }) }
        if self.slash.is_some() {
            let n = self.slash_items().len();
            match vk {
                VK_ESCAPE => { self.slash = None; return self.redraw() }
                VK_UP | VK_DOWN if n > 0 => { let s = self.slash.as_mut().unwrap(); s.1 = (s.1 + if vk == VK_DOWN { 1 } else { n - 1 }) % n; return self.redraw() }
                VK_RETURN | VK_TAB if n > 0 => { let i = self.slash.unwrap().1; return self.run(Act::Slash(i)) }
                _ => {}
            }
        }
        if let Some(a) = self.shortcut_of(vk, ctrl, shift) { self.from = From::Box(r(self.g.size().0 / 2., 60., 0., 0.)); return self.run(a) }
        if vk == VK_ESCAPE && self.finding.is_some() { return self.run(Act::FindClose) }
        if vk == VK_ESCAPE && self.in_settings { return self.show_settings() }
        if self.field_key(vk, ctrl, shift) || self.focus != Focus::Body { return }
        let page = self.window() - 40.;
        let Some(n) = self.active else {
            match vk { VK_NEXT => self.scroll_by(page), VK_PRIOR => self.scroll_by(-page), VK_HOME => self.scroll_to(0.), VK_END => self.scroll_to(1e9), VK_ESCAPE => { self.sel.clear(); self.redraw() } VK_DELETE if !self.sel.is_empty() && !self.in_settings => self.run(Act::BulkDelete), _ => {} }
            return;
        };
        let o = &mut self.tabs[n];
        let file = o.file.is_some();
        let caret = o.doc.caret;
        match vk {
            VK_LEFT | VK_RIGHT => {
                let rtl = o.rtl(caret.p);
                let on = (vk == VK_RIGHT) != rtl;
                let (a, b) = o.doc.selection();
                let to = if a != b && !shift { if on { b } else { a } } else if ctrl { o.doc.jump(on) } else { o.step(on) };
                self.go(to, shift)
            }
            VK_UP if !file && !shift && o.caret().1 <= o.lines[0].y + 1. => self.set_focus(Focus::Title),
            VK_UP | VK_DOWN | VK_PRIOR | VK_NEXT => {
                let (x, y, h) = o.caret();
                let x = o.goal_x.unwrap_or(x);
                let to = o.hit(x, match vk { VK_UP => y - 12., VK_DOWN => y + h + 12., VK_PRIOR => y - page, _ => y + page });
                self.go(to, shift);
                self.tabs[n].goal_x = Some(x);
            }
            // the ends of the line that one sees
            VK_HOME | VK_END => {
                let to = if ctrl { if vk == VK_HOME { Pos::default() } else { let p = o.doc.paras.len() - 1; Pos { p, i: o.doc.len(p) } } } else { let (_, y, h) = o.caret(); let rtl = o.rtl(caret.p); o.hit_in(caret.p, if (vk == VK_HOME) != rtl { -1e5 } else { 1e5 }, y + h / 2.) };
                self.go(to, shift)
            }
            VK_BACK | VK_DELETE => {
                let on = vk == VK_DELETE;
                let t = &o.doc.paras[caret.p].text;
                // Backspace takes a vowel sign before its letter
                let sign = !on && caret.i > 0 && matches!(t[caret.i - 1], 0x64B..=0x65F | 0x670);
                let to = if ctrl { o.doc.jump(on) } else if sign { Pos { i: caret.i - 1, ..caret } } else { o.step(on) };
                self.edit(|d| d.erase(on, to));
                self.follow_slash("");
            }
            VK_RETURN => { self.slash = None; self.edit(|d| d.enter(shift && !file)) }
            VK_TAB => {
                let p = &o.doc.paras[caret.p];
                if p.kind.list() { self.edit(|d| d.indent(if shift { -1 } else { 1 })) }
                else if p.cell.is_some() { self.edit(|d| d.next_cell(shift)) }
                else if !shift || file { self.edit(|d| d.type_in("\t")) }
            }
            _ => {}
        }
    }
}
fn held(k: VIRTUAL_KEY) -> bool { unsafe { GetKeyState(k.0 as i32) < 0 } }
/// The name shown when the mouse rests on a button.
fn tip_of(a: &Act) -> Option<&'static str> {
    Some(match a {
        Act::Mark(Mark::Bold) => "bold", Act::Mark(Mark::Italic) => "italic", Act::Mark(Mark::Underline) => "underline", Act::Mark(Mark::Strike) => "strike", Act::Palette(false) => "textColor", Act::Palette(true) => "highlight",
        Act::HeadingMenu => "heading", Act::List(Kind::Bullet) => "bullets", Act::List(Kind::Number) => "numbers", Act::List(_) => "checklist", Act::Dir(None) => "dirAuto", Act::Dir(Some(true)) => "dirRtl", Act::Dir(_) => "dirLtr",
        Act::Images => "insertImage", Act::Sketch => "sketch", Act::SkTool(Tool::Pen) => "pen", Act::SkTool(Tool::Marker) => "marker", Act::SkTool(_) => "eraser", Act::SkUndo(false) => "undo", Act::SkUndo(_) => "redo", Act::SkClear => "clear", Act::EditSketch(_) => "sketch", Act::Paper => "paperStyle", Act::Find(_) => "find", Act::Pin(_, on) => if *on { "pin" } else { "unpin" }, Act::Support => "supportTitle", Act::Settings => "settings", Act::New => "newNoteTip",
        Act::FontMenu => "font", Act::WeightMenu => "weight", Act::SizeMenu => "size", Act::SortMenu => "sort", Act::View("grid") => "gridView", Act::View(_) => "listView", Act::AskGroup => "newGroup", Act::AskFolder(_) => "newFolder", Act::FindMore => "replace", Act::Unselect => "clearSelection", Act::ImageDelete => "delete",
        _ => return None,
    })
}

/// A page that another program copied.
pub fn clipboard_html(h: HWND) -> Option<String> {
    unsafe {
        let kind = RegisterClipboardFormatW(w!("HTML Format"));
        if IsClipboardFormatAvailable(kind).is_err() { return None }
        OpenClipboard(Some(h)).ok()?;
        let s = GetClipboardData(kind).ok().and_then(|d| {
            let g = HGLOBAL(d.0);
            let p = GlobalLock(g) as *const u8;
            let s = (!p.is_null()).then(|| { let b = std::slice::from_raw_parts(p, GlobalSize(g)); String::from_utf8_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())]).into_owned() });
            let _ = GlobalUnlock(g);
            s
        });
        let _ = CloseClipboard();
        s
    }
}
pub fn clipboard(h: HWND) -> Option<String> {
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
/// Copies words, and the page `html` for programs that take it.
pub fn set_clipboard(h: HWND, s: &str, html: &str) {
    unsafe {
        if OpenClipboard(Some(h)).is_err() { return }
        let _ = EmptyClipboard();
        let put = |kind: u32, bytes: &[u8]| if let Ok(g) = GlobalAlloc(GMEM_MOVEABLE, bytes.len()) {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), GlobalLock(g) as *mut u8, bytes.len());
            let _ = GlobalUnlock(g);
            let _ = SetClipboardData(kind, Some(HANDLE(g.0)));
        };
        if !s.is_empty() { put(CF_UNICODETEXT.0 as u32, &s.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect::<Vec<_>>()); }
        if !html.is_empty() { put(RegisterClipboardFormatW(w!("HTML Format")), &[html.as_bytes(), &[0]].concat()); }
        let _ = CloseClipboard();
    }
}

/// "Show animations in Windows"
fn animated() -> bool {
    let mut on = windows::core::BOOL(1);
    unsafe { let _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut on as *mut _ as _), Default::default()); }
    on.as_bool()
}
pub fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> { APP.with(|a| a.try_borrow_mut().ok()?.as_mut().map(f)) }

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
            WM_SIZE => { with(|a| { a.g.resize(lp.0 as u32 & 0xffff, lp.0 as u32 >> 16); a.fit_board(); a.redraw() }); }
            WM_DPICHANGED => {
                let r = &*(lp.0 as *const RECT);
                with(|a| a.lost());
                let _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER);
            }
            WM_GETMINMAXINFO => { let i = &mut *(lp.0 as *mut MINMAXINFO); i.ptMinTrackSize = POINT { x: (520. * dpi) as i32, y: (360. * dpi) as i32 }; }
            WM_MOUSEWHEEL => { with(|a| {
                let n = (wp.0 >> 16) as i16 as f32 / 120.;
                if let Some(p) = &mut a.popup { p.scroll = (p.scroll - n * 96.).clamp(0., p.most.get().max(0.)); return a.redraw() }
                if a.dialog.is_some() || a.board.is_some() { return }
                a.slash = None;
                if wp.0 & 8 != 0 && a.active.is_some() { a.run(Act::Zoom(if n > 0. { 1 } else { -1 })) } else if wp.0 & 4 != 0 && a.is_file() { let i = a.active.unwrap(); a.tabs[i].slide(n * -100.); a.redraw() } else { a.scroll_by(n * -100.) }
            }); }
            WM_MOUSEHWHEEL => { with(|a| if let Some(i) = a.active { a.tabs[i].slide((wp.0 >> 16) as i16 as f32 / 1.2); a.redraw() }); }
            CHANGED => { with(|a| a.changed_outside()); }
            WM_SETTINGCHANGE => { with(|a| if a.dark != pages::is_dark(&a.settings) { a.apply("theme") }); }
            WM_COPYDATA => {
                let d = &*(lp.0 as *const COPYDATASTRUCT);
                if d.dwData == 1 && d.cbData < 1 << 20 {
                    let s = if d.cbData == 0 { String::new() } else { String::from_utf16_lossy(std::slice::from_raw_parts(d.lpData as *const u16, d.cbData as usize / 2)) };
                    if IsIconic(h).as_bool() { let _ = ShowWindow(h, SW_RESTORE); }
                    let _ = SetForegroundWindow(h);
                    with(|a| for f in s.lines() { a.open_path(f); });
                }
                return LRESULT(1);
            }
            // how hard a pen presses; the mouse messages that follow do the drawing
            WM_POINTERDOWN | WM_POINTERUPDATE | WM_POINTERUP => {
                let mut pen = POINTER_PEN_INFO::default();
                let hard = if GetPointerPenInfo(wp.0 as u32 & 0xffff, &mut pen).is_ok() && pen.penMask & PEN_MASK_PRESSURE != 0 && m != WM_POINTERUP { pen.pressure as f32 / 1024. } else { 0.5 };
                with(|a| a.pressure = hard);
                return DefWindowProcW(h, m, wp, lp);
            }
            WM_LBUTTONDOWN => { with(|a| a.down(xy)); }
            WM_MOUSEMOVE => {
                let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 });
                with(|a| a.moved(xy));
            }
            WM_MOUSELEAVE => { with(|a| a.moved((-1., -1.))); }
            WM_LBUTTONUP => { with(|a| a.up(xy)); }
            WM_RBUTTONUP => { with(|a| a.right(xy)); }
            WM_MBUTTONUP => { with(|a| if let Some((_, Act::Tab(i) | Act::Close(i))) = a.under(xy) { a.run(Act::Close(i)) }); }
            WM_CAPTURECHANGED => { with(|a| { a.drag = Drag::None; if a.carried.take().is_some() { a.redraw(); } }); }
            WM_SETCURSOR if lp.0 as u32 & 0xffff == HTCLIENT => { let c = with(|a| a.cursor()).unwrap_or(IDC_ARROW); if let Ok(c) = LoadCursorW(None, c) { SetCursor(Some(c)); } return LRESULT(1) }
            WM_KEYDOWN => { with(|a| { let (k, code) = (VIRTUAL_KEY(wp.0 as u16), (lp.0 >> 16 & 0xff) as u32); if matches!(k, VK_BACK | VK_DELETE) { a.lightly(|a| a.key(k, code)) } else { a.key(k, code) } }); }
            WM_KEYUP if wp.0 == VK_SHIFT.0 as usize => { with(|a| if let (Some(right), true, true) = (a.combo.take(), held(VK_CONTROL), a.active.is_some()) { a.run(Act::Dir(Some(right))) }); }
            WM_CHAR => {
                let c = wp.0 as u16;
                with(|a| match c {
                    0xD800..=0xDBFF => a.high = c,
                    0xDC00..=0xDFFF => { let s = String::from_utf16_lossy(&[a.high, c]); a.lightly(|a| a.typed(&s)) }
                    c if c >= 32 && c != 127 => a.lightly(|a| a.typed(&String::from_utf16_lossy(&[c]))),
                    _ => {}
                });
            }
            WM_TIMER if wp.0 == SAVE => { with(|a| { a.save_all(); a.save_session(); }); }
            WM_TIMER if wp.0 == TOAST => { with(|a| { let _ = KillTimer(Some(h), TOAST); a.toast = None; a.redraw() }); }
            WM_TIMER if wp.0 == TIP => { with(|a| a.show_tip()); }
            WM_TIMER if wp.0 == REST => { let _ = KillTimer(Some(h), REST); with(|a| a.g.rest()); }
            WM_TIMER if wp.0 == UPDATES => { SetTimer(Some(h), UPDATES, 6 * 3_600_000, None); with(|a| if a.settings["checkUpdates"] != false { crate::update::check(h) }); }
            crate::update::NEWS => { with(|a| a.news()); }
            crate::spell::SPELLED => { with(|a| a.spelled()); }
            WM_TIMER => { with(|a| { a.spell(); a.caret_on = !a.caret_on; if a.board.is_some() { return } if let (Focus::Body, Some(i)) = (a.focus, a.active) { a.redraw_in(a.caret_box(i)) } else if a.focus == Focus::Title { a.redraw_page() } else { a.redraw() } }); }
            JOB => if let Some(job) = with(|a| a.job.take()).flatten() { let got = ask(h, &job); with(|a| a.job_done(job, got)); },
            // other programs may have changed the notes meanwhile
            WM_SETFOCUS => { with(|a| { a.blink(); if a.active.is_none() && a.painted { a.refresh(); } a.redraw() }); }
            WM_KILLFOCUS => { with(|a| { let _ = KillTimer(Some(h), 1); a.caret_on = false; a.redraw() }); }
            WM_CLOSE => if with(|a| {
                let ok = a.save_all() || a.lose();
                if ok {
                    // text that is in no file is kept for the next start, unless that is turned off
                    if a.settings["restoreSession"] == false { if let Some(i) = (0..a.tabs.len()).find(|i| !a.may_close(*i)) { let _ = i; return false } }
                    let was = if a.in_settings { a.back } else { a.active }.map(|i| a.tabs[i].text("id").to_string());
                    for o in &a.tabs { if o.empty() { let _ = a.store.delete_forever(o.text("id")); } }
                    if a.tabs.iter().any(|o| o.empty()) { a.tabs.retain(|o| !o.empty()); a.active = was.and_then(|id| a.tabs.iter().position(|o| o.text("id") == id)); a.back = None; }
                    a.save_bounds();
                    a.save_session();
                }
                ok
            }).unwrap_or(true) { let _ = DestroyWindow(h); },
            // Windows is shutting down
            WM_QUERYENDSESSION => { with(|a| { a.save_all(); a.save_session(); }); return LRESULT(1) }
            WM_DESTROY => {
                if let Some(f) = with(|a| a.installer.take()).flatten() { let _ = std::process::Command::new(f).args(["/S", "--updated", "--force-run"]).spawn(); }
                PostQuitMessage(0)
            }
            _ => return DefWindowProcW(h, m, wp, lp),
        }
    }
    LRESULT(0)
}

const UPDATES: usize = 9;
const REST: usize = 10;

pub fn run() -> Result<()> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = OleInitialize(None);
        let dir = |v: &str| PathBuf::from(std::env::var_os(v).unwrap_or_default());
        let store = Store::open(&dir("APPDATA").join("TakeNote"), &dir("USERPROFILE").join("Documents")).map_err(|e| windows::core::Error::new(E_FAIL, format!("{e:?}")))?;
        // --open <note id> [scroll], --view list, --scroll <y>; everything else is a file to open
        let args: Vec<String> = std::env::args().skip(1).collect();
        let arg = |k: &str| args.iter().position(|x| x == k).and_then(|i| args.get(i + 1)).cloned();
        let here = std::env::current_dir().unwrap_or_default();
        let files: Vec<String> = if args.iter().any(|a| a.starts_with("--")) { vec![] } else { args.iter().map(|a| here.join(a)).filter(|p| p.is_file()).map(|p| p.to_string_lossy().into_owned()).collect() };
        if args.iter().all(|a| !a.starts_with("--")) && pages::hand_over(&files) { return Ok(()) }
        // the taskbar keeps the window under the icon that was pinned
        let _ = SetCurrentProcessExplicitAppUserModelID(w!("com.omarchereef.takenote"));
        let inst = GetModuleHandleW(None)?;
        let wc = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst.into(), hCursor: LoadCursorW(None, IDC_ARROW)?, hIcon: LoadIconW(Some(inst.into()), PCWSTR(1 as _)).unwrap_or_default(), lpszClassName: w!("TakeNoteNative"), ..Default::default() };
        RegisterClassW(&wc);
        let b = store.settings()["windowBounds"].clone();
        let n = |k: &str, d: i32| b[k].as_f64().map_or(d, |v| v as i32);
        let h = CreateWindowExW(WINDOW_EX_STYLE(0), wc.lpszClassName, w!("TakeNote"), WS_OVERLAPPEDWINDOW, n("x", CW_USEDEFAULT), n("y", CW_USEDEFAULT), n("width", 1180), n("height", 780), None, None, Some(inst.into()), None)?;
        // the saved size is what one sees: Windows adds invisible borders for resizing around it
        if b.is_object() {
            let d = GetDpiForWindow(h);
            let k = d as f32 / 96.;
            let e = GetSystemMetricsForDpi(SM_CXSIZEFRAME, d) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, d) - 1;
            let _ = SetWindowPos(h, None, n("x", 0) - e, n("y", 0), (n("width", 1180) as f32 * k) as i32 + 2 * e, (n("height", 780) as f32 * k) as i32 + e, SWP_NOZORDER | SWP_NOACTIVATE);
        }
        let a = App::new(Gfx::new(h)?, store);
        pages::frame_theme(h, a.dark);
        // a frame of one pixel keeps the shadow and the round corners of Windows 11
        let _ = DwmExtendFrameIntoClientArea(h, &MARGINS { cxLeftWidth: 0, cxRightWidth: 0, cyTopHeight: 1, cyBottomHeight: 0 });
        APP.with(|x| *x.borrow_mut() = Some(a));
        crate::drop::take_files(h);
        with(|a| {
            a.start_watch();
            if args.is_empty() || !files.is_empty() { a.restore_session(); }
            for f in &files { a.open_path(f); }
            if let Some(id) = arg("--open") { for id in id.split(',') { a.open_note(id); } }
            if arg("--view").is_some() { a.settings["libraryView"] = "list".into(); }
        });
        let _ = SetWindowPos(h, None, 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER);
        let _ = ShowWindow(h, if b["maximized"] == true { SW_SHOWMAXIMIZED } else { SW_SHOWNORMAL });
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
        SetTimer(Some(h), UPDATES, 8000, None);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() { let _ = TranslateMessage(&m); DispatchMessageW(&m); }
    }
    Ok(())
}
