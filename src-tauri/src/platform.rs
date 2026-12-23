//! The few things that need Windows itself.

use std::path::Path;

#[cfg(windows)]
pub fn hide(dir: &Path) {
    use std::os::windows::ffi::OsStrExt;
    use windows::{
        core::PCWSTR,
        Win32::Storage::FileSystem::{
            GetFileAttributesW, SetFileAttributesW, FILE_ATTRIBUTE_HIDDEN, FILE_FLAGS_AND_ATTRIBUTES, INVALID_FILE_ATTRIBUTES,
        },
    };
    let wide: Vec<u16> = dir.as_os_str().encode_wide().chain([0]).collect();
    let name = PCWSTR(wide.as_ptr());
    unsafe {
        let now = GetFileAttributesW(name);
        if now != INVALID_FILE_ATTRIBUTES {
            let _ = SetFileAttributesW(name, FILE_FLAGS_AND_ATTRIBUTES(now) | FILE_ATTRIBUTE_HIDDEN);
        }
    }
}
#[cfg(not(windows))]
pub fn hide(_dir: &Path) {}

/// Same taskbar identity as TakeNote 1.x, so a pinned icon keeps working after the update.
pub fn set_app_id(_id: &str) {
    #[cfg(windows)]
    unsafe {
        let _ = windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID(&windows::core::HSTRING::from(_id));
    }
}

/// A web page cannot see where a dropped file lives. WebView2 can tell the app: the page posts
/// `{ tnFile: <request id> }` together with the file, and the answer goes back as a `file-path` event.
#[cfg(windows)]
pub fn answer_dropped_files(window: &tauri::WebviewWindow) {
    use tauri::Emitter;
    use webview2_com::{
        take_pwstr,
        Microsoft::Web::WebView2::Win32::{ICoreWebView2File, ICoreWebView2WebMessageReceivedEventArgs2},
        WebMessageReceivedEventHandler,
    };
    use windows::core::{Interface, PWSTR};

    let target = window.clone();
    let _ = window.with_webview(move |view| unsafe {
        let Ok(core) = view.controller().CoreWebView2() else { return };
        let handler = WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            let mut raw = PWSTR::null();
            args.WebMessageAsJson(&mut raw)?;
            let message: serde_json::Value = serde_json::from_str(&take_pwstr(raw)).unwrap_or_default();
            let Some(id) = message.get("tnFile").cloned() else { return Ok(()) };
            let path = (|| -> windows::core::Result<String> {
                let objects = args.cast::<ICoreWebView2WebMessageReceivedEventArgs2>()?.AdditionalObjects()?;
                let file: ICoreWebView2File = objects.GetValueAtIndex(0)?.cast()?;
                let mut path = PWSTR::null();
                file.Path(&mut path)?;
                Ok(take_pwstr(path))
            })()
            .unwrap_or_default();
            let _ = target.emit("file-path", serde_json::json!({ "id": id, "path": path }));
            Ok(())
        }));
        let mut token = Default::default();
        let _ = core.add_WebMessageReceived(&handler, &mut token);
    });
}
#[cfg(not(windows))]
pub fn answer_dropped_files(_window: &tauri::WebviewWindow) {}
