//! Updates from GitHub Releases: finds the newest `TakeNote-Setup-….exe`, downloads it and checks its SHA-256.
//! The installer runs silently once the window is closed, and starts TakeNote again.
use serde_json::Value;

#[derive(Clone, Debug)]
pub struct Release { pub version: String, pub url: String, pub name: String, pub size: u64, pub sha256: String }

pub fn parse(v: &str) -> [u32; 3] {
    let mut out = [0; 3];
    for (o, p) in out.iter_mut().zip(v.trim_start_matches(['v', 'V']).split(['.', '-'])) { *o = p.parse().unwrap_or(0); }
    out
}
/// Releases before 2.0.0 are the old program and never replace this one.
pub fn newer(v: &str, than: &str) -> bool { parse(v) > parse(than) && parse(v) >= [2, 0, 0] }
pub fn from_release(rel: &Value) -> Option<Release> {
    let text = |v: &Value, k: &str| v[k].as_str().unwrap_or("").to_string();
    let version = text(rel, "tag_name").trim_start_matches(['v', 'V']).to_string();
    let setups: Vec<&Value> = rel["assets"].as_array()?.iter().filter(|a| { let n = text(a, "name").to_lowercase(); n.contains("setup") && n.ends_with(".exe") && !n.contains(['/', '\\']) }).collect();
    let a = setups.iter().find(|a| text(a, "name").contains(&version)).or(setups.first())?;
    // without a checksum nothing is installed
    let sha256 = a["digest"].as_str()?.strip_prefix("sha256:")?.to_lowercase();
    Some(Release { url: text(a, "browser_download_url"), name: text(a, "name"), size: a["size"].as_u64().unwrap_or(0), sha256, version })
}

#[cfg(windows)]
pub use win::*;
#[cfg(windows)]
mod win {
    use super::*;
    use std::{path::PathBuf, sync::Mutex};
    use windows::{
        core::{w, HSTRING, PCWSTR},
        Win32::{Foundation::*, Networking::WinHttp::*, Security::Cryptography::*, UI::WindowsAndMessaging::*},
    };
    pub const NEWS: u32 = WM_APP + 4;
    pub enum News { Found(Release), Latest, NoAnswer, Percent(u64), Ready(PathBuf), Failed(String) }
    static ALL: Mutex<Vec<News>> = Mutex::new(vec![]);
    pub fn news() -> Vec<News> { std::mem::take(&mut ALL.lock().unwrap()) }

    fn tell(window: usize, n: News) {
        ALL.lock().unwrap().push(n);
        unsafe { let _ = PostMessageW(Some(HWND(window as _)), NEWS, WPARAM(0), LPARAM(0)); }
    }
    /// Asks GitHub for the newest release.
    pub fn check(window: HWND) {
        let window = window.0 as usize;
        std::thread::spawn(move || tell(window, match latest() {
            Ok(Some(r)) if newer(&r.version, env!("CARGO_PKG_VERSION")) => News::Found(r),
            Ok(_) => News::Latest,
            Err(_) => News::NoAnswer,
        }));
    }
    pub fn download(window: HWND, r: Release) {
        let window = window.0 as usize;
        std::thread::spawn(move || {
            let mut shown = 0;
            tell(window, match fetch(&r, &mut |p| if p != shown { shown = p; tell(window, News::Percent(p)) }) { Ok(f) => News::Ready(f), Err(e) => News::Failed(e) });
        });
    }
    pub fn latest() -> Result<Option<Release>, String> {
        let body = get("https://api.github.com/repos/omarchereef/take-note/releases/latest", 4 << 20, &mut |_| {})?;
        Ok(from_release(&serde_json::from_slice(&body).map_err(|e| e.to_string())?))
    }
    /// Downloads the installer and gives its place on the disk once its checksum is right.
    pub fn fetch(r: &Release, progress: &mut dyn FnMut(u64)) -> Result<PathBuf, String> {
        let size = r.size.max(1);
        let body = get(&r.url, 1 << 30, &mut |got| progress((got * 100 / size).min(100)))?;
        let mut sum = [0u8; 32];
        unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, &body, &mut sum).ok().map_err(|e| e.message())?; }
        if sum.iter().map(|b| format!("{b:02x}")).collect::<String>() != r.sha256 { return Err("SHA-256".into()) }
        let file = std::env::temp_dir().join(&r.name);
        std::fs::write(&file, body).map_err(|e| e.to_string())?;
        Ok(file)
    }
    struct Handle(*mut core::ffi::c_void);
    impl Handle { fn new(h: *mut core::ffi::c_void) -> Result<Handle, String> { if h.is_null() { Err(windows::core::Error::from_thread().message()) } else { Ok(Handle(h)) } } }
    impl Drop for Handle { fn drop(&mut self) { unsafe { let _ = WinHttpCloseHandle(self.0); } } }
    fn get(url: &str, most: usize, progress: &mut dyn FnMut(u64)) -> Result<Vec<u8>, String> {
        let e = |e: windows::core::Error| e.message();
        let (host, path) = url.strip_prefix("https://").and_then(|u| u.split_once('/')).ok_or("https")?;
        unsafe {
            let s = Handle::new(WinHttpOpen(w!("TakeNote"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0))?;
            let c = Handle::new(WinHttpConnect(s.0, &HSTRING::from(host), INTERNET_DEFAULT_HTTPS_PORT, 0))?;
            let q = Handle::new(WinHttpOpenRequest(c.0, w!("GET"), &HSTRING::from(format!("/{path}")), PCWSTR::null(), PCWSTR::null(), std::ptr::null(), WINHTTP_FLAG_SECURE))?;
            WinHttpSendRequest(q.0, None, None, 0, 0, 0).map_err(e)?;
            WinHttpReceiveResponse(q.0, std::ptr::null_mut()).map_err(e)?;
            let (mut status, mut n) = (0u32, 4u32);
            WinHttpQueryHeaders(q.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, PCWSTR::null(), Some(&mut status as *mut _ as _), &mut n, std::ptr::null_mut()).map_err(e)?;
            if status != 200 { return Err(format!("GitHub: {status}")) }
            let (mut out, mut buf) = (vec![], vec![0u8; 64 * 1024]);
            loop {
                let mut n = 0;
                WinHttpReadData(q.0, buf.as_mut_ptr() as _, buf.len() as u32, &mut n).map_err(e)?;
                if n == 0 { return Ok(out) }
                out.extend_from_slice(&buf[..n as usize]);
                if out.len() > most { return Err("size".into()) }
                progress(out.len() as u64);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn versions() {
        assert!(newer("v2.0.1", "2.0.0") && newer("2.10.0", "2.9.9") && newer("2.0.0", "0.1.0"));
        assert!(!newer("1.3.0", "0.1.0") && !newer("2.0.0", "v2.0.0"));
    }
    #[test]
    fn picks_the_installer_with_the_version() {
        let a = |n: &str| json!({ "name": n, "browser_download_url": n, "size": 1, "digest": "sha256:AB" });
        let r = from_release(&json!({ "tag_name": "v2.1.0", "assets": [a("TakeNote-Portable-x64.zip"), a("TakeNote-Setup-x64.exe"), a("TakeNote-Setup-2.1.0-x64.exe")] })).unwrap();
        assert_eq!((r.name.as_str(), r.sha256.as_str()), ("TakeNote-Setup-2.1.0-x64.exe", "ab"));
        assert!(from_release(&json!({ "tag_name": "v3", "assets": [] })).is_none());
        assert!(from_release(&json!({ "tag_name": "v3", "assets": [{ "name": "TakeNote-Setup.exe" }] })).is_none());
    }
    /// Needs the network: `cargo test -- --ignored`.
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn downloads_the_newest_release() {
        let mut r = latest().unwrap().unwrap();
        let mut last = 0;
        let f = fetch(&r, &mut |p| last = p).unwrap();
        assert_eq!((std::fs::metadata(&f).unwrap().len(), last), (r.size, 100));
        std::fs::remove_file(f).unwrap();
        r.sha256 = "00".into();
        assert!(fetch(&r, &mut |_| {}).is_err());
    }
}
