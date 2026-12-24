//! Storage layer: every note is a plain JSON `.tnote` file inside the notes folder.
//! The layout is the same one TakeNote 1.x used, so existing notes, folders, covers and the
//! recycle bin keep working:
//!
//! ```text
//! <notes folder>/<note>.tnote
//! <notes folder>/<folder>/<note>.tnote
//! <notes folder>/.takenote/{trash,assets/<note id>,folders.json,groups.json}
//! ```

use base64::{engine::general_purpose::STANDARD as B64, Engine};
use regex_lite::Regex;
use serde_json::{json, Map, Value};
use std::{
    collections::{HashMap, HashSet},
    fs, io,
    path::{Component, Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        LazyLock,
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const META_DIR: &str = ".takenote";
const EXT: &str = ".tnote";

pub type Res<T> = Result<T, String>;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

pub fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64
}

/// Until this moment the folder watcher ignores changes, because TakeNote is making them itself.
static MUTE_UNTIL: AtomicU64 = AtomicU64::new(0);
fn mute() {
    MUTE_UNTIL.store(now_ms() + 1500, Ordering::Relaxed);
}
pub fn muted() -> bool {
    now_ms() < MUTE_UNTIL.load(Ordering::Relaxed)
}

fn random_hex(bytes: usize) -> String {
    let mut b = [0u8; 8];
    getrandom::fill(&mut b[..bytes]).expect("system random source");
    b[..bytes].iter().map(|x| format!("{x:02x}")).collect()
}

/// Time in base 36 followed by 8 random hex digits.
pub fn uid() -> String {
    let mut n = now_ms();
    let mut out = Vec::new();
    while n > 0 {
        out.push(b"0123456789abcdefghijklmnopqrstuvwxyz"[(n % 36) as usize]);
        n /= 36;
    }
    out.reverse();
    String::from_utf8(out).unwrap() + &random_hex(4)
}

/// Ids become file and folder names, so anything that could leave the notes folder is refused.
fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_alphanumeric())
}

fn safe_name(s: &str) -> String {
    let spaced: String = s
        .chars()
        .map(|c| if c < ' ' || "\\/:*?\"<>|".contains(c) { ' ' } else { c })
        .collect();
    let joined = spaced.split_whitespace().collect::<Vec<_>>().join(" ");
    let cut: String = joined.trim_start_matches('.').chars().take(80).collect();
    let name = cut.trim().to_string();
    let low = name.to_ascii_lowercase();
    let reserved = matches!(low.as_str(), "con" | "prn" | "aux" | "nul")
        || (low.len() == 4
            && (low.starts_with("com") || low.starts_with("lpt"))
            && low.as_bytes()[3].is_ascii_digit());
    match name {
        n if n.is_empty() => "Untitled".into(),
        n if reserved => format!("_{n}"),
        n => n,
    }
}

/// Windows drops trailing dots from folder names, so they are removed before the name is used.
fn safe_folder(s: &str) -> String {
    let n = safe_name(s);
    match n.trim_end_matches(['.', ' ']) {
        "" => "Untitled".into(),
        t => t.to_string(),
    }
}

fn same_path(a: &Path, b: &Path) -> bool {
    if cfg!(windows) {
        a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
    } else {
        a == b
    }
}

/// Write to a temporary file first, so a crash never leaves a half-written note.
fn write_atomic(file: &Path, data: &[u8]) -> io::Result<()> {
    mute();
    replace_file(file, data)
}
fn replace_file(file: &Path, data: &[u8]) -> io::Result<()> {
    let mut tmp = file.as_os_str().to_owned();
    tmp.push(format!(".{}.tmp", random_hex(3)));
    let tmp = PathBuf::from(tmp);
    let write = || -> io::Result<()> {
        let mut f = fs::File::create(&tmp)?;
        io::Write::write_all(&mut f, data)?;
        f.sync_all()?;
        drop(f);
        // antivirus and sync apps can hold a file for a moment on Windows
        let mut tries = 0;
        loop {
            match fs::rename(&tmp, file) {
                Err(e) if e.kind() == io::ErrorKind::PermissionDenied && tries < 6 => {
                    tries += 1;
                    std::thread::sleep(Duration::from_millis(40 * tries));
                }
                r => return r,
            }
        }
    };
    let r = write();
    if r.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    r
}

/// JSON with one space of indentation, like the files written by TakeNote 1.x.
fn pretty(v: &Value) -> Vec<u8> {
    use serde::Serialize;
    let mut out = Vec::new();
    let fmt = serde_json::ser::PrettyFormatter::with_indent(b" ");
    v.serialize(&mut serde_json::Serializer::with_formatter(&mut out, fmt)).expect("JSON");
    out
}

/// JavaScript can write half of an emoji as a lone `\ud83d` escape, which strict JSON refuses.
/// Those are replaced so the note still opens.
pub fn parse_json(bytes: &[u8]) -> Res<Value> {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    if let Ok(v) = serde_json::from_slice(bytes) {
        return Ok(v);
    }
    let text = String::from_utf8_lossy(bytes);
    let b = text.as_bytes();
    let unit = |i: usize| -> Option<u16> {
        (b.get(i) == Some(&b'\\') && b.get(i + 1) == Some(&b'u'))
            .then(|| text.get(i + 2..i + 6))
            .flatten()
            .and_then(|h| u16::from_str_radix(h, 16).ok())
    };
    let mut out = String::with_capacity(text.len());
    let (mut i, mut from) = (0, 0);
    while i < b.len() {
        if b[i] != b'\\' {
            i += 1;
            continue;
        }
        match unit(i) {
            Some(0xD800..=0xDBFF) if matches!(unit(i + 6), Some(0xDC00..=0xDFFF)) => i += 12,
            Some(0xD800..=0xDFFF) => {
                out.push_str(&text[from..i]);
                out.push_str("\\ufffd");
                i += 6;
                from = i;
            }
            _ => i += 2,
        }
    }
    out.push_str(text.get(from..).unwrap_or(""));
    serde_json::from_str(&out).map_err(err)
}

fn read_json(p: &Path) -> Res<Value> {
    parse_json(&fs::read(p).map_err(err)?)
}

/// A text field of a note ("" when it is missing or is not text).
fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or("")
}
fn flag(v: &Value, key: &str) -> bool {
    v.get(key).and_then(Value::as_bool).unwrap_or(false)
}
fn number(v: &Value, key: &str) -> Option<Value> {
    v.get(key).filter(|x| x.as_f64().is_some_and(|n| n > 0.0)).cloned()
}

fn defaults() -> Value {
    json!({
        "notesDir": "",
        "theme": "system",
        "uiLanguage": "en",
        "fontFamily": "Segoe UI Variable Text",
        "fontSize": 16,
        "fontWeight": 400,
        "lineHeight": 1.7,
        "spellcheck": true,
        "wordWrap": true,
        "newTabType": "note",
        "libraryView": "grid",
        "libraryShow": "both",
        "librarySort": "updated",
        "restoreSession": true,
        "showStatusBar": true,
        "checkUpdates": true,
        "windowBounds": null
    })
}

pub fn mime_of(file: &str) -> &'static str {
    match file.rsplit('.').next().unwrap_or("").to_ascii_lowercase().as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "bmp" => "image/bmp",
        _ => "image/png",
    }
}

#[derive(Clone)]
struct Cached {
    mtime: Option<SystemTime>,
    id: String,
    meta: Value,
}

pub struct Store {
    settings: Value,
    settings_path: PathBuf,
    session_path: PathBuf,
    root: PathBuf,
    /// note id -> file
    index: HashMap<String, PathBuf>,
    cache: HashMap<PathBuf, Cached>,
}

impl Store {
    pub fn open(data_dir: &Path, documents: &Path) -> Res<Store> {
        fs::create_dir_all(data_dir).map_err(err)?;
        let settings_path = data_dir.join("settings.json");
        let mut settings = defaults();
        if let Ok(Value::Object(saved)) = read_json(&settings_path) {
            settings.as_object_mut().unwrap().extend(saved);
        }
        if text(&settings, "notesDir").is_empty() {
            settings["notesDir"] = json!(documents.join("TakeNote").to_string_lossy());
        }
        let mut s = Store {
            root: PathBuf::from(text(&settings, "notesDir")),
            settings,
            settings_path,
            session_path: data_dir.join("session.json"),
            index: HashMap::new(),
            cache: HashMap::new(),
        };
        s.ensure_dirs()?;
        s.persist_settings();
        Ok(s)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }
    fn meta_dir(&self) -> PathBuf {
        self.root.join(META_DIR)
    }
    fn trash_dir(&self) -> PathBuf {
        self.meta_dir().join("trash")
    }
    fn assets_dir(&self, id: &str) -> Res<PathBuf> {
        if !valid_id(id) {
            return Err("Bad note id".into());
        }
        Ok(self.meta_dir().join("assets").join(id))
    }
    fn trash_file(&self, id: &str) -> Res<PathBuf> {
        if !valid_id(id) {
            return Err("Bad note id".into());
        }
        Ok(self.trash_dir().join(format!("{id}{EXT}")))
    }

    fn ensure_dirs(&mut self) -> Res<()> {
        fs::create_dir_all(self.trash_dir()).map_err(err)?;
        fs::create_dir_all(self.meta_dir().join("assets")).map_err(err)?;
        crate::platform::hide(&self.meta_dir());
        Ok(())
    }

    // ---------- settings & session ----------
    fn persist_settings(&self) {
        let _ = replace_file(&self.settings_path, &serde_json::to_vec_pretty(&self.settings).unwrap());
    }
    pub fn settings(&self) -> Value {
        self.settings.clone()
    }
    pub fn set_settings(&mut self, patch: Value) -> Value {
        if let Value::Object(p) = patch {
            // the notes folder only changes through change_notes_dir
            let p = p.into_iter().filter(|(k, _)| k != "notesDir");
            self.settings.as_object_mut().unwrap().extend(p);
        }
        self.persist_settings();
        self.settings()
    }
    pub fn load_session(&self) -> Value {
        read_json(&self.session_path).unwrap_or(Value::Null)
    }
    pub fn save_session(&self, data: &Value) -> Res<()> {
        replace_file(&self.session_path, &serde_json::to_vec(data).unwrap()).map_err(err)
    }

    // ---------- folders ----------
    /// Folder names come from the interface and from note files: only one plain name is accepted.
    fn folder_path(&self, folder: &str) -> Res<PathBuf> {
        if folder.is_empty() {
            return Ok(self.root.clone());
        }
        let mut parts = Path::new(folder).components();
        match (parts.next(), parts.next()) {
            (Some(Component::Normal(n)), None) if !n.to_string_lossy().starts_with('.') => Ok(self.root.join(n)),
            _ => Err("Bad folder name".into()),
        }
    }
    fn folder_of(&self, p: &Path) -> String {
        p.parent()
            .and_then(|d| d.strip_prefix(&self.root).ok())
            .map(|r| r.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    pub fn folder_meta(&self) -> Value {
        read_json(&self.meta_dir().join("folders.json")).ok().filter(Value::is_object).unwrap_or_else(|| json!({}))
    }
    fn write_folder_meta(&self, m: &Value) -> Res<()> {
        write_atomic(&self.meta_dir().join("folders.json"), &pretty(m)).map_err(err)
    }
    pub fn groups(&self) -> Value {
        read_json(&self.meta_dir().join("groups.json")).ok().filter(Value::is_array).unwrap_or_else(|| json!([]))
    }
    pub fn save_groups(&self, groups: Value) -> Res<Value> {
        let g = if groups.is_array() { groups } else { json!([]) };
        write_atomic(&self.meta_dir().join("groups.json"), &pretty(&g)).map_err(err)?;
        Ok(g)
    }
    pub fn set_folder_meta(&self, name: &str, patch: Value) -> Res<Value> {
        let mut m = self.folder_meta();
        let all = m.as_object_mut().unwrap();
        let mut one = all.get(name).and_then(Value::as_object).cloned().unwrap_or_default();
        if let Value::Object(p) = patch {
            one.extend(p);
        }
        one.retain(|_, v| !v.is_null() && v.as_str() != Some(""));
        if one.is_empty() {
            all.shift_remove(name);
        } else {
            all.insert(name.into(), Value::Object(one));
        }
        self.write_folder_meta(&m)?;
        Ok(m)
    }

    pub fn list_folders(&self) -> Res<Vec<String>> {
        let mut out: Vec<String> = fs::read_dir(&self.root)
            .map_err(err)?
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| !n.starts_with('.'))
            .collect();
        out.sort_by_key(|n| n.to_lowercase());
        Ok(out)
    }
    pub fn create_folder(&self, name: &str) -> Res<String> {
        let base = safe_folder(name);
        let mut n = base.clone();
        let mut i = 2;
        while self.root.join(&n).exists() {
            n = format!("{base} ({i})");
            i += 1;
        }
        mute();
        fs::create_dir(self.root.join(&n)).map_err(err)?;
        Ok(n)
    }
    pub fn rename_folder(&mut self, old: &str, new: &str) -> Res<String> {
        let n = safe_folder(new);
        if n == old {
            return Ok(n);
        }
        let (from, to) = (self.folder_path(old)?, self.root.join(&n));
        if to.exists() && !same_path(&from, &to) {
            return Err("A folder with this name already exists".into());
        }
        mute();
        fs::rename(&from, &to).map_err(err)?;
        let mut m = self.folder_meta();
        if let Some(v) = m.as_object_mut().unwrap().shift_remove(old) {
            m[&n] = v;
            self.write_folder_meta(&m)?;
        }
        self.list_notes()?;
        Ok(n)
    }
    /// The notes inside go to the recycle bin. A folder that also holds other files is kept.
    pub fn delete_folder(&mut self, name: &str) -> Res<()> {
        if name.is_empty() {
            return Err("Bad folder name".into());
        }
        let dir = self.folder_path(name)?;
        let ids: Vec<String> =
            self.list_notes()?.iter().filter(|m| text(m, "folder") == name).map(|m| text(m, "id").to_string()).collect();
        for id in ids {
            self.trash_note(&id)?;
        }
        mute();
        let _ = fs::remove_dir(&dir);
        let mut m = self.folder_meta();
        if m.as_object_mut().unwrap().shift_remove(name).is_some() {
            self.write_folder_meta(&m)?;
        }
        Ok(())
    }

    // ---------- notes ----------
    fn meta_from(&self, n: &Value, p: &Path) -> Value {
        static THUMB: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"<img[^>]+src="(tnasset://[^"]+)""#).unwrap());
        let (html, body) = (text(n, "html"), text(n, "text"));
        let mut m = json!({
            "id": text(n, "id"),
            "title": text(n, "title"),
            "preview": body.chars().take(300).collect::<String>(),
            "pinned": flag(n, "pinned"),
            "color": text(n, "color"),
            "icon": text(n, "icon"),
            "cover": text(n, "cover"),
            "paper": text(n, "paper"),
            "pattern": text(n, "pattern"),
            "folder": self.folder_of(p),
            "path": p.to_string_lossy(),
            "thumb": THUMB.captures(html).map_or("", |c| c.get(1).unwrap().as_str()),
            "hasSketch": html.contains("data-sketch"),
            "words": body.split_whitespace().count()
        });
        for k in ["created", "updated"] {
            if let Some(v) = number(n, k) {
                m[k] = v;
            }
        }
        m
    }

    fn scan_dir(&mut self, dir: &Path, top: bool, out: &mut Vec<Cached>) {
        let Ok(entries) = fs::read_dir(dir) else { return };
        for e in entries.flatten() {
            let (p, name) = (e.path(), e.file_name().to_string_lossy().into_owned());
            let Ok(kind) = e.file_type() else { continue };
            if kind.is_dir() {
                if top && !name.starts_with('.') {
                    self.scan_dir(&p, false, out);
                }
                continue;
            }
            if !kind.is_file() || !name.ends_with(EXT) {
                continue;
            }
            let mtime = fs::metadata(&p).and_then(|m| m.modified()).ok();
            if let Some(c) = self.cache.get(&p).filter(|c| c.mtime.is_some() && c.mtime == mtime) {
                out.push(c.clone());
                continue;
            }
            // a file that cannot be read is skipped, never changed
            let Ok(n) = read_json(&p) else { continue };
            let id = text(&n, "id").to_string();
            if id.is_empty() {
                continue;
            }
            let c = Cached { mtime, id, meta: self.meta_from(&n, &p) };
            self.cache.insert(p, c.clone());
            out.push(c);
        }
    }

    /// A copied `.tnote` carries the same id as its original: the copy gets its own id.
    fn re_id(&mut self, p: &Path) -> Res<Cached> {
        let mut n = read_json(p)?;
        let (old, id) = (text(&n, "id").to_string(), uid());
        if let (Ok(from), Ok(to)) = (self.assets_dir(&old), self.assets_dir(&id)) {
            let _ = copy_dir(&from, &to);
        }
        retarget(&mut n, &old, &id);
        n["id"] = json!(id);
        n.as_object_mut().unwrap().shift_remove("portable");
        write_atomic(p, &pretty(&n)).map_err(err)?;
        let c = Cached { mtime: fs::metadata(p).and_then(|m| m.modified()).ok(), id, meta: self.meta_from(&n, p) };
        self.cache.insert(p.to_path_buf(), c.clone());
        Ok(c)
    }

    pub fn list_notes(&mut self) -> Res<Vec<Value>> {
        let known = std::mem::take(&mut self.index);
        let mut found = Vec::new();
        self.scan_dir(&self.root.clone(), true, &mut found);
        let path_of = |c: &Cached| PathBuf::from(text(&c.meta, "path"));

        // the id stays on the file we already knew, else on the oldest one
        let mut order: Vec<usize> = (0..found.len()).collect();
        order.sort_by(|&a, &b| {
            let key = |i: usize| {
                let c: &Cached = &found[i];
                let p = path_of(c);
                (known.get(&c.id) != Some(&p), c.meta["created"].as_f64().unwrap_or(0.0), p)
            };
            key(a).partial_cmp(&key(b)).unwrap()
        });
        let mut seen = HashSet::new();
        for i in order {
            let id = found[i].id.clone();
            if !valid_id(&id) || !seen.insert(id) {
                if let Ok(c) = self.re_id(&path_of(&found[i])) {
                    seen.insert(c.id.clone());
                    found[i] = c;
                } else {
                    found[i].id.clear();
                }
            }
        }
        found.retain(|c| !c.id.is_empty());
        self.index = found.iter().map(|c| (c.id.clone(), path_of(c))).collect();
        let live: HashSet<&PathBuf> = self.index.values().collect();
        self.cache.retain(|p, _| live.contains(p));
        Ok(found.into_iter().map(|c| c.meta).collect())
    }

    pub fn path_of(&mut self, id: &str) -> Res<Option<PathBuf>> {
        if !self.index.get(id).is_some_and(|p| p.exists()) {
            self.list_notes()?;
        }
        Ok(self.index.get(id).cloned())
    }

    pub fn read_note(&mut self, id: &str) -> Res<Option<Value>> {
        let Some(p) = self.path_of(id)? else { return Ok(None) };
        let mut n = read_json(&p)?;
        n["folder"] = json!(self.folder_of(&p));
        n["path"] = json!(p.to_string_lossy());
        Ok(Some(n))
    }

    fn unique_path(dir: &Path, base: &str, own: Option<&Path>) -> PathBuf {
        let mut name = format!("{base}{EXT}");
        let mut i = 2;
        loop {
            let p = dir.join(&name);
            if let Some(o) = own.filter(|o| same_path(o, &p)) {
                return o.to_path_buf();
            }
            if !p.exists() {
                return p;
            }
            name = format!("{base} ({i}){EXT}");
            i += 1;
        }
    }

    /// Saves the note under a file name made from its title. Returns `{ path, folder }`.
    pub fn save_note(&mut self, note: &Value) -> Res<Value> {
        let id = text(note, "id").to_string();
        if !valid_id(&id) {
            return Err("Bad note id".into());
        }
        let cur = self.path_of(&id)?;
        let folder = match note.get("folder").and_then(Value::as_str) {
            Some(f) => f.to_string(),
            None => cur.as_deref().map(|p| self.folder_of(p)).unwrap_or_default(),
        };
        let dir = self.folder_path(&folder)?;
        if !dir.exists() {
            mute();
            fs::create_dir_all(&dir).map_err(err)?;
        }
        let data = json!({
            "version": 1,
            "id": id,
            "title": text(note, "title"),
            "html": text(note, "html"),
            "text": text(note, "text"),
            "created": number(note, "created").unwrap_or_else(|| json!(now_ms())),
            "updated": number(note, "updated").unwrap_or_else(|| json!(now_ms())),
            "pinned": flag(note, "pinned"),
            "color": text(note, "color"),
            "font": note.get("font").cloned().unwrap_or(Value::Null),
            "icon": text(note, "icon"),
            "cover": text(note, "cover"),
            "paper": text(note, "paper"),
            "pattern": text(note, "pattern")
        });
        let target = Self::unique_path(&dir, &safe_name(&display_title(&data)), cur.as_deref());
        write_atomic(&target, &pretty(&data)).map_err(err)?;
        if let Some(old) = cur.filter(|c| *c != target) {
            let _ = fs::remove_file(&old);
            self.cache.remove(&old);
        }
        let r = json!({ "path": target.to_string_lossy(), "folder": self.folder_of(&target) });
        self.index.insert(id, target);
        Ok(r)
    }

    pub fn create_note(&mut self, folder: &str) -> Res<Value> {
        let now = now_ms();
        let mut n = json!({
            "id": uid(), "title": "", "html": "", "text": "", "created": now, "updated": now,
            "pinned": false, "color": "", "folder": folder
        });
        let r = self.save_note(&n)?;
        n["path"] = r["path"].clone();
        n["folder"] = r["folder"].clone();
        Ok(n)
    }

    pub fn move_note(&mut self, id: &str, folder: &str) -> Res<Value> {
        let Some(mut n) = self.read_note(id)? else { return Ok(Value::Null) };
        n["folder"] = json!(folder);
        self.save_note(&n)
    }

    pub fn duplicate_note(&mut self, id: &str) -> Res<Option<String>> {
        let Some(mut n) = self.read_note(id)? else { return Ok(None) };
        let nid = uid();
        let (from, to) = (self.assets_dir(id)?, self.assets_dir(&nid)?);
        if from.exists() {
            copy_dir(&from, &to).map_err(err)?;
        }
        retarget(&mut n, id, &nid);
        n["title"] = json!(format!("{} (copy)", display_title(&n)));
        n["id"] = json!(nid);
        n["created"] = json!(now_ms());
        n["updated"] = json!(now_ms());
        n["pinned"] = json!(false);
        self.save_note(&n)?;
        Ok(Some(nid))
    }

    // ---------- recycle bin ----------
    pub fn trash_note(&mut self, id: &str) -> Res<bool> {
        let Some(p) = self.path_of(id)? else { return Ok(false) };
        let mut n = read_json(&p)?;
        n["trashedFrom"] = json!(self.folder_of(&p));
        n["trashedAt"] = json!(now_ms());
        write_atomic(&self.trash_file(id)?, &pretty(&n)).map_err(err)?;
        fs::remove_file(&p).map_err(err)?;
        self.cache.remove(&p);
        self.index.remove(id);
        Ok(true)
    }
    pub fn list_trash(&self) -> Vec<Value> {
        let Ok(entries) = fs::read_dir(self.trash_dir()) else { return vec![] };
        entries
            .flatten()
            .filter_map(|e| {
                let id = e.file_name().to_string_lossy().strip_suffix(EXT)?.to_string();
                let n = read_json(&e.path()).ok()?;
                let mut m = self.meta_from(&n, &e.path());
                m["id"] = json!(id);
                m["folder"] = json!(text(&n, "trashedFrom"));
                m["trashedAt"] = n.get("trashedAt").cloned().unwrap_or(json!(0));
                m["trashed"] = json!(true);
                Some(m)
            })
            .collect()
    }
    pub fn restore_note(&mut self, id: &str) -> Res<bool> {
        let p = self.trash_file(id)?;
        let mut n = read_json(&p)?;
        // a note with this id can be back in the folder already (copied from a backup): keep both
        if self.path_of(id)?.is_some() {
            let nid = uid();
            let _ = copy_dir(&self.assets_dir(id)?, &self.assets_dir(&nid)?);
            retarget(&mut n, id, &nid);
            n["id"] = json!(nid);
        } else {
            n["id"] = json!(id);
        }
        let from = text(&n, "trashedFrom").to_string();
        n["folder"] = json!(if self.folder_path(&from).is_ok() { from } else { String::new() });
        self.save_note(&n)?;
        fs::remove_file(&p).map_err(err)?;
        Ok(true)
    }
    /// Deletes from the recycle bin, or the live note when it is not in the bin (empty new notes).
    pub fn delete_forever(&mut self, id: &str) -> Res<bool> {
        let binned = self.trash_file(id)?;
        let live = self.path_of(id)?;
        mute();
        if binned.exists() {
            fs::remove_file(&binned).map_err(err)?;
            if live.is_some() {
                return Ok(true); // the pictures still belong to the live note
            }
        } else if let Some(p) = live {
            fs::remove_file(&p).map_err(err)?;
            self.cache.remove(&p);
            self.index.remove(id);
        }
        let _ = fs::remove_dir_all(self.assets_dir(id)?);
        Ok(true)
    }
    pub fn empty_trash(&mut self) -> Res<bool> {
        for m in self.list_trash() {
            self.delete_forever(text(&m, "id"))?;
        }
        Ok(true)
    }

    // ---------- portable .tnote (pictures embedded) ----------
    fn inline_assets(&self, s: &str) -> String {
        static RE: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"(?i)tnasset://([a-z0-9]+)/([a-z0-9]+\.[a-z0-9]+)").unwrap());
        RE.replace_all(s, |c: &regex_lite::Captures| match self.asset_path(&c[1], &c[2]).and_then(|p| fs::read(p).ok()) {
            Some(b) => format!("data:{};base64,{}", mime_of(&c[2]), B64.encode(b)),
            None => c[0].to_string(),
        })
        .into_owned()
    }
    pub fn export_tnote(&mut self, id: &str, dest: &Path) -> Res<()> {
        let mut n = self.read_note(id)?.ok_or("Note not found")?;
        let o = n.as_object_mut().unwrap();
        for k in ["path", "folder", "pinned"] {
            o.shift_remove(k);
        }
        for k in ["html", "cover"] {
            let v = self.inline_assets(o.get(k).and_then(Value::as_str).unwrap_or(""));
            o.insert(k.into(), json!(v));
        }
        o.insert("portable".into(), json!(true));
        write_atomic(dest, &serde_json::to_vec(&n).unwrap()).map_err(err)
    }
    fn extract_data(&self, id: &str, s: &str) -> Res<String> {
        static RE: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"data:image/[a-z+]+;base64,[A-Za-z0-9+/=]+").unwrap());
        let (mut out, mut last) = (String::new(), 0);
        for m in RE.find_iter(s) {
            out.push_str(&s[last..m.start()]);
            out.push_str(&self.save_asset_data(id, m.as_str(), None)?);
            last = m.end();
        }
        out.push_str(&s[last..]);
        Ok(out)
    }
    /// Opens a `.tnote` from anywhere: a file of this library as it is, any other one as a new note.
    pub fn import_tnote(&mut self, file: &Path) -> Res<String> {
        let mut j = read_json(file)?;
        if !j.is_object() {
            return Err("Not a TakeNote file".into());
        }
        self.list_notes()?;
        let file = std::path::absolute(file).map_err(err)?;
        if let Some((id, _)) = self.index.iter().find(|(_, p)| same_path(p, &file)) {
            return Ok(id.clone());
        }
        let old = text(&j, "id").to_string();
        if self.index.contains_key(&old) && !flag(&j, "portable") {
            return Ok(old);
        }
        let id = uid();
        for k in ["html", "cover"] {
            j[k] = json!(self.extract_data(&id, text(&j, k))?);
        }
        j["id"] = json!(id);
        j["folder"] = json!("");
        j["updated"] = json!(now_ms());
        j["pinned"] = json!(false);
        self.save_note(&j)?;
        Ok(id)
    }

    // ---------- pictures ----------
    pub fn save_asset_data(&self, bucket: &str, data_url: &str, ext: Option<&str>) -> Res<String> {
        let (head, body) = data_url
            .strip_prefix("data:")
            .and_then(|d| d.split_once(";base64,"))
            .ok_or("Bad picture data")?;
        let ext = ext.filter(|e| valid_id(e)).unwrap_or(match head {
            "image/jpeg" => "jpg",
            "image/gif" => "gif",
            "image/webp" => "webp",
            "image/svg+xml" => "svg",
            "image/bmp" => "bmp",
            _ => "png",
        });
        let bytes = B64.decode(body.trim()).map_err(err)?;
        let dir = self.assets_dir(bucket)?;
        fs::create_dir_all(&dir).map_err(err)?;
        let name = format!("{}.{ext}", uid());
        write_atomic(&dir.join(&name), &bytes).map_err(err)?;
        Ok(format!("tnasset://{bucket}/{name}"))
    }
    pub fn save_asset_file(&self, bucket: &str, file: &Path) -> Res<String> {
        let ext = file.extension().map(|e| e.to_string_lossy().to_lowercase()).filter(|e| valid_id(e));
        let dir = self.assets_dir(bucket)?;
        fs::create_dir_all(&dir).map_err(err)?;
        let name = format!("{}.{}", uid(), ext.as_deref().unwrap_or("png"));
        mute();
        fs::copy(file, dir.join(&name)).map_err(err)?;
        Ok(format!("tnasset://{bucket}/{name}"))
    }
    pub fn asset_path(&self, bucket: &str, file: &str) -> Option<PathBuf> {
        let (name, ext) = file.split_once('.')?;
        (valid_id(name) && valid_id(ext)).then(|| self.assets_dir(bucket).ok().map(|d| d.join(file)))?
    }

    // ---------- change the notes folder ----------
    pub fn change_notes_dir(&mut self, dir: &Path, move_existing: bool) -> Res<Value> {
        let dir = std::path::absolute(dir).map_err(err)?;
        let old = self.root.clone();
        if same_path(&dir, &old) {
            return Ok(self.settings());
        }
        fs::create_dir_all(&dir).map_err(err)?;
        if move_existing {
            mute();
            for e in fs::read_dir(&old).map_err(err)?.flatten() {
                let src = e.path();
                let is_dir = e.file_type().is_ok_and(|t| t.is_dir());
                let is_note = e.file_name().to_string_lossy().ends_with(EXT);
                // the new folder can be inside the old one
                if (is_dir || is_note) && !dir.starts_with(&src) {
                    move_tree(&src, &dir.join(e.file_name())).map_err(err)?;
                }
            }
        }
        self.settings["notesDir"] = json!(dir.to_string_lossy());
        self.root = dir;
        self.cache.clear();
        self.index.clear();
        self.ensure_dirs()?;
        self.persist_settings();
        Ok(self.settings())
    }
}

fn display_title(n: &Value) -> String {
    let title = text(n, "title").trim();
    if !title.is_empty() {
        return title.to_string();
    }
    match text(n, "text").lines().map(str::trim).find(|l| !l.is_empty()) {
        Some(l) => l.chars().take(60).collect(),
        None => "Untitled".into(),
    }
}

/// Points the picture links of a copied note at the copy's own pictures.
fn retarget(n: &mut Value, old: &str, new: &str) {
    for k in ["html", "cover"] {
        let v = text(n, k).replace(&format!("tnasset://{old}/"), &format!("tnasset://{new}/"));
        n[k] = json!(v);
    }
}

fn copy_dir(from: &Path, to: &Path) -> io::Result<()> {
    if !from.exists() {
        return Ok(());
    }
    fs::create_dir_all(to)?;
    for e in fs::read_dir(from)? {
        let e = e?;
        if e.file_type()?.is_file() {
            fs::copy(e.path(), to.join(e.file_name()))?;
        }
    }
    Ok(())
}

/// Moves a file or a folder. A file that already exists at the destination is left where it was,
/// so nothing is ever overwritten or lost.
fn move_tree(src: &Path, dst: &Path) -> io::Result<()> {
    if src.is_dir() {
        if !dst.exists() && fs::rename(src, dst).is_ok() {
            return Ok(());
        }
        fs::create_dir_all(dst)?;
        for e in fs::read_dir(src)? {
            let e = e?;
            move_tree(&e.path(), &dst.join(e.file_name()))?;
        }
        let _ = fs::remove_dir(src); // only succeeds when it is empty
        return Ok(());
    }
    if dst.exists() {
        return Ok(());
    }
    if fs::rename(src, dst).is_err() {
        fs::copy(src, dst)?;
        fs::remove_file(src)?;
    }
    Ok(())
}

/// The web view cannot always load `tnasset://…` links directly (WebView2 serves custom schemes from
/// `http://<scheme>.localhost`). Files always keep `tnasset://`; links are translated on the way.
#[cfg(windows)]
const WEB_PREFIX: &str = "http://tnasset.localhost/";
#[cfg(not(windows))]
const WEB_PREFIX: &str = "tnasset://";

pub fn link_to_web(s: &str) -> String {
    s.replace("tnasset://", WEB_PREFIX)
}
pub fn to_web(v: &mut Value) {
    map_links(v, &link_to_web);
}
pub fn from_web(v: &mut Value) {
    map_links(v, &|s| s.replace(WEB_PREFIX, "tnasset://"));
}
fn map_links(v: &mut Value, f: &dyn Fn(&str) -> String) {
    fn walk(o: &mut Map<String, Value>, f: &dyn Fn(&str) -> String) {
        for (k, v) in o.iter_mut() {
            match v {
                Value::String(s) if matches!(k.as_str(), "html" | "cover" | "thumb") => *s = f(s),
                _ => map_links(v, f),
            }
        }
    }
    match v {
        Value::Object(o) => walk(o, f),
        Value::Array(a) => a.iter_mut().for_each(|x| map_links(x, f)),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Tmp(PathBuf);
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn store() -> (Tmp, Store) {
        let d = std::env::temp_dir().join(format!("tn-{}", uid()));
        let s = Store::open(&d.join("data"), &d.join("docs")).unwrap();
        (Tmp(d), s)
    }
    const PNG: &str = "data:image/png;base64,iVBORw0KGgo=";

    fn note(s: &mut Store, title: &str, folder: &str) -> String {
        let mut n = s.create_note(folder).unwrap();
        n["title"] = json!(title);
        n["text"] = json!("سطر أول\nsecond line");
        s.save_note(&n).unwrap();
        text(&n, "id").to_string()
    }

    #[test]
    fn file_follows_title_and_folder() {
        let (_t, mut s) = store();
        let id = note(&mut s, "قائمة: المهام?", "");
        assert_eq!(s.path_of(&id).unwrap().unwrap().file_name().unwrap(), "قائمة المهام.tnote");
        s.move_note(&id, "Work").unwrap();
        assert_eq!(s.path_of(&id).unwrap().unwrap(), s.root().join("Work").join("قائمة المهام.tnote"));
        assert_eq!(s.list_notes().unwrap().len(), 1);
        let second = note(&mut s, "قائمة المهام", "Work");
        assert!(s.path_of(&second).unwrap().unwrap().ends_with("قائمة المهام (2).tnote"));
    }

    #[test]
    fn copied_file_gets_its_own_id_and_pictures() {
        let (_t, mut s) = store();
        let id = note(&mut s, "a", "");
        let url = s.save_asset_data(&id, PNG, None).unwrap();
        let mut n = s.read_note(&id).unwrap().unwrap();
        n["html"] = json!(format!("<img src=\"{url}\">"));
        s.save_note(&n).unwrap();
        let p = s.path_of(&id).unwrap().unwrap();
        fs::copy(&p, s.root().join("a - copy.tnote")).unwrap();
        let l = s.list_notes().unwrap();
        assert_eq!(l.len(), 2);
        assert_eq!(s.path_of(&id).unwrap().unwrap(), p, "the original keeps its id");
        let copy = l.iter().find(|m| m["id"] != json!(id)).unwrap();
        let cid = text(copy, "id");
        assert!(text(copy, "thumb").starts_with(&format!("tnasset://{cid}/")));
        assert_eq!(fs::read_dir(s.assets_dir(cid).unwrap()).unwrap().count(), 1);
    }

    #[test]
    fn trash_restore_delete() {
        let (_t, mut s) = store();
        let id = note(&mut s, "x", "F");
        s.save_asset_data(&id, PNG, None).unwrap();
        s.delete_folder("F").unwrap();
        assert!(s.list_notes().unwrap().is_empty() && s.list_folders().unwrap().is_empty());
        assert_eq!(s.list_trash()[0]["folder"], "F");
        s.restore_note(&id).unwrap();
        assert_eq!(s.list_notes().unwrap()[0]["folder"], "F");
        assert!(s.list_trash().is_empty());
        s.trash_note(&id).unwrap();
        s.empty_trash().unwrap();
        assert!(s.list_trash().is_empty() && !s.assets_dir(&id).unwrap().exists());
    }

    #[test]
    fn emptying_the_bin_keeps_a_live_note_with_the_same_id() {
        let (_t, mut s) = store();
        let id = note(&mut s, "x", "");
        let p = s.path_of(&id).unwrap().unwrap();
        let backup = fs::read(&p).unwrap();
        s.save_asset_data(&id, PNG, None).unwrap();
        s.trash_note(&id).unwrap();
        fs::write(&p, backup).unwrap();
        s.empty_trash().unwrap();
        assert!(p.exists() && s.assets_dir(&id).unwrap().exists());
    }

    #[test]
    fn portable_round_trip() {
        let (t, mut s) = store();
        let id = note(&mut s, "p", "");
        let url = s.save_asset_data(&id, PNG, None).unwrap();
        let mut n = s.read_note(&id).unwrap().unwrap();
        n["html"] = json!(format!("<p>a<img src=\"{url}\">b</p>"));
        n["cover"] = json!(format!("{url}#p=50,20"));
        s.save_note(&n).unwrap();
        let out = t.0.join("p.tnote");
        s.export_tnote(&id, &out).unwrap();
        assert!(!fs::read_to_string(&out).unwrap().contains("tnasset:"));
        let nid = s.import_tnote(&out).unwrap();
        assert_ne!(nid, id);
        let m = s.read_note(&nid).unwrap().unwrap();
        assert!(text(&m, "html").starts_with(&format!("<p>a<img src=\"tnasset://{nid}/")));
        assert!(text(&m, "cover").ends_with(".png#p=50,20"));
        assert_eq!(fs::read_dir(s.assets_dir(&nid).unwrap()).unwrap().count(), 2);
        let own = s.path_of(&id).unwrap().unwrap();
        assert_eq!(s.import_tnote(&own).unwrap(), id);
    }

    #[test]
    fn hostile_ids_and_folders_stay_inside() {
        let (_t, mut s) = store();
        fs::write(s.root().join("bad.tnote"), r#"{"id":"..","title":"bad","html":""}"#).unwrap();
        let l = s.list_notes().unwrap();
        assert!(valid_id(text(&l[0], "id")));
        assert!(s.delete_forever("..").is_err() && s.asset_path("..", "a.png").is_none());
        assert!(s.create_note("../out").is_err() && s.create_note(".takenote").is_err());
        assert!(s.asset_path("abc", "../../x.png").is_none());
    }

    #[test]
    fn half_emoji_still_opens() {
        let (_t, mut s) = store();
        fs::write(s.root().join("e.tnote"), r#"{"id":"abc","title":"a\ud83d","text":"\ud83d\ude00 c:\\ud"}"#).unwrap();
        let l = s.list_notes().unwrap();
        assert_eq!(l[0]["title"], "a\u{fffd}");
        assert_eq!(l[0]["preview"], "😀 c:\\ud");
    }

    #[test]
    fn moving_the_notes_folder_never_overwrites() {
        let (t, mut s) = store();
        let id = note(&mut s, "same", "F");
        let url = s.save_asset_data(&id, PNG, None).unwrap();
        let (old, new) = (s.root().to_path_buf(), t.0.join("new"));
        fs::create_dir_all(new.join("F")).unwrap();
        fs::write(new.join("F/same.tnote"), r#"{"id":"other","title":"same"}"#).unwrap();
        s.change_notes_dir(&new, true).unwrap();
        assert!(old.join("F/same.tnote").exists(), "a conflicting note stays in the old folder");
        assert_eq!(text(&read_json(&new.join("F/same.tnote")).unwrap(), "id"), "other");
        let file = url.rsplit('/').next().unwrap();
        assert!(s.asset_path(&id, file).unwrap().exists());
        // into a folder inside the current one
        let inner = new.join("inner");
        s.change_notes_dir(&inner, true).unwrap();
        assert_eq!(s.list_notes().unwrap().len(), 1);
    }

    #[test]
    fn names() {
        assert_eq!(safe_name("a/b:c  d"), "a b c d");
        assert_eq!(safe_name("..."), "Untitled");
        assert_eq!(safe_name("CON"), "_CON");
        assert_eq!(safe_name("com1"), "_com1");
        assert_eq!(safe_folder("Work..."), "Work");
    }
}
