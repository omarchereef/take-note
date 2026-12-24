<p align="center"><img src="docs/icon.png" width="120" alt="TakeNote logo"></p>
<h1 align="center">TakeNote</h1>
<p align="center"><b>A modern Windows 11-style notepad that finally handles Arabic right.</b><br>
Per-paragraph RTL / LTR · Notion-style blocks & tables · icons & covers · images · sketch pad · folders · grid & list views · autosave & session restore.</p>

<p align="center">
  <a href="https://github.com/omarchereef/take-note/releases/latest"><img src="https://img.shields.io/github/v/release/omarchereef/take-note?label=download&color=4F5BFF" alt="Latest release"></a>
  <a href="https://github.com/omarchereef/take-note/releases"><img src="https://img.shields.io/github/downloads/omarchereef/take-note/total?color=6E5BFF" alt="Downloads"></a>
  <img src="https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-2E9BFF" alt="Windows 10 and 11">
  <img src="https://img.shields.io/badge/written%20in-Rust-dea584" alt="Written in Rust">
  <img src="https://img.shields.io/badge/license-MIT-green" alt="MIT license">
  <a href="https://ba9chich.com/en/omarcherifx33"><img src="https://img.shields.io/badge/support-Ba9chich-e8557a" alt="Support on Ba9chich"></a>
</p>

## ⬇️ Download

<table align="center">
  <tr><th>Version</th><th>Download</th><th>Requirements</th></tr>
  <tr>
    <td><b>⭐ Installer (recommended)</b><br><sub>No admin rights, file icons for <code>.tnote</code>, updates itself</sub></td>
    <td align="center"><a href="https://github.com/omarchereef/take-note/releases/latest/download/TakeNote-Setup-x64.exe"><img src="https://img.shields.io/badge/Download-Setup%20.exe-4F5BFF?style=for-the-badge&logo=windows&logoColor=white" alt="Download the installer"></a></td>
    <td>Windows 10 / 11 (64-bit)</td>
  </tr>
  <tr>
    <td><b>Portable</b><br><sub>Unzip and run <code>TakeNote.exe</code>, nothing installed</sub></td>
    <td align="center"><a href="https://github.com/omarchereef/take-note/releases/latest/download/TakeNote-Portable-x64.zip"><img src="https://img.shields.io/badge/Download-Portable%20.zip-555E6B?style=flat-square&logo=windows&logoColor=white" alt="Download the portable version"></a></td>
    <td>Windows 10 / 11 (64-bit)</td>
  </tr>
  <tr>
    <td><b>Source code</b><br><sub>For developers only</sub></td>
    <td align="center"><a href="https://github.com/omarchereef/take-note/archive/refs/heads/main.zip"><img src="https://img.shields.io/badge/Download-Source%20.zip-555E6B?style=flat-square&logo=github&logoColor=white" alt="Download the source code"></a></td>
    <td>Rust</td>
  </tr>
</table>

<p align="center"><sub>Not sure? Take the <b>blue button</b>. Then open the file and follow the steps.<br>
Windows may say <i>“Windows protected your PC”</i> the first time, because TakeNote isn't signed with a paid certificate: click <b>More info → Run anyway</b>.</sub></p>

<p align="center">
  <img src="docs/screenshot-note.png" width="49%" alt="A note mixing Arabic and English">
  <img src="docs/screenshot-dark.png" width="49%" alt="Dark theme">
</p>

<p align="center">Created by <b>Omar Chereef</b>, a designer and motion designer from Tunisia who builds tools with AI.</p>

---

## ✨ What's inside

### ↔️ Arabic and English, side by side
Windows Notepad gives the whole document one direction, so mixing Arabic and English scrambles punctuation and word order. In TakeNote **every paragraph takes its direction from its first letter**: an Arabic line is right-to-left, the next English line is left-to-right, and words from the other language inside a line stay in the right order. Need to force it? **Ctrl + Right Shift** (RTL) and **Ctrl + Left Shift** (LTR), the standard Windows shortcuts, or the buttons in the toolbar.

### 🔤 Fonts the way you want
Any installed font, a **weight from Thin to Black** and any size. A built-in Arabic font (IBM Plex Sans Arabic, 7 weights) makes Arabic look good everywhere. Bold, italic, underline, strikethrough, text color, highlight, headings and quotes.

### 🖼️ Images and a quick sketch pad
Insert images with a button, paste them or drag them in. Need to draw something to remember it? Open the **sketch pad**: pen with pressure, highlighter, eraser, colors, undo/redo and a transparent, white or grid background. Double-click a sketch to edit it again.

### 🧱 Notion-style blocks
Type **`/`** to insert a heading, checklist, list, **table**, quote, **callout**, divider, code block, image or sketch. Markdown shortcuts work while you type: `# ` headings, `- ` bullets, `1. ` numbers, `[] ` checklist, `> ` quote, `---` divider.

### 📊 Tables
Tab jumps to the next cell and adds a row at the end; right-click to add or delete rows and columns. Each cell takes its own direction, so Arabic and English cells live side by side.

### 😀 Icons, covers and paper colors
Give a note an emoji **icon**, a **cover** (your own photo or a gradient) and a **paper color** — white, cream, blue, dark navy or any color you pick. The text color adapts automatically so it always stays readable.

### 🗃️ Folders, groups and multi-select
Folders get icons and covers. Put several folders in a **group** with its own icon and cover. Select many notes or folders at once (checkbox, Ctrl/Shift + click or Ctrl + A) to move, pin or delete them together.

### ✅ Lists and checklists
Bulleted, numbered and **checklists** — tick items with a click, in Arabic or English.

### 🗂️ Organized like a notes app
A library of your notes in a **grid or a list**, with search, sorting, **pinned notes**, colors, **folders** with icons (drag a note onto a folder to move it) and a recycle bin. *All notes* can show your notes, your folders, or both.

<p align="center">
  <img src="docs/screenshot-blocks.png" width="49%" alt="Cover, icon, table and callout">
  <img src="docs/screenshot-library.png" width="49%" alt="Notes library with folders">
</p>

### 📝 Still a real notepad
Tabs, open and save plain `.txt` files (UTF-8 / UTF-16, Windows or Unix line endings), find & replace, zoom, line and column in the status bar.

### 💾 You never lose anything
Everything saves automatically. Close TakeNote and open it again: **your tabs come back exactly as you left them**, even text files you never saved. Your notes are plain `.tnote` files in a folder **you choose** in Settings, easy to back up or sync.

### 🔄 Always up to date
TakeNote checks this repository's releases and shows an **Update** button when a new version is out. One click downloads and installs it, no administrator rights needed. Your notes are kept.

### 🪶 Light on your computer
Written in Rust and drawn directly by Windows, with no browser inside. The installer is about 1 MB, TakeNote opens almost at once, uses around 20 MB of memory in a normal window, and no processor time while you are not using it.

### 🎨 Made for Windows 11
Light and dark themes, a custom title bar with tabs, Fluent icons, file icons for `.tnote`, English and العربية interface.

---

## ⌨️ Keyboard shortcuts

| Action | Shortcut |
| --- | --- |
| New note / new text file | Ctrl + N / Ctrl + Shift + N |
| Open file | Ctrl + O |
| Save / save a copy as .tnote | Ctrl + S / Ctrl + Shift + S |
| Close tab · next tab | Ctrl + W · Ctrl + Tab |
| Find / Replace | Ctrl + F / Ctrl + H |
| Right-to-left / left-to-right paragraph | Ctrl + Right Shift / Ctrl + Left Shift |
| Bulleted · numbered · checklist | Ctrl + Shift + 8 · 7 · 9 |
| Paste as plain text | Ctrl + Shift + V |
| Insert a block | / |
| Insert time/date | F5 |
| Zoom | Ctrl + + / Ctrl + − / Ctrl + 0 |

---

## 💜 Support TakeNote
TakeNote is free and open source, and I build it in my spare time. If it helps you, you can support its development with a small tip on **[Ba9chich](https://ba9chich.com/en/omarcherifx33)**. Every bit helps me keep improving it and building more free tools.

You can also ⭐ **star this repository**, report bugs, suggest ideas in [Issues](https://github.com/omarchereef/take-note/issues), and share TakeNote with a friend.

---

## 🛠️ Build from source
Requirements: [Rust](https://rustup.rs) and, for the installer, [NSIS](https://nsis.sourceforge.io).

```bash
cargo run              # run the app (Windows)
cargo test             # storage, editing, text files, sketches and updater
cargo build --release  # → target/release/TakeNote.exe
cd build
makensis -DVERSION=2.0.0 -DBIN=../target/release -DOUT=../TakeNote-Setup.exe installer.nsi
```

**Releasing:** raise `version` in `Cargo.toml`, run `cargo check` so `Cargo.lock` follows, write the changes in `RELEASE_NOTES.md` and push to `main`. The GitHub Action builds and tests TakeNote on Windows, creates the tag and publishes the installer and the portable zip. Every installed copy of TakeNote then gets an update notification.

```
src/     the app, in Rust: window and drawing (Direct2D, DirectWrite), note editor (per-paragraph bidi),
         library, sketch pad, settings, storage (.tnote files), text files, updater
assets/  covers, icons and the English and Arabic words of the interface (words.txt)
fonts/   IBM Plex Sans Arabic
build/   installer script and icons (.ico for the app, .tnote and .txt files; regenerate with gen-icons.py)
tests/   checks that install and update the real app on Windows
```

## Credits
Icons: [Fluent UI System Icons](https://github.com/microsoft/fluentui-system-icons) (MIT). Arabic font: [IBM Plex Sans Arabic](https://github.com/IBM/plex) (SIL OFL 1.1).

## License
[MIT](LICENSE) © Omar Chereef
