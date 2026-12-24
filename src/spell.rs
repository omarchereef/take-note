//! Misspelled words, found by the spell checker of Windows on a thread of its own, so that typing never waits for it.
use std::sync::{mpsc::{channel, Sender}, Mutex};
use windows::{
    core::{w, HSTRING, PCWSTR, PWSTR},
    Win32::{
        Foundation::*,
        Globalization::*,
        System::{Com::*, Registry::*},
        UI::WindowsAndMessaging::*,
    },
};

pub const SPELLED: u32 = WM_APP + 3;
/// Letters from and to.
pub type Wrong = Box<[(u32, u32)]>;
enum Ask { Line(u32, Vec<u16>), Better(String, Sender<Vec<String>>), Learn(String) }
pub struct Speller(Sender<Ask>);
/// What was found, by the number of the question.
static FOUND: Mutex<Vec<(u32, Wrong)>> = Mutex::new(vec![]);

pub fn found() -> Vec<(u32, Wrong)> { std::mem::take(&mut FOUND.lock().unwrap()) }

impl Speller {
    pub fn start(window: HWND) -> Speller {
        let (ask, asked) = channel();
        let window = window.0 as usize;
        std::thread::spawn(move || {
            let all = unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); checkers() };
            while let Ok(q) = asked.recv() {
                match q {
                    Ask::Line(id, text) => {
                        let wrong = check(&all, &text);
                        FOUND.lock().unwrap().push((id, wrong));
                        unsafe { let _ = PostMessageW(Some(HWND(window as _)), SPELLED, WPARAM(0), LPARAM(0)); }
                    }
                    Ask::Better(word, back) => { let _ = back.send(better(&all, &word)); }
                    Ask::Learn(word) => for (_, c) in all.iter().filter(|c| c.0 == arabic(&word)).take(1) { unsafe { let _ = c.Add(&HSTRING::from(&word)); } },
                }
            }
        });
        Speller(ask)
    }
    pub fn line(&self, id: u32, text: Vec<u16>) { let _ = self.0.send(Ask::Line(id, text)); }
    /// Words that may have been meant.
    pub fn better(&self, word: &str) -> Vec<String> {
        let (back, answer) = channel();
        let _ = self.0.send(Ask::Better(word.into(), back));
        answer.recv_timeout(std::time::Duration::from_millis(500)).unwrap_or_default()
    }
    pub fn learn(&self, word: &str) { let _ = self.0.send(Ask::Learn(word.into())); }
}
fn arabic(s: &str) -> bool { s.chars().any(|c| matches!(c as u32, 0x600..=0x6FF | 0x750..=0x77F)) }

/// The checkers for the languages the person set up in Windows, and English. True: for Arabic letters.
unsafe fn checkers() -> Vec<(bool, ISpellChecker)> {
    let Ok(f) = CoCreateInstance::<_, ISpellCheckerFactory>(&SpellCheckerFactory, None, CLSCTX_INPROC_SERVER) else { return vec![] };
    let mut names = vec![];
    let mut buf = [0u16; 1024];
    let mut size = size_of_val(&buf) as u32;
    if RegGetValueW(HKEY_CURRENT_USER, w!("Control Panel\\International\\User Profile"), w!("Languages"), RRF_RT_REG_MULTI_SZ, None, Some(buf.as_mut_ptr() as _), Some(&mut size)).is_ok() {
        names.extend(buf[..size as usize / 2].split(|c| *c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy));
    }
    names.push("en-US".into());
    let mut all: Vec<(bool, ISpellChecker)> = vec![];
    let mut had: Vec<String> = vec![];
    for n in names {
        // one for each language: en-GB makes en-US unnecessary
        let short = n.split('-').next().unwrap_or("").to_string();
        let name = HSTRING::from(&n);
        if had.contains(&short) || !f.IsSupported(&name).is_ok_and(|b| b.as_bool()) { continue }
        if let Ok(c) = f.CreateSpellChecker(&name) { all.push((matches!(short.as_str(), "ar" | "fa" | "ur"), c)); had.push(short); }
    }
    all
}
unsafe fn errors(c: &ISpellChecker, text: &[u16]) -> Vec<(u32, u32)> {
    let mut out = vec![];
    let z: Vec<u16> = text.iter().map(|c| if *c == 0 { 32 } else { *c }).chain([0]).collect();
    let Ok(all) = c.Check(PCWSTR(z.as_ptr())) else { return out };
    let mut e = None;
    while all.Next(&mut e).is_ok() {
        let Some(k) = e.take() else { break };
        // a word written twice is not misspelled
        if k.CorrectiveAction().is_ok_and(|a| a == CORRECTIVE_ACTION_DELETE) { continue }
        if let (Ok(from), Ok(len)) = (k.StartIndex(), k.Length()) { out.push((from, from + len)); }
    }
    out
}
/// A word is wrong when no language that uses its letters knows it.
fn check(all: &[(bool, ISpellChecker)], text: &[u16]) -> Wrong {
    let mut out = vec![];
    for kind in [false, true] {
        let mut mine = all.iter().filter(|c| c.0 == kind).map(|c| &c.1);
        let Some(first) = mine.next() else { continue };
        for (a, b) in unsafe { errors(first, text) } {
            let Some(word) = text.get(a as usize..b as usize) else { continue };
            if arabic(&String::from_utf16_lossy(word)) == kind && mine.clone().all(|c| unsafe { !errors(c, word).is_empty() }) { out.push((a, b)); }
        }
    }
    out.sort();
    out.into()
}
fn better(all: &[(bool, ISpellChecker)], word: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for (_, c) in all.iter().filter(|c| c.0 == arabic(word)) {
        unsafe {
            let Ok(list) = c.Suggest(&HSTRING::from(word)) else { continue };
            for _ in 0..4 {
                let (mut s, mut n) = ([PWSTR::null()], 0);
                if list.Next(&mut s, Some(&mut n)).is_err() || n == 0 { break }
                let text = s[0].to_string().unwrap_or_default();
                CoTaskMemFree(Some(s[0].0 as _));
                if text != word && !out.contains(&text) { out.push(text); }
            }
        }
    }
    out.truncate(5);
    out
}
