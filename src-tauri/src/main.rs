// TakeNote — created by Omar Chereef — https://github.com/omarchereef/take-note
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod files;
mod platform;
mod store;
mod updater;

use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use serde_json::{json, Value};
use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Mutex,
    },
    time::Duration,
};
use store::{from_web, link_to_web, to_web, Res, Store};
use tauri::{
    http, webview::NewWindowResponse, window::Color, AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, State, Theme,
    WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent,
};
use tauri_plugin_dialog::{DialogExt, FileDialogBuilder, FilePath};
use tauri_plugin_opener::OpenerExt;

const APP_ID: &str = "com.omarchereef.takenote";
pub const REPO: &str = "omarchereef/take-note";
const DARK: Color = Color(0x20, 0x20, 0x20, 255);
const LIGHT: Color = Color(0xf3, 0xf3, 0xf3, 255);

pub type SharedStore = Mutex<Store>;
type Db<'a> = State<'a, SharedStore>;

#[derive(Default)]
struct Shell {
    /// files passed on the command line, opened once the interface is ready
    pending: Mutex<Vec<String>>,
    /// the interface has saved everything: the window may close
    may_close: AtomicBool,
    bounds_change: AtomicU64,
    watcher: Mutex<Option<RecommendedWatcher>>,
}

// ---------- window ----------

fn files_from_args(args: &[String], cwd: &Path) -> Vec<String> {
    args.iter()
        .skip(1)
        .filter(|a| !a.is_empty() && !a.starts_with('-'))
        .map(|a| cwd.join(a))
        .filter(|p| p.is_file())
        .map(|p| p.to_string_lossy().into_owned())
        .collect()
}

fn theme_of(name: &str) -> Option<Theme> {
    match name {
        "dark" => Some(Theme::Dark),
        "light" => Some(Theme::Light),
        _ => None,
    }
}

fn open_window(app: &AppHandle, settings: &Value) -> tauri::Result<()> {
    let b = &settings["windowBounds"];
    let num = |k: &str| b[k].as_f64();
    let area = app.primary_monitor()?.map(|m| {
        let s = m.work_area().size.to_logical::<f64>(m.scale_factor());
        (s.width - 80.0, s.height - 80.0)
    });
    let (max_w, max_h) = area.unwrap_or((1280.0, 820.0));
    let w = num("width").unwrap_or(max_w.min(1280.0)).max(520.0);
    let h = num("height").unwrap_or(max_h.min(820.0)).max(360.0);
    let theme = theme_of(settings["theme"].as_str().unwrap_or("system"));

    let opener = app.clone();
    let links = app.clone();
    let mut builder = WebviewWindowBuilder::new(app, "main", WebviewUrl::default())
        .title("TakeNote")
        .inner_size(w, h)
        .min_inner_size(520.0, 360.0)
        .decorations(false)
        .shadow(true)
        .visible(false)
        .theme(theme)
        .background_color(if theme == Some(Theme::Dark) { DARK } else { LIGHT })
        // the page handles dropped files itself
        .disable_drag_drop_handler()
        .enable_clipboard_access()
        // no F5 reload, Ctrl+P print or Ctrl+F browser search
        .browser_accelerator_keys(false)
        .on_navigation(move |url| {
            let own = matches!(url.scheme(), "tauri" | "about") || url.host_str() == Some("tauri.localhost");
            if !own {
                open_link(&links, url.as_str());
            }
            own
        })
        .on_new_window(move |url, _| {
            open_link(&opener, url.as_str());
            NewWindowResponse::Deny
        })
        .on_page_load(|window, load| {
            if load.event() == tauri::webview::PageLoadEvent::Finished {
                let _ = window.show();
                let _ = window.set_focus();
            }
        });
    // go back to the last place, unless that screen is no longer connected
    let place = num("x").zip(num("y")).filter(|(x, y)| {
        app.available_monitors().unwrap_or_default().iter().any(|m| {
            let (p, s) = (m.position().to_logical::<f64>(m.scale_factor()), m.size().to_logical::<f64>(m.scale_factor()));
            x + w > p.x + 60.0 && *x < p.x + s.width - 60.0 && *y > p.y - 10.0 && *y < p.y + s.height - 60.0
        })
    });
    builder = match place {
        Some((x, y)) => builder.position(x, y),
        None => builder.center(),
    };
    let window = builder.maximized(b["maximized"] == json!(true)).build()?;
    platform::answer_dropped_files(&window);

    let w = window.clone();
    window.on_window_event(move |e| match e {
        WindowEvent::Resized(_) | WindowEvent::Moved(_) => save_bounds_soon(&w),
        WindowEvent::CloseRequested { api, .. } => {
            let shell = w.state::<Shell>();
            if shell.may_close.load(Ordering::SeqCst) {
                return;
            }
            api.prevent_close();
            save_bounds(&w);
            let _ = w.emit("before-close", ());
            // the interface saves and answers with `ready_to_close`; never hang if it does not
            let w = w.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(2500));
                finish_close(&w);
            });
        }
        _ => {}
    });
    Ok(())
}

fn finish_close(w: &WebviewWindow) {
    if !w.state::<Shell>().may_close.swap(true, Ordering::SeqCst) {
        let _ = w.close();
    }
}

fn save_bounds(w: &WebviewWindow) {
    if w.is_minimized().unwrap_or(true) || !w.is_visible().unwrap_or(false) {
        return;
    }
    let store = w.state::<SharedStore>();
    let mut b = if w.is_maximized().unwrap_or(false) {
        let old = store.lock().unwrap().settings()["windowBounds"].clone();
        let mut b = if old.is_object() { old } else { json!({}) };
        b["maximized"] = json!(true);
        b
    } else {
        let (Ok(scale), Ok(p), Ok(s)) = (w.scale_factor(), w.outer_position(), w.inner_size()) else { return };
        let (p, s): (LogicalPosition<f64>, LogicalSize<f64>) = (p.to_logical(scale), s.to_logical(scale));
        json!({ "x": p.x, "y": p.y, "width": s.width, "height": s.height, "maximized": false })
    };
    for v in b.as_object_mut().unwrap().values_mut() {
        if let Some(n) = v.as_f64() {
            *v = json!(n.round() as i64);
        }
    }
    let mut store = store.lock().unwrap();
    if store.settings()["windowBounds"] != b {
        store.set_settings(json!({ "windowBounds": b }));
    }
}

fn save_bounds_soon(w: &WebviewWindow) {
    let turn = w.state::<Shell>().bounds_change.fetch_add(1, Ordering::SeqCst) + 1;
    let w = w.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(500));
        if w.state::<Shell>().bounds_change.load(Ordering::SeqCst) == turn {
            save_bounds(&w);
        }
    });
}

#[tauri::command]
fn win_minimize(window: WebviewWindow) {
    let _ = window.minimize();
}
#[tauri::command]
fn win_toggle_maximize(window: WebviewWindow) {
    let _ = if window.is_maximized().unwrap_or(false) { window.unmaximize() } else { window.maximize() };
}
#[tauri::command]
fn win_is_maximized(window: WebviewWindow) -> bool {
    window.is_maximized().unwrap_or(false)
}
#[tauri::command]
fn win_close(window: WebviewWindow) {
    let _ = window.close();
}
#[tauri::command]
fn ready_to_close(window: WebviewWindow) {
    finish_close(&window);
}
#[tauri::command]
fn set_overlay(window: WebviewWindow, theme: String) {
    let _ = window.set_background_color(Some(if theme == "dark" { DARK } else { LIGHT }));
}

// ---------- watch the notes folder for changes made outside the app ----------

fn start_watch(app: &AppHandle) {
    let root = app.state::<SharedStore>().lock().unwrap().root().to_path_buf();
    let (tx, rx) = std::sync::mpsc::channel::<()>();
    let base = root.clone();
    let watcher = notify::recommended_watcher(move |e: notify::Result<notify::Event>| {
        let Ok(e) = e else { return };
        if e.kind.is_access() || store::muted() {
            return;
        }
        let ours = |p: &PathBuf| {
            let Ok(rel) = p.strip_prefix(&base) else { return false };
            let rel = rel.to_string_lossy();
            // notes and folders; not the recycle bin, pictures or other files
            !rel.is_empty() && !rel.starts_with(".takenote") && (rel.to_lowercase().ends_with(".tnote") || !rel.contains('.'))
        };
        if e.paths.iter().any(ours) {
            let _ = tx.send(());
        }
    })
    .and_then(|mut w| w.watch(&root, RecursiveMode::Recursive).map(|_| w));
    // replacing the old watcher closes its channel, which ends its thread
    *app.state::<Shell>().watcher.lock().unwrap() = watcher.ok();
    let app = app.clone();
    std::thread::spawn(move || {
        while rx.recv().is_ok() {
            while rx.recv_timeout(Duration::from_millis(400)).is_ok() {}
            let _ = app.emit("notes-changed", ());
        }
    });
}

// ---------- commands: app ----------

#[tauri::command]
fn app_info(app: AppHandle, shell: State<Shell>) -> Value {
    let pending = std::mem::take(&mut *shell.pending.lock().unwrap());
    let platform = if cfg!(windows) { "win32" } else { std::env::consts::OS };
    json!({ "version": app.package_info().version.to_string(), "platform": platform, "repo": REPO, "pendingFiles": pending })
}

fn open_link(app: &AppHandle, url: &str) {
    let low = url.to_ascii_lowercase();
    if ["http://", "https://", "mailto:"].iter().any(|s| low.starts_with(s)) {
        let _ = app.opener().open_url(url, None::<&str>);
    }
}
#[tauri::command(async)]
fn open_external(app: AppHandle, url: String) {
    open_link(&app, &url);
}
#[tauri::command(async)]
fn show_item(app: AppHandle, path: String) {
    let _ = app.opener().reveal_item_in_dir(path);
}
#[tauri::command(async)]
fn open_folder(app: AppHandle, path: String) {
    if Path::new(&path).is_dir() {
        let _ = app.opener().open_path(path, None::<&str>);
    }
}
#[tauri::command(async)]
fn list_fonts() -> Vec<String> {
    let mut db = fontdb::Database::new();
    db.load_system_fonts();
    let mut out: Vec<String> =
        db.faces().filter_map(|f| f.families.first().map(|(n, _)| n.clone())).filter(|n| !n.starts_with(['.', '@'])).collect();
    out.sort();
    out.dedup();
    out
}

#[tauri::command(async)]
fn settings_get(db: Db) -> Value {
    db.lock().unwrap().settings()
}
#[tauri::command(async)]
fn settings_set(window: WebviewWindow, db: Db, patch: Value) -> Value {
    if let Some(t) = patch["theme"].as_str() {
        let _ = window.set_theme(theme_of(t));
    }
    db.lock().unwrap().set_settings(patch)
}
#[tauri::command(async)]
fn session_load(db: Db) -> Value {
    db.lock().unwrap().load_session()
}
#[tauri::command(async)]
fn session_save(db: Db, data: Value) -> Res<()> {
    db.lock().unwrap().save_session(&data)
}

// ---------- commands: notes ----------

#[tauri::command(async)]
fn notes_list(db: Db) -> Res<Value> {
    let mut s = db.lock().unwrap();
    let mut v = json!({
        "notes": s.list_notes()?, "trash": s.list_trash(), "folders": s.list_folders()?,
        "folderMeta": s.folder_meta(), "groups": s.groups(), "root": s.root().to_string_lossy()
    });
    to_web(&mut v);
    Ok(v)
}
#[tauri::command(async)]
fn notes_read(db: Db, id: String) -> Res<Option<Value>> {
    let mut n = db.lock().unwrap().read_note(&id)?;
    if let Some(n) = &mut n {
        to_web(n);
    }
    Ok(n)
}
#[tauri::command(async)]
fn notes_save(db: Db, mut note: Value) -> Res<Value> {
    from_web(&mut note);
    db.lock().unwrap().save_note(&note)
}
#[tauri::command(async)]
fn notes_create(db: Db, folder: Option<String>) -> Res<Value> {
    db.lock().unwrap().create_note(&folder.unwrap_or_default())
}
#[tauri::command(async)]
fn notes_move(db: Db, id: String, folder: Option<String>) -> Res<Value> {
    db.lock().unwrap().move_note(&id, &folder.unwrap_or_default())
}
#[tauri::command(async)]
fn notes_duplicate(db: Db, id: String) -> Res<Option<String>> {
    db.lock().unwrap().duplicate_note(&id)
}
#[tauri::command(async)]
fn notes_trash(db: Db, id: String) -> Res<bool> {
    db.lock().unwrap().trash_note(&id)
}
#[tauri::command(async)]
fn notes_restore(db: Db, id: String) -> Res<bool> {
    db.lock().unwrap().restore_note(&id)
}
#[tauri::command(async)]
fn notes_delete_forever(db: Db, id: String) -> Res<bool> {
    db.lock().unwrap().delete_forever(&id)
}
#[tauri::command(async)]
fn notes_empty_trash(db: Db) -> Res<bool> {
    db.lock().unwrap().empty_trash()
}
#[tauri::command(async)]
fn notes_path(db: Db, id: String) -> Res<Option<PathBuf>> {
    db.lock().unwrap().path_of(&id)
}
#[tauri::command(async)]
fn notes_import(db: Db, file: PathBuf) -> Res<String> {
    db.lock().unwrap().import_tnote(&file)
}
#[tauri::command(async)]
fn notes_export_txt(window: WebviewWindow, text: String, title: String) -> Res<Option<PathBuf>> {
    let Some(p) = save_as(&window, &title, "txt", &[("Text", &["txt"])]) else { return Ok(None) };
    std::fs::write(&p, text).map_err(|e| e.to_string())?;
    Ok(Some(p))
}
#[tauri::command(async)]
fn notes_export_tnote(window: WebviewWindow, db: Db, id: String, title: String) -> Res<Option<PathBuf>> {
    let Some(p) = save_as(&window, &title, "tnote", &[("TakeNote note", &["tnote"])]) else { return Ok(None) };
    db.lock().unwrap().export_tnote(&id, &p)?;
    Ok(Some(p))
}

#[tauri::command(async)]
fn folders_list(db: Db) -> Res<Vec<String>> {
    db.lock().unwrap().list_folders()
}
#[tauri::command(async)]
fn folders_create(db: Db, name: String) -> Res<String> {
    db.lock().unwrap().create_folder(&name)
}
#[tauri::command(async)]
fn folders_rename(db: Db, name: String, new_name: String) -> Res<String> {
    db.lock().unwrap().rename_folder(&name, &new_name)
}
#[tauri::command(async)]
fn folders_delete(db: Db, name: String) -> Res<()> {
    db.lock().unwrap().delete_folder(&name)
}
#[tauri::command(async)]
fn folders_set_meta(db: Db, name: String, mut meta: Value) -> Res<Value> {
    from_web(&mut meta);
    let mut all = db.lock().unwrap().set_folder_meta(&name, meta)?;
    to_web(&mut all);
    Ok(all)
}
#[tauri::command(async)]
fn groups_save(db: Db, mut groups: Value) -> Res<Value> {
    from_web(&mut groups);
    let mut saved = db.lock().unwrap().save_groups(groups)?;
    to_web(&mut saved);
    Ok(saved)
}
#[tauri::command(async)]
fn assets_save_data(db: Db, bucket: String, data_url: String, ext: Option<String>) -> Res<String> {
    db.lock().unwrap().save_asset_data(&bucket, &data_url, ext.as_deref()).map(|u| link_to_web(&u))
}
#[tauri::command(async)]
fn assets_save_file(db: Db, bucket: String, file: PathBuf) -> Res<String> {
    db.lock().unwrap().save_asset_file(&bucket, &file).map(|u| link_to_web(&u))
}

// ---------- commands: dialogs & text files ----------

type Filters<'a> = &'a [(&'a str, &'a [&'a str])];

fn dialog(window: &WebviewWindow, filters: Filters) -> FileDialogBuilder<tauri::Wry> {
    let d = window.dialog().file().set_parent(window);
    filters.iter().fold(d, |d, (name, ext)| d.add_filter(*name, ext))
}
fn paths(files: Option<Vec<FilePath>>) -> Vec<PathBuf> {
    files.unwrap_or_default().into_iter().filter_map(|f| f.into_path().ok()).collect()
}
fn save_as(window: &WebviewWindow, name: &str, ext: &str, filters: Filters) -> Option<PathBuf> {
    let name = if name.trim().is_empty() { "note" } else { name.trim() };
    let p = dialog(window, filters).set_file_name(format!("{name}.{ext}")).blocking_save_file()?.into_path().ok()?;
    // some dialogs do not add the extension
    let has = p.extension().is_some_and(|e| e.eq_ignore_ascii_case(ext));
    Some(if has { p } else { PathBuf::from(format!("{}.{ext}", p.to_string_lossy())) })
}

#[tauri::command(async)]
fn pick_images(window: WebviewWindow) -> Vec<PathBuf> {
    let filters: Filters = &[("Images", &["png", "jpg", "jpeg", "gif", "webp", "bmp", "svg"])];
    paths(dialog(&window, filters).blocking_pick_files())
}
#[tauri::command(async)]
fn pick_dir(window: WebviewWindow, current: Option<PathBuf>) -> Option<PathBuf> {
    let mut d = dialog(&window, &[]);
    if let Some(c) = current.filter(|c| c.is_dir()) {
        d = d.set_directory(c);
    }
    d.blocking_pick_folder()?.into_path().ok()
}
#[tauri::command(async)]
fn change_notes_dir(app: AppHandle, db: Db, dir: PathBuf, move_existing: bool) -> Res<Value> {
    // stop watching first: on Windows an open watcher blocks moving the folder's contents
    app.state::<Shell>().watcher.lock().unwrap().take();
    let r = db.lock().unwrap().change_notes_dir(&dir, move_existing);
    start_watch(&app);
    r
}
#[tauri::command(async)]
fn file_open_dialog(window: WebviewWindow) -> Vec<PathBuf> {
    let filters: Filters = &[
        ("Text files", &["txt", "md", "log", "ini", "json", "csv", "xml", "html", "css", "js", "tnote"]),
        ("All files", &["*"]),
    ];
    paths(dialog(&window, filters).blocking_pick_files())
}
#[tauri::command(async)]
fn file_save_dialog(window: WebviewWindow, suggested: Option<String>) -> Option<PathBuf> {
    let suggested = suggested.filter(|s| !s.is_empty()).unwrap_or_else(|| "Untitled.txt".into());
    let p = Path::new(&suggested);
    let mut d = dialog(&window, &[("Text document", &["txt"]), ("All files", &["*"])]);
    if let Some(dir) = p.parent().filter(|d| d.is_dir()) {
        d = d.set_directory(dir);
    }
    d.set_file_name(p.file_name().unwrap_or_default().to_string_lossy()).blocking_save_file()?.into_path().ok()
}
#[tauri::command(async)]
fn file_read(path: PathBuf) -> Res<Value> {
    files::read(&path)
}
#[tauri::command(async)]
fn file_write(path: PathBuf, text: String, eol: Option<String>, encoding: Option<String>) -> Res<Value> {
    files::write(&path, &text, eol.as_deref().unwrap_or("LF"), encoding.as_deref().unwrap_or("UTF-8"))
}

// ---------- pictures ----------

/// Serves `tnasset://<note id>/<file>` (seen as `http://tnasset.localhost/<note id>/<file>` on Windows).
fn serve_asset(app: &AppHandle, uri: &http::Uri) -> http::Response<Vec<u8>> {
    let mut parts: Vec<&str> = uri.path().split('/').filter(|p| !p.is_empty()).collect();
    if let Some(host) = uri.host().filter(|h| !h.ends_with("localhost")) {
        parts.insert(0, host);
    }
    let file = match parts[..] {
        [bucket, file] => app.state::<SharedStore>().lock().unwrap().asset_path(bucket, file),
        _ => None,
    };
    let body = file.as_ref().and_then(|f| std::fs::read(f).ok());
    let mime = file.map_or("text/plain", |f| store::mime_of(&f.to_string_lossy()));
    http::Response::builder()
        .status(if body.is_some() { 200 } else { 404 })
        .header("Content-Type", mime)
        .header("Access-Control-Allow-Origin", "*")
        .header("Cache-Control", "no-cache")
        .body(body.unwrap_or_default())
        .unwrap()
}

fn main() {
    platform::set_app_id(APP_ID);
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, cwd| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.show();
                let _ = w.set_focus();
            }
            for f in files_from_args(&args, Path::new(&cwd)) {
                let _ = app.emit("open-path", f);
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::Builder::new().open_js_links_on_click(false).build())
        .plugin(tauri_plugin_notification::init())
        .manage(Shell::default())
        .manage(updater::Updates::default())
        .register_asynchronous_uri_scheme_protocol("tnasset", |ctx, req, responder| {
            let app = ctx.app_handle().clone();
            std::thread::spawn(move || responder.respond(serve_asset(&app, req.uri())));
        })
        .invoke_handler(tauri::generate_handler![
            app_info, open_external, show_item, open_folder, list_fonts,
            win_minimize, win_toggle_maximize, win_is_maximized, win_close, ready_to_close, set_overlay,
            settings_get, settings_set, session_load, session_save,
            notes_list, notes_read, notes_save, notes_create, notes_move, notes_duplicate, notes_trash, notes_restore,
            notes_delete_forever, notes_empty_trash, notes_path, notes_import, notes_export_txt, notes_export_tnote,
            folders_list, folders_create, folders_rename, folders_delete, folders_set_meta, groups_save,
            assets_save_data, assets_save_file, pick_images, pick_dir, change_notes_dir,
            file_open_dialog, file_save_dialog, file_read, file_write,
            updater::update_check, updater::update_download, updater::update_install
        ])
        .setup(|app| {
            let h = app.handle();
            // the same folder TakeNote 1.x used: %APPDATA%\TakeNote
            let data = h.path().config_dir()?.join("TakeNote");
            let documents = h.path().document_dir().or_else(|_| h.path().home_dir())?;
            let store = Store::open(&data, &documents)?;
            let settings = store.settings();
            app.manage(Mutex::new(store));
            let cwd = std::env::current_dir().unwrap_or_default();
            let args: Vec<String> = std::env::args_os().map(|a| a.to_string_lossy().into_owned()).collect();
            *app.state::<Shell>().pending.lock().unwrap() = files_from_args(&args, &cwd);
            open_window(h, &settings)?;
            start_watch(h);
            updater::start(h.clone());
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("TakeNote could not start");
}
