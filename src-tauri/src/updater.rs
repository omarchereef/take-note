//! In-app updates from GitHub Releases: finds the newest `TakeNote-Setup-…exe`, downloads it, checks
//! its SHA-256 and runs it silently. The installer starts TakeNote again.

use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::PathBuf,
    sync::Mutex,
    time::Duration,
};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_notification::NotificationExt;

use crate::{SharedStore, REPO};

const CHECK_EVERY: Duration = Duration::from_secs(6 * 60 * 60);

#[derive(Clone)]
struct Release {
    version: String,
    url: String,
    name: String,
    size: u64,
    sha256: Option<String>,
    page: String,
}

#[derive(Default)]
pub struct Updates {
    latest: Mutex<Option<Release>>,
    downloaded: Mutex<Option<PathBuf>>,
    /// held for as long as a download runs
    busy: Mutex<()>,
}

type Res<T> = Result<T, String>;
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn current() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

fn parse(v: &str) -> [u32; 3] {
    let mut out = [0; 3];
    for (o, p) in out.iter_mut().zip(v.trim_start_matches(['v', 'V']).split(['.', '-'])) {
        *o = p.parse().unwrap_or(0);
    }
    out
}

fn client() -> Res<reqwest::blocking::Client> {
    reqwest::blocking::Client::builder()
        .user_agent("TakeNote")
        .connect_timeout(Duration::from_secs(20))
        .timeout(None)
        .build()
        .map_err(err)
}

fn from_release(rel: &Value) -> Option<Release> {
    let text = |v: &Value, k: &str| v[k].as_str().unwrap_or("").to_string();
    let version = text(rel, "tag_name").trim_start_matches(['v', 'V']).to_string();
    let setups: Vec<&Value> = rel["assets"]
        .as_array()?
        .iter()
        .filter(|a| {
            let n = text(a, "name").to_lowercase();
            n.contains("setup") && n.ends_with(".exe") && !n.contains(['/', '\\'])
        })
        .collect();
    let a = setups.iter().find(|a| text(a, "name").contains(&version)).or(setups.first())?;
    Some(Release {
        url: text(a, "browser_download_url"),
        name: text(a, "name"),
        size: a["size"].as_u64().unwrap_or(0),
        sha256: a["digest"].as_str().and_then(|d| d.strip_prefix("sha256:")).map(str::to_lowercase),
        page: text(rel, "html_url"),
        version,
    })
}

fn find(app: &AppHandle) -> Res<Value> {
    let r = client()?
        .get(format!("https://api.github.com/repos/{REPO}/releases/latest"))
        .header("Accept", "application/vnd.github+json")
        .timeout(Duration::from_secs(30))
        .send()
        .map_err(err)?;
    if r.status() == 404 {
        return Ok(json!({ "available": false, "current": current() }));
    }
    if !r.status().is_success() {
        return Err(format!("GitHub: {}", r.status().as_u16()));
    }
    let rel: Value = serde_json::from_slice(&r.bytes().map_err(err)?).map_err(err)?;
    let found = from_release(&rel);
    let info = match &found {
        Some(f) => json!({
            "available": parse(&f.version) > parse(current()),
            "current": current(),
            "version": f.version,
            "notes": rel["body"].as_str().unwrap_or(""),
            "page": f.page
        }),
        None => json!({ "available": false, "current": current() }),
    };
    *app.state::<Updates>().latest.lock().unwrap() = found;
    Ok(info)
}

fn download(app: &AppHandle) -> Res<()> {
    let state = app.state::<Updates>();
    let rel = state.latest.lock().unwrap().clone().ok_or("No installer in the latest release")?;
    let mut r = client()?.get(&rel.url).send().map_err(err)?;
    if !r.status().is_success() {
        return Err(format!("Download failed ({})", r.status().as_u16()));
    }
    let total = r.content_length().unwrap_or(rel.size);
    let file = std::env::temp_dir().join(&rel.name);
    let mut out = fs::File::create(&file).map_err(err)?;
    let (mut got, mut shown, mut hash) = (0u64, u64::MAX, Sha256::new());
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = r.read(&mut buf).map_err(err)?;
        if n == 0 {
            break;
        }
        out.write_all(&buf[..n]).map_err(err)?;
        hash.update(&buf[..n]);
        got += n as u64;
        let pct = (got * 100).checked_div(total).unwrap_or(0).min(100);
        if pct != shown {
            shown = pct;
            let _ = app.emit("update-progress", json!({ "got": got, "total": total, "pct": pct }));
        }
    }
    out.sync_all().map_err(err)?;
    drop(out);
    let sum: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if (rel.size > 0 && got != rel.size) || rel.sha256.is_some_and(|s| s != sum) {
        let _ = fs::remove_file(&file);
        return Err("The downloaded file is damaged, try again".into());
    }
    *state.downloaded.lock().unwrap() = Some(file);
    Ok(())
}

fn with_error(r: Res<Value>) -> Value {
    r.unwrap_or_else(|e| json!({ "error": e, "current": current() }))
}

/// Commands run inside the async runtime, where the blocking HTTP client is not allowed (it panics).
fn on_own_thread(f: impl FnOnce() -> Res<Value> + Send + 'static) -> Value {
    with_error(std::thread::spawn(f).join().unwrap_or_else(|_| Err("Unexpected error".into())))
}

#[tauri::command(async)]
pub fn update_check(app: AppHandle) -> Value {
    on_own_thread(move || find(&app))
}

#[tauri::command(async)]
pub fn update_download(app: AppHandle) -> Value {
    let state = app.state::<Updates>();
    let Ok(_running) = state.busy.try_lock() else { return json!({ "busy": true }) };
    let app = app.clone();
    on_own_thread(move || download(&app).map(|_| json!({ "ok": true })))
}

#[tauri::command(async)]
pub fn update_install(app: AppHandle) -> Value {
    let file = app.state::<Updates>().downloaded.lock().unwrap().clone().filter(|f| f.exists());
    let run = || -> Res<Value> {
        let file = file.ok_or("Download the update first")?;
        // silent install into the same folder, then TakeNote starts again
        std::process::Command::new(file).args(["/S", "--updated", "--force-run"]).spawn().map_err(err)?;
        let app = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            app.exit(0);
        });
        Ok(json!({ "ok": true }))
    };
    with_error(run())
}

/// Looks for an update shortly after the start and then every six hours.
pub fn start(app: AppHandle) {
    if cfg!(debug_assertions) {
        return;
    }
    std::thread::spawn(move || {
        let mut notified = String::new();
        std::thread::sleep(Duration::from_secs(8));
        loop {
            let on = app.state::<SharedStore>().lock().unwrap().settings()["checkUpdates"] != json!(false);
            if let Some(info) = on.then(|| find(&app).ok()).flatten().filter(|i| i["available"] == json!(true)) {
                let version = info["version"].as_str().unwrap_or("").to_string();
                let _ = app.emit("update-available", &info);
                if notified != version {
                    let body = format!("TakeNote {version} is available");
                    let _ = app.notification().builder().title("TakeNote").body(body).show();
                    notified = version;
                }
            }
            std::thread::sleep(CHECK_EVERY);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert!(parse("v2.0.1") > parse("2.0.0") && parse("1.10.0") > parse("1.9.9"));
        assert_eq!(parse("2.0.0"), parse("v2.0.0"));
    }

    #[test]
    fn picks_the_versioned_installer() {
        let a = |n: &str| json!({ "name": n, "browser_download_url": n, "size": 1, "digest": "sha256:AB" });
        let rel = json!({ "tag_name": "v2.1.0", "assets": [a("TakeNote-Portable-x64.zip"), a("TakeNote-Setup-x64.exe"), a("TakeNote-Setup-2.1.0-x64.exe")] });
        let r = from_release(&rel).unwrap();
        assert_eq!((r.name.as_str(), r.sha256.as_deref()), ("TakeNote-Setup-2.1.0-x64.exe", Some("ab")));
        assert!(from_release(&json!({ "tag_name": "v3", "assets": [] })).is_none());
    }
}
