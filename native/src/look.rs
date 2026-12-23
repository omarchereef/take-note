//! Colours, words, covers and paper of TakeNote 1.3.0 (renderer/styles.css, i18n.js, util.js).
use crate::{gfx::{rgb, rgba, Color, Gfx, R}, store::Store, svg};
use windows::Win32::{Foundation::{FILETIME, SYSTEMTIME}, System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime}};

#[derive(Clone, Copy)]
pub struct Theme {
    pub bg: Color, pub layer: Color, pub layer2: Color, pub card: Color, pub card_hover: Color, pub stroke: Color, pub stroke_strong: Color,
    pub text: Color, pub text2: Color, pub text3: Color, pub hover: Color, pub accent: Color, pub accent_text: Color, pub accent_soft: Color, pub sel: Color, pub shadow: Color,
}
pub const LIGHT: Theme = Theme {
    bg: rgb(0xf3f3f3), layer: rgb(0xfbfbfb), layer2: rgb(0xffffff), card: rgb(0xffffff), card_hover: rgb(0xf9f9f9), stroke: rgba(0, 0.0803), stroke_strong: rgba(0, 0.14),
    text: rgb(0x1a1a1a), text2: rgb(0x5d5d5d), text3: rgb(0x8a8a8a), hover: rgba(0, 0.0373), accent: rgb(0x005fb8), accent_text: rgb(0xffffff), accent_soft: rgba(0x005fb8, 0.1), sel: rgba(0x005fb8, 0.22), shadow: rgba(0, 0.14),
};
pub const DARK: Theme = Theme {
    bg: rgb(0x202020), layer: rgb(0x272727), layer2: rgb(0x2c2c2c), card: rgb(0x2b2b2b), card_hover: rgb(0x323232), stroke: rgba(0xffffff, 0.0698), stroke_strong: rgba(0xffffff, 0.12),
    text: rgb(0xffffff), text2: rgb(0xc5c5c5), text3: rgb(0x8b8b8b), hover: rgba(0xffffff, 0.0605), accent: rgb(0x60cdff), accent_text: rgb(0), accent_soft: rgba(0x60cdff, 0.12), sel: rgba(0x60cdff, 0.3), shadow: rgba(0, 0.36),
};
impl Theme {
    /// The colours on coloured paper depend on the paper, not on the app theme.
    pub fn on_paper(self, paper: &str) -> Theme {
        let Some(c) = svg::color(paper) else { return self };
        let l = |v: f32| if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
        if 0.2126 * l(c[0]) + 0.7152 * l(c[1]) + 0.0722 * l(c[2]) < 0.35 {
            Theme { text: rgb(0xffffff), text2: rgb(0xd0d0d0), text3: rgb(0x9a9a9a), hover: rgba(0xffffff, 0.08), stroke: rgba(0xffffff, 0.1), stroke_strong: rgba(0xffffff, 0.18), accent: rgb(0x60cdff), accent_soft: rgba(0x60cdff, 0.14), sel: rgba(0x60cdff, 0.3), ..self }
        } else {
            Theme { text: rgb(0x1a1a1a), text2: rgb(0x4d4d4d), text3: rgb(0x7a7a7a), hover: rgba(0, 0.05), stroke: rgba(0, 0.09), stroke_strong: rgba(0, 0.16), accent: rgb(0x005fb8), accent_soft: rgba(0x005fb8, 0.1), sel: rgba(0x005fb8, 0.22), ..self }
        }
    }
}

/// English and Arabic words of the interface.
pub fn t(key: &str, ar: bool) -> &'static str {
    let (en, a) = match key {
        "notes" => ("Notes", "الملاحظات"), "all" => ("All notes", "كل الملاحظات"), "pinned" => ("Pinned", "المثبتة"), "folders" => ("Folders", "المجلدات"),
        "trash" => ("Recycle bin", "سلة المحذوفات"), "openDir" => ("Open notes folder", "فتح مجلد الملاحظات"), "search" => ("Search notes", "ابحث في الملاحظات"),
        "both" => ("Both", "الكل"), "new" => ("New note", "ملاحظة جديدة"), "file" => ("File", "ملف"), "edit" => ("Edit", "تحرير"), "view" => ("View", "عرض"), "support" => ("Support", "الدعم"),
        "untitled" => ("Untitled", "بدون عنوان"), "title" => ("Title", "العنوان"), "edited" => ("Edited", "آخر تعديل"), "noFolder" => ("No folder", "بدون مجلد"),
        "addIcon" => ("Add icon", "إضافة أيقونة"), "addCover" => ("Add cover", "إضافة غلاف"), "paper" => ("Paper", "الورقة"), "words" => ("words", "كلمة"), "chars" => ("characters", "حرف"),
        "saving" => ("Saving…", "جارٍ الحفظ…"), "saveError" => ("Not saved", "لم يُحفظ"), "copyOf" => ("copy", "نسخة"), "closeAnyway" => ("Some changes could not be saved. Close anyway and lose them?", "تعذّر حفظ بعض التغييرات. هل تريد الإغلاق وفقدانها؟"),
        "saved" => ("Saved", "تم الحفظ"), "empty" => ("No notes here yet", "لا توجد ملاحظات هنا بعد"), "trashEmpty" => ("The recycle bin is empty", "سلة المحذوفات فارغة"),
        "body" => ("Start writing, or type / for blocks…", "ابدأ الكتابة، أو اكتب / لإدراج عنصر…"), "plex" => ("IBM Plex Sans Arabic (built-in)", "IBM Plex Sans Arabic (مدمج)"),
        "w100" => ("Thin", "رفيع جدًا"), "w200" => ("Extra Light", "رفيع"), "w300" => ("Light", "خفيف"), "w400" => ("Regular", "عادي"), "w500" => ("Medium", "متوسط"),
        "w600" => ("Semibold", "شبه عريض"), "w700" => ("Bold", "عريض"), "w800" => ("Extra Bold", "عريض جدًا"), "w900" => ("Black", "أسود"),
        _ => return crate::words::word(key, ar),
    };
    if ar { a } else { en }
}
/// A sentence with a word put in.
pub fn with(key: &str, ar: bool, what: &str) -> String { t(key, ar).replace("{0}", what) }
pub fn count_text(n: usize, ar: bool) -> String { match (n, ar) { (1, true) => "ملاحظة واحدة".into(), (1, _) => "1 note".into(), (_, true) => format!("{n} ملاحظات"), _ => format!("{n} notes") } }

fn local(ms: f64) -> SYSTEMTIME {
    let n = ((ms / 1000. + 11_644_473_600.) * 1e7) as u64;
    let f = FILETIME { dwLowDateTime: n as u32, dwHighDateTime: (n >> 32) as u32 };
    let (mut u, mut l) = Default::default();
    unsafe { let _ = FileTimeToSystemTime(&f, &mut u); let _ = SystemTimeToTzSpecificLocalTime(None, &u, &mut l); }
    l
}
/// The time and the date as Windows writes them.
pub fn now(_ar: bool) -> String {
    use windows::Win32::Globalization::*;
    let l = local(crate::store::now_ms() as f64);
    let (mut a, mut b) = ([0u16; 80], [0u16; 80]);
    unsafe {
        let n = GetTimeFormatEx(None, TIME_NOSECONDS, Some(&l), None, Some(&mut a));
        let m = GetDateFormatEx(None, DATE_SHORTDATE, Some(&l), None, Some(&mut b), None);
        format!("{} {}", String::from_utf16_lossy(&a[..(n.max(1) - 1) as usize]), String::from_utf16_lossy(&b[..(m.max(1) - 1) as usize]))
    }
}
pub fn date(ms: f64, with_time: bool, ar: bool) -> String {
    if ms <= 0. { return String::new() }
    let (d, now) = (local(ms), local(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0., |d| d.as_millis() as f64)));
    let time = format!("{:02}:{:02} {}", (d.wHour + 11) % 12 + 1, d.wMinute, match (d.wHour < 12, ar) { (true, true) => "ص", (false, true) => "م", (true, _) => "AM", _ => "PM" });
    if (d.wDay, d.wMonth, d.wYear) == (now.wDay, now.wMonth, now.wYear) { return time }
    const AR: [&str; 12] = ["جانفي", "فيفري", "مارس", "أفريل", "ماي", "جوان", "جويلية", "أوت", "سبتمبر", "أكتوبر", "نوفمبر", "ديسمبر"];
    const EN: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let m = d.wMonth.clamp(1, 12) as usize - 1;
    let mut s = if ar { format!("{} {}", d.wDay, AR[m]) } else { format!("{} {}", EN[m], d.wDay) };
    if d.wYear != now.wYear { s += &if ar { format!(" {}", d.wYear) } else { format!(", {}", d.wYear) }; }
    if with_time { s += " "; s += &time; }
    s
}

macro_rules! art { ($($n:literal $c:literal),*) => { [$(($n, rgb($c), include_str!(concat!("../../renderer/covers/", $n, ".svg")), include_str!(concat!("../../renderer/covers/", $n, "-bg.svg")))),*] } }
static ART: [(&str, Color, &str, &str); 15] = art!["work" 0xE8EEFB, "content" 0xFFE7EC, "games" 0xE7E4FF, "todo" 0xDDF5EC, "ideas" 0xFFF3D1, "study" 0xE3EEFF, "music" 0xEFE9FF, "film" 0xE9ECF5,
    "design" 0xFFE9E3, "code" 0xE2E8F4, "travel" 0xA9CCFF, "calm" 0xCFE7FF, "night" 0x1E2A44, "food" 0xFFEBD6, "finance" 0xE4F4E8];

type Glow = (f32, f32, f32, f32, Color, f32);
const fn g(rx: f32, ry: f32, x: f32, y: f32, c: u32, a: f32, stop: f32) -> Glow { (rx / 100., ry / 100., x / 100., y / 100., rgba(c, a), stop / 100.) }
/// Plain colour covers: the first glow is the top one.
const GLOWS: [(u32, Glow, Glow); 10] = [
    (0x1E2A44, g(70., 120., 85., 10., 0x3E5199, 1., 60.), g(60., 110., 8., 100., 0xFF6F61, 0.45, 60.)),
    (0xFFEDE7, g(60., 120., 18., 20., 0xFFD0C4, 1., 62.), g(55., 110., 85., 85., 0xFFC2D4, 1., 60.)),
    (0xEAF2FF, g(60., 120., 15., 15., 0xC9DFFF, 1., 62.), g(55., 110., 88., 90., 0xD5CCFF, 1., 60.)),
    (0xE5F7F0, g(60., 120., 12., 85., 0xB4EAD8, 1., 62.), g(55., 110., 85., 15., 0xC8E9FF, 1., 60.)),
    (0xF1ECFF, g(60., 120., 20., 20., 0xDCD2FF, 1., 62.), g(55., 110., 85., 85., 0xFFD6EA, 1., 60.)),
    (0xFFF4DA, g(60., 120., 15., 80., 0xFFE19A, 1., 62.), g(55., 110., 85., 20., 0xFFC9B6, 1., 60.)),
    (0x0F2E4A, g(70., 120., 80., 15., 0x1F6FA8, 1., 60.), g(60., 110., 10., 95., 0x2FBF9B, 0.45, 60.)),
    (0x0E2350, g(70., 130., 25., 0., 0x3B7BF6, 1., 60.), g(60., 120., 90., 100., 0x8B7CF6, 1., 62.)),
    (0xF3F4F6, g(60., 120., 15., 20., 0xE6EBF2, 1., 62.), g(55., 110., 85., 85., 0xF5EBDF, 1., 60.)),
    (0x262A33, g(70., 120., 85., 10., 0x434A5C, 1., 60.), g(60., 110., 10., 100., 0x8B7CF6, 0.35, 60.)),
];

pub fn asset(s: &Store, url: &str) -> Option<std::path::PathBuf> {
    let (bucket, file) = url.strip_prefix("tnasset://")?.split_once('/')?;
    s.asset_path(bucket, file.split(['#', '?']).next()?)
}
/// Names of the drawn covers.
pub fn arts() -> impl Iterator<Item = &'static str> { ART.iter().map(|a| a.0) }
/// `art:<name>`, `gradient:<n>` or a picture with an optional position `#p=x,y`.
pub fn cover(gfx: &Gfx, s: &Store, cover: &str, q: R) {
    if let Some(name) = cover.strip_prefix("art:") {
        let a = ART.iter().find(|a| a.0 == name).unwrap_or(&ART[0]);
        gfx.art_cover(a.0, a.2, a.3, a.1, q);
    } else if let Some(n) = cover.strip_prefix("gradient:") {
        let (back, a, b) = GLOWS[n.parse::<usize>().unwrap_or(0).min(9)];
        gfx.fill(q, rgb(back));
        for (rx, ry, x, y, c, stop) in [b, a] { gfx.glow(q, rx, ry, x, y, c, stop); }
    } else if let Some(file) = asset(s, cover) {
        let (x, y) = cover.split_once("#p=").and_then(|p| p.1.split_once(',')).map_or((50., 50.), |(x, y)| (x.parse().unwrap_or(50.), y.parse().unwrap_or(50.)));
        gfx.picture(&file, q, x / 100., y / 100.);
    }
}

pub fn pattern(gfx: &Gfx, name: &str, q: R, shift: f32) {
    let (ink, soft) = ([0.502, 0.502, 0.502, 0.22], [0.502, 0.502, 0.502, 0.12]);
    let row = |step: f32, at: f32, c: Color| { let mut y = q.y - shift.rem_euclid(step) + at; while y < q.y + q.h { if y >= q.y { gfx.fill(R { x: q.x, y, w: q.w, h: 1. }, c); } y += step; } };
    let col = |step: f32, c: Color| { let mut x = q.x; while x < q.x + q.w { gfx.fill(R { x, y: q.y, w: 1., h: q.h }, c); x += step; } };
    const INK: &str = "fill='none' stroke='rgba(128,128,128,.22)' stroke-width='1.6' stroke-linecap='round' stroke-linejoin='round'";
    let tile = |w: f32, h: f32, body: &str| gfx.tiles(name, &format!("<svg viewBox='0 0 {w} {h}'>{}</svg>", body.replace("ST/", &format!("{INK}/")).replace("DOT", "fill='rgba(128,128,128,.22)'")), (w, h), q, shift);
    match name {
        "lines" => row(32., 31., ink),
        "grid" => { row(24., 0., soft); col(24., soft) }
        "graph" => { row(12., 0., soft); col(12., soft); row(60., 0., ink); col(60., ink) }
        "dots" => tile(22., 22., "<circle cx='11' cy='11' r='1.5' DOT/>"),
        "diagonal" => tile(20., 20., "<path d='M-2 22L22 -2M-12 12L12 -12M8 32L32 8' stroke='rgba(128,128,128,.12)' stroke-width='1' fill='none'/>"),
        "waves" => tile(64., 32., "<path d='M0 16q8-8 16 0t16 0 16 0 16 0' ST/>"),
        "stars" => tile(90., 90., "<path d='M22 14l2.2 5 5.3.5-4 3.6 1.2 5.2-4.7-2.8-4.7 2.8 1.2-5.2-4-3.6 5.3-.5z' ST/><circle cx='66' cy='30' r='1.8' DOT/><path d='M60 62v10M55 67h10' ST/><circle cx='22' cy='70' r='1.4' DOT/>"),
        "hearts" => tile(80., 80., "<path d='M20 28c-6-4-9-7-9-11a4.5 4.5 0 0 1 9-1 4.5 4.5 0 0 1 9 1c0 4-3 7-9 11z' ST/><path d='M60 66c-4-3-6-5-6-8a3 3 0 0 1 6-.7 3 3 0 0 1 6 .7c0 3-2 5-6 8z' ST/><circle cx='62' cy='20' r='1.6' DOT/>"),
        "leaves" => tile(96., 96., "<path d='M20 40c0-14 10-22 24-22 0 14-10 22-24 22zM20 40l14-12' ST/><path d='M70 82c-10 0-16-7-16-17 10 0 16 7 16 17zM70 82l-9-10' ST/>"),
        "doodles" => tile(120., 120., "<circle cx='22' cy='24' r='7' ST/><path d='M70 18l8 14H62z' ST/><path d='M100 60l10 10M110 60l-10 10' ST/><rect x='18' y='78' width='14' height='14' rx='3' ST/><path d='M54 94q6-8 12 0t12 0' ST/><path d='M60 54v8M56 58h8' ST/>"),
        "confetti" => tile(110., 110., "<rect x='16' y='18' width='10' height='4' rx='2' fill='rgba(255,111,97,.35)' transform='rotate(30 21 20)'/><circle cx='70' cy='24' r='3' fill='rgba(59,123,246,.32)'/><rect x='88' y='70' width='10' height='4' rx='2' fill='rgba(47,191,155,.38)' transform='rotate(-40 93 72)'/><circle cx='34' cy='76' r='3' fill='rgba(255,201,77,.5)'/><rect x='56' y='92' width='9' height='4' rx='2' fill='rgba(139,124,246,.38)' transform='rotate(70 60 94)'/><circle cx='100' cy='30' r='2' fill='rgba(255,111,97,.35)'/>"),
        _ => {}
    }
}
