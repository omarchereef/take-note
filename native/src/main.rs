//! TakeNote drawn by Windows itself (Direct2D + DirectWrite) instead of a web view. It works on the same notes folder.
#![cfg_attr(windows, windows_subsystem = "windows")]
#![allow(dead_code)]

mod doc;
mod edit;
mod field;
mod words;
mod clean;
mod sketch;
mod svg;
#[path = "../../src-tauri/src/store.rs"]
mod store;
#[path = "../../src-tauri/src/files.rs"]
mod files;
mod platform { pub fn hide(_: &std::path::Path) {} }
#[cfg(windows)]
mod acts;
#[cfg(windows)]
mod board;
#[cfg(windows)]
mod drop;
#[cfg(windows)]
mod gfx;
#[cfg(windows)]
mod library;
#[cfg(windows)]
mod look;
#[cfg_attr(not(windows), allow(dead_code))]
mod motion;
#[cfg(windows)]
mod note;
#[cfg(windows)]
mod over;
#[cfg(windows)]
mod pages;
#[cfg(windows)]
mod spell;
#[cfg(windows)]
mod ui;
#[cfg_attr(not(windows), allow(dead_code))]
mod update;

fn main() {
    #[cfg(windows)]
    ui::run().unwrap();
}
