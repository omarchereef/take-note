//! The settings page, tabs of text files, and what is kept from one start to the next.
use crate::{
    acts::SIZES,
    doc::{direction, Doc, Pos},
    files,
    gfx::{fade, r, Face, R},
    library::s,
    look::{t, with, DARK, LIGHT},
    note::{File, Open},
    over::Item,
    spell::Speller,
    update::{self, News},
    ui::{Act, App, Filter, Focus},
};
use serde_json::{json, Value};
use windows::{
    core::{w, HSTRING, PCWSTR},
    Win32::{Foundation::*, Graphics::Dwm::*, Storage::FileSystem::*, System::Threading::*, UI::{HiDpi::GetDpiForWindow, WindowsAndMessaging::*}},
};

/// Other programs changed the notes folder.
pub const CHANGED: u32 = WM_APP + 2;
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Dark when the setting says so, or Windows itself.
pub fn is_dark(settings: &Value) -> bool {
    use windows::Win32::System::Registry::*;
    match s(settings, "theme") {
        "dark" => true, "light" => false,
        _ => { let (mut v, mut n) = (1u32, 4u32); unsafe { let _ = RegGetValueW(HKEY_CURRENT_USER, w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"), w!("AppsUseLightTheme"), RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as _), Some(&mut n)); } v == 0 }
    }
}
pub fn is_arabic(settings: &Value) -> bool { match s(settings, "uiLanguage") { "ar" => true, "en" => false, _ => (unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() } & 0x3ff) == 1 } }
/// The bar and the frame that Windows draws follow the theme.
pub fn frame_theme(h: HWND, dark: bool) { let on = windows::core::BOOL(dark as i32); unsafe { let _ = DwmSetWindowAttribute(h, DWMWA_USE_IMMERSIVE_DARK_MODE, &on as *const _ as _, 4); } }

/// Tells the window when notes or folders change in `root`. Ends with the window.
pub fn watch(h: HWND, root: std::path::PathBuf, turn: std::sync::Arc<std::sync::atomic::AtomicU32>) {
    use std::sync::atomic::Ordering::SeqCst;
    let mine = turn.fetch_add(1, SeqCst) + 1;
    let window = h.0 as usize;
    // it only waits: a small stack is enough
    let _ = std::thread::Builder::new().stack_size(64 << 10).spawn(move || unsafe {
        let Ok(k) = FindFirstChangeNotificationW(&HSTRING::from(root.as_path()), true, FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_DIR_NAME | FILE_NOTIFY_CHANGE_LAST_WRITE) else { return };
        while turn.load(SeqCst) == mine {
            let r = WaitForSingleObject(k, 1000);
            if r == WAIT_TIMEOUT { continue }
            if r != WAIT_OBJECT_0 { break }
            if !crate::store::muted() {
                // changes often come in groups
                Sleep(400);
                if PostMessageW(Some(HWND(window as _)), CHANGED, WPARAM(0), LPARAM(0)).is_err() { break }
            }
            if FindNextChangeNotification(k).is_err() { break }
        }
        let _ = FindCloseChangeNotification(k);
    });
}

impl App {
    // ---------- settings ----------
    /// Makes a changed setting seen at once.
    pub fn apply(&mut self, k: &str) {
        match k {
            "theme" => {
                self.dark = is_dark(&self.settings);
                self.c = if self.dark { DARK } else { LIGHT };
                frame_theme(self.g.hwnd, self.dark);
                self.g.unbake("");
                for o in &mut self.tabs { o.drop_layouts(); }
            }
            "spellcheck" => for o in &mut self.tabs { o.respell(); },
            "uiLanguage" => { self.ar = is_arabic(&self.settings); self.g.unbake(""); for o in &mut self.tabs { o.drop_layouts(); } }
            "fontFamily" | "fontSize" | "fontWeight" | "wordWrap" => {
                for o in &mut self.tabs { o.measure(&self.settings); }
                if self.active.is_some() { self.use_font(); } else { let f = s(&self.settings, "fontFamily").to_string(); if self.in_settings { self.g.set_note_font(&f); } }
            }
            _ => {}
        }
        self.redraw();
    }
    pub fn show_settings(&mut self) {
        if self.in_settings { let back = self.back.filter(|i| *i < self.tabs.len()); return self.activate(back) }
        let back = self.active;
        self.activate(None);
        self.back = back;
        self.in_settings = true;
        self.lib_scroll = self.scroll.replace(0.);
        let f = s(&self.settings, "fontFamily").to_string();
        self.g.set_note_font(&f);
        self.redraw();
    }
    /// The choices of a setting: value, name.
    fn choices(&self, k: &str) -> Vec<(Value, String)> {
        let ar = self.ar;
        let words = |all: &[(&str, &str)]| all.iter().map(|(v, l)| ((*v).into(), t(l, ar).to_string())).collect();
        match k {
            "theme" => words(&[("system", "themeSystem"), ("light", "themeLight"), ("dark", "themeDark")]),
            "uiLanguage" => vec![("en".into(), "English".into()), ("ar".into(), "العربية".into())],
            "newTabType" => words(&[("note", "newTabNote"), ("text", "newTabText")]),
            "fontFamily" => self.font_names().into_iter().map(|f| { let l = if f == "TN Plex Arabic" { t("plex", ar).to_string() } else { f.clone() }; (f.into(), l) }).collect(),
            "fontWeight" => (1..10).map(|n| ((n * 100).into(), t(&format!("w{}", n * 100), ar).to_string())).collect(),
            _ => SIZES.iter().map(|n| ((*n).into(), n.to_string())).collect(),
        }
    }
    pub fn choose_menu(&self, k: &'static str) -> Vec<Item> {
        let now = &self.settings[k];
        self.choices(k).into_iter().map(|(v, l)| Item::check(l, "", v == *now || v.as_f64().is_some() && v.as_f64() == now.as_f64(), Act::Set(k, v))).collect()
    }
    /// A box that opens a list, as in the command bar.
    pub fn select_box(&self, b: R, label: &str, act: Act) {
        let (g, c) = (&self.g, &self.c);
        self.hot(b, act);
        g.fill_round(b, 4., c.layer2);
        g.border(b, 4., 1., c.stroke);
        g.fill(r(b.x + 3., b.y + b.h - 1., b.w - 6., 1.), c.stroke_strong);
        // long names are cut at the arrow, on the end side
        let q = self.at(b, 11., 0., b.w - 32., b.h);
        g.clip(q);
        let fw = g.width(label, 13., 400) + 2.;
        g.text(label, Face::Ui, 13., 400, c.text, self.at(b, 11., 0., fw.max(q.w), b.h), self.start());
        g.unclip();
        let a = self.at(b, b.w - 17., b.h / 2. - 4., 10., 8.);
        let (ax, ay) = (a.x, a.y);
        g.line((ax + 1.5, ay + 2.2), (ax + 5., ay + 5.7), 1.8, c.text); g.line((ax + 5., ay + 5.7), (ax + 8.5, ay + 2.2), 1.8, c.text);
    }
    fn toggle(&self, b: R, k: &'static str) {
        let (g, c) = (&self.g, &self.c);
        let on = self.settings[k] != false;
        self.hot(b, Act::Flip(k));
        let m = self.motion.ease(&format!("toggle {k}"), on as u8 as f32, 150.);
        if m < 1. { g.border(b, 10., 1., fade(c.text2, 1. - m)); }
        if m > 0. { g.fill_round(b, 10., fade(c.accent, m)); }
        let d = self.at(b, 4. + 20. * m, 4., 12., 12.);
        g.circle(d.x + 6., d.y + 6., 6., crate::gfx::mix(c.text2, c.accent_text, m));
    }
    pub fn paint_settings(&self, v: R) {
        let (g, c, ar) = (&self.g, &self.c, self.ar);
        self.view_h.set(v.h);
        self.page.set(v);
        g.clip(v);
        let old = self.clip.replace(v);
        let scrolls = self.content_h.get() > v.h;
        let full = v.w - if scrolls { 12. } else { 0. };
        let w = full.min(1000.) - 72.;
        let x = v.x + (full - w) / 2. + if ar && scrolls { 12. } else { 0. };
        let y = Cell::new(v.y - self.whole(self.scroll.get()));
        let top = y.get();
        let down = |h: f32| y.replace(y.get() + h);
        down(26.);
        g.text(t("settings", ar), Face::Ui, 28., 600, c.text, r(x, y.get(), w, 37.), self.start());
        down(37. + 18.);
        let first = Cell::new(true);
        let section = |k: &str| {
            // margins of neighbours fall together
            down(if first.replace(false) { 4. } else { 19. });
            g.text(t(k, ar), Face::Ui, 14., 600, c.text, r(x, y.get(), w, 19.), self.start());
            down(19. + 8.);
        };
        /// What stands at the end of a card.
        enum End { None, Pick(&'static str), Turn(&'static str), Dir, Check }
        let card = |icon: &'static str, title: &str, desc: &str, end: End| {
            let room = match end { End::Pick(_) => 216., End::Turn(_) => 56., End::Dir => 46. + 6. + self.button_w(t("change", ar), "", false) + 16., End::Check => self.button_w(t("checkNow", ar), "", false) + 16., End::None => 0. };
            let (start, tw) = (19. + if icon == "logo" { 40. } else { 20. } + 16., w - 38. - 36. - room - if icon == "logo" { 20. } else { 0. });
            let mut text = None;
            if !desc.is_empty() { let u: Vec<u16> = desc.encode_utf16().collect(); text = g.paragraph(&u, 12., 16., tw, ar); }
            let th = 19. + text.as_ref().map_or(0., |d| d.1 + 2.);
            let h = (th + 26.).max(66.);
            let b = r(x, down(h + 3.), w, h);
            if b.y > v.y + v.h || b.y + h < v.y { return }
            g.fill_round(b, 6., c.card);
            g.border(b, 6., 1., c.stroke);
            if icon == "logo" { g.embedded("logo big", crate::ui::LOGO, self.at(b, 19., (h - 40.) / 2., 40., 40.)); } else { g.icon(icon, self.at(b, 19., (h - 20.) / 2., 20., 20.), c.text); }
            let ty = (h - th) / 2.;
            g.text(title, Face::Ui, 14., if icon == "logo" { 600 } else { 400 }, c.text, self.at(b, start, ty, tw, 19.), self.start());
            if let Some((l, _)) = &text { let q = self.at(b, start, ty + 21., tw, 0.); g.text_at(l, q.x, q.y, c.text2); }
            match end {
                End::None => {}
                End::Pick(k) => {
                    let now = &self.settings[k];
                    // the long list of fonts is only read when it opens
                    let label = match k { "fontFamily" => if now == "TN Plex Arabic" { t("plex", ar).into() } else { now.as_str().unwrap_or("").to_string() }, _ => self.choices(k).into_iter().find(|x| x.0 == *now || x.0.as_f64().is_some() && x.0.as_f64() == now.as_f64()).map_or(String::new(), |x| x.1) };
                    self.select_box(self.at(b, w - 19. - 200., (h - 32.) / 2., 200., 32.), &label, Act::Choose(k));
                }
                End::Turn(k) => self.toggle(self.at(b, w - 19. - 40., (h - 20.) / 2., 40., 20.), k),
                End::Dir => {
                    let cw = self.button_w(t("change", ar), "", false);
                    self.button(self.at(b, w - 19. - cw, (h - 32.) / 2., cw, 32.), t("change", ar), "", 0, Act::PickDir);
                    self.button(self.at(b, w - 19. - cw - 52., (h - 32.) / 2., 46., 32.), "", "folder_open", 0, Act::OpenDir);
                }
                End::Check => { let cw = self.button_w(t("checkNow", ar), "", false); self.button(self.at(b, w - 19. - cw, (h - 32.) / 2., cw, 32.), t("checkNow", ar), "", 0, Act::Update); }
            }
        };
        section("appearance");
        card("color", t("theme", ar), t("themeDesc", ar), End::Pick("theme"));
        card("text_paragraph_direction", t("language", ar), t("languageDesc", ar), End::Pick("uiLanguage"));
        section("textFormatting");
        card("text_font", t("defaultFont", ar), t("defaultFontDesc", ar), End::Pick("fontFamily"));
        card("text_bold", t("weight", ar), "", End::Pick("fontWeight"));
        card("text_font_size", t("size", ar), "", End::Pick("fontSize"));
        let size = self.settings["fontSize"].as_f64().unwrap_or(16.) as f32;
        let sample: Vec<u16> = t("fontPreview", ar).encode_utf16().collect();
        let rtl = direction(&sample).unwrap_or(ar);
        if let Ok(l) = g.layout(&sample, Face::Note, size, self.settings["fontWeight"].as_f64().unwrap_or(400.) as u16, 0., w - 38., rtl) {
            let h = crate::gfx::measure(&l).1 + 30.;
            let b = r(x, down(h + 3.), w, h);
            g.fill_round(b, 6., c.card);
            g.border(b, 6., 1., c.stroke);
            g.text_at(&l, b.x + 19., b.y + 15., c.text);
        }
        card("text_align_left", t("wordWrap", ar), t("wordWrapDesc", ar), End::Turn("wordWrap"));
        card("text_underline", t("spellcheck", ar), t("spellcheckDesc", ar), End::Turn("spellcheck"));
        section("storage");
        card("folder", t("notesDir", ar), &format!("\u{200e}{}\u{200e}", self.store.root().to_string_lossy()), End::Dir);
        section("behavior");
        card("arrow_reset", t("restoreSession", ar), t("restoreSessionDesc", ar), End::Turn("restoreSession"));
        card("add", t("newTabType", ar), "", End::Pick("newTabType"));
        card("info", t("statusBar", ar), t("statusBarDesc", ar), End::Turn("showStatusBar"));
        card("arrow_download", t("checkUpdates", ar), "", End::Turn("checkUpdates"));
        section("about");
        card("logo", &format!("TakeNote v{VERSION}"), &format!("{}\n{}", t("aboutText", ar), t("madeBy", ar)), End::Check);
        let b = r(x, down(69.), w, 66.);
        g.fill_round(b, 6., c.card);
        g.border(b, 6., 1., c.stroke);
        g.icon("heart", self.at(b, 19., 23., 20., 20.), c.text);
        let mut lx = 55.;
        for (label, act) in [(t("github", ar).to_string(), Act::Url("https://github.com/omarchereef/take-note")), (format!("{} ♥", t("support", ar)), Act::Support)] {
            let lw = g.width(&label, 14., 400) + 2.;
            let q = self.at(b, lx, 23., lw, 20.);
            if self.hot(q, act) { g.fill(r(q.x, q.y + 18., lw - 1., 1.), c.accent); }
            g.text(&label, Face::Ui, 14., 400, c.accent, q, self.start());
            lx += lw + 24.;
        }
        down(57.);
        self.content_h.set(y.get() - top);
        g.unclip();
        self.clip.set(old);
        self.scrollbar(v, self.scroll.get(), self.content_h.get());
    }
    /// Another notes folder was chosen; the question what happens to the notes comes first.
    pub fn ask_dir(&mut self, dir: String) {
        if std::path::Path::new(&dir) == self.store.root() { return }
        let ar = self.ar;
        self.question(t("moveNotesTitle", ar).into(), t("moveNotesText", ar).into(), vec![(t("moveNotes", ar).into(), Some(Act::UseDir(dir.clone(), true)), true, false), (t("no", ar).into(), Some(Act::UseDir(dir, false)), false, false), (t("cancel", ar).into(), None, false, false)]);
    }
    pub fn use_dir(&mut self, dir: &str, take: bool) {
        self.save_all();
        // an open watcher blocks moving what the folder holds
        self.watcher.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        std::thread::sleep(std::time::Duration::from_millis(1100));
        match self.store.change_notes_dir(dir.as_ref(), take) { Ok(v) => self.settings = v, Err(e) => self.toast(format!("{e:?}"), None) }
        self.start_watch();
        // tabs of notes that are not there any more close
        for i in (0..self.tabs.len()).rev() {
            if self.tabs[i].file.is_some() { continue }
            match self.store.read_note(self.tabs[i].text("id")) {
                Ok(Some(n)) => { let z = self.tabs[i].zoom; self.tabs[i] = Open::new(n, &self.settings, &self.g, &self.store); self.tabs[i].zoom = z; self.tabs[i].measure(&self.settings); }
                _ => { self.tabs.remove(i); self.back = None; }
            }
        }
        self.refresh();
    }
    /// Another program changed notes: the library follows, and open notes that are not being edited are read again.
    pub fn changed_outside(&mut self) {
        for i in 0..self.tabs.len() {
            let o = &self.tabs[i];
            if o.file.is_some() || o.touched { continue }
            let Ok(Some(n)) = self.store.read_note(o.text("id")) else { continue };
            if n["updated"] == o.note["updated"] || n["html"] == o.note["html"] { continue }
            let (z, scroll, caret) = (o.zoom, o.scroll, o.doc.caret);
            let mut o = Open::new(n, &self.settings, &self.g, &self.store);
            o.zoom = z;
            o.scroll = scroll;
            o.measure(&self.settings);
            if caret.p < o.doc.paras.len() { let at = Pos { p: caret.p, i: caret.i.min(o.doc.len(caret.p)) }; o.doc.caret = at; o.doc.anchor = at; }
            self.tabs[i] = o;
        }
        self.refresh();
    }
    pub fn start_watch(&self) { watch(self.g.hwnd, self.store.root().to_path_buf(), self.watcher.clone()); }

    // ---------- text files ----------
    pub fn is_file(&self) -> bool { self.active.is_some_and(|i| self.tabs[i].file.is_some()) }
    pub fn new_text(&mut self) {
        let f = File { name: t("untitled", self.ar).into(), eol: "CRLF".into(), encoding: "UTF-8".into(), ..Default::default() };
        let o = Open::text_file("", f, &self.settings);
        self.tabs.push(o);
        self.activate(Some(self.tabs.len() - 1));
    }
    /// Opens a file of the disk: a note is taken into the library, everything else is shown as text.
    pub fn open_path(&mut self, p: &str) {
        if p.to_lowercase().ends_with(".tnote") {
            return match self.store.import_tnote(p.as_ref()) { Ok(id) => { self.refresh(); self.open_note(&id) } Err(_) => self.toast(format!("{}: {p}", t("fileChanged", self.ar)), None) }
        }
        if let Some(i) = self.tabs.iter().position(|o| o.file.as_ref().is_some_and(|f| !f.path.is_empty() && f.path.to_lowercase() == p.to_lowercase())) { return self.activate(Some(i)) }
        let Ok(v) = files::read(p.as_ref()) else { return self.toast(format!("{}: {p}", t("fileChanged", self.ar)), None) };
        let f = File { path: p.into(), name: s(&v, "name").into(), eol: s(&v, "eol").into(), encoding: s(&v, "encoding").into(), ..Default::default() };
        let o = Open::text_file(s(&v, "text"), f, &self.settings);
        // an empty tab without a file makes room, as in Notepad
        let i = match self.active.filter(|i| self.tabs[*i].file.as_ref().is_some_and(|f| f.path.is_empty()) && self.tabs[*i].bare()) { Some(i) => { self.tabs[i] = o; i } None => { self.tabs.push(o); self.tabs.len() - 1 } };
        self.activate(Some(i));
    }
    /// Writes the text file of tab `i`, or asks first where to. `close`: the tab goes away afterwards.
    pub fn save_file(&mut self, i: usize, other: bool, close: bool) {
        let Some(f) = self.tabs.get(i).and_then(|o| o.file.as_ref()) else { return };
        if f.path.is_empty() || other {
            let name = if f.path.is_empty() && f.name == t("untitled", self.ar) {
                let first = self.tabs[i].doc.paras.iter().map(|p| String::from_utf16_lossy(&p.text)).find(|l| !l.trim().is_empty()).unwrap_or_default();
                let first: String = first.trim().chars().take(40).filter(|c| !"\\/:*?\"<>|".contains(*c)).collect();
                format!("{}.txt", if first.is_empty() { "Untitled" } else { &first })
            } else { f.name.clone() };
            return self.job(crate::acts::Job::File(i, name, close));
        }
        let path = f.path.clone();
        self.write_file(i, &path, close);
    }
    pub fn write_file(&mut self, i: usize, path: &str, close: bool) {
        let Some(o) = self.tabs.get_mut(i) else { return };
        let Some(f) = &mut o.file else { return };
        match files::write(path.as_ref(), &o.doc.to_text(), &f.eol, &f.encoding) {
            Ok(v) => { f.path = path.into(); f.name = s(&v, "name").into(); f.saved = o.doc.text_hash(); f.dirty = false; if close { self.drop_tab(i); } self.save_soon(); }
            Err(e) => self.toast(e, None),
        }
        self.redraw();
    }
    /// True when the tab may close at once; otherwise the question is on the screen.
    pub fn may_close(&mut self, i: usize) -> bool {
        let o = &self.tabs[i];
        let Some(f) = &o.file else { return true };
        if !f.dirty || o.bare() && f.path.is_empty() { return true }
        let (ar, name) = (self.ar, o.name(self.ar));
        self.activate(Some(i));
        self.question("TakeNote".into(), with("unsavedText", ar, &name), vec![(t("save", ar).into(), Some(Act::SaveFile(i, false, true)), true, false), (t("dontSave", ar).into(), Some(Act::Forget(i)), false, false), (t("cancel", ar).into(), None, false, false)]);
        false
    }

    // ---------- from one start to the next ----------
    pub fn save_session(&mut self) {
        let id = |i: usize| format!("t{i}");
        let filter = match &self.filter { Filter::All => json!({ "type": "all", "folder": "" }), Filter::Pinned => json!({ "type": "pinned", "folder": "" }), Filter::Trash => json!({ "type": "trash", "folder": "" }), Filter::Folder(f) => json!({ "type": "folder", "folder": f }), Filter::Group(g) => json!({ "type": "group", "group": g }) };
        let tabs: Vec<Value> = self.tabs.iter().enumerate().map(|(i, o)| {
            let zoom = (o.zoom * 10.).round() as f64 / 10.;
            let Some(f) = &o.file else { return json!({ "id": id(i), "type": "note", "zoom": zoom, "noteId": o.text("id"), "scroll": o.scroll.round() }) };
            let mut v = json!({ "id": id(i), "type": "file", "zoom": zoom, "dir": match f.dir { None => "auto", Some(true) => "rtl", _ => "ltr" }, "name": f.name, "dirty": f.dirty, "eol": f.eol, "encoding": f.encoding, "sel": [o.doc.offset(o.doc.selection().0), o.doc.offset(o.doc.selection().1)], "scroll": o.scroll.round() });
            if !f.path.is_empty() { v["filePath"] = f.path.clone().into(); }
            if f.dirty || f.path.is_empty() { v["content"] = o.doc.to_text().into(); }
            v
        }).collect();
        let now = if self.in_settings { self.back } else { self.active };
        let v = json!({ "v": 1, "view": if self.active.is_some() { "editor" } else { "library" }, "active": now.map_or("home".into(), id), "libFilter": filter, "tabs": tabs });
        if v != self.session { let _ = self.store.save_session(&v); self.session = v; }
    }
    pub fn restore_session(&mut self) {
        if self.settings["restoreSession"] == false { return }
        let v = self.store.load_session();
        let k = &v["libFilter"];
        self.filter = match s(k, "type") { "pinned" => Filter::Pinned, "trash" => Filter::Trash, "folder" if self.folders.iter().any(|f| f == s(k, "folder")) => Filter::Folder(s(k, "folder").into()), "group" if self.groups.iter().any(|g| s(g, "id") == s(k, "group")) => Filter::Group(s(k, "group").into()), _ => Filter::All };
        let mut open = None;
        for tab in v["tabs"].as_array().into_iter().flatten() {
            let o = if s(tab, "type") == "note" {
                match self.store.read_note(s(tab, "noteId")) { Ok(Some(n)) => Some(Open::new(n, &self.settings, &self.g, &self.store)), _ => None }
            } else {
                let (path, dirty) = (s(tab, "filePath"), tab["dirty"] == true);
                let disk = if path.is_empty() { None } else { files::read(path.as_ref()).ok() };
                let own = tab["content"].as_str();
                let mut f = File { path: path.into(), name: s(tab, "name").into(), eol: s(tab, "eol").into(), encoding: s(tab, "encoding").into(), dir: match s(tab, "dir") { "rtl" => Some(true), "ltr" => Some(false), _ => None }, ..Default::default() };
                match (own, disk) {
                    (Some(""), None) if path.is_empty() => None,
                    (Some(text), d) if dirty || d.is_none() => {
                        let mut o = Open::text_file(text, f, &self.settings);
                        let saved = Doc::from_text(d.as_ref().map_or("", |d| s(d, "text"))).text_hash();
                        if let Some(f) = &mut o.file { f.saved = saved; f.dirty = o.doc.text_hash() != saved; }
                        Some(o)
                    }
                    (_, Some(d)) => { f.eol = s(&d, "eol").into(); f.encoding = s(&d, "encoding").into(); Some(Open::text_file(s(&d, "text"), f, &self.settings)) }
                    _ => None,
                }
            };
            let Some(mut o) = o else { continue };
            if let (Some(a), true) = (tab["sel"].as_array(), o.file.is_some()) { let at = |i: usize| a.get(i).and_then(Value::as_u64).unwrap_or(0) as usize; o.doc.anchor = o.doc.at_offset(at(0)); o.doc.caret = o.doc.at_offset(at(1)); }
            o.zoom = tab["zoom"].as_f64().unwrap_or(1.).clamp(0.5, 5.) as f32;
            o.measure(&self.settings);
            o.scroll = tab["scroll"].as_f64().unwrap_or(0.) as f32;
            self.tabs.push(o);
            if s(&v, "view") == "editor" && s(&v, "active") == s(tab, "id") { open = Some(self.tabs.len() - 1); }
        }
        if open.is_some() { self.activate(open); }
    }
    /// Remembers where the window stands, in the way the older versions do.
    /// What the check for updates or the download has to say.
    pub fn news(&mut self) {
        let ar = self.ar;
        for n in update::news() {
            match n {
                News::Found(r) => { self.toast_for(t("updateAvailable", ar).replace("{0}", &r.version), Some((t("updateNow", ar).into(), Act::UpdateNow)), 30_000); self.release = Some(r); }
                News::Latest => if self.asked_update { self.toast(t("upToDate", ar), None) },
                News::NoAnswer => if self.asked_update { self.toast(t("updateFailed", ar), None) },
                News::Percent(p) => self.toast_for(t("downloadingUpdate", ar).replace("{0}", &p.to_string()), None, 600_000),
                News::Failed(e) => self.toast(t("updateError", ar).replace("{0}", &e), None),
                // the installer starts once the window has closed and everything is saved
                News::Ready(f) => { self.toast_for(t("installingUpdate", ar), None, 60_000); self.installer = Some(f); unsafe { let _ = PostMessageW(Some(self.g.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)); } }
            }
        }
        self.asked_update = false;
        self.redraw();
    }
    /// Checks the spelling of what the window shows, unless that is turned off.
    pub fn spell(&mut self) {
        let Some(i) = self.active.filter(|_| !self.in_settings && !self.is_file()) else { return };
        if self.settings["spellcheck"] == false { return }
        let h = self.view().h;
        let window = self.g.hwnd;
        let sp = self.speller.get_or_insert_with(|| Speller::start(window));
        self.tabs[i].spell(sp, h);
    }
    pub fn spelled(&mut self) {
        let mut any = false;
        for (id, wrong) in crate::spell::found() {
            for o in &mut self.tabs { if let Some(l) = o.lines.iter_mut().find(|l| l.asked == id) { any |= l.wrong != wrong; l.wrong = wrong; break } }
        }
        if any { self.redraw() }
    }
    pub fn save_bounds(&mut self) {
        let h = self.g.hwnd;
        let mut b = self.settings["windowBounds"].clone();
        unsafe {
            if IsZoomed(h).as_bool() { if !b.is_object() { b = json!({}); } b["maximized"] = true.into(); } else if !IsIconic(h).as_bool() {
                let (mut q, k) = (RECT::default(), GetDpiForWindow(h) as f64 / 96.);
                if DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut q as *mut _ as _, size_of::<RECT>() as u32).is_err() { return }
                b = json!({ "x": (q.left as f64 / k).round(), "y": (q.top as f64 / k).round(), "width": ((q.right - q.left) as f64 / k).round(), "height": ((q.bottom - q.top) as f64 / k).round(), "maximized": false });
            }
        }
        if b != self.settings["windowBounds"] { self.settings = self.store.set_settings(json!({ "windowBounds": b })); }
    }
    /// Puts dropped files where they belong: pictures into the open note, everything else into tabs.
    pub fn dropped(&mut self, files: Vec<String>, p: (f32, f32)) {
        let picture = |f: &String| { let f = f.to_lowercase(); [".png", ".jpg", ".jpeg", ".gif", ".webp", ".bmp", ".svg"].iter().any(|e| f.ends_with(e)) };
        let (pics, rest): (Vec<String>, Vec<String>) = files.into_iter().partition(picture);
        if !pics.is_empty() && self.active.is_some() && !self.is_file() {
            self.set_focus(Focus::Body);
            if let (true, Some(i), Some(to)) = (self.view().has(p), self.active, self.text_under(p)) { let d = &mut self.tabs[i].doc; d.caret = to; d.anchor = to; }
            self.add_pictures(&pics);
        }
        for f in rest { self.open_path(&f); }
    }
    pub fn caret_line(&self, o: &Open) -> (usize, usize) { let Pos { p, i } = o.doc.selection().0; (p + 1, i + 1) }
}
use std::cell::Cell;

/// Finds a window of TakeNote that already runs and gives it the files to open. True when there is one.
pub fn hand_over(files: &[String]) -> bool {
    use windows::Win32::System::DataExchange::COPYDATASTRUCT;
    unsafe {
        let Ok(h) = FindWindowW(w!("TakeNoteNative"), PCWSTR::null()) else { return false };
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        let text: Vec<u16> = files.join("\n").encode_utf16().collect();
        let d = COPYDATASTRUCT { dwData: 1, cbData: (text.len() * 2) as u32, lpData: text.as_ptr() as _ };
        SendMessageW(h, WM_COPYDATA, Some(WPARAM(0)), Some(LPARAM(&d as *const _ as isize)));
        true
    }
}
/// The path of the picture that the clipboard holds, written to a temporary file.
pub fn clipboard_picture(h: HWND) -> Option<std::path::PathBuf> {
    use windows::Win32::System::{DataExchange::*, Memory::*};
    unsafe {
        let png = RegisterClipboardFormatW(w!("PNG"));
        let dib = 8u32; // CF_DIB
        let kind = if IsClipboardFormatAvailable(png).is_ok() { png } else if IsClipboardFormatAvailable(dib).is_ok() { dib } else { return None };
        OpenClipboard(Some(h)).ok()?;
        let bytes = GetClipboardData(kind).ok().and_then(|d| {
            let m = HGLOBAL(d.0);
            let p = GlobalLock(m) as *const u8;
            let b = (!p.is_null()).then(|| std::slice::from_raw_parts(p, GlobalSize(m)).to_vec());
            let _ = GlobalUnlock(m);
            b
        });
        let _ = CloseClipboard();
        let bytes = bytes?;
        let dir = std::env::temp_dir();
        if kind == png { let p = dir.join(format!("tn-{}.png", crate::store::uid())); std::fs::write(&p, bytes).ok()?; return Some(p) }
        // a picture in memory is a BMP file without its first 14 bytes
        let n = |i: usize| bytes.get(i..i + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        let (head, bits, comp, used) = (n(0)?, n(12)? >> 16, n(16)?, n(32)?);
        let colors = if used > 0 { used } else if bits <= 8 { 1 << bits } else { 0 };
        let at = 14 + head + colors * 4 + if comp == 3 && head == 40 { 12 } else { 0 };
        let mut out = b"BM".to_vec();
        out.extend((bytes.len() as u32 + 14).to_le_bytes()); out.extend([0; 4]); out.extend(at.to_le_bytes()); out.extend(&bytes);
        let (bmp, p) = (dir.join(format!("tn-{}.bmp", crate::store::uid())), dir.join(format!("tn-{}.png", crate::store::uid())));
        std::fs::write(&bmp, out).ok()?;
        let r = crate::gfx::to_png(&bmp, &p);
        let _ = std::fs::remove_file(bmp);
        r.ok()?;
        Some(p)
    }
}
