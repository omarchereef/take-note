//! What lies over the page: menus, pickers, dialogs, messages, the search bar and fields to type in.
use crate::{
    doc::{direction, Kind},
    field::Field,
    gfx::{boxes, fade, measure, r, rgb, rgba, Align, Color, Face, R},
    look::{self, cover, t, with},
    ui::{Act, App, Filter, Focus},
};
use windows::Win32::Graphics::DirectWrite::{IDWriteTextLayout, DWRITE_HIT_TEST_METRICS, DWRITE_WORD_WRAPPING_NO_WRAP};

pub enum Item { Line, Head(String), Colors(Vec<(&'static str, Act)>), Do { label: String, icon: &'static str, key: &'static str, check: Option<bool>, danger: bool, act: Act } }
impl Item {
    pub fn new(label: impl Into<String>, icon: &'static str, key: &'static str, act: Act) -> Item { Item::Do { label: label.into(), icon, key, check: None, danger: false, act } }
    pub fn check(label: impl Into<String>, key: &'static str, on: bool, act: Act) -> Item { Item::Do { label: label.into(), icon: "", key, check: Some(on), danger: false, act } }
    pub fn danger(label: impl Into<String>, icon: &'static str, act: Act) -> Item { Item::Do { label: label.into(), icon, key: "", check: None, danger: true, act } }
    fn high(&self) -> f32 { match self { Item::Line => 9., Item::Head(_) => 26., Item::Colors(_) => 32., Item::Do { .. } => 32. } }
}
/// Whose icon or cover is chosen.
#[derive(Clone, PartialEq, Debug)]
pub enum Target { Note, Callout(usize), Folder(String), Group(String) }
pub enum Pop { Menu(Vec<Item>), Icons(Target), Covers(Target), Paper, Palette(bool) }
/// Where a popup hangs: under a button, or at a point.
#[derive(Clone, Copy, Debug)]
pub enum From { Box(R), Point(f32, f32) }
pub struct Popup { pub what: Pop, pub from: From, pub scroll: f32, pub most: std::cell::Cell<f32>, pub pick: Option<usize>, pub id: u32 }
pub struct Dialog { pub title: String, pub text: String, pub hint: String, pub field: Option<Field>, /// label, act, whether it is the main one, whether it destroys something
    pub buttons: Vec<(String, Option<Act>, bool, bool)>, pub support: bool }
pub struct Toast { pub text: String, pub act: Option<(String, Act)>, pub id: u32 }
#[derive(Default)]
pub struct Finding { pub find: Field, pub with: Field, pub more: bool, pub at: usize, pub all: Vec<(crate::doc::Pos, crate::doc::Pos)> }
/// A field as it was last drawn, for the mouse.
pub struct Spot { pub who: Focus, pub q: R, pub x: f32, pub layout: IDWriteTextLayout }

const EMOJIS: &str = "📝 📒 📓 📔 📕 📗 📘 📙 📚 📖 🗒️ 🗂️ 📁 📂 📌 📍 📎 🖇️ ✏️ 🖊️ 🖌️ 🎨 🖼️ 🎬 🎥 🎞️ 📷 🎵 🎧 🎤 🎮 🕹️ 💡 🔥 ⭐ ✨ ⚡ 💎 🚀 🎯 🏆 🎁 🎉 ❤️ 💜 💙 💚 💛 🧡 🤍 ✅ ☑️ ❗ ❓ ⚠️ 🔒 🔑 🧠 💼 💰 💳 🧾 📈 📊 🗓️ ⏰ ⌛ 🏠 🏢 🕌 ✈️ 🚗 🌍 🌙 ☀️ 🌱 🌸 🍕 ☕ 🍰 🛒 🎓 🏋️ ⚽ 🐈 🐶 👤 👥 💬 📞 ✉️ 💻 📱 ⚙️ 🔧 🧪 🧩 🇹🇳";
pub const INKS: [&str; 12] = ["", "#1a1a1a", "#7a7574", "#e81123", "#ff8c00", "#c19c00", "#107c10", "#00b7c3", "#0078d4", "#5c2d91", "#e3008c", "#ffffff"];
pub const MARKERS: [&str; 12] = ["", "#fff100", "#ffd8a8", "#ffc9c9", "#c3fae8", "#a5d8ff", "#d0bfff", "#ffdeeb", "#d3f9d8", "#e9ecef", "#ffe066", "#b2f2bb"];
pub const NOTE_COLORS: [&str; 10] = ["", "#e81123", "#ff8c00", "#ffb900", "#107c10", "#00b7c3", "#0078d4", "#8764b8", "#e3008c", "#7a7574"];
const PAPERS: [&str; 12] = ["", "#ffffff", "#fdf6e3", "#fff4c2", "#e7f5ff", "#e6fcf5", "#fff0f6", "#f1f3f5", "#2b2b2b", "#1e2a44", "#14213d", "#0b0b0b"];
const PATTERNS: [&str; 12] = ["", "lines", "grid", "dots", "graph", "waves", "stars", "hearts", "leaves", "doodles", "confetti", "diagonal"];
const DANGER: Color = rgb(0xc42b1c);

impl App {
    // ---------- parts ----------
    /// The box of a popup, with its shadow.
    fn sheet(&self, q: R, radius: f32, high: bool) {
        let (g, c) = (&self.g, &self.c);
        if high { g.shadow(q, radius, 32., 64., rgba(0, 0.18)); g.shadow(q, radius, 2., 21., rgba(0, 0.14)); } else { g.shadow(q, radius, 8., 16., c.shadow); }
        g.fill_round(q, radius, c.layer2);
        g.border(q, radius, 1., c.stroke);
        self.covers.borrow_mut().push(q);
        self.hot(q, Act::Held);
    }
    fn danger(&self) -> Color { if self.dark { rgb(0xff99a4) } else { DANGER } }
    pub fn button_w(&self, label: &str, icon: &str, small: bool) -> f32 { self.g.width(label, if small { 12.5 } else { 14. }, 400) + if small { 22. } else { 30. } + if icon.is_empty() { 0. } else { 16. + if label.is_empty() { 0. } else { 8. } } }
    /// A button with words. `look`: 0 plain, 1 accent, 2 danger.
    pub fn button(&self, q: R, label: &str, icon: &'static str, look: u8, act: Act) {
        let (g, c) = (&self.g, &self.c);
        let hot = self.hot(q, act);
        let ink = match look { 1 => c.accent_text, 2 => self.danger(), _ => c.text };
        if look == 1 { g.fill_round(q, 4., if hot { fade(c.accent, 0.9) } else { c.accent }); } else {
            g.fill_round(q, 4., if hot { c.card_hover } else { c.layer2 });
            g.border(q, 4., 1., c.stroke);
            g.fill(r(q.x + 3., q.y + q.h - 1., q.w - 6., 1.), c.stroke_strong);
        }
        let size = if q.h < 32. { 12.5 } else { 14. };
        let w = g.width(label, size, 400);
        let all = w + if icon.is_empty() { 0. } else { 16. + if label.is_empty() { 0. } else { 8. } };
        let mut x = (q.w - all) / 2.;
        if !icon.is_empty() { g.icon(icon, self.at(q, x, (q.h - 16.) / 2., 16., 16.), ink); x += 24.; }
        g.text(label, Face::Ui, size, 400, ink, self.at(q, x, 0., w + 1., q.h), self.start());
    }
    pub fn tool(&self, q: R, icon: &'static str, on: bool, act: Act) {
        let hot = self.hot(q, act);
        if on { self.g.fill_round(q, 4., self.c.accent_soft); } else if hot { self.g.fill_round(q, 4., self.c.hover); }
        self.g.icon(icon, r(q.x + (q.w - 16.) / 2., q.y + (q.h - 16.) / 2., 16., 16.), if on { self.c.accent } else { self.c.text });
    }

    // ---------- fields ----------
    /// The words of a field in `q`, with caret and selection.
    pub fn paint_field(&self, q: R, f: &Field, who: Focus, hint: &str, font: (Face, f32, u16), ink: Color, faint: Color) {
        let g = &self.g;
        let (face, size, weight) = font;
        let here = self.focus == who;
        let rtl = direction(&f.text).unwrap_or(self.ar);
        self.hot(q, Act::Focus(who));
        if f.text.is_empty() && !hint.is_empty() { g.text(hint, face, size, weight, faint, q, if direction(&hint.encode_utf16().collect::<Vec<_>>()).unwrap_or(rtl) { Align::Right } else { Align::Left }); }
        let line = |w: f32| g.layout(&f.text, face, size, weight, 0., w, rtl).ok().inspect(|l| unsafe { let _ = l.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP); });
        let Some(l) = line(1e5) else { return };
        let full = measure(&l).0 + 3.;
        let w = full.max(q.w);
        let Some(l) = line(w) else { return };
        let (mut cx, mut cy, mut m) = (0., 0., DWRITE_HIT_TEST_METRICS::default());
        unsafe { let _ = l.HitTestTextPosition(f.caret as u32, false, &mut cx, &mut cy, &mut m); }
        // a long line is moved until its caret can be seen
        let off = if !here { if rtl { w - q.w } else { 0. } } else if rtl { (w - q.w).min(cx - 2.).max(0.) } else { (cx - q.w + 3.).max(0.) };
        let (x, h) = (q.x - off, g.content(face, size));
        let y = q.y + (q.h - h) / 2.;
        g.clip(q);
        let (a, b) = f.sel();
        if here && a != b { for k in boxes(&l, a, b - a, x, y) { g.fill(r(k.x, y, k.w, h), self.c.sel); } }
        g.text_at(&l, x, y, ink);
        if here && self.caret_on { g.fill(r((x + cx).round() - if rtl { 1. } else { 0. }, y, 1., h), self.c.accent); }
        g.unclip();
        let mut spots = self.spots.borrow_mut();
        spots.retain(|s| s.who != who);
        spots.push(Spot { who, q, x, layout: l });
    }
    /// A field with its box, as in dialogs.
    fn boxed_field(&self, q: R, f: &Field, who: Focus, hint: &str) {
        let (g, c) = (&self.g, &self.c);
        g.fill_round(q, 4., c.layer);
        g.border(q, 4., 1., c.stroke);
        let on = self.focus == who;
        g.fill(r(q.x + 2., q.y + q.h - if on { 2. } else { 1. }, q.w - 4., if on { 2. } else { 1. }), if on { c.accent } else { c.stroke_strong });
        self.paint_field(r(q.x + 10., q.y, q.w - 20., q.h), f, who, hint, (Face::Ui, 14., 400), c.text, rgb(0x757575));
    }

    // ---------- all of it ----------
    pub fn paint_over(&self, v: R) {
        self.covers.borrow_mut().clear();
        let (w, h) = self.g.size();
        let all = r(0., 0., w, h);
        if self.finding.is_some() { self.paint_find(v); }
        if !self.sel.is_empty() && self.active.is_none() { self.paint_bulk(v); }
        self.paint_image_bar(v);
        if self.slash.is_some() { self.paint_slash(v); }
        if let Some(d) = &self.dialog {
            self.covers.borrow_mut().push(all);
            self.hot(all, if d.support { Act::CloseDialog } else { Act::Held });
            self.g.fill(all, rgba(0, 0.3));
            if d.support { self.paint_support(w, h) } else { self.paint_dialog(d, w, h) }
        }
        self.paint_board(w, h);
        if let Some(p) = &self.popup {
            self.covers.borrow_mut().push(all);
            self.hot(all, Act::Dismiss);
            self.paint_popup(p, w, h);
        }
        if let Some(x) = &self.toast { self.paint_toast(x, w, h); }
        if let Some((q, tip)) = &self.tip {
            let s = t(tip, self.ar);
            let tw = self.g.width(s, 12., 400) + 18.;
            let b = r((q.x + q.w / 2. - tw / 2.).min(w - tw - 4.).max(4.), q.y + q.h + 6., tw, 28.);
            self.g.shadow(b, 4., 8., 16., self.c.shadow);
            self.g.fill_round(b, 4., self.c.layer2);
            self.g.border(b, 4., 1., self.c.stroke);
            self.g.text(s, Face::Ui, 12., 400, self.c.text, b, Align::Center);
        }
    }
    /// Comes in like the CSS animation "pop": it fades in while it moves down 4 px.
    fn popping(&self, id: u32, q: R, f: impl FnOnce(R)) {
        let k = self.motion.ease(&format!("pop {id}"), 1., 120.);
        if k >= 1. { return f(q) }
        self.g.faded(r(q.x - 60., q.y - 40., q.w + 120., q.h + 140.), k);
        f(R { y: q.y - 4. * (1. - k), ..q });
        self.g.unclip_round();
    }
    fn place(&self, from: From, pw: f32, ph: f32, edge: f32, under: f32) -> R {
        let (w, h) = self.g.size();
        let (x, y) = match from { From::Box(b) => (if self.ar { b.x + b.w - pw } else { b.x }, b.y + b.h + under), From::Point(x, y) => (x, y) };
        r(x.min(w - pw - edge).max(edge).round(), y.min(h - ph - edge).max(edge).round(), pw, ph)
    }
    fn paint_popup(&self, p: &Popup, w: f32, h: f32) {
        match &p.what {
            Pop::Menu(items) => {
                let (mw, mh) = self.menu_size(items);
                let mh = mh.min(h - 8.);
                self.popping(p.id, self.place(p.from, mw, mh, 4., 4.), |q| self.paint_menu(q, items, p.pick, p.scroll, &p.most));
            }
            Pop::Palette(back) => self.popping(p.id, self.place(match p.from { From::Box(b) if self.ar => From::Box(R { x: b.x + 194., w: 0., ..b }), f => f }, 194., 74., 8., 4.), |q| {
                self.sheet(q, 8., false);
                for (i, c) in (if *back { MARKERS } else { INKS }).into_iter().enumerate() { self.swatch(r(q.x + 11. + (i % 6) as f32 * 30., q.y + 11. + (i / 6) as f32 * 30., 22., 22.), c, if *back { Act::Marker(c) } else { Act::Ink(c) }); }
            }),
            Pop::Icons(to) => {
                let list: Vec<&'static str> = EMOJIS.split(' ').collect();
                let rows = list.len().div_ceil(10) as f32 * 32. - 2.;
                p.most.set(rows - 240.);
                self.popping(p.id, self.place(p.from, 344., 300., 8., 6.), |q| {
                    self.sheet(q, 8., false);
                    let b = r(q.x + 11., q.y + 11., 322., 240.);
                    self.within(b, || for (i, e) in list.iter().enumerate() {
                        let k = self.at(b, (i % 10) as f32 * 32., (i / 10) as f32 * 32. - p.scroll, 30., 30.);
                        if k.y > b.y + b.h || k.y + 30. < b.y { continue }
                        if self.hot(k, Act::SetIcon(to.clone(), e)) { self.g.fill_round(k, 6., self.c.hover); }
                        self.g.emoji(e, 19., k);
                    });
                    self.button(r(q.x + 11., q.y + 261., 322., 28.), t("removeIcon", self.ar), "", 0, Act::SetIcon(to.clone(), ""));
                });
            }
            Pop::Covers(to) => {
                let ph: f32 = 11. + 16. + 8. + 5. * 58. + 4. * 6. + 8. + 16. + 8. + 86. + 8. + 28. + 11.;
                let high = ph.min(h - 32.);
                p.most.set(ph - high);
                self.popping(p.id, self.place(p.from, 384., high, 8., 6.), |q| {
                    self.sheet(q, 8., false);
                    self.within(q.inset(1.), || {
                        let q = R { y: q.y - p.scroll, h: ph, ..q };
                        let (g, c) = (&self.g, &self.c);
                        let set = |b: R, art: String| {
                            let hot = self.hot(b, Act::SetCover(to.clone(), art.clone()));
                            g.baked(&format!("pick {art}"), b, None, |b| if g.clip_round(b, [6.; 4]).is_ok() { cover(g, &self.store, &art, b); g.unclip_round(); });
                            if hot { g.border(b, 6., 2., c.accent); } else { g.border(b, 6., 1., c.stroke); }
                        };
                        let head = |y: f32, k: &str| g.text(t(k, self.ar), Face::Ui, 12., 600, c.text2, self.at(q, 11., y, 362., 16.), self.start());
                        head(11., "illustrations");
                        for (i, n) in look::arts().enumerate() { set(self.at(q, 11. + (i % 3) as f32 * 122.67, 35. + (i / 3) as f32 * 64., 116.67, 58.), format!("art:{n}")); }
                        let y = 35. + 314. + 8.;
                        head(y, "colors");
                        for i in 0..10 { set(self.at(q, 11. + (i % 5) as f32 * 73.6, y + 24. + (i / 5) as f32 * 46., 67.6, 40.), format!("gradient:{i}")); }
                        let y = y + 24. + 86. + 8.;
                        let (up, off) = (t("uploadImage", self.ar), t("removeCover", self.ar));
                        let (a, b) = (self.button_w(up, "image", true), self.button_w(off, "", true));
                        self.button(self.at(q, 373. - a - b - 6., y, a, 28.), up, "image", 0, Act::OwnCover(to.clone()));
                        self.button(self.at(q, 373. - b, y, b, 28.), off, "", 0, Act::SetCover(to.clone(), String::new()));
                    });
                });
            }
            Pop::Paper => {
                let Some(o) = self.active.map(|i| &self.tabs[i]) else { return };
                let (paper, pattern) = (o.text("paper"), o.text("pattern"));
                self.popping(p.id, self.place(p.from, 344., 286., 8., 6.), |q| {
                    self.sheet(q, 8., false);
                    let (g, c) = (&self.g, &self.c);
                    let head = |y: f32, k: &str| g.text(t(k, self.ar), Face::Ui, 12., 600, c.text2, self.at(q, 11., y, 322., 16.), self.start());
                    let cell = |i: usize, y: f32| self.at(q, 11. + (i % 6) as f32 * 55., y + (i / 6) as f32 * 46., 47., 38.);
                    let edge = |b: R, on: bool, hot: bool| { g.border(b, 8., 1., c.stroke_strong); if on || hot { let d = if on { 4. } else { 3. }; g.border(r(b.x - d, b.y - d, b.w + 2. * d, b.h + 2. * d), 8. + d, 2., c.accent); } };
                    head(11., "paperColor");
                    for (i, k) in PAPERS.into_iter().enumerate() {
                        let b = cell(i, 35.);
                        let hot = self.hot(b, Act::SetPaper(k));
                        match crate::svg::color(k) { Some(k) => g.fill_round(b, 8., k), None => if g.clip_round(b, [8.; 4]).is_ok() {
                            // half light, half dark
                            g.fill(b, rgb(0x202020));
                            for d in 0..38 { g.fill(r(b.x, b.y + d as f32, b.w * (1. - d as f32 / 38.), 1.), rgb(0xf3f3f3)); }
                            g.unclip_round();
                        } }
                        edge(b, k == paper, hot && k != paper);
                    }
                    let b = self.at(q, 11., 127., 322., 28.);
                    if self.hot(b, Act::OwnPaper) { g.fill_round(b, 4., c.hover); }
                    g.text(t("customColor", self.ar), Face::Ui, 12.5, 400, c.text2, self.at(b, 0., 0., 260., 28.), self.start());
                    let k = self.at(b, 282., 3., 40., 22.);
                    g.fill_round(k, 4., crate::svg::color(paper).unwrap_or(rgb(0xffffff)));
                    g.border(k, 4., 1., c.stroke_strong);
                    head(163., "paperPattern");
                    for (i, n) in PATTERNS.into_iter().enumerate() {
                        let b = cell(i, 187.);
                        let hot = self.hot(b, Act::SetPattern(n));
                        g.fill_round(b, 8., crate::svg::color(paper).unwrap_or(rgb(0xffffff)));
                        if n.is_empty() { g.icon("dismiss", r(b.x + 15.5, b.y + 11., 16., 16.), rgb(0x5d5d5d)); }
                        else if g.clip_round(b, [8.; 4]).is_ok() { look::pattern(g, n, b, 0.); g.unclip_round(); }
                        edge(b, n == pattern, hot && n != pattern);
                    }
                });
            }
        }
        let _ = w;
    }
    fn within(&self, q: R, f: impl FnOnce()) {
        self.g.clip(q);
        let old = self.clip.replace(q);
        f();
        self.clip.set(old);
        self.g.unclip();
    }
    pub fn swatch(&self, b: R, color: &str, act: Act) {
        let g = &self.g;
        let hot = self.hot(b, act);
        let (x, y, k) = (b.x + b.w / 2., b.y + b.h / 2., b.w / 2.);
        match crate::svg::color(color) { Some(c) => g.circle(x, y, k, c), None => { let d = k * 0.7; g.line((x - d, y + d), (x + d, y - d), 1.6, self.danger()); } }
        g.border(b, k, if hot { 2. } else { 1. }, if hot { self.c.accent } else { self.c.stroke_strong });
    }
    fn menu_size(&self, items: &[Item]) -> (f32, f32) {
        let w = items.iter().map(|i| match i {
            Item::Do { label, key, .. } => 58. + self.g.width(label, 14., 400) + if key.is_empty() { 0. } else { 36. + self.g.width(key, 12., 400) },
            Item::Colors(c) => c.len() as f32 * 26. + 24.,
            _ => 0.,
        }).fold(210., f32::max) + 10.;
        (w.ceil().min(440.), items.iter().map(Item::high).sum::<f32>() + 10.)
    }
    fn paint_menu(&self, q: R, items: &[Item], pick: Option<usize>, scroll: f32, most: &std::cell::Cell<f32>) {
        let (g, c) = (&self.g, &self.c);
        self.sheet(q, 8., false);
        let high: f32 = items.iter().map(Item::high).sum();
        most.set((high + 10. - q.h).max(0.));
        let b = q.inset(5.);
        self.within(b, || {
            let mut y = -scroll;
            for (i, item) in items.iter().enumerate() {
                let k = r(b.x, b.y + y, b.w, item.high());
                y += item.high();
                if k.y > b.y + b.h || k.y + k.h < b.y { continue }
                match item {
                    Item::Line => g.fill(r(k.x, k.y + 4., k.w, 1.), c.stroke),
                    Item::Head(s) => g.text(s, Face::Ui, 11.5, 600, c.text3, self.at(k, 10., 6., k.w - 20., 16.), self.start()),
                    Item::Colors(all) => for (n, (color, act)) in all.iter().enumerate() { self.swatch(self.at(k, 10. + n as f32 * 26., 6., 20., 20.), color, act.clone()); },
                    Item::Do { label, icon, key, check, danger, act } => {
                        let hot = self.hot(k, act.clone());
                        if hot || pick == Some(i) { g.fill_round(k, 4., c.hover); }
                        let ink = if *danger { self.danger() } else { c.text };
                        if *check == Some(true) { let m = self.at(k, 10., 8., 16., 16.); g.line((m.x + 3., m.y + 8.5), (m.x + 6.5, m.y + 12.), 1.5, ink); g.line((m.x + 6.5, m.y + 12.), (m.x + 13., m.y + 4.5), 1.5, ink); }
                        if !icon.is_empty() { g.icon(icon, self.at(k, 10., 8., 16., 16.), ink); }
                        let kw = if key.is_empty() { 0. } else { g.width(key, 12., 400) + 1. };
                        g.text(label, Face::Ui, 14., 400, ink, self.at(k, 38., 0., k.w - 48. - kw, 32.), self.start());
                        if kw > 0. { g.text(key, Face::Ui, 12., 400, c.text3, self.at(k, k.w - 10. - kw, 0., kw, 32.), Align::Left); }
                    }
                }
            }
        });
        if most.get() > 0. { let h = (b.h * b.h / high).max(24.); let y = b.y + (b.h - h) * scroll / most.get(); g.fill_round(self.at(r(b.x, y, b.w, h), b.w - 5., 0., 4., h), 2., [0.5, 0.5, 0.5, 0.5]); }
    }

    // ---------- dialogs ----------
    fn paint_dialog(&self, d: &Dialog, w: f32, h: f32) {
        let (g, c) = (&self.g, &self.c);
        let bw = 440f32.min(w - 40.);
        let inner = bw - 50.;
        let u: Vec<u16> = d.text.encode_utf16().collect();
        let text = (!u.is_empty()).then(|| g.paragraph(&u, 14., 21., inner, direction(&u).unwrap_or(self.ar))).flatten();
        let bh = 23. + 27. + 10. + text.as_ref().map_or(0., |t| t.1 + 14.) + if d.field.is_some() { 48. } else { 0. } + 8. + 73. + 1.;
        let q = r(((w - bw) / 2.).round(), ((h - bh) / 2.).round(), bw, bh);
        self.sheet(q, 8., true);
        g.text(&d.title, Face::Ui, 20., 600, c.text, self.at(q, 25., 23., inner, 27.), self.start());
        let mut y = 60.;
        if let Some((l, th)) = &text { g.text_at(l, q.x + 25., q.y + y, c.text); y += th + 14.; }
        if let Some(f) = &d.field { self.boxed_field(self.at(q, 25., y, inner, 32.), f, Focus::Dialog, &d.hint); }
        let foot = r(q.x + 1., q.y + q.h - 74., q.w - 2., 73.);
        if g.clip_round(foot, [0., 0., 7., 7.]).is_ok() { g.fill(foot, c.layer); g.unclip_round(); }
        g.fill(r(foot.x, foot.y, foot.w, 1.), c.stroke);
        let widths: Vec<f32> = d.buttons.iter().map(|b| self.button_w(&b.0, "", false).max(110.)).collect();
        let mut x = q.w - 25. - widths.iter().sum::<f32>() - 8. * (widths.len() as f32 - 1.);
        for (i, (label, _, main, danger)) in d.buttons.iter().enumerate() {
            self.button(self.at(q, x, q.h - 53., widths[i], 32.), label, "", if *main { 1 } else if *danger { 2 } else { 0 }, Act::Answer(i));
            x += widths[i] + 8.;
        }
    }
    fn paint_support(&self, w: f32, h: f32) {
        let (g, c, ar) = (&self.g, &self.c, self.ar);
        let pink = rgb(0xe8557a);
        let u: Vec<u16> = t("supportText", ar).encode_utf16().collect();
        let Some((l, th)) = g.paragraph(&u, 13.5, 22.3, 342., ar) else { return };
        unsafe { let _ = l.SetTextAlignment(windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_ALIGNMENT_CENTER); }
        let bh = 35. + 64. + 16. + 30. + 10. + th + 20. + 44. + 8. + 40. + 14. + 16. + 25.;
        let q = r(((w - 400.) / 2.).round(), ((h - bh) / 2.).max(4.).round(), 400., bh);
        self.sheet(q, 8., true);
        self.tool(self.at(q, 360., 8., 32., 32.), "dismiss", false, Act::CloseDialog);
        let k = r(q.x + 168., q.y + 35., 64., 64.);
        g.fill_round(k, 22., fade(pink, 0.12));
        g.icon("heart_filled", k.inset(17.), pink);
        let mut y = q.y + 115.;
        g.text(t("supportTitle", ar), Face::Ui, 22., 600, c.text, r(q.x + 20., y, 360., 30.), Align::Center);
        y += 40.;
        g.text_at(&l, q.x + 29., y, c.text2);
        y += th + 20.;
        let b = r(q.x + 29., y, 342., 44.);
        g.shadow(b, 4., 12., 28., fade(pink, 0.35));
        g.fill_round(b, 4., if self.hot(b, Act::Url("https://ba9chich.com/en/omarcherifx33")) { rgb(0xf05f85) } else { pink });
        let s = t("supportOnBa9chich", ar);
        let sw = g.width(s, 14., 600);
        g.icon("heart_filled", self.at(b, (342. - sw - 24.) / 2., 14., 16., 16.), [1.; 4]);
        g.text(s, Face::Ui, 14., 600, [1.; 4], self.at(b, (342. - sw - 24.) / 2. + 24., 0., sw + 2., 44.), self.start());
        y += 52.;
        self.button(r(q.x + 29., y, 342., 40.), &format!("★ {}", t("starOnGithub", ar)), "", 0, Act::Url("https://github.com/omarchereef/take-note"));
        g.text(t("supportThanks", ar), Face::Ui, 11.5, 400, c.text3, r(q.x + 20., y + 54., 360., 16.), Align::Center);
    }
    fn paint_toast(&self, x: &Toast, w: f32, h: f32) {
        let tw = self.g.width(&x.text, 14., 400).min(w - 160.);
        let bw = x.act.as_ref().map_or(0., |a| self.button_w(&a.0, "", true) + 14.);
        let (all, high) = (tw + bw + 35., if bw > 0. { 50. } else { 41. });
        self.popping(x.id, r(((w - all) / 2.).round(), h - 44. - high, all, high), |q| {
            self.sheet(q, 8., false);
            self.g.text(&x.text, Face::Ui, 14., 400, self.c.text, self.at(q, 17., 0., tw + 1., q.h), self.start());
            if let Some((l, a)) = &x.act { self.button(self.at(q, 31. + tw, 11., bw - 14., 28.), l, "", 0, a.clone()); }
        });
    }

    // ---------- bars ----------
    fn paint_find(&self, v: R) {
        let Some(f) = &self.finding else { return };
        let (g, c, ar) = (&self.g, &self.c, self.ar);
        let (one, every) = (t("replace", ar), t("replaceAll", ar));
        let (a, b) = (self.button_w(one, "", true), self.button_w(every, "", true));
        let w = (220f32 + 4. + 54. + 4. * 36.).max(if f.more { 220. + a + b + 8. } else { 0. }) + 14.;
        let h = if f.more { 82. } else { 46. };
        let q = r(if ar { 24. } else { v.x + v.w - w - 24. }, v.y + 8., w, h);
        self.sheet(q, 8., false);
        self.boxed_field(self.at(q, 7., 8., 220., 30.), &f.find, Focus::Find, t("find", ar));
        let n = if f.find.text.is_empty() { String::new() } else if f.all.is_empty() { "0/0".into() } else { format!("\u{200e}{}/{}\u{200e}", f.at + 1, f.all.len()) };
        g.text(&n, Face::Ui, 12., 400, c.text2, self.at(q, 231., 7., 54., 32.), Align::Center);
        for (i, act) in [Act::FindGo(false), Act::FindGo(true), Act::FindMore, Act::FindClose].into_iter().enumerate() {
            let k = self.at(q, 289. + i as f32 * 36., 7., 32., 32.);
            if i < 2 { if self.hot(k, act) { g.fill_round(k, 4., c.hover); } self.chevron(k.inset(8.), if i == 0 { -90. } else { 90. }, c.text); }
            else { self.tool(k, if i == 2 { "arrow_hook_up_left" } else { "dismiss" }, false, act); }
        }
        if f.more {
            self.boxed_field(self.at(q, 7., 45., 220., 30.), &f.with, Focus::Replace, t("replaceWith", ar));
            self.button(self.at(q, 231., 46., a, 28.), one, "", 0, Act::ReplaceOne);
            self.button(self.at(q, 235. + a, 46., b, 28.), every, "", 0, Act::ReplaceAll);
        }
    }
    fn paint_bulk(&self, v: R) {
        let ar = self.ar;
        let ids = |k: &str| -> Vec<String> { self.sel.iter().filter_map(|x| x.strip_prefix(k)).map(String::from).collect() };
        let (notes, folders, trash) = (ids("n:"), ids("f:"), self.filter == Filter::Trash);
        let mut all: Vec<(&str, &'static str, u8, Act)> = vec![];
        if !notes.is_empty() && folders.is_empty() && !trash { all.push((t("moveTo", ar), "folder_arrow_right", 0, Act::MoveMenu(notes.clone()))); all.push((t("pin", ar), "pin", 0, Act::Pin(notes.clone(), true))); }
        if !folders.is_empty() && notes.is_empty() { all.push((t("moveToGroup", ar), "apps", 0, Act::GroupMenu(folders.clone()))); }
        if trash { all.push((t("restore", ar), "arrow_reset", 0, Act::Restore(notes.clone()))); }
        all.push((t(if trash { "deleteForever" } else { "delete" }, ar), "delete", 2, Act::BulkDelete));
        let label = with("selectedCount", ar, &self.sel.len().to_string());
        let lw = self.g.width(&label, 14., 600) + 1.;
        let widths: Vec<f32> = all.iter().map(|b| self.button_w(b.0, b.1, true)).collect();
        let w = 17. + lw + 8. + widths.iter().map(|w| w + 6.).sum::<f32>() + 6. + 32. + 9.;
        let side = self.side_w();
        let main = self.at(v, side, 0., v.w - side, v.h);
        self.popping(self.bulk_id, r((main.x + (main.w - w) / 2.).round(), v.y + v.h - 18. - 46., w, 46.), |q| {
            self.sheet(q, 10., true);
            self.g.text(&label, Face::Ui, 14., 600, self.c.text, self.at(q, 17., 0., lw, 46.), self.start());
            let mut x = 17. + lw + 14.;
            for ((l, i, look, act), w) in all.into_iter().zip(widths) { self.button(self.at(q, x, 9., w, 28.), l, i, look, act); x += w + 6.; }
            self.tool(self.at(q, x, 7., 32., 32.), "dismiss", false, Act::Unselect);
        });
    }
    fn paint_image_bar(&self, v: R) {
        let Some(o) = self.active.map(|i| &self.tabs[i]) else { return };
        let (p, d) = (o.doc.caret.p, &o.doc);
        if self.focus != Focus::Body || d.selection().0.p != d.selection().1.p || !matches!(d.paras[p].kind, Kind::Image(_)) || self.popup.is_some() { return }
        let l = o.lines[p].area;
        let top = v.y + l.y - o.scroll;
        if top > v.y + v.h || top + l.h < v.y { return }
        let drawing = matches!(d.paras[p].kind, Kind::Image(n) if d.images[n as usize].tag.contains("data-sketch"));
        let w = 4. * 46. + 3. * 2. + 34. + 10. + if drawing { 34. } else { 0. };
        let q = r((l.x + l.w / 2. - w / 2.).min(v.w - w - 8.).max(8.), (top - 46.).max(v.y + 4.), w, 38.);
        self.sheet(q, 8., false);
        for (i, (s, k)) in [("S", 25.), ("M", 50.), ("L", 75.), ("100%", 100.)].into_iter().enumerate() {
            let b = r(q.x + 5. + i as f32 * 48., q.y + 5., 46., 28.);
            if self.hot(b, Act::ImageSize(k)) { self.g.fill_round(b, 4., self.c.hover); }
            self.g.text(s, Face::Ui, 12.5, 400, self.c.text, b, Align::Center);
        }
        if drawing { self.tool(r(q.x + 5. + 192., q.y + 5., 32., 28.), "inking_tool", false, Act::EditSketch(p)); }
        self.tool(r(q.x + q.w - 37., q.y + 5., 32., 28.), "delete", false, Act::ImageDelete);
    }
    fn paint_slash(&self, v: R) {
        let (Some(s), Some(o)) = (&self.slash, self.active.map(|i| &self.tabs[i])) else { return };
        let items = self.slash_items();
        if items.is_empty() { return }
        let mut rows = vec![Item::Head(t("blocks", self.ar).into())];
        rows.extend(items.into_iter().enumerate().map(|(i, (label, icon, _))| Item::new(label, icon, "", Act::Slash(i))));
        let high = (rows.iter().map(Item::high).sum::<f32>() + 10.).min(340.);
        let (x, y, h) = o.caret();
        let (top, foot) = (v.y + y - o.scroll, v.y + y - o.scroll + h);
        let wh = self.g.size().1;
        let q = r(if self.ar { x - 260. } else { x }.min(v.w - 268.).max(8.), if foot + 6. + high > wh { top - high - 6. } else { foot + 6. }, 260., high);
        // the chosen row stays in sight
        let pos = 26. + s.1 as f32 * 32.;
        let scroll = (pos + 32. - (high - 10.)).max(0.);
        self.popping(s.2, q, |q| self.paint_menu(q, &rows, Some(s.1 + 1), scroll, &std::cell::Cell::new(0.)));
    }
}
