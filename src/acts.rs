//! What the menus hold and what every command does.
use crate::{
    clean,
    doc::{Doc, Image, Kind},
    edit::{Mark, Op},
    field::Field,
    library::s,
    look::{asset, t, with},
    note::Open,
    pages,
    over::{Dialog, Finding, From, Item, Pop, Popup, Target, Toast, NOTE_COLORS},
    ui::{Act, App, Filter, Focus},
    update,
};
use serde_json::{json, Value};
use windows::{
    core::{Interface, HSTRING, PCWSTR, PWSTR},
    Win32::{
        Foundation::{COLORREF, HWND},
        System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_ALL},
        UI::{Controls::Dialogs::*, Shell::{Common::COMDLG_FILTERSPEC, *}, WindowsAndMessaging::*},
    },
};

/// A question that a window of Windows asks. It runs outside of the App, which goes on painting meanwhile.
#[derive(Clone, Debug)]
pub enum Job { Images(Option<Target>), Tnote(String, String), Txt(String, String), Color, Open, Folder, /// tab, suggested name, whether the tab closes afterwards
    File(usize, String, bool) }
pub const JOB: u32 = WM_APP + 1;
const TOAST: usize = 3;
pub const SIZES: [u16; 18] = [10, 11, 12, 13, 14, 15, 16, 18, 20, 22, 24, 28, 32, 36, 42, 48, 60, 72];
const FONTS: [&str; 24] = ["Segoe UI Variable Text", "Segoe UI", "TN Plex Arabic", "Arial", "Tahoma", "Calibri", "Cambria", "Candara", "Consolas", "Cascadia Code", "Cascadia Mono", "Courier New", "Georgia", "Times New Roman", "Trebuchet MS", "Verdana", "Sakkal Majalla", "Traditional Arabic", "Simplified Arabic", "Arabic Typesetting", "Andalus", "Dubai", "Aldhabi", "Urdu Typesetting"];

/// A name that a file can have.
fn file_name(s: &str) -> String { s.replace(['\\', '/', ':', '*', '?', '"', '<', '>', '|'], "") }

/// Shows the window of a job and returns what was chosen there.
pub fn ask(h: HWND, job: &Job) -> Vec<String> {
    let path = |i: &IShellItem| unsafe { i.GetDisplayName(SIGDN_FILESYSPATH).ok().map(|p: PWSTR| { let s = p.to_string().unwrap_or_default(); CoTaskMemFree(Some(p.0 as _)); s }) };
    let kinds = |d: &IFileDialog, name: &str, spec: &str| unsafe {
        let (n, k) = (HSTRING::from(name), HSTRING::from(spec));
        let _ = d.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: PCWSTR(n.as_ptr()), pszSpec: PCWSTR(k.as_ptr()) }]);
    };
    let run = || -> windows::core::Result<Vec<String>> {
        unsafe {
            match job {
                Job::Images(to) => {
                    let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_ALL)?;
                    kinds(&d.cast()?, "Images", "*.png;*.jpg;*.jpeg;*.gif;*.webp;*.bmp;*.svg");
                    if to.is_none() { d.SetOptions(d.GetOptions()? | FOS_ALLOWMULTISELECT)?; }
                    d.Show(Some(h))?;
                    let all = d.GetResults()?;
                    Ok((0..all.GetCount()?).filter_map(|i| path(&all.GetItemAt(i).ok()?)).collect())
                }
                Job::Open => {
                    let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_ALL)?;
                    let names = ["Text files", "All files"].map(HSTRING::from);
                    let specs = ["*.txt;*.md;*.log;*.ini;*.json;*.csv;*.xml;*.html;*.css;*.js;*.tnote", "*.*"].map(HSTRING::from);
                    d.SetFileTypes(&[0, 1].map(|i| COMDLG_FILTERSPEC { pszName: PCWSTR(names[i].as_ptr()), pszSpec: PCWSTR(specs[i].as_ptr()) }))?;
                    d.SetOptions(d.GetOptions()? | FOS_ALLOWMULTISELECT)?;
                    d.Show(Some(h))?;
                    let all = d.GetResults()?;
                    Ok((0..all.GetCount()?).filter_map(|i| path(&all.GetItemAt(i).ok()?)).collect())
                }
                Job::Folder => {
                    let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_ALL)?;
                    d.SetOptions(d.GetOptions()? | FOS_PICKFOLDERS)?;
                    d.Show(Some(h))?;
                    Ok(path(&d.GetResult()?).into_iter().collect())
                }
                Job::File(_, name, _) => {
                    let d: IFileSaveDialog = CoCreateInstance(&FileSaveDialog, None, CLSCTX_ALL)?;
                    let names = ["Text files", "All files"].map(HSTRING::from);
                    let specs = ["*.txt", "*.*"].map(HSTRING::from);
                    d.SetFileTypes(&[0, 1].map(|i| COMDLG_FILTERSPEC { pszName: PCWSTR(names[i].as_ptr()), pszSpec: PCWSTR(specs[i].as_ptr()) }))?;
                    if name.to_lowercase().ends_with(".txt") { d.SetDefaultExtension(&HSTRING::from("txt"))?; } else { d.SetFileTypeIndex(2)?; }
                    d.SetFileName(&HSTRING::from(name.as_str()))?;
                    d.Show(Some(h))?;
                    Ok(path(&d.GetResult()?).into_iter().collect())
                }
                Job::Tnote(_, name) | Job::Txt(_, name) => {
                    let ext = if matches!(job, Job::Txt(..)) { "txt" } else { "tnote" };
                    let d: IFileSaveDialog = CoCreateInstance(&FileSaveDialog, None, CLSCTX_ALL)?;
                    kinds(&d.cast()?, ext, &format!("*.{ext}"));
                    d.SetDefaultExtension(&HSTRING::from(ext))?;
                    d.SetFileName(&HSTRING::from(format!("{}.{ext}", file_name(name))))?;
                    d.Show(Some(h))?;
                    Ok(path(&d.GetResult()?).into_iter().collect())
                }
                Job::Color => {
                    let mut own = [COLORREF(0xffffff); 16];
                    let mut c = CHOOSECOLORW { lStructSize: size_of::<CHOOSECOLORW>() as u32, hwndOwner: h, lpCustColors: own.as_mut_ptr(), Flags: CC_FULLOPEN | CC_RGBINIT, rgbResult: COLORREF(0xffffff), ..Default::default() };
                    if !ChooseColorW(&mut c).as_bool() { return Ok(vec![]) }
                    let v = c.rgbResult.0;
                    Ok(vec![format!("#{:02x}{:02x}{:02x}", v & 255, v >> 8 & 255, v >> 16 & 255)])
                }
            }
        }
    };
    run().unwrap_or_default()
}

impl App {
    // ---------- windows over the page ----------
    pub fn next_id(&mut self) -> u32 { self.ids += 1; self.ids }
    fn pop(&mut self, what: Pop) { let id = self.next_id(); self.popup = Some(Popup { what, from: self.from, scroll: 0., most: Default::default(), pick: None, id }); }
    pub fn menu(&mut self, items: Vec<Item>) { self.pop(Pop::Menu(items)); }
    pub fn toast(&mut self, text: impl Into<String>, act: Option<(String, Act)>) { self.toast_for(text, act, 4000) }
    pub fn toast_for(&mut self, text: impl Into<String>, act: Option<(String, Act)>, ms: u32) {
        let id = self.next_id();
        self.toast = Some(Toast { text: text.into(), act, id });
        unsafe { SetTimer(Some(self.g.hwnd), TOAST, ms, None); }
    }
    pub fn question(&mut self, title: String, text: String, buttons: Vec<(String, Option<Act>, bool, bool)>) { self.dialog = Some(Dialog { title, text, hint: String::new(), field: None, buttons, support: false }); }
    /// Asks before something is gone for good.
    fn confirm(&mut self, title: &str, text: String, ok: &str, act: Act) {
        let ar = self.ar;
        self.question(t(title, ar).into(), text, vec![(t(ok, ar).into(), Some(act), true, true), (t("cancel", ar).into(), None, false, false)]);
    }
    /// Asks for a name. The answer is in `self.answer` when `act` runs.
    fn name(&mut self, title: &str, hint: &str, value: &str, act: Act) {
        let ar = self.ar;
        let mut f = Field::new(value);
        f.all();
        self.dialog = Some(Dialog { title: t(title, ar).into(), text: String::new(), hint: t(hint, ar).into(), field: Some(f), buttons: vec![(t("ok", ar).into(), Some(act), true, false), (t("cancel", ar).into(), None, false, false)], support: false });
        self.set_focus(Focus::Dialog);
    }
    pub fn answer(&mut self, i: Option<usize>) {
        let Some(d) = self.dialog.take() else { return };
        if self.focus == Focus::Dialog { self.set_focus(Focus::Body); }
        let Some(act) = i.and_then(|i| d.buttons.into_iter().nth(i)).and_then(|b| b.1) else { return };
        if let Some(f) = d.field { self.answer = f.str().trim().into(); if self.answer.is_empty() { return } }
        self.act(act);
    }
    pub fn job(&mut self, j: Job) { self.job = Some(j); unsafe { let _ = PostMessageW(Some(self.g.hwnd), JOB, Default::default(), Default::default()); } }
    /// What the window of a job answered.
    pub fn job_done(&mut self, job: Job, got: Vec<String>) {
        let Some(first) = got.first().cloned() else { return };
        match job {
            Job::Images(None) => self.add_pictures(&got),
            Job::Images(Some(to)) => {
                let bucket = match &to { Target::Folder(_) => "folders".into(), Target::Group(_) => "groups".into(), _ => self.open_id() };
                match self.store.save_asset_file(&bucket, first.as_ref()) {
                    Ok(url) => { let note = to == Target::Note; self.act(Act::SetCover(to, url)); if note { self.act(Act::CoverMove); } }
                    Err(e) => self.toast(format!("{e:?}"), None),
                }
            }
            Job::Tnote(id, _) => { let r = self.store.export_tnote(&id, first.as_ref()); self.told(r, first); }
            Job::Txt(text, _) => { let r = std::fs::write(&first, text.replace('\n', "\r\n")).map_err(|e| e.to_string()); self.told(r, first); }
            Job::Open => for f in got { self.open_path(&f); },
            Job::Folder => self.ask_dir(first),
            Job::File(i, _, close) => self.write_file(i, &first, close),
            Job::Color if self.board.is_some() => self.board_act(Act::SkColor(first)),
            Job::Color => self.set_note(&[("paper", first.into())]),
        }
        self.redraw();
    }
    fn told<E: std::fmt::Debug>(&mut self, r: Result<(), E>, path: String) { match r { Ok(()) => self.toast(path, None), Err(e) => self.toast(format!("{e:?}"), None) } }

    // ---------- the open note ----------
    fn open_id(&self) -> String { self.active.map_or(String::new(), |i| s(&self.tabs[i].note, "id").into()) }
    /// Changes the text of the open note and saves it soon.
    pub fn edit(&mut self, f: impl FnOnce(&mut Doc)) {
        let Some(i) = self.active else { return };
        self.stop();
        let o = &mut self.tabs[i];
        let had = o.doc.images.len();
        o.edit(f);
        for n in had..o.doc.images.len() { let m = &mut o.doc.images[n]; m.size = asset(&self.store, &m.src).and_then(|p| self.g.picture_size(&p)).unwrap_or((0., 0.)); }
        let changed = o.touched || o.file.is_some();
        if self.finding.is_some() { self.search_again(false); }
        if changed { self.save_soon(); }
        self.reveal();
    }
    /// Properties of the open note: icon, cover, paper.
    pub fn set_note(&mut self, new: &[(&'static str, Value)]) {
        let Some(i) = self.active else { return };
        for (k, v) in new { self.tabs[i].set(k, v.clone()); }
        self.tabs[i].touched = true;
        self.save_soon();
        self.redraw();
    }
    fn set_font(&mut self, k: &str, v: Value) {
        let Some(i) = self.active else { return };
        // the font of text files is the one of the settings
        if self.is_file() { return self.setting(match k { "family" => "fontFamily", "size" => "fontSize", _ => "fontWeight" }, v) }
        let mut f = json!({ "family": self.tabs[i].font(&self.settings), "size": self.tabs[i].pick(&self.settings, "size", "fontSize", 16.), "weight": self.tabs[i].pick(&self.settings, "weight", "fontWeight", 400.) });
        f[k] = v;
        self.set_note(&[("font", f)]);
        self.tabs[i].measure(&self.settings);
        self.use_font();
    }
    pub fn add_pictures(&mut self, files: &[String]) {
        let id = self.open_id();
        let mut new = vec![];
        for f in files { match self.store.save_asset_file(&id, f.as_ref()) { Ok(url) => new.push(Image::new(&url, "")), Err(e) => self.toast(format!("{e:?}"), None) } }
        self.edit(|d| d.insert_images(new));
    }
    fn in_field(&mut self) -> Option<&mut Field> { let f = self.focus; self.field(f) }
    pub fn field(&mut self, who: Focus) -> Option<&mut Field> {
        match who {
            Focus::Body => None,
            Focus::Title => { let i = self.active?; Some(&mut self.tabs[i].title) }
            Focus::Search => Some(&mut self.search),
            Focus::Dialog => self.dialog.as_mut()?.field.as_mut(),
            Focus::Find => Some(&mut self.finding.as_mut()?.find),
            Focus::Replace => Some(&mut self.finding.as_mut()?.with),
        }
    }
    /// After the words of the field in use changed.
    pub fn field_changed(&mut self) {
        self.caret_on = true;
        match self.focus {
            Focus::Title => if let Some(i) = self.active { let v = self.tabs[i].title.str(); self.tabs[i].set("title", v.trim().into()); self.tabs[i].touched = true; self.save_soon(); },
            Focus::Search => { self.stop(); self.scroll.set(0.); }
            Focus::Find => self.search_again(true),
            _ => {}
        }
        self.redraw();
    }

    // ---------- finding ----------
    fn search_again(&mut self, first: bool) {
        let (Some(i), Some(f)) = (self.active, &mut self.finding) else { return };
        f.all = self.tabs[i].doc.find_all(&f.find.str());
        if first || f.at >= f.all.len() { f.at = 0; }
        if first { self.show_found(); }
    }
    fn show_found(&mut self) {
        let (Some(i), Some(f)) = (self.active, &self.finding) else { return };
        let Some(&(a, _)) = f.all.get(f.at) else { return self.redraw() };
        let v = self.view();
        let o = &self.tabs[i];
        let (_, y, h) = o.place(a);
        if y < o.scroll + 60. || y + h > o.scroll + v.h - 40. { self.scroll_to(y - v.h / 3.); }
        self.redraw();
    }
    fn close_find(&mut self) { if self.finding.take().is_some() { self.set_focus(Focus::Body); } }

    // ---------- the library ----------
    pub fn refresh(&mut self) {
        self.notes = self.store.list_notes().unwrap_or_default();
        self.trash = self.store.list_trash();
        self.folders = self.store.list_folders().unwrap_or_default();
        self.folder_meta = self.store.folder_meta();
        self.groups = self.store.groups().as_array().cloned().unwrap_or_default();
        let gone = match &self.filter { Filter::Folder(f) => !self.folders.contains(f), Filter::Group(g) => !self.groups.iter().any(|x| s(x, "id") == g), _ => false };
        if gone { self.filter = Filter::All; }
        let keys = self.keys();
        self.sel.retain(|k| keys.contains(k));
        self.g.unbake("card ");
        self.redraw();
    }
    fn tab_of(&self, id: &str) -> Option<usize> { self.tabs.iter().position(|o| s(&o.note, "id") == id) }
    /// Changes properties of a note, open or not, without calling it edited.
    fn set_props(&mut self, id: &str, new: &[(&'static str, Value)]) {
        let ar = self.ar;
        let r = if let Some(i) = self.tab_of(id) {
            for (k, v) in new { self.tabs[i].set(k, v.clone()); }
            self.tabs[i].save(&mut self.store, ar)
        } else {
            match self.store.read_note(id) { Ok(Some(mut n)) => { for (k, v) in new { n[*k] = v.clone(); } self.store.save_note(&n).map(|_| ()).map_err(|e| format!("{e:?}")) } Ok(None) => Ok(()), Err(e) => Err(format!("{e:?}")) }
        };
        if let Err(e) = r { self.toast(e, None); }
    }
    fn move_notes(&mut self, ids: &[String], folder: &str) {
        self.save_all();
        for id in ids {
            match self.store.move_note(id, folder) {
                Ok(r) => if let Some(i) = self.tab_of(id) { for k in ["folder", "path"] { self.tabs[i].note[k] = r[k].clone(); } },
                Err(e) => self.toast(format!("{e:?}"), None),
            }
        }
        self.sel.clear();
        self.refresh();
    }
    fn forget_tabs(&mut self, ids: &[String]) {
        for id in ids { if let Some(i) = self.tab_of(id) { self.drop_tab(i); } }
    }
    fn save_groups(&mut self) { if let Err(e) = self.store.save_groups(Value::Array(self.groups.clone())) { self.toast(format!("{e:?}"), None); } self.refresh(); }
    fn folder_set(&mut self, folder: &str, patch: Value) { if let Err(e) = self.store.set_folder_meta(folder, patch) { self.toast(format!("{e:?}"), None); } }
    fn new_folder(&mut self) -> Option<String> { let n = self.answer.clone(); match self.store.create_folder(&n) { Ok(f) => Some(f), Err(e) => { self.toast(format!("{e:?}"), None); None } } }
    fn new_group(&mut self) -> String {
        let id = format!("g{}", crate::store::uid());
        self.groups.push(json!({ "id": id, "name": self.answer, "icon": "", "cover": "" }));
        self.save_groups();
        id
    }

    // ---------- menus ----------
    pub fn context(&mut self, act: Option<Act>) {
        let ar = self.ar;
        let w = |k: &str| t(k, ar);
        match act {
            Some(Act::Note(id)) => {
                if self.sel.len() > 1 && self.sel.contains(&format!("n:{id}")) { return self.bulk_menu() }
                if self.filter == Filter::Trash { return self.menu(vec![Item::new(w("restore"), "arrow_reset", "", Act::Restore(vec![id.clone()])), Item::danger(w("deleteForever"), "delete_dismiss", Act::AskForever(vec![id]))]) }
                let Some(n) = self.notes.iter().find(|n| s(n, "id") == id) else { return };
                let (pinned, one, title) = (n["pinned"] == true, vec![id.clone()], self.display_title(n));
                self.menu(vec![
                    Item::new(w("open"), "open", "", Act::Note(id.clone())), Item::new(w(if pinned { "unpin" } else { "pin" }), if pinned { "pin_off" } else { "pin" }, "", Act::Pin(one.clone(), !pinned)),
                    Item::new(format!("{}…", w("moveTo")), "folder_arrow_right", "", Act::MoveMenu(one.clone())), Item::new(w("duplicate"), "copy", "", Act::Duplicate(id.clone())),
                    Item::new(w("saveTnote"), "save", "", Act::SaveTnote(id.clone(), title)), Item::new(w("showInExplorer"), "folder_open", "", Act::Reveal(id.clone())),
                    Item::new(w("select"), "checkbox_checked", "", Act::Select(format!("n:{id}"))), Item::Line,
                    Item::Colors(NOTE_COLORS.into_iter().map(|c| (c, Act::Paint(id.clone(), c))).collect()), Item::Line, Item::danger(w("delete"), "delete", Act::Trash(one)),
                ]);
            }
            Some(Act::Nav(Filter::Folder(f)) | Act::Card(f)) => {
                if self.sel.len() > 1 && self.sel.contains(&format!("f:{f}")) { return self.bulk_menu() }
                let (one, to) = (vec![f.clone()], Target::Folder(f.clone()));
                let (cover, grouped) = (!self.meta(&f, "cover").is_empty(), !self.group_of(&f).is_empty());
                let mut m = vec![
                    Item::new(w("open"), "open", "", Act::Nav(Filter::Folder(f.clone()))), Item::new(w("newNote"), "note_add", "", Act::NewIn(f.clone())), Item::Line, Item::new(w("rename"), "rename", "", Act::AskFolderName(f.clone())),
                    Item::new(w("changeIcon"), "emoji", "", Act::Icons(to.clone())), Item::new(w(if cover { "changeCover" } else { "addCover" }), "image", "", Act::Covers(to)), Item::new(format!("{}…", w("moveToGroup")), "apps", "", Act::GroupMenu(one.clone())),
                ];
                if grouped { m.push(Item::new(w("removeFromGroup"), "", "", Act::SetGroup(one.clone(), String::new()))); }
                m.extend([Item::new(w("showInExplorer"), "folder_open", "", Act::RevealFolder(f.clone())), Item::new(w("select"), "checkbox_checked", "", Act::Select(format!("f:{f}"))), Item::Line, Item::danger(w("delete"), "delete", Act::AskDropFolders(one))]);
                self.menu(m);
            }
            Some(Act::Nav(Filter::Group(g)) | Act::Fold(g)) => {
                let to = Target::Group(g.clone());
                let cover = self.groups.iter().any(|x| s(x, "id") == g && !s(x, "cover").is_empty());
                self.menu(vec![
                    Item::new(w("open"), "open", "", Act::Nav(Filter::Group(g.clone()))), Item::new(w("newFolder"), "folder_add", "", Act::AskFolder(g.clone())), Item::Line, Item::new(w("rename"), "rename", "", Act::AskGroupName(g.clone())),
                    Item::new(w("changeIcon"), "emoji", "", Act::Icons(to.clone())), Item::new(w(if cover { "changeCover" } else { "addCover" }), "image", "", Act::Covers(to)), Item::Line, Item::danger(w("deleteGroup"), "delete", Act::AskDropGroup(g)),
                ]);
            }
            Some(Act::Tab(i) | Act::Close(i)) => { let mut m = vec![Item::new(w("closeTab"), "", "Ctrl+W", Act::Close(i)), Item::new(w("closeOthers"), "", "", Act::CloseOthers(i))]; let show = match &self.tabs[i].file { None => Some(Act::Reveal(self.open_id_of(i))), Some(f) if !f.path.is_empty() => Some(Act::RevealFile(f.path.clone())), _ => None }; if let Some(a) = show { m.extend([Item::Line, Item::new(w("showInExplorer"), "folder_open", "", a)]); } self.menu(m) }
            Some(Act::Focus(who)) if who != Focus::Body => { self.set_focus(who); self.menu(vec![Item::new(w("undo"), "arrow_undo", "Ctrl+Z", Act::Undo(false)), Item::Line, Item::new(w("cut"), "", "Ctrl+X", Act::Cut), Item::new(w("copy"), "copy", "Ctrl+C", Act::Copy), Item::new(w("paste"), "", "Ctrl+V", Act::Paste(true)), Item::Line, Item::new(w("selectAll"), "", "Ctrl+A", Act::All)]) }
            None if self.active.is_some() => self.act(Act::EditMenu),
            None if self.filter != Filter::Trash => {
                let group = if let Filter::Group(g) = &self.filter { g.clone() } else { String::new() };
                self.menu(vec![Item::new(w("newNote"), "note_add", "", Act::New), Item::new(w("newFolder"), "folder_add", "", Act::AskFolder(group)), Item::new(w("newGroup"), "apps", "", Act::AskGroup), Item::Line, Item::new(w("selectAll"), "", "Ctrl+A", Act::All)]);
            }
            _ => {}
        }
    }
    fn chosen(&self, k: &str) -> Vec<String> { self.sel.iter().filter_map(|x| x.strip_prefix(k)).map(String::from).collect() }
    fn bulk_menu(&mut self) {
        let ar = self.ar;
        let (notes, folders, trash) = (self.chosen("n:"), self.chosen("f:"), self.filter == Filter::Trash);
        let mut m = vec![];
        if !notes.is_empty() && folders.is_empty() && !trash { m.push(Item::new(format!("{}…", t("moveTo", ar)), "folder_arrow_right", "", Act::MoveMenu(notes.clone()))); m.push(Item::new(t("pin", ar), "pin", "", Act::Pin(notes.clone(), true))); }
        if !folders.is_empty() && notes.is_empty() { m.push(Item::new(format!("{}…", t("moveToGroup", ar)), "apps", "", Act::GroupMenu(folders))); }
        if trash { m.push(Item::new(t("restore", ar), "arrow_reset", "", Act::Restore(notes))); }
        m.push(Item::danger(format!("{} ({})", t(if trash { "deleteForever" } else { "delete" }, ar), self.sel.len()), "delete", Act::BulkDelete));
        m.push(Item::new(t("clearSelection", ar), "dismiss", "", Act::Unselect));
        self.menu(m);
    }
    fn table_items(&self) -> Vec<Item> {
        if self.active.is_none_or(|i| { let d = &self.tabs[i].doc; d.paras[d.caret.p].cell.is_none() }) { return vec![] }
        let ar = self.ar;
        let one = |k: &str, icon, op| Item::new(t(k, ar), icon, "", Act::Table(op));
        // the first column of an Arabic table is at the right
        let (left, right) = if ar { (Op::ColAfter, Op::ColBefore) } else { (Op::ColBefore, Op::ColAfter) };
        vec![Item::Line, one("rowAbove", "table", Op::RowAbove), one("rowBelow", "", Op::RowBelow), one("colLeft", "", left), one("colRight", "", right), one("headerRow", "", Op::Header), one("delRow", "", Op::DelRow), one("delCol", "", Op::DelCol), Item::danger(t("delTable", ar), "delete", Act::Table(Op::DelTable))]
    }
    pub fn font_names(&self) -> Vec<String> {
        let mut all: Vec<String> = FONTS.iter().map(|f| f.to_string()).collect();
        all.extend(self.g.families());
        all.push(s(&self.settings, "fontFamily").into());
        let mut seen = std::collections::HashSet::new();
        all.retain(|f| !f.is_empty() && !f.starts_with('@') && seen.insert(f.clone()));
        all
    }
    /// The blocks that "/" offers: name, icon, act.
    pub fn slash_items(&self) -> Vec<(&'static str, &'static str, Act)> {
        let (Some((from, _, _)), Some(i)) = (&self.slash, self.active) else { return vec![] };
        let d = &self.tabs[i].doc;
        let q = String::from_utf16_lossy(d.paras[from.p].text.get(from.i + 1..d.caret.i.max(from.i + 1)).unwrap_or(&[])).to_lowercase();
        const ALL: [(&str, &str, &str); 14] = [("blkText", "text_font", "text paragraph نص"), ("blkH1", "text_font_size", "h1 heading title عنوان"), ("blkH2", "text_font_size", "h2 heading عنوان"), ("blkH3", "text_font_size", "h3 heading عنوان"), ("checklist", "task_list_ltr", "todo check task checklist مهام"), ("bullets", "text_bullet_list_ltr", "bullet list ul قائمة"), ("numbers", "text_number_list_ltr", "number ordered ol قائمة مرقمة"), ("blkTable", "table", "table grid جدول"), ("blkQuote", "text_quote", "quote اقتباس"), ("blkCallout", "lightbulb", "callout note tip ملاحظة تنبيه"), ("blkDivider", "line_horizontal_1", "divider line hr separator فاصل خط"), ("blkCode", "code", "code كود"), ("insertImage", "image", "image photo picture صورة"), ("sketch", "inking_tool", "sketch draw drawing رسم")];
        let act = |k: &str| match k { "blkText" => Act::Kind(Kind::Text), "blkH1" => Act::Kind(Kind::H1), "blkH2" => Act::Kind(Kind::H2), "blkH3" => Act::Kind(Kind::H3), "checklist" => Act::List(Kind::Check(false)), "bullets" => Act::List(Kind::Bullet), "numbers" => Act::List(Kind::Number), "blkTable" => Act::NewTable, "blkQuote" => Act::Kind(Kind::Quote), "blkCallout" => Act::Callout, "blkDivider" => Act::Rule, "blkCode" => Act::Kind(Kind::Pre), "sketch" => Act::Sketch, _ => Act::Images };
        ALL.into_iter().filter(|(k, _, words)| q.is_empty() || t(k, self.ar).to_lowercase().contains(&q) || words.contains(&q)).map(|(k, icon, _)| (t(k, self.ar), icon, act(k))).collect()
    }
    /// Follows what is typed after "/".
    pub fn follow_slash(&mut self, typed: &str) {
        let Some(i) = self.active else { return };
        let d = &self.tabs[i].doc;
        let c = d.caret;
        let text = &d.paras[c.p].text;
        if typed == "/" && (c.i < 2 || char::from_u32(text[c.i - 2] as u32).is_some_and(char::is_whitespace)) {
            let id = self.next_id();
            self.slash = Some((crate::doc::Pos { p: c.p, i: c.i - 1 }, 0, id));
            return;
        }
        let Some((from, _, _)) = self.slash else { return };
        let ok = c.p == from.p && c.i > from.i && text.get(from.i) == Some(&47) && c.i - from.i <= 21 && !text[from.i + 1..c.i].contains(&32);
        if ok { self.slash.as_mut().unwrap().1 = 0; } else { self.slash = None; }
    }
    /// "# ", "- ", "1. " and the like at the start of a line. True when one was used.
    fn shortcut(&mut self, typed: &str) -> bool {
        let Some(i) = self.active else { return false };
        let d = &self.tabs[i].doc;
        let c = d.caret;
        if c != d.anchor || d.paras[c.p].kind != Kind::Text { return false }
        let act = match (typed, String::from_utf16_lossy(&d.paras[c.p].text[..c.i]).as_str()) {
            (" ", "#") => Act::Kind(Kind::H1), (" ", "##") => Act::Kind(Kind::H2), (" ", "###") => Act::Kind(Kind::H3), (" ", "-" | "*") => Act::List(Kind::Bullet), (" ", "1.") => Act::List(Kind::Number),
            (" ", "[]" | "[ ]") => Act::List(Kind::Check(false)), (" ", ">") => Act::Kind(Kind::Quote), ("-", "--") => Act::Rule, ("`", "``") => Act::Kind(Kind::Pre), _ => return false,
        };
        // the sign is typed first, so that undo brings it back
        self.edit(|d| d.type_in(typed));
        self.edit(|d| { d.anchor = crate::doc::Pos { p: c.p, i: 0 }; d.erase(false, d.anchor); });
        self.act(act);
        true
    }
    pub fn typed(&mut self, text: &str) {
        if self.board.is_some() || self.popup.is_some() || self.dialog.is_some() && self.focus != Focus::Dialog { return }
        if let Some(f) = self.in_field() { f.insert(text); return self.field_changed() }
        if self.active.is_none() { return }
        if self.is_file() { return self.edit(|d| d.type_in(text)) }
        if self.shortcut(text) { return }
        self.edit(|d| d.type_in(text));
        self.follow_slash(text);
        self.redraw();
    }

    // ---------- commands ----------
    pub fn act(&mut self, act: Act) {
        let ar = self.ar;
        let w = |k: &str| t(k, ar);
        let note = self.active.map(|i| self.open_id_of(i));
        let file = self.is_file();
        // a text file has no looks
        if file && matches!(act, Act::Mark(_) | Act::Ink(_) | Act::Marker(_) | Act::Kind(_) | Act::List(_) | Act::Table(_) | Act::NewTable | Act::Rule | Act::Callout | Act::Images | Act::Sketch | Act::Paper | Act::Palette(_) | Act::HeadingMenu) { return }
        match act {
            Act::Settings => self.show_settings(),
            Act::Sketch => { self.set_focus(Focus::Body); self.open_board(None) }
            Act::EditSketch(p) => self.open_board(Some(p)),
            Act::SkOwn => self.job(Job::Color),
            Act::SkTool(_) | Act::SkColor(_) | Act::SkUndo(_) | Act::SkClear | Act::SkBack(_) | Act::SkPapers | Act::SkCancel | Act::SkInsert => self.board_act(act),
            Act::Choose(k) => { let m = self.choose_menu(k); self.menu(m); self.show_checked(); }
            Act::Set(k, v) => self.setting(k, v),
            Act::PickDir => self.job(Job::Folder),
            Act::UseDir(d, take) => self.use_dir(&d, take),
            Act::NewText => self.new_text(),
            Act::NewTab => if s(&self.settings, "newTabType") == "text" { self.new_text() } else { self.run(Act::NewIn(String::new())) },
            Act::OpenFile => self.job(Job::Open),
            Act::SaveFile(i, other, close) => self.save_file(i, other, close),
            Act::Correct(p, a, b, k) => self.edit(|d| { d.anchor = crate::doc::Pos { p, i: a }; d.caret = crate::doc::Pos { p, i: b }; d.type_in(&k); }),
            Act::Learn(k) => { if let Some(s) = &self.speller { s.learn(&k); } self.tabs.iter_mut().for_each(|o| o.respell()); }
            Act::Update => { self.asked_update = true; update::check(self.g.hwnd); }
            Act::UpdateNow => if let Some(r) = self.release.clone() { self.toast_for(t("downloadingUpdate", ar).replace("{0}", "0"), None, 600_000); update::download(self.g.hwnd, r); },
            Act::Forget(i) => if i < self.tabs.len() { self.drop_tab(i); },
            Act::RevealFile(p) => reveal(&p),
            Act::FileMenu => {
                let mut m = vec![Item::new(w("newNote"), "note_add", "Ctrl+N", Act::New), Item::new(w("newTextTab"), "document_add", "Ctrl+Shift+N", Act::NewText), Item::new(w("openFile"), "folder_open", "Ctrl+O", Act::OpenFile)];
                if let (Some(i), true) = (self.active, file) {
                    m.extend([Item::Line, Item::new(w("save"), "save", "Ctrl+S", Act::SaveFile(i, false, false)), Item::new(w("saveAs"), "", "Ctrl+Shift+S", Act::SaveFile(i, true, false)), Item::Line, Item::new(w("closeTab"), "", "Ctrl+W", Act::Close(i))]);
                } else if let Some(id) = &note {
                    let title = self.active.map_or(String::new(), |i| self.tabs[i].name(ar));
                    m.extend([Item::Line, Item::new(w("save"), "save", "Ctrl+S", Act::Save), Item::new(w("saveTnote"), "", "Ctrl+Shift+S", Act::SaveTnote(id.clone(), title)), Item::new(w("exportTxt"), "", "", Act::SaveTxt),
                        Item::new(w("showInExplorer"), "folder_open", "", Act::Reveal(id.clone())), Item::danger(w("delete"), "delete", Act::Trash(vec![id.clone()])), Item::Line, Item::new(w("closeTab"), "", "Ctrl+W", Act::Close(self.active.unwrap()))]);
                }
                m.push(Item::Line);
                m.push(Item::new(w("settings"), "settings", "Ctrl+,", Act::Settings));
                m.push(Item::new(w("exit"), "", "", Act::Quit));
                self.menu(m);
            }
            Act::EditMenu => {
                let dir = self.active.and_then(|i| self.tabs[i].dir());
                let mut m = vec![
                    Item::new(w("undo"), "arrow_undo", "Ctrl+Z", Act::Undo(false)), Item::new(w("redo"), "arrow_redo", "Ctrl+Y", Act::Undo(true)), Item::Line, Item::new(w("cut"), "", "Ctrl+X", Act::Cut), Item::new(w("copy"), "copy", "Ctrl+C", Act::Copy),
                    Item::new(w("paste"), "", "Ctrl+V", Act::Paste(false)), Item::new(w("pastePlain"), "", "Ctrl+Shift+V", Act::Paste(true)), Item::Line, Item::new(w("find"), "search", "Ctrl+F", Act::Find(false)), Item::new(w("replace"), "", "Ctrl+H", Act::Find(true)),
                    Item::new(w("selectAll"), "", "Ctrl+A", Act::All), Item::new(w("timeDate"), "", "F5", Act::Date), Item::Line, Item::check(w("dirAuto"), "", dir.is_none(), Act::Dir(None)), Item::check(w("dirRtl"), "", dir == Some(true), Act::Dir(Some(true))), Item::check(w("dirLtr"), "", dir == Some(false), Act::Dir(Some(false))),
                ];
                if file { m.remove(6); }
                m.extend(self.table_items());
                // a click on a misspelled word offers better ones
                if let (Some(i), From::Point(..), Some(sp)) = (self.active.filter(|_| !file), self.from, &self.speller) {
                    let (o, (a, b)) = (&self.tabs[i], self.tabs[i].doc.selection());
                    if let Some((x, y)) = o.wrong_at(a).filter(|_| a == b) {
                        let word = String::from_utf16_lossy(&o.doc.paras[a.p].text[x..y]);
                        let mut first: Vec<Item> = sp.better(&word).into_iter().map(|k| Item::new(k.clone(), "", "", Act::Correct(a.p, x, y, k))).collect();
                        first.push(Item::new(if ar { "إضافة إلى القاموس" } else { "Add to dictionary" }, "add", "", Act::Learn(word)));
                        first.push(Item::Line);
                        m.splice(0..0, first);
                    }
                }
                self.menu(m);
            }
            Act::ViewMenu => {
                let list = s(&self.settings, "libraryView") == "list";
                let mut m = vec![];
                if note.is_some() { m.extend([Item::new(w("zoomIn"), "", "Ctrl+Plus", Act::Zoom(1)), Item::new(w("zoomOut"), "", "Ctrl+Minus", Act::Zoom(-1)), Item::new(w("zoomReset"), "", "Ctrl+0", Act::Zoom(0)), Item::Line]); }
                m.extend([Item::check(w("statusBar"), "", self.settings["showStatusBar"] != false, Act::Flip("showStatusBar")), Item::check(w("wordWrap"), "", self.settings["wordWrap"] != false, Act::Flip("wordWrap")), Item::Line, Item::check(w("gridView"), "", !list, Act::View("grid")), Item::check(w("listView"), "", list, Act::View("list"))]);
                self.menu(m);
            }
            Act::HeadingMenu => self.menu(vec![Item::new(w("blkText"), "", "", Act::Kind(Kind::Text)), Item::new(w("blkH1"), "", "", Act::Kind(Kind::H1)), Item::new(w("blkH2"), "", "", Act::Kind(Kind::H2)), Item::new(w("blkH3"), "", "", Act::Kind(Kind::H3)), Item::new(w("blkQuote"), "", "", Act::Kind(Kind::Quote))]),
            Act::SortMenu => { let now = s(&self.settings, "librarySort").to_string(); self.menu([("sortUpdated", "updated"), ("sortCreated", "created"), ("sortTitle", "title")].into_iter().map(|(k, v)| Item::check(w(k), "", now == v || v == "updated" && now.is_empty(), Act::Sort(v))).collect()) }
            Act::FontMenu => { let Some(i) = self.active else { return }; let now = self.tabs[i].font(&self.settings); let m = self.font_names().into_iter().map(|f| Item::check(if f == "TN Plex Arabic" { w("plex").to_string() } else { f.clone() }, "", f == now, Act::Font(f))).collect(); self.menu(m); self.show_checked(); }
            Act::WeightMenu => { let Some(i) = self.active else { return }; let now = self.tabs[i].pick(&self.settings, "weight", "fontWeight", 400.) as u16; self.menu((1..10).map(|n| Item::check(w(&format!("w{}", n * 100)), "", now == n * 100, Act::Weight(n * 100))).collect()) }
            Act::SizeMenu => { let Some(i) = self.active else { return }; let now = self.tabs[i].pick(&self.settings, "size", "fontSize", 16.) as u16; self.menu(SIZES.into_iter().map(|n| Item::check(n.to_string(), "", now == n, Act::Size(n))).collect()); self.show_checked(); }
            Act::MoveMenu(ids) => {
                let mut m = vec![Item::new(w("noFolder"), "notebook", "", Act::Move(ids.clone(), String::new()))];
                m.extend(self.folders.iter().map(|f| { let e = self.meta(f, "icon"); Item::new(if e.is_empty() { f.clone() } else { format!("{e}  {f}") }, if e.is_empty() { "folder" } else { "" }, "", Act::Move(ids.clone(), f.clone())) }));
                m.extend([Item::Line, Item::new(format!("{}…", w("newFolder")), "folder_add", "", Act::AskMove(ids))]);
                self.menu(m);
            }
            Act::GroupMenu(folders) => {
                let mut m = vec![Item::new(w("noGroup"), "folder", "", Act::SetGroup(folders.clone(), String::new()))];
                m.extend(self.groups.iter().map(|x| { let e = s(x, "icon"); Item::new(if e.is_empty() { s(x, "name").to_string() } else { format!("{e}  {}", s(x, "name")) }, if e.is_empty() { "apps" } else { "" }, "", Act::SetGroup(folders.clone(), s(x, "id").into())) }));
                m.extend([Item::Line, Item::new(format!("{}…", w("newGroup")), "add", "", Act::AskGroupFor(folders))]);
                self.menu(m);
            }
            Act::Palette(b) => self.pop(Pop::Palette(b)),
            Act::Icons(to) => self.pop(Pop::Icons(to)),
            Act::Covers(to) => self.pop(Pop::Covers(to)),
            Act::Paper => self.pop(Pop::Paper),
            Act::CloseDialog => self.answer(None),
            Act::Answer(i) => self.answer(Some(i)),
            Act::Support => self.dialog = Some(Dialog { title: String::new(), text: String::new(), hint: String::new(), field: None, buttons: vec![], support: true }),
            Act::Url(u) => unsafe { ShellExecuteW(None, windows::core::w!("open"), &HSTRING::from(u), None, None, SW_SHOWNORMAL); },

            // ---- notes and folders
            Act::New => { let f = if let (Filter::Folder(f), None) = (&self.filter, self.active) { f.clone() } else { String::new() }; self.act(Act::NewIn(f)) }
            Act::NewIn(f) => match self.store.create_note(&f) {
                Ok(n) => { self.sel.clear(); self.refresh(); let id = s(&n, "id").to_string(); self.open_note(&id); self.set_focus(Focus::Title); }
                Err(e) => self.toast(format!("{e:?}"), None),
            },
            Act::Pin(ids, on) => { for id in &ids { self.set_props(id, &[("pinned", on.into())]); } self.sel.clear(); self.refresh(); }
            Act::Paint(id, c) => { self.set_props(&id, &[("color", c.into())]); self.refresh(); }
            Act::Move(ids, f) => self.move_notes(&ids, &f),
            Act::AskMove(ids) => self.name("newFolder", "folderName", "", Act::MoveNew(ids)),
            Act::MoveNew(ids) => if let Some(f) = self.new_folder() { self.move_notes(&ids, &f); },
            Act::Duplicate(id) => { self.save_all(); if let Err(e) = self.store.duplicate_note(&id) { self.toast(format!("{e:?}"), None); } self.refresh(); }
            Act::Restore(ids) => { for id in &ids { if let Err(e) = self.store.restore_note(id) { self.toast(format!("{e:?}"), None); } } self.sel.clear(); self.refresh(); }
            Act::Trash(ids) => {
                self.save_all();
                self.forget_tabs(&ids);
                let mut ok = true;
                for id in &ids { if let Err(e) = self.store.trash_note(id) { ok = false; self.toast(format!("{e:?}"), None); } }
                self.sel.clear();
                self.refresh();
                if ok { self.toast(w("movedToTrash"), Some((w("undoAction").into(), Act::Restore(ids)))); }
            }
            Act::AskForever(ids) => self.confirm("deleteForever", w("deleteForeverText").into(), "delete", Act::Forever(ids)),
            Act::Forever(ids) => { for id in &ids { if let Err(e) = self.store.delete_forever(id) { self.toast(format!("{e:?}"), None); } } self.sel.clear(); self.refresh(); }
            Act::AskEmpty => self.confirm("emptyTrashTitle", w("emptyTrashText").into(), "emptyTrash", Act::Empty),
            Act::Empty => { if let Err(e) = self.store.empty_trash() { self.toast(format!("{e:?}"), None); } self.refresh(); }
            Act::BulkDelete => {
                let (notes, folders) = (self.chosen("n:"), self.chosen("f:"));
                if self.filter == Filter::Trash { self.act(Act::AskForever(notes)) }
                else if folders.is_empty() { self.act(Act::Trash(notes)) }
                else { self.confirm("deleteFolderTitle", with("deleteFolderText", ar, &folders.join("، ")), "delete", Act::DropBoth(notes, folders)) }
            }
            Act::DropBoth(notes, folders) => { if !notes.is_empty() { self.act(Act::Trash(notes)); } self.act(Act::DropFolders(folders)); }
            Act::AskDropFolders(f) => self.confirm("deleteFolderTitle", with("deleteFolderText", ar, &f.join("، ")), "delete", Act::DropFolders(f)),
            Act::DropFolders(folders) => {
                self.save_all();
                for f in &folders {
                    let ids: Vec<String> = self.notes.iter().filter(|n| s(n, "folder") == f).map(|n| s(n, "id").into()).collect();
                    self.forget_tabs(&ids);
                    if let Err(e) = self.store.delete_folder(f) { self.toast(format!("{e:?}"), None); }
                }
                self.sel.clear();
                self.refresh();
            }
            Act::AskFolder(g) => self.name("newFolder", "folderName", "", Act::MakeFolder(g)),
            Act::MakeFolder(g) => if let Some(f) = self.new_folder() { if !g.is_empty() { self.folder_set(&f, json!({ "group": g })); } self.refresh(); self.run(Act::Nav(Filter::Folder(f))); },
            Act::AskFolderName(f) => self.name("rename", "folderName", &f.clone(), Act::RenameFolder(f)),
            Act::RenameFolder(old) => {
                let new = self.answer.clone();
                if new == old { return }
                self.save_all();
                match self.store.rename_folder(&old, &new) {
                    Ok(n) => {
                        for o in &mut self.tabs { if s(&o.note, "folder") == old { o.note["folder"] = n.clone().into(); } }
                        if self.filter == Filter::Folder(old) { self.filter = Filter::Folder(n); }
                    }
                    Err(e) => self.toast(format!("{e:?}"), None),
                }
                self.refresh();
            }
            Act::AskGroup => self.name("newGroup", "groupName", "", Act::MakeGroup),
            Act::MakeGroup => { let id = self.new_group(); self.run(Act::Nav(Filter::Group(id))); }
            Act::AskGroupFor(f) => self.name("newGroup", "groupName", "", Act::GroupNew(f)),
            Act::GroupNew(f) => { let id = self.new_group(); self.act(Act::SetGroup(f, id)); }
            Act::SetGroup(folders, g) => { for f in &folders { self.folder_set(f, json!({ "group": g })); } self.sel.clear(); self.refresh(); }
            Act::AskGroupName(g) => { let n = self.groups.iter().find(|x| s(x, "id") == g).map_or(String::new(), |x| s(x, "name").into()); self.name("rename", "groupName", &n, Act::RenameGroup(g)); }
            Act::RenameGroup(g) => { let n = self.answer.clone(); for x in &mut self.groups { if s(x, "id") == g { x["name"] = n.clone().into(); } } self.save_groups(); }
            Act::AskDropGroup(g) => { let n = self.groups.iter().find(|x| s(x, "id") == g).map_or(String::new(), |x| s(x, "name").into()); self.confirm("deleteGroup", with("deleteGroupText", ar, &n), "delete", Act::DropGroup(g)); }
            Act::DropGroup(g) => {
                let own: Vec<String> = self.folders.iter().filter(|f| self.group_of(f) == g).cloned().collect();
                for f in &own { self.folder_set(f, json!({ "group": "" })); }
                self.groups.retain(|x| s(x, "id") != g);
                self.save_groups();
            }
            Act::SetIcon(to, icon) => match to {
                Target::Note => self.set_note(&[("icon", icon.into())]),
                Target::Callout(p) => self.edit(|d| d.set_icon(p, icon)),
                Target::Folder(f) => { self.folder_set(&f, json!({ "icon": icon })); self.refresh(); }
                Target::Group(g) => { for x in &mut self.groups { if s(x, "id") == g { x["icon"] = icon.into(); } } self.save_groups(); }
            },
            Act::OwnCover(to) => self.job(Job::Images(Some(to))),
            Act::SetCover(to, art) => match to {
                Target::Folder(f) => { self.folder_set(&f, json!({ "cover": art })); self.refresh(); }
                Target::Group(g) => { for x in &mut self.groups { if s(x, "id") == g { x["cover"] = art.clone().into(); } } self.save_groups(); }
                _ => self.set_note(&[("cover", art.into())]),
            },
            Act::CoverMove => { let Some(i) = self.active else { return }; self.set_focus(Focus::Body); self.moving_cover = Some(self.tabs[i].text("cover").to_string()); }
            Act::CoverSave => if let Some(c) = self.moving_cover.take() {
                // whole percents, and nothing when it stands in the middle
                let c = match c.split_once("#p=") { Some((base, at)) => { let at = at.split(',').map(|v| format!("{}", v.parse::<f32>().unwrap_or(50.).round())).collect::<Vec<_>>().join(","); if at == "50,50" { base.into() } else { format!("{base}#p={at}") } } None => c };
                self.set_note(&[("cover", c.into())])
            },
            Act::CoverCancel => self.moving_cover = None,
            Act::Sort(v) => { self.setting("librarySort", v.into()); self.scroll.set(0.); }
            Act::Flip(k) => { let on = self.settings[k] == false; self.setting(k, on.into()); }
            Act::Select(k) => self.select(k, false),
            Act::Unselect => self.sel.clear(),
            Act::Reveal(id) => if let Ok(Some(p)) = self.store.path_of(&id) { reveal(&p.to_string_lossy()); },
            Act::RevealFolder(f) => unsafe { ShellExecuteW(None, windows::core::w!("open"), &HSTRING::from(self.store.root().join(f).as_path()), None, None, SW_SHOWNORMAL); },
            Act::SaveTnote(id, name) => { self.save_all(); self.job(Job::Tnote(id, name)); }
            Act::SaveTxt => { let Some(i) = self.active else { return }; let o = &self.tabs[i]; let title = o.title.str(); let text = if title.is_empty() { o.doc.plain() } else { format!("{title}\n\n{}", o.doc.plain()) }; let name = o.name(ar); self.job(Job::Txt(text, name)); }
            Act::Save => { let Some(i) = self.active else { return }; if file { return self.save_file(i, false, false) } self.tabs[i].touched = true; if self.save_all() { let p = self.tabs[i].text("path").to_string(); self.toast(with("savedTo", ar, &p), None); } }
            Act::CloseOthers(i) => { // from the end, so that the places of the others stay; a question stops it
                for n in (0..self.tabs.len()).rev() { if n != i { self.run(Act::Close(n)); if self.dialog.is_some() { break } } } }

            // ---- the text
            Act::Undo(redo) => { if let Some(f) = self.in_field() { if f.undo(redo) { self.field_changed(); } } else { self.edit(|d| { d.undo(redo); }) } }
            Act::All => {
                if let Some(f) = self.in_field() { f.all(); } else if let Some(i) = self.active { let d = &mut self.tabs[i].doc; d.anchor = Default::default(); let p = d.paras.len() - 1; d.caret = crate::doc::Pos { p, i: d.len(p) }; } else { self.sel = self.keys(); if self.sel.len() == 1 || self.bulk_id == 0 { self.bulk_id = self.next_id(); } }
            }
            Act::Copy | Act::Cut => {
                if let Some(f) = self.in_field() { let c = f.chosen(); if !c.is_empty() { crate::ui::set_clipboard(self.g.hwnd, &c, ""); if act == Act::Cut { self.in_field().unwrap().insert(""); self.field_changed(); } } return }
                let Some(i) = self.active else { return };
                let d = &self.tabs[i].doc;
                if d.caret == d.anchor && !d.paras[d.caret.p].kind.solid() { return }
                crate::ui::set_clipboard(self.g.hwnd, &d.selected_text(), &if file { String::new() } else { clean::wrap(&d.selected_html()) });
                if act == Act::Cut { self.edit(|d| d.erase(false, d.caret)); }
            }
            Act::Paste(plain) => {
                let html = if plain || file || self.focus != Focus::Body { None } else { crate::ui::clipboard_html(self.g.hwnd) };
                if let (Some(h), true) = (html, self.active.is_some()) {
                    let page = clean::clean(&h);
                    if !page.is_empty() { let page = self.keep_pictures(&page); return self.edit(|d| d.insert_doc(Doc::from_html(&page))) }
                }
                if self.active.is_some() && !file && !plain && self.focus == Focus::Body && crate::ui::clipboard(self.g.hwnd).is_none() {
                    let Some(p) = pages::clipboard_picture(self.g.hwnd) else { return };
                    self.add_pictures(&[p.to_string_lossy().into_owned()]);
                    let _ = std::fs::remove_file(p);
                    return;
                }
                let Some(text) = crate::ui::clipboard(self.g.hwnd) else { return };
                if let Some(f) = self.in_field() { f.insert(&text); return self.field_changed() }
                self.edit(|d| d.type_in(&text));
            }
            Act::Date => { let now = crate::look::now(ar); self.edit(|d| d.type_in(&now)) }
            Act::Dir(d) => if let (Some(i), true) = (self.active, file) { if let Some(f) = &mut self.tabs[i].file { f.dir = d; } self.save_soon(); self.reveal(); } else { self.edit(|x| x.set_dir(d)) },
            Act::Mark(m) => { self.set_focus(Focus::Body); self.edit(|d| d.mark(m)) }
            Act::Ink(c) => { if !c.is_empty() { self.ink = c; } self.act(Act::Mark(Mark::Color(crate::svg::color(c)))) }
            Act::Marker(c) => { if !c.is_empty() { self.marker = c; } self.act(Act::Mark(Mark::Back(crate::svg::color(c)))) }
            Act::Kind(k) => { self.set_focus(Focus::Body); self.edit(|d| d.set_kind(k)) }
            Act::List(k) => { self.set_focus(Focus::Body); self.edit(|d| d.list(k)) }
            Act::Table(op) => self.edit(|d| d.table(op, false)),
            Act::NewTable => self.edit(|d| d.insert_table(3, 3)),
            Act::Rule => self.edit(|d| d.insert_rule()),
            Act::Callout => self.edit(|d| d.callout()),
            Act::Images => self.job(Job::Images(None)),
            Act::Slash(i) => {
                let Some(it) = self.slash_items().into_iter().nth(i) else { return };
                let Some((from, _, _)) = self.slash.take() else { return };
                self.edit(|d| { d.anchor = from; d.erase(false, from); });
                self.act(it.2);
            }
            Act::ImageSize(k) => self.edit(|d| { let p = d.caret.p; if let Kind::Image(n) = d.paras[p].kind { let m = d.images[n as usize].sized(k); d.set_image(p, m); } }),
            Act::ImageDelete => self.edit(|d| d.erase(false, d.caret)),
            Act::Font(f) => self.set_font("family", f.into()),
            Act::Weight(n) => self.set_font("weight", n.into()),
            Act::Size(n) => self.set_font("size", n.into()),
            Act::SetPaper(c) => self.set_note(&[("paper", c.into())]),
            Act::SetPattern(c) => self.set_note(&[("pattern", c.into())]),
            Act::OwnPaper => self.job(Job::Color),
            Act::Zoom(by) => { let Some(i) = self.active else { return }; let o = &mut self.tabs[i]; o.zoom = if by == 0 { 1. } else { ((o.zoom * 10.).round() + by as f32).clamp(5., 50.) / 10. }; o.measure(&self.settings); }
            Act::Find(more) => {
                let Some(i) = self.active else { return self.set_focus(Focus::Search) };
                let mut q = self.tabs[i].doc.selected_text();
                let mut f = self.finding.take().unwrap_or_else(|| Finding { find: self.last_find.clone(), ..Default::default() });
                if q.contains('\n') || q.is_empty() { q = f.find.str(); }
                f.find = Field::new(&q);
                f.find.all();
                f.more = more;
                self.finding = Some(f);
                self.set_focus(Focus::Find);
                self.search_again(true);
            }
            Act::FindGo(on) => { let Some(f) = &mut self.finding else { return self.act(Act::Find(false)) }; let n = f.all.len(); if n > 0 { f.at = (f.at + if on { 1 } else { n - 1 }) % n; self.show_found(); } }
            Act::FindMore => if let Some(f) = &mut self.finding { f.more = !f.more; },
            Act::FindClose => { if let Some(f) = &self.finding { self.last_find = f.find.clone(); } self.close_find() }
            Act::ReplaceOne | Act::ReplaceAll => {
                let Some(f) = &self.finding else { return };
                let (all, at, new) = (f.all.clone(), f.at, f.with.str());
                if all.is_empty() { return }
                if act == Act::ReplaceAll { self.edit(|d| d.replace(&all, &new)); self.search_again(true); } else { self.edit(|d| d.replace(&all[at..=at], &new)); self.search_again(false); self.show_found(); }
            }
            _ => {}
        }
    }
    fn open_id_of(&self, i: usize) -> String { s(&self.tabs[i].note, "id").into() }
    /// Pictures that a pasted page carries inside itself become files of the note.
    fn keep_pictures(&self, page: &str) -> String {
        let (mut out, mut rest, id) = (String::new(), page, self.open_id());
        while let Some(i) = rest.find("data:image/") {
            out.push_str(&rest[..i]);
            let end = rest[i..].find('"').map_or(rest.len(), |e| i + e);
            out.push_str(&self.store.save_asset_data(&id, &rest[i..end], None).unwrap_or_default());
            rest = &rest[end..];
        }
        out + rest
    }
    /// Long menus open where the present choice can be seen.
    fn show_checked(&mut self) {
        let Some(p) = &mut self.popup else { return };
        if let Pop::Menu(items) = &p.what { let at = items.iter().position(|i| matches!(i, Item::Do { check: Some(true), .. })).unwrap_or(0); p.scroll = (at as f32 * 32. - 200.).max(0.); }
        let (h, top) = (self.g.size().1, match p.from { From::Box(b) => b.y + b.h, From::Point(_, y) => y });
        let _ = (h, top);
    }
    pub fn setting(&mut self, k: &str, v: Value) { self.settings = self.store.set_settings(json!({ k: v })); self.apply(k); }
    /// Chooses a card or lets go of it; with Shift everything up to it.
    pub fn select(&mut self, k: String, range: bool) {
        if self.sel.is_empty() { self.bulk_id = self.next_id(); }
        let keys = self.keys();
        let at = |k: &String| keys.iter().position(|x| x == k);
        if let (true, Some(a), Some(b)) = (range, self.last_sel.as_ref().and_then(at), at(&k)) {
            for x in &keys[a.min(b)..=a.max(b)] { if !self.sel.contains(x) { self.sel.push(x.clone()); } }
            return;
        }
        if let Some(i) = self.sel.iter().position(|x| *x == k) { self.sel.remove(i); } else { self.sel.push(k.clone()); }
        self.last_sel = Some(k);
    }
}
/// Shows a file in File Explorer.
fn reveal(path: &str) { unsafe { ShellExecuteW(None, windows::core::w!("open"), windows::core::w!("explorer.exe"), &HSTRING::from(format!("/select,\"{path}\"")), None, SW_SHOWNORMAL); } }

impl Open {
    /// The direction chosen for the line with the caret, or for the whole text file.
    pub fn dir(&self) -> Option<bool> { self.file.as_ref().map_or(self.doc.paras[self.doc.caret.p].forced, |f| f.dir) }
    pub fn name(&self, ar: bool) -> String {
        if let Some(f) = &self.file { return if f.name.is_empty() { t("untitled", ar).into() } else { f.name.clone() } }
        let n = self.title.str(); if !n.trim().is_empty() { return n.trim().into() } self.doc.saved_text().lines().map(str::trim).find(|l| !l.is_empty()).map_or(t("untitled", ar).into(), |l| l.chars().take(60).collect()) }
}
