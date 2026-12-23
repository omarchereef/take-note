//! The library: sidebar, folders, note cards and rows.
use crate::{gfx::{fade, mix, r, rgb, Align, Face, R}, look::{self, count_text, cover, t}, ui::{Act, App, Filter, Focus}};
use serde_json::Value;

pub fn s<'a>(v: &'a Value, k: &str) -> &'a str { v[k].as_str().unwrap_or("") }
pub struct Look { side: f32, pad: f32, min: f32, gap: f32, h1: f32, top: f32, bottom: f32, head_gap: f32 }

impl App {
    fn sizes(&self) -> Look {
        match self.g.size().0 {
            w if w <= 760. => Look { side: 56., pad: 12., min: 150., gap: 8., h1: 20., top: 12., bottom: 8., head_gap: 10. },
            w if w <= 1000. => Look { side: 204., pad: 18., min: 176., gap: 10., h1: 22., top: 16., bottom: 10., head_gap: 10. },
            _ => Look { side: 240., pad: 28., min: 210., gap: 14., h1: 26., top: 20., bottom: 14., head_gap: 16. },
        }
    }
    pub fn side_w(&self) -> f32 { self.sizes().side }
    pub fn meta(&self, folder: &str, key: &str) -> &str { s(&self.folder_meta[folder], key) }
    pub fn group_of(&self, folder: &str) -> &str { let g = self.meta(folder, "group"); if self.groups.iter().any(|x| s(x, "id") == g) { g } else { "" } }
    fn count_in(&self, folder: &str) -> usize { self.notes.iter().filter(|n| s(n, "folder") == folder).count() }
    fn pinned(n: &Value) -> bool { n["pinned"] == true }

    pub fn shown(&self) -> Vec<&Value> {
        let mut l: Vec<&Value> = match &self.filter {
            Filter::All => self.notes.iter().collect(),
            Filter::Pinned => self.notes.iter().filter(|n| Self::pinned(n)).collect(),
            Filter::Folder(f) => self.notes.iter().filter(|n| s(n, "folder") == f).collect(),
            Filter::Group(g) => self.notes.iter().filter(|n| self.group_of(s(n, "folder")) == g).collect(),
            Filter::Trash => self.trash.iter().collect(),
        };
        let q = self.search.str().trim().to_lowercase();
        if !q.is_empty() { l.retain(|n| s(n, "title").to_lowercase().contains(&q) || s(n, "preview").to_lowercase().contains(&q)); }
        let time = |n: &Value, k: &str| n[k].as_f64().unwrap_or(0.);
        match s(&self.settings, "librarySort") {
            "title" => l.sort_by_cached_key(|n| if s(n, "title").is_empty() { s(n, "preview") } else { s(n, "title") }.to_lowercase()),
            "created" => l.sort_by(|a, b| time(b, "created").total_cmp(&time(a, "created"))),
            _ => { let k = |n: &Value| if time(n, "trashedAt") > 0. { time(n, "trashedAt") } else { time(n, "updated") }; l.sort_by(|a, b| k(b).total_cmp(&k(a))) }
        }
        l
    }

    /// What the list shows: "notes", "folders" or "both".
    fn show(&self) -> &str {
        if !self.search.str().trim().is_empty() { return "notes" }
        let show = match &self.filter { Filter::All => s(&self.settings, "libraryShow"), Filter::Group(_) => "both", _ => "notes" };
        if show.is_empty() || show == "folders" && self.folders.is_empty() && self.groups.is_empty() { "both" } else { show }
    }
    /// Everything that can be selected, in the order of the list: "n:" and a note, "f:" and a folder.
    pub fn keys(&self) -> Vec<String> {
        let show = self.show();
        let mut out = vec![];
        if show != "notes" {
            let ids: Vec<&str> = if let Filter::Group(g) = &self.filter { vec![g] } else { self.groups.iter().map(|x| s(x, "id")).chain([""]).collect() };
            for id in ids { out.extend(self.folders.iter().filter(|f| self.group_of(f) == id).map(|f| format!("f:{f}"))); }
        }
        if show != "folders" {
            let (pins, rest): (Vec<&Value>, Vec<&Value>) = self.shown().into_iter().partition(|n| Self::pinned(n) && self.filter == Filter::All);
            out.extend(pins.into_iter().chain(rest).map(|n| format!("n:{}", s(n, "id"))));
        }
        out
    }
    pub fn paint_library(&self, area: R) {
        let z = self.sizes();
        let side = self.at(area, 0., 0., z.side, area.h);
        if !self.alone.get() { self.paint_side(side, z.side < 100.); }
        let main = self.at(area, z.side, 0., area.w - z.side, area.h);
        // the part that scrolls is painted alone when only that changed
        let top = if self.alone.get() { self.page.get().y - main.y } else { self.paint_head(main, &z) };
        self.paint_list(r(main.x, main.y + top, main.w, main.h - top), &z);
    }

    fn paint_side(&self, q: R, slim: bool) {
        let (g, c, ar) = (&self.g, &self.c, self.ar);
        g.fill(q, c.bg);
        g.fill(self.at(q, q.w - 1., 0., 1., q.h), c.stroke);
        let edge = if slim { 4. } else { 6. };
        let inner = r(q.x + if ar { edge + 1. } else { edge }, q.y + 8., q.w - 2. * edge - 1., q.h - 16.);
        let mut y = 2.;
        let item = |y: f32, active: bool, icon: &'static str, emoji: &str, label: &str, count: Option<usize>, chevron: Option<bool>, indent: bool, act: Act| {
            let b = r(inner.x, inner.y + y, inner.w, 36.);
            let hot = self.hot(b, act.clone());
            if hot || active { g.fill_round(b, 6., c.hover); }
            // a note is being carried over a folder
            if hot && self.carried.is_some() && matches!(act, Act::Nav(Filter::Folder(_) | Filter::All)) { g.fill_round(b, 6., c.accent_soft); g.border(b, 6., 2., c.accent); }
            if active { g.fill_round(self.at(b, 0., 10., 3., 16.), 1.5, c.accent); }
            let mut x = if slim { (b.w - 16.) / 2. } else if indent { 30. } else { 10. };
            if let Some(open) = chevron.filter(|_| !slim) {
                let q = self.at(b, x - 4. + 2., 12., 12., 12.);
                let shut = self.motion.ease(&format!("fold {act:?}"), !open as u8 as f32, 120.);
                self.chevron(q, 90. + shut * if ar { 90. } else { -90. }, c.text);
                x += 18.;
            }
            let i = self.at(b, x, 10., 16., 16.);
            if emoji.is_empty() { g.icon(icon, i, c.text) } else { g.emoji(emoji, 15., i) }
            if slim { return }
            let n = count.map_or(String::new(), |n| n.to_string());
            let w = if n.is_empty() { 0. } else { g.width(&n, 12., 400) };
            g.text(label, Face::Ui, 14., 400, c.text, self.at(b, x + 28., 0., b.w - x - 28. - 22. - w, 36.), self.start());
            if !n.is_empty() { g.text(&n, Face::Ui, 12., 400, c.text3, self.at(b, b.w - 10. - w, 0., w + 1., 36.), Align::Left); }
        };
        let is = |f: &Filter| self.filter == *f;
        item(y, is(&Filter::All), "notebook", "", t("all", ar), Some(self.notes.len()), None, false, Act::Nav(Filter::All)); y += 38.;
        item(y, is(&Filter::Pinned), "pin", "", t("pinned", ar), Some(self.notes.iter().filter(|n| Self::pinned(n)).count()), None, false, Act::Nav(Filter::Pinned)); y += 38.;
        if !slim {
            let h = r(inner.x, inner.y + y, inner.w, 46.);
            g.text(t("folders", ar), Face::Ui, 12., 600, c.text2, self.at(h, 10., 14., h.w - 80., 28.), self.start());
            for (i, name) in [(0, "apps"), (1, "folder_add")] {
                let b = self.at(h, h.w - 68. + i as f32 * 30., 14., 28., 28.);
                if self.hot(b, if i == 0 { Act::AskGroup } else { Act::AskFolder(String::new()) }) { g.fill_round(b, 4., c.hover); }
                g.icon(name, b.inset(6.), c.text2);
            }
        }
        y += 48.;
        let folder = |y: f32, f: &String, indent: bool| item(y, self.filter == Filter::Folder(f.clone()), "folder", self.meta(f, "icon"), f, Some(self.count_in(f)), None, indent, Act::Nav(Filter::Folder(f.clone())));
        for x in &self.groups {
            let id = s(x, "id").to_string();
            let own: Vec<&String> = self.folders.iter().filter(|f| self.group_of(f) == id).collect();
            let open = !self.collapsed.contains(&id);
            item(y, is(&Filter::Group(id.clone())), "apps", s(x, "icon"), s(x, "name"), Some(own.iter().map(|f| self.count_in(f)).sum()), Some(open), false, Act::Nav(Filter::Group(id.clone())));
            if !slim { self.hot(self.at(r(inner.x, inner.y + y, inner.w, 36.), 4., 8., 20., 20.), Act::Fold(id)); }
            y += 38.;
            if open { for f in own { folder(y, f, true); y += 38.; } }
        }
        for f in self.folders.iter().filter(|f| self.group_of(f).is_empty()) { folder(y, f, false); y += 38.; }
        y += 20.;
        item(y, is(&Filter::Trash), "delete", "", t("trash", ar), (!self.trash.is_empty()).then_some(self.trash.len()), None, false, Act::Nav(Filter::Trash));
        // foot
        let b = r(inner.x, inner.y + inner.h - 36., inner.w, 36.);
        g.fill(r(inner.x, b.y - 7., inner.w, 1.), c.stroke);
        let hot = self.hot(b, Act::OpenDir);
        if hot { g.fill_round(b, 6., c.hover); }
        let ink = if hot { c.text } else { c.text2 };
        g.icon("folder_open", self.at(b, if slim { (b.w - 16.) / 2. } else { 10. }, 10., 16., 16.), ink);
        if !slim { g.text(t("openDir", ar), Face::Ui, 14., 400, ink, self.at(b, 38., 0., b.w - 48., 36.), self.start()); }
    }

    /// Title and tools. Returns the height used.
    fn paint_head(&self, m: R, z: &Look) -> f32 {
        let (g, c, ar) = (&self.g, &self.c, self.ar);
        let all = self.filter == Filter::All;
        let mut y = 0.;
        let banner = match &self.filter { Filter::Folder(f) => self.meta(f, "cover"), Filter::Group(id) => self.groups.iter().find(|x| s(x, "id") == id).map_or("", |x| s(x, "cover")), _ => "" };
        if !banner.is_empty() { cover(g, &self.store, banner, r(m.x, m.y, m.w, 150.)); y += 150.; }

        let shows = [("notes", "notes"), ("folders", "folders"), ("both", "both")];
        let show_w: Vec<f32> = shows.iter().map(|(_, k)| (g.width(t(k, ar), 12.5, 400) + 20.).max(32.)).collect();
        let new_w = g.width(t("new", ar), 14., 400) + 54.;
        let mut tools = vec![]; // width of each tool after the search box
        if all { tools.push(show_w.iter().sum::<f32>() + 4.); }
        tools.extend([32., 66., new_w]);
        // the search box asks for 197, then grows to between 140 and 320
        let want = 197. + tools.iter().map(|w| w + 8.).sum::<f32>();
        let inner = m.w - 2. * z.pad;
        let narrow = m.w + z.side <= 760.;
        let title_min = if narrow { inner } else if z.side < 210. { 120. } else { 160. };
        let below = title_min + z.head_gap + want > inner;
        let w = if narrow { inner } else { want.min(inner) };
        let mut lines: Vec<Vec<f32>> = vec![vec![200.]];
        for t in &tools {
            let l = lines.last_mut().unwrap();
            if l.iter().map(|w| w + 8.).sum::<f32>() + t > w + 0.01 { lines.push(vec![*t]); } else { l.push(*t); }
        }
        let tools_h = lines.len() as f32 * 40. - 8.;
        let title_h = (z.h1 * 1.33).round();
        let row = if below { title_h } else { tools_h.max(title_h) };
        let name = match &self.filter {
            Filter::All => t("all", ar).into(), Filter::Pinned => t("pinned", ar).into(), Filter::Trash => t("trash", ar).into(),
            Filter::Folder(f) => format!("{} {f}", self.meta(f, "icon")).trim().to_string(),
            Filter::Group(id) => self.groups.iter().find(|x| s(x, "id") == id).map_or(String::new(), |x| format!("{} {}", s(x, "icon"), s(x, "name")).trim().to_string()),
        };
        y += z.top;
        g.text(&name, Face::Ui, z.h1, 600, c.text, self.at(m, z.pad, y, if below { inner } else { inner - w - z.head_gap }, row), self.start());
        let ty = if below { y + row + z.head_gap } else { y + (row - tools_h) / 2. };
        let x0 = if below { z.pad } else { z.pad + inner - w };

        let grid = s(&self.settings, "libraryView") != "list";
        let toggle = |b: R, on: bool, act: Act| { let hot = self.hot(b, act); if on { g.fill_round(b, 4., c.accent_soft) } else if hot { g.fill_round(b, 4., c.hover) } if on { c.accent } else { c.text } };
        let mut n = 0;
        let first = if all { 0 } else { 1 };
        for (k, line) in lines.iter().enumerate() {
            let (mut x, y) = (x0, ty + k as f32 * 40.);
            for (i, &tw) in line.iter().enumerate() {
                if k == 0 && i == 0 {
                    let sw = (w - line[1..].iter().map(|w| w + 8.).sum::<f32>()).min(if narrow { 1e4 } else { 320. });
                    let b = self.at(m, x, y, sw, 32.);
                    g.fill_round(b, 4., c.layer2);
                    g.border(b, 4., 1., c.stroke);
                    let on = self.focus == Focus::Search;
                    g.fill(r(b.x + 3., b.y + if on { 30. } else { 31. }, b.w - 6., if on { 2. } else { 1. }), if on { c.accent } else { c.stroke_strong });
                    g.icon("search", self.at(b, 11., 8., 16., 16.), c.text2);
                    self.paint_field(self.at(b, 35., 0., sw - 46., 32.), &self.search, Focus::Search, t("search", ar), (Face::Ui, 14., 400), c.text, rgb(0x757575));
                    x += sw + 8.;
                    continue;
                }
                match n + first {
                    0 => { let mut sx = x; for (j, (id, key)) in shows.iter().enumerate() {
                        let b = self.at(m, sx, y, show_w[j], 32.);
                        let now = s(&self.settings, "libraryShow");
                        let ink = toggle(b, now == *id, Act::Show(id));
                        g.text(t(key, ar), Face::Ui, 12.5, 400, ink, b, Align::Center);
                        sx += show_w[j] + 2.;
                    } }
                    1 => { let b = self.at(m, x, y, 32., 32.); let ink = toggle(b, false, Act::SortMenu); g.icon("arrow_sort", b.inset(8.), ink); }
                    2 => for (j, (id, icon, on)) in [("grid", "grid", grid), ("list", "text_bullet_list_ltr", !grid)].into_iter().enumerate() {
                        let b = self.at(m, x + j as f32 * 34., y, 32., 32.);
                        let ink = toggle(b, on, Act::View(id));
                        g.icon(icon, b.inset(8.), ink);
                    },
                    _ => {
                        let b = self.at(m, x, y, tw, 32.);
                        g.fill_round(b, 4., if self.hot(b, Act::New) && !self.dark { rgb(0x1a6fc2) } else { c.accent });
                        g.icon("note_add", self.at(b, 15., 8., 16., 16.), c.accent_text);
                        g.text(t("new", ar), Face::Ui, 14., 400, c.accent_text, self.at(b, 39., 0., tw - 54., 32.), self.start());
                    }
                }
                n += 1; x += tw + 8.;
            }
        }
        y + if below { row + z.head_gap + tools_h } else { row } + z.bottom
    }

    fn paint_list(&self, q: R, z: &Look) {
        let ar = self.ar;
        let grid = s(&self.settings, "libraryView") != "list";
        // measure first: the scroll bar takes 12 px when the list is taller than the window
        let mut w = q.w;
        let mut h = self.flow(r(q.x, q.y, w, q.h), z, grid, false);
        if h > q.h { w -= 12.; h = self.flow(r(q.x, q.y, w, q.h), z, grid, false); }
        self.content_h.set(h); self.view_h.set(q.h);
        let outside = self.motion.busy.take();
        self.page.set(q);
        self.g.clip(q);
        self.clip.set(q);
        self.flow(r(if ar { q.x + q.w - w } else { q.x }, q.y - self.whole(self.scroll.get()), w, q.h), z, grid, true);
        self.clip.set(R { x: 0., y: 0., w: 1e5, h: 1e5 });
        self.g.unclip();
        self.scrollbar(q, self.scroll.get(), h);
        self.page_busy.set(self.motion.busy.replace(outside));
    }

    /// Places everything in the list. Returns the height of the content.
    fn flow(&self, q: R, z: &Look, grid: bool, draw: bool) -> f32 {
        let (g, c, ar) = (&self.g, &self.c, self.ar);
        let (x0, w) = (z.pad, q.w - 2. * z.pad);
        let mut y = 4.;
        let mut margin = 0f32; // bottom margin of the last block, joined with the next top margin
        let section = |y: &mut f32, margin: &mut f32, icon: &'static str, label: &str| {
            *y += margin.max(10.);
            if draw && self.visible(q.y + *y, 16.) {
                g.icon(icon, self.at(q, x0 + 2., *y + 1., 14., 14.), c.text2);
                g.text(label, Face::Ui, 12., 600, c.text2, self.at(q, x0 + 22., *y, w - 24., 16.), self.start());
            }
            *y += 16.; *margin = 10.;
        };
        let cols = (((w + z.gap) / (z.min + z.gap)) as usize).max(1);
        let cw = (w - z.gap * (cols - 1) as f32) / cols as f32;
        let all = self.filter == Filter::All;
        let show = self.show();
        let mut folders_shown = 0;
        if self.filter == Filter::Trash && !self.trash.is_empty() {
            let k = t("emptyTrash", ar);
            if draw { self.button(self.at(q, x0 + 2., y + 10., self.button_w(k, "delete_dismiss", true), 28.), k, "delete_dismiss", 2, Act::AskEmpty); }
            y += 38.; margin = 10.;
        }
        if show != "notes" {
            let mut parts: Vec<(Option<&Value>, &str)> = vec![];
            if let Filter::Group(id) = &self.filter { parts.push((None, id)); } else {
                parts.extend(self.groups.iter().map(|x| (Some(x), s(x, "id"))));
                parts.push((None, ""));
            }
            for (head, id) in parts {
                let own: Vec<&String> = self.folders.iter().filter(|f| self.group_of(f) == id).collect();
                if let Some(x) = head { self.group_head(q, x0, w, &mut y, &mut margin, x, own.len(), draw); }
                else if own.is_empty() { continue }
                else if id.is_empty() { section(&mut y, &mut margin, "folder", t("folders", ar)); }
                if own.is_empty() { continue }
                y += margin;
                folders_shown += own.len();
                if grid {
                    for line in own.chunks(cols) {
                        let height = |f: &str| if self.meta(f, "cover").is_empty() { 78. } else { 142. + 12. };
                        for (i, f) in line.iter().enumerate() { if draw { self.folder_card(self.at(q, x0 + i as f32 * (cw + z.gap), y, cw, height(f)), f); } }
                        y += line.iter().map(|f| height(f)).fold(0., f32::max) + z.gap;
                    }
                    y -= z.gap;
                } else { for f in own { if draw { self.folder_row(self.at(q, x0, y, w, 56.), f); } y += 60.; } y -= 4.; }
                margin = 18.;
            }
        }
        let list = self.shown();
        if list.is_empty() && folders_shown == 0 && self.groups.is_empty() | (show == "notes") {
            if draw {
                let mid = q.x + q.w / 2.;
                let trash = self.filter == Filter::Trash;
                let lost = !self.search.text.is_empty();
                g.icon(if lost { "search" } else if trash { "delete" } else { "note" }, r(mid - 28., q.y + 84., 56., 56.), [c.text2[0], c.text2[1], c.text2[2], 0.35]);
                g.text(t(if lost { "noResults" } else if trash { "trashEmpty" } else { "empty" }, ar), Face::Ui, 16.4, 600, c.text, r(q.x, q.y + 150., q.w, 24.), Align::Center);
                if !lost && !trash { g.text(t("emptyText", ar), Face::Ui, 14., 400, c.text2, r(q.x, q.y + 184., q.w, 20.), Align::Center); }
            }
            return 260.;
        }
        if show == "folders" && !list.is_empty() {
            y += margin.max(16.);
            if draw && self.visible(q.y + y, 50.) {
                let b = self.at(q, x0, y, w, 50.);
                g.fill_round(b, 8., c.accent_soft);
                g.icon("info", self.at(b, 14., 17., 16., 16.), c.text);
                let k = t("showBoth", ar);
                let kw = self.button_w(k, "", true);
                g.text(&look::with("notesHidden", ar, &list.len().to_string()), Face::Ui, 13., 400, c.text, self.at(b, 40., 0., w - 70. - kw, 50.), self.start());
                self.button(self.at(b, w - 14. - kw, 11., kw, 28.), k, "", 0, Act::Show("both"));
            }
            y += 50.; margin = 16.;
        }
        if show != "folders" {
            let all = all && self.search.str().trim().is_empty();
            let (pins, rest): (Vec<&Value>, Vec<&Value>) = if all { list.into_iter().partition(|n| Self::pinned(n)) } else { (vec![], list) };
            let label = if !pins.is_empty() || folders_shown > 0 { t("notes", ar) } else { "" };
            for (icon, label, items) in [("pin", t("pinned", ar), pins), ("note", label, rest)] {
                if items.is_empty() { continue }
                if !label.is_empty() { section(&mut y, &mut margin, icon, label); }
                y += margin;
                for line in items.chunks(if grid { cols } else { 1 }) {
                    let h = if grid { 220. } else { 56. };
                    if draw && self.visible(q.y + y - 20., h + 40.) {
                        for (i, n) in line.iter().enumerate() { if grid { self.note_card(self.at(q, x0 + i as f32 * (cw + z.gap), y, cw, h), n) } else { self.note_row(self.at(q, x0, y, w, h), n) } }
                    }
                    y += h + if grid { z.gap } else { 4. };
                }
                y -= if grid { z.gap } else { 4. };
                margin = 18.;
            }
        }
        // the padding of the scrolled box holds the last margin apart from it
        y + margin + z.pad
    }
    fn visible(&self, y: f32, h: f32) -> bool { let k = self.clip.get(); y + h > k.y && y < k.y + k.h }

    fn group_head(&self, q: R, x0: f32, w: f32, y: &mut f32, margin: &mut f32, x: &Value, n: usize, draw: bool) {
        let (g, c, ar) = (&self.g, &self.c, self.ar);
        *y += margin.max(14.);
        let ch = if s(x, "cover").is_empty() { 0. } else { 64. };
        let h = ch + 42.;
        if draw && self.visible(q.y + *y, h) {
            let b = self.at(q, x0, *y, w, h);
            let hot = self.hot(b, Act::Nav(Filter::Group(s(x, "id").into())));
            g.fill_round(b, 10., c.card);
            if ch > 0. { self.art(s(x, "cover"), r(b.x + 1., b.y + 1., b.w - 2., 64.), [9., 9., 0., 0.]); }
            g.border(b, 10., 1., if hot { c.stroke_strong } else { c.stroke });
            let i = self.at(b, 15., 11. + ch, 20., 20.);
            if s(x, "icon").is_empty() { g.icon("apps", i.inset(1.), c.accent) } else { g.emoji(s(x, "icon"), 20., i) }
            let count = format!("{n} · {}", t("folders", ar));
            let cw = g.width(&count, 12., 400) + 1.;
            g.text(s(x, "name"), Face::Ui, 15., 700, c.text, self.at(b, 45., 1. + ch, w - 75. - cw, 40.), self.start());
            g.text(&count, Face::Ui, 12., 400, c.text3, self.at(b, w - 15. - cw, 1. + ch, cw, 40.), self.start());
        }
        *y += h; *margin = 10.;
    }

    /// A cover with round corners.
    fn art(&self, art: &str, q: R, radii: [f32; 4]) {
        self.g.baked(&format!("{art}|{radii:?}"), q, None, |q| if self.g.clip_round(q, radii).is_ok() { cover(&self.g, &self.store, art, q); self.g.unclip_round(); });
    }
    /// The note's colour along the start side of its box.
    fn stripe(&self, name: &str, k: crate::gfx::Color, b: R, radius: f32) {
        let ar = self.ar;
        self.g.baked(&format!("stripe {name} {ar}"), self.at(b, 0., 0., 4., b.h), None, |q| if self.g.clip_round(r(if ar { q.x - 36. } else { q.x }, q.y, 40., q.h), [radius; 4]).is_ok() { self.g.fill(q, k); self.g.unclip_round(); });
    }
    /// How far the mouse has brought a card forward, 0 to 1.
    fn lifted(&self, b: R, act: Act) -> f32 {
        let hot = self.hot(b, act.clone());
        self.motion.ease(&format!("card {act:?}"), hot as u8 as f32, 120.)
    }
    fn frame(&self, b: R, k: f32, back: crate::gfx::Color, radius: f32, lift: bool) -> R {
        let (g, c) = (&self.g, &self.c);
        let px = g.dpi();
        let b = if lift { R { y: b.y - (k * px).round() / px, ..b } } else { b };
        if k > 0. { g.shadow(b, radius, 8., 16., fade(c.shadow, k)); }
        g.fill_round(b, radius, back);
        b
    }
    /// The box that selects a card, shown while the mouse is on it.
    fn select_box(&self, b: R, k: f32, key: String) {
        let (g, c) = (&self.g, &self.c);
        let on = self.sel.contains(&key);
        let k = if self.sel.is_empty() { k } else { 1. };
        if k <= 0. { return }
        self.hot(b, Act::Select(key));
        if on {
            g.fill_round(b, 6., c.accent);
            let at = |x: f32, y: f32| (b.x + 4. + x * 14. / 16., b.y + 4. + y * 14. / 16.);
            g.line(at(3., 8.5), at(6.5, 12.), 1.8, c.accent_text); g.line(at(6.5, 12.), at(13., 4.5), 1.8, c.accent_text);
            return;
        }
        g.shadow(b, 6., 1., 3., [0., 0., 0., 0.15 * k]);
        g.fill_round(b, 6., fade(c.card, k));
        g.border(b, 6., 1.5, fade(c.stroke_strong, k));
    }

    fn folder_card(&self, b: R, f: &str) {
        let (g, c) = (&self.g, &self.c);
        if !self.visible(b.y - 20., b.h + 40.) { return }
        let k = self.lifted(b, Act::Card(f.into()));
        if k == 0. && self.gliding() && self.sel.is_empty() { g.baked(&format!("card folder {f}"), b, Some(c.layer), |b| self.folder_card_at(b, f, 0.)) } else { self.folder_card_at(b, f, k) }
    }
    fn folder_card_at(&self, b: R, f: &str, k: f32) {
        let (g, c, ar) = (&self.g, &self.c, self.ar);
        let b = self.frame(b, k, c.card, 8., false);
        let i = b.inset(1.);
        let art = self.meta(f, "cover");
        let icon = self.meta(f, "icon");
        let place = if art.is_empty() { self.at(i, 16., 18., 40., 40.) } else {
            self.art(art, r(i.x, i.y, i.w, 70.), [7., 7., 0., 0.]);
            self.at(i, 16., 98., 40., 40.)
        };
        if art.is_empty() { g.fill_round(place, 10., c.hover); } else { g.shadow(place, 10., 2., 6., [0., 0., 0., 0.15]); g.fill_round(place, 10., c.card); }
        if icon.is_empty() { g.icon("folder", place.inset(9.), c.accent) } else { g.emoji(icon, 22., place) }
        // small covers of the notes inside
        let mut room = i.w - 84.;
        if art.is_empty() {
            let own: Vec<&Value> = self.notes.iter().filter(|n| s(n, "folder") == f && !(s(n, "cover").is_empty() && s(n, "thumb").is_empty())).take(3).collect();
            if !own.is_empty() { room -= 12. + own.len() as f32 * 16.; }
            for (j, n) in own.iter().enumerate() {
                let p = self.at(i, i.w - 16. - 26. - (own.len() - 1 - j) as f32 * 16., 21., 26., 34.);
                g.shadow(p, 4., 1., 3., [0., 0., 0., 0.15]);
                g.fill_round(p, 4., c.card);
                let art = if s(n, "cover").is_empty() { s(n, "thumb") } else { s(n, "cover") };
                self.art(art, p.inset(2.), [2.; 4]);
            }
        }
        let ty = place.y - b.y + 3.;
        g.text(f, Face::Ui, 14., 600, c.text, self.at(b, 69., ty, room, 19.), self.own(f));
        g.text(&count_text(self.count_in(f), ar), Face::Ui, 12., 400, c.text3, self.at(b, 69., ty + 21., room, 16.), self.start());
        self.edge(b, 8., mix(c.stroke, c.stroke_strong, k), &format!("f:{f}"));
        self.select_box(self.at(b, 9., 9., 22., 22.), k, format!("f:{f}"));
    }
    /// The border of a card, or the ring around a chosen one.
    fn edge(&self, b: R, radius: f32, c: crate::gfx::Color, key: &str) { if self.sel.iter().any(|x| x == key) { self.g.border(b, radius, 2., self.c.accent) } else { self.g.border(b, radius, 1., c) } }
    fn folder_row(&self, b: R, f: &str) {
        let (g, c) = (&self.g, &self.c);
        if !self.visible(b.y, b.h) { return }
        let hot = self.hot(b, Act::Card(f.into()));
        self.row(&format!("f:{f}"), b, hot, self.meta(f, "icon"), self.meta(f, "cover"), "folder");
        let meta = count_text(self.count_in(f), self.ar);
        let w = g.width(&meta, 12., 400) + 1.;
        g.text(&meta, Face::Ui, 12., 400, c.text3, self.at(b, b.w - 45. - w, 0., w, 56.), self.start());
        g.text(f, Face::Ui, 14., 600, c.text, self.at(b, 61., 0., b.w - 120. - w, 56.), self.own(f));
    }
    fn row(&self, key: &str, b: R, hot: bool, icon: &str, art: &str, fallback: &'static str) {
        let (g, c) = (&self.g, &self.c);
        g.fill_round(b, 6., if hot { c.card_hover } else { c.card });
        self.edge(b, 6., c.stroke, key);
        let i = self.at(b, 15., 12., 32., 32.);
        if art.is_empty() || !icon.is_empty() && fallback == "note" { g.fill_round(i, 6., c.hover); }
        else { self.art(art, i, [6.; 4]); }
        if !icon.is_empty() { g.emoji(icon, 18., i) } else if art.is_empty() { g.icon(fallback, i.inset(8.), c.text) }
        self.select_box(self.at(b, b.w - 33., 17., 22., 22.), self.motion.ease(&format!("row {key}"), hot as u8 as f32, 120.), key.into());
    }

    pub fn display_title(&self, n: &Value) -> String {
        if !s(n, "title").is_empty() { return s(n, "title").into() }
        s(n, "preview").lines().map(str::trim).find(|l| !l.is_empty()).map_or(t("untitled", self.ar).into(), |l| l.chars().take(60).collect())
    }
    fn preview(n: &Value) -> Vec<&str> {
        let mut l: Vec<&str> = s(n, "preview").lines().filter(|l| !l.is_empty()).collect();
        if s(n, "title").is_empty() && !l.is_empty() { l.remove(0); }
        l
    }
    fn note_row(&self, b: R, n: &Value) {
        let (g, c, ar) = (&self.g, &self.c, self.ar);
        let hot = self.hot(b, Act::Note(s(n, "id").into()));
        let art = if s(n, "cover").is_empty() { s(n, "thumb") } else { s(n, "cover") };
        self.row(&format!("n:{}", s(n, "id")), b, hot, s(n, "icon"), art, "note");
        if let Some(k) = crate::svg::color(s(n, "color")) { self.stripe(s(n, "color"), k, b.inset(1.), 5.); }
        // date, folder and pin from the far end
        let mut x = b.w - 45.;
        let mut parts = vec![look::date(n["updated"].as_f64().unwrap_or(0.), true, ar)];
        if !s(n, "folder").is_empty() && !matches!(self.filter, Filter::Folder(_)) { parts.push(s(n, "folder").into()); }
        for p in &parts { let w = g.width(p, 12., 400) + 1.; x -= w; g.text(p, Face::Ui, 12., 400, c.text3, self.at(b, x, 0., w, 56.), self.start()); x -= 10.; }
        if Self::pinned(n) { x -= 13.; g.icon("pin", self.at(b, x, 21.5, 13., 13.), c.accent); x -= 10.; }
        let w = x - 61. - 4.;
        let title = self.display_title(n);
        g.text(&title, Face::Ui, 14., 600, c.text, self.at(b, 61., 10.5, w, 19.), self.own(&title));
        let p = Self::preview(n).join(" ");
        g.text(&p, Face::Ui, 12.5, 400, c.text2, self.at(b, 61., 29.5, w, 16.), self.own(&p));
    }

    fn note_card(&self, b: R, n: &Value) {
        let id = s(n, "id");
        let k = self.lifted(b, Act::Note(id.into()));
        // while the page glides, a card is drawn once and then only moved
        if k == 0. && self.gliding() && self.sel.is_empty() { self.g.baked(&format!("card {id}"), b, Some(self.c.layer), |b| self.note_card_at(b, n, 0.)) } else { self.note_card_at(b, n, k) }
    }
    fn note_card_at(&self, b: R, n: &Value, k: f32) {
        let ar = self.ar;
        let (g, paper) = (&self.g, s(n, "paper"));
        let c = if paper.is_empty() { self.c } else { self.c.on_paper(paper) };
        let back = crate::svg::color(paper).unwrap_or(c.card);
        let b = self.frame(b, k, back, 8., true);
        let i = b.inset(1.);
        let art = if s(n, "cover").is_empty() { s(n, "thumb") } else { s(n, "cover") };
        let pattern = s(n, "pattern");
        if !pattern.is_empty() { g.baked(&format!("paper {pattern}"), i, None, |q| if g.clip_round(q, [7.; 4]).is_ok() { look::pattern(g, pattern, q, 0.); g.unclip_round(); }); }
        if !art.is_empty() {
            self.art(art, r(i.x, i.y, i.w, 92.), [7., 7., 0., 0.]);
            g.fill(r(i.x, i.y + 91., i.w, 1.), c.stroke);
        }
        if let Some(k) = crate::svg::color(s(n, "color")) { self.stripe(s(n, "color"), k, i, 7.); }
        let icon = s(n, "icon");
        let mut y = if art.is_empty() { 12. } else { 104. };
        if !icon.is_empty() {
            if art.is_empty() { g.emoji(icon, 28., self.at(i, 14., 12., 38.5, 28.)); y = 46.; }
            else { g.emoji(icon, 28., self.at(i, 12., 70., 38.5, 28.)); y = 114.; }
        }
        let w = i.w - 28.;
        let title = self.display_title(n);
        g.text(&title, Face::Ui, 14.5, 600, c.text, self.at(i, 14., y, w, 20.), self.own(&title));
        y += 26.;
        let foot = i.h - 27.;
        let area = self.at(i, 14., y, w, foot - 6. - y);
        g.clip(area);
        let mut ly = area.y;
        for line in Self::preview(n).iter().take(8) {
            if ly > area.y + area.h { break }
            let u: Vec<u16> = line.encode_utf16().collect();
            let Some((l, h)) = g.paragraph(&u, 12.5, 19.375, w, crate::doc::direction(&u).unwrap_or(false)) else { break };
            g.text_at(&l, area.x, ly, c.text2);
            ly += h;
        }
        g.unclip();
        // date · folder
        let when = if n["trashedAt"].as_f64().unwrap_or(0.) > 0. { &n["trashedAt"] } else { &n["updated"] };
        let mut x = 14.;
        let put = |x: &mut f32, s: &str| { let w = g.width(s, 11.5, 400); g.text(s, Face::Ui, 11.5, 400, c.text3, self.at(i, *x, foot, w + 1., 15.), self.start()); *x += w; };
        put(&mut x, &look::date(when.as_f64().unwrap_or(0.), false, ar));
        let f = s(n, "folder");
        if !f.is_empty() && !matches!(self.filter, Filter::Folder(_)) {
            x += 9.; put(&mut x, "·"); x += 9.;
            let e = self.meta(f, "icon");
            if e.is_empty() { g.icon("folder", self.at(i, x, foot + 1.5, 12., 12.), c.text3); x += 18.; } else { g.emoji(e, 11.5, self.at(i, x, foot, 15.8, 15.)); x += 15.8; }
            put(&mut x, f);
        }
        if Self::pinned(n) {
            let q = self.at(i, i.w - 32., 8., 24., 24.);
            g.circle(q.x + 12., q.y + 12., 13., c.stroke);
            g.circle(q.x + 12., q.y + 12., 12., c.card);
            g.icon("pin", q.inset(5.5), c.accent);
        }
        let key = format!("n:{}", s(n, "id"));
        self.edge(b, 8., mix(c.stroke, c.stroke_strong, k), &key);
        self.select_box(self.at(b, 9., 9., 22., 22.), k, key);
    }
}
