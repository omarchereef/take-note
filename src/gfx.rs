//! Drawing with Direct2D, text with DirectWrite, pictures with WIC.
use crate::svg::{self, Drawing, Seg};
use std::{cell::RefCell, collections::HashMap, hash::{Hash, Hasher}, path::Path};
use windows::{
    core::{w, Interface, Result, HSTRING, PCWSTR},
    Win32::{
        Foundation::{GENERIC_READ, HWND, RECT},
        Graphics::{Direct2D::{Common::*, *}, DirectWrite::*, Dxgi::{Common::DXGI_FORMAT_B8G8R8A8_UNORM, *}, Imaging::*},
        System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER},
        UI::{HiDpi::GetDpiForWindow, WindowsAndMessaging::GetClientRect},
    },
};
use windows_numerics::{Matrix3x2, Vector2};

pub type Color = [f32; 4];
pub const fn rgb(c: u32) -> Color { [(c >> 16 & 255) as f32 / 255., (c >> 8 & 255) as f32 / 255., (c & 255) as f32 / 255., 1.] }
pub const fn rgba(c: u32, a: f32) -> Color { let [r, g, b, _] = rgb(c); [r, g, b, a] }
/// From `a` to `b`, `k` of the way.
pub fn mix(a: Color, b: Color, k: f32) -> Color { std::array::from_fn(|i| a[i] + (b[i] - a[i]) * k) }
pub fn fade(c: Color, k: f32) -> Color { [c[0], c[1], c[2], c[3] * k] }
pub fn d2c(c: Color) -> D2D1_COLOR_F { D2D1_COLOR_F { r: c[0], g: c[1], b: c[2], a: c[3] } }

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct R { pub x: f32, pub y: f32, pub w: f32, pub h: f32 }
pub const fn r(x: f32, y: f32, w: f32, h: f32) -> R { R { x, y, w, h } }
impl R {
    /// Is `b` inside this box?
    pub fn holds(&self, b: R) -> bool { b.x >= self.x - 0.01 && b.y >= self.y - 0.01 && b.x + b.w <= self.x + self.w + 0.01 && b.y + b.h <= self.y + self.h + 0.01 }
    pub fn has(&self, (x, y): (f32, f32)) -> bool { x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h }
    /// As high as `b` and beside it.
    pub fn high(&self, b: R) -> R { R { y: b.y, h: b.h, ..*self } }
    pub fn inset(&self, d: f32) -> R { r(self.x + d, self.y + d, self.w - 2. * d, self.h - 2. * d) }
    /// The box both have in common.
    pub fn and(&self, b: R) -> R { let (x, y) = (self.x.max(b.x), self.y.max(b.y)); r(x, y, ((self.x + self.w).min(b.x + b.w) - x).max(0.), ((self.y + self.h).min(b.y + b.h) - y).max(0.)) }
    /// The box around both.
    pub fn or(&self, b: R) -> R { let (x, y) = (self.x.min(b.x), self.y.min(b.y)); r(x, y, (self.x + self.w).max(b.x + b.w) - x, (self.y + self.h).max(b.y + b.h) - y) }
    fn d(&self) -> D2D_RECT_F { D2D_RECT_F { left: self.x, top: self.y, right: self.x + self.w, bottom: self.y + self.h } }
}
#[derive(Clone, Copy, PartialEq)]
pub enum Align { Left, Center, Right }
/// Ui: the interface, Note: a note's text (its font, Arabic in IBM Plex when that font has none), Emoji, Mono.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Face { Ui, Note, Emoji, Mono }

const FONTS: [(&str, u16, &[u8]); 14] = {
    macro_rules! f { ($s:literal, $w:literal) => { ($s, $w, include_bytes!(concat!("../fonts/", $s, "-", $w, ".ttf")) as &[u8]) } }
    [f!("arabic", 100), f!("arabic", 200), f!("arabic", 300), f!("arabic", 400), f!("arabic", 500), f!("arabic", 600), f!("arabic", 700),
     f!("latin", 100), f!("latin", 200), f!("latin", 300), f!("latin", 400), f!("latin", 500), f!("latin", 600), f!("latin", 700)]
};
const ICONS: &str = include_str!("../assets/icons.svg");

/// The window's own picture, drawn by the processor (WARP): the driver of a graphics card would take more memory
/// than all the rest, and only what changed is painted anyway.
struct Screen { device: ID2D1Device, dxgi: IDXGIDevice, chain: IDXGISwapChain1, dc: ID2D1DeviceContext }
impl Screen {
    fn new(hwnd: HWND, d2d: &ID2D1Factory) -> Result<Screen> {
        use windows::Win32::Graphics::{Direct3D::D3D_DRIVER_TYPE_WARP, Direct3D11::*};
        unsafe {
            let mut d3d = None;
            D3D11CreateDevice(None, D3D_DRIVER_TYPE_WARP, Default::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_SINGLETHREADED | D3D11_CREATE_DEVICE_PREVENT_INTERNAL_THREADING_OPTIMIZATIONS, None, D3D11_SDK_VERSION, Some(&mut d3d), None, None)?;
            let dxgi: IDXGIDevice = d3d.unwrap().cast()?;
            let factory: IDXGIFactory2 = dxgi.GetAdapter()?.GetParent()?;
            let look = DXGI_SWAP_CHAIN_DESC1 {
                Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                // one picture that keeps what is on it, so that a part can be painted anew
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT, BufferCount: 1, SwapEffect: DXGI_SWAP_EFFECT_SEQUENTIAL, ..Default::default()
            };
            let chain = factory.CreateSwapChainForHwnd(&dxgi, hwnd, &look, None, None)?;
            let _ = factory.MakeWindowAssociation(hwnd, DXGI_MWA_NO_ALT_ENTER);
            let device = d2d.cast::<ID2D1Factory1>()?.CreateDevice(&dxgi)?;
            // letters and shapes kept ready for the next frame
            device.SetMaximumTextureMemory(4 << 20);
            let dc = device.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            Ok(Screen { device, dxgi, chain, dc })
        }
    }
    /// Draws into the picture of the window from now on.
    fn aim(&self, dpi: f32) -> Result<()> {
        unsafe {
            let look = D2D1_BITMAP_PROPERTIES1 { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_IGNORE }, dpiX: dpi, dpiY: dpi, bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW, ..Default::default() };
            let b = self.dc.CreateBitmapFromDxgiSurface(&self.chain.GetBuffer::<IDXGISurface>(0)?, Some(&look))?;
            self.dc.SetTarget(&b);
            self.dc.SetDpi(dpi, dpi);
        }
        Ok(())
    }
}

pub struct Gfx {
    /// a picture is being moved about in its box, so all of it is kept at hand
    pub moving: std::cell::Cell<bool>,
    pub hwnd: HWND, d2d: ID2D1Factory, dw: IDWriteFactory, wic: IWICImagingFactory, emoji_face: std::cell::OnceCell<Option<IDWriteFontFace>>,
    screen: Option<Screen>,
    /// the plain way, where the other one is missing
    simple: Option<ID2D1HwndRenderTarget>, t: RefCell<Option<ID2D1RenderTarget>>, brush: Option<ID2D1SolidColorBrush>, round: ID2D1StrokeStyle,
    system: IDWriteFontCollection, plex: Option<IDWriteFontCollection1>,
    /// the first installed interface font, and the note font (None: the built-in one)
    ui: HSTRING, pub note: Option<HSTRING>, note_arabic: bool,
    formats: RefCell<HashMap<(Face, u32, u16), IDWriteTextFormat>>,
    metrics: RefCell<HashMap<Face, (f32, f32)>>,
    icons: RefCell<HashMap<&'static str, (ID2D1PathGeometry, f32)>>,
    /// covers and pictures at the size they are shown, dropped when unused for a while
    art: RefCell<HashMap<String, (ID2D1Bitmap, u32)>>, frame: u32,
    /// texts laid out for the last frames, by a hash of all that shapes them
    texts: RefCell<HashMap<u64, (IDWriteTextLayout, (f32, f32), u32)>>,
}

pub fn is_arabic(c: u16) -> bool { matches!(c, 0x0600..=0x06FF | 0x0750..=0x077F | 0x0870..=0x08FF | 0x200C..=0x200E | 0xFB50..=0xFDFF | 0xFE70..=0xFEFC) }

impl Gfx {
    pub fn new(hwnd: HWND) -> Result<Gfx> {
        unsafe {
            let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let mut system = None;
            dw.GetSystemFontCollection(&mut system, false)?;
            let system = system.unwrap();
            let ui = if has_family(&system, "Segoe UI Variable Text") { "Segoe UI Variable Text" } else { "Segoe UI" };
            let round = d2d.CreateStrokeStyle(&D2D1_STROKE_STYLE_PROPERTIES { startCap: D2D1_CAP_STYLE_ROUND, endCap: D2D1_CAP_STYLE_ROUND, dashCap: D2D1_CAP_STYLE_ROUND, lineJoin: D2D1_LINE_JOIN_ROUND, miterLimit: 10., ..Default::default() }, None)?;
            Ok(Gfx {
                moving: Default::default(), hwnd, d2d, dw, emoji_face: Default::default(), wic: CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?, screen: None, simple: None, t: Default::default(), brush: None, round, system, plex: None,
                ui: ui.into(), note: None, note_arabic: false, formats: Default::default(), metrics: Default::default(), icons: Default::default(), art: Default::default(), frame: 0, texts: Default::default(),
            })
        }
    }

    // ---------- frame ----------
    pub fn dpi(&self) -> f32 { unsafe { GetDpiForWindow(self.hwnd) }.max(96) as f32 / 96. }
    pub fn size(&self) -> (f32, f32) {
        let mut q = RECT::default();
        unsafe { let _ = GetClientRect(self.hwnd, &mut q); }
        (q.right as f32 / self.dpi(), q.bottom as f32 / self.dpi())
    }
    /// Nothing is on the window yet: all must be painted.
    pub fn fresh(&self) -> bool { self.t.borrow().is_none() }
    /// `part`: only a part of the window is painted, which says nothing about what the rest still needs.
    pub fn begin(&mut self, part: bool) -> Result<()> {
        if !part { self.fit_window(); }
        unsafe {
            if self.fresh() {
                let dpi = self.dpi() * 96.;
                let t: ID2D1RenderTarget = match Screen::new(self.hwnd, &self.d2d).and_then(|s| s.aim(dpi).map(|_| s)) {
                    Ok(s) => { let t = s.dc.cast()?; self.screen = Some(s); t }
                    Err(_) => {
                        let mut q = RECT::default();
                        GetClientRect(self.hwnd, &mut q)?;
                        let s = self.d2d.CreateHwndRenderTarget(
                            &D2D1_RENDER_TARGET_PROPERTIES { dpiX: dpi, dpiY: dpi, ..Default::default() },
                            &D2D1_HWND_RENDER_TARGET_PROPERTIES { hwnd: self.hwnd, pixelSize: D2D_SIZE_U { width: q.right.max(1) as u32, height: q.bottom.max(1) as u32 }, presentOptions: D2D1_PRESENT_OPTIONS_IMMEDIATELY | D2D1_PRESENT_OPTIONS_RETAIN_CONTENTS },
                        )?;
                        let t = s.cast()?; self.simple = Some(s); t
                    }
                };
                self.brush = Some(t.CreateSolidColorBrush(&d2c([0.; 4]), None)?);
                self.t = RefCell::new(Some(t));
            }
            if !part { self.frame += 1; }
            self.t().BeginDraw();
            Ok(())
        }
    }
    /// False when the graphics device was lost: draw again.
    pub fn end(&mut self) -> bool {
        let ok = unsafe { self.t().EndDraw(None, None) }.is_ok() && self.screen.as_ref().is_none_or(|s| unsafe { s.chain.Present(0, DXGI_PRESENT(0)) }.is_ok());
        let f = self.frame;
        self.art.borrow_mut().retain(|_, a| a.1 + 12 > f);
        self.texts.borrow_mut().retain(|_, a| a.2 + 12 > f);
        if !ok { self.reset(); }
        ok
    }
    /// Nothing happens for a while: forgets what the last frames did not show and gives unused memory back to Windows.
    pub fn rest(&self) {
        let f = self.frame;
        self.art.borrow_mut().retain(|_, a| a.1 >= f);
        self.texts.borrow_mut().retain(|_, a| a.2 >= f);
        if let Some(s) = &self.screen { unsafe { s.device.ClearResources(0); if let Ok(d) = s.dxgi.cast::<IDXGIDevice3>() { d.Trim(); } } }
        // HEAP_OPTIMIZE_RESOURCES_INFORMATION: version 1, no flags
        let what = [1u32, 0];
        unsafe { let _ = windows::Win32::System::Memory::HeapSetInformation(None, windows::Win32::System::Memory::HeapOptimizeResources, Some(what.as_ptr() as _), size_of_val(&what)); }
    }
    pub fn reset(&mut self) { self.brush = None; self.t = Default::default(); self.art.borrow_mut().clear(); self.screen = None; self.simple = None; }
    /// The picture grows and shrinks with the window. Looked at before each full frame, as a window that is maximised
    /// from the inside says so while its own click is still being handled.
    fn fit_window(&mut self) {
        let mut q = RECT::default();
        unsafe { let _ = GetClientRect(self.hwnd, &mut q); }
        let (w, h) = (q.right.max(1) as u32, q.bottom.max(1) as u32);
        if let Some(s) = &self.simple { unsafe { let n = s.GetPixelSize(); if (n.width, n.height) != (w, h) { let _ = s.Resize(&D2D_SIZE_U { width: w, height: h }); } } }
        if let Some(s) = &self.screen {
            if unsafe { s.chain.GetDesc1() }.is_ok_and(|d| (d.Width, d.Height) == (w, h)) { return }
            unsafe { s.dc.SetTarget(None); }
            if unsafe { s.chain.ResizeBuffers(1, w, h, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SWAP_CHAIN_FLAG(0)) }.and_then(|_| s.aim(self.dpi() * 96.)).is_err() { self.reset(); }
        }
    }
    fn t(&self) -> ID2D1RenderTarget { self.t.borrow().clone().unwrap() }
    fn ink(&self, c: Color) -> &ID2D1SolidColorBrush { let b = self.brush.as_ref().unwrap(); unsafe { b.SetColor(&d2c(c)) }; b }
    pub fn brush(&self, c: Color) -> Result<ID2D1SolidColorBrush> { unsafe { self.t().CreateSolidColorBrush(&d2c(c), None) } }

    // ---------- shapes ----------
    pub fn fill(&self, q: R, c: Color) { unsafe { self.t().FillRectangle(&q.d(), self.ink(c)) } }
    pub fn fill_round(&self, q: R, radius: f32, c: Color) { unsafe { self.t().FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: q.d(), radiusX: radius, radiusY: radius }, self.ink(c)) } }
    /// A CSS border: drawn inside the box.
    pub fn border(&self, q: R, radius: f32, width: f32, c: Color) {
        let i = q.inset(width / 2.);
        let e = (radius - width / 2.).max(0.);
        unsafe { self.t().DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: i.d(), radiusX: e, radiusY: e }, self.ink(c), width, None) }
    }
    pub fn dashes(&self, q: R, radius: f32, width: f32, c: Color) {
        let look = D2D1_STROKE_STYLE_PROPERTIES { dashStyle: D2D1_DASH_STYLE_DASH, ..Default::default() };
        unsafe { if let Ok(s) = self.d2d.CreateStrokeStyle(&look, None) { let i = q.inset(width / 2.); self.t().DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: i.d(), radiusX: radius, radiusY: radius }, self.ink(c), width, &s) } }
    }
    pub fn line(&self, a: (f32, f32), b: (f32, f32), width: f32, c: Color) { unsafe { self.t().DrawLine(v(a), v(b), self.ink(c), width, &self.round) } }
    pub fn circle(&self, x: f32, y: f32, radius: f32, c: Color) { unsafe { self.t().FillEllipse(&D2D1_ELLIPSE { point: v((x, y)), radiusX: radius, radiusY: radius }, self.ink(c)) } }
    /// A soft shadow, close to a CSS box-shadow of this blur.
    pub fn shadow(&self, q: R, radius: f32, dy: f32, blur: f32, c: Color) {
        // steps of two points are too fine to be seen in a wide shadow
        let n = if blur > 32. { blur / 2. } else { blur.max(2.) } as i32;
        let rings = || for i in 0..n {
            let g = blur / 2. - (i as f32 + 0.5) * blur / n as f32;
            // outer rings are faint: weights of a triangle add up to the full colour in the middle
            let k = 1. - ((i as f32 + 0.5) / n as f32 * 2. - 1.).abs();
            let mut e = q.inset(-g); e.y += dy;
            self.fill_round(e, (radius + g).max(0.), [c[0], c[1], c[2], c[3] * k * 2. / n as f32]);
        };
        if blur < 8. || q.w.min(q.h) < 30. { return rings() }
        // what lies under the box itself is never seen: only the four sides around it are painted
        let (all, i) = (R { y: q.y + dy - blur / 2., ..q.inset(-blur / 2.) }.or(q), q.inset(radius * 0.3 + 1.));
        let (right, bottom) = (all.x + all.w, all.y + all.h);
        for side in [r(all.x, all.y, all.w, i.y - all.y), r(all.x, i.y + i.h, all.w, bottom - i.y - i.h), r(all.x, i.y, i.x - all.x, i.h), r(i.x + i.w, i.y, right - i.x - i.w, i.h)] {
            self.clip_sharp(side);
            rings();
            self.unclip();
        }
    }
    pub fn clip(&self, q: R) { unsafe { self.t().PushAxisAlignedClip(&q.d(), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE) } }
    /// The same without a soft edge: a point of the screen is inside or not.
    pub fn clip_sharp(&self, q: R) { unsafe { self.t().PushAxisAlignedClip(&q.d(), D2D1_ANTIALIAS_MODE_ALIASED) } }
    pub fn unclip(&self) { unsafe { self.t().PopAxisAlignedClip() } }
    /// Clips to a box with rounded corners (top-left, top-right, bottom-right, bottom-left).
    pub fn clip_round(&self, q: R, radii: [f32; 4]) -> Result<()> {
        unsafe {
            let g = self.geometry(&svg::rounded(q.x, q.y, q.w, q.h, radii))?;
            let p = D2D1_LAYER_PARAMETERS { contentBounds: q.d(), geometricMask: std::mem::ManuallyDrop::new(Some(g.cast()?)), maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, maskTransform: Matrix3x2::identity(), opacity: 1., ..Default::default() };
            self.t().PushLayer(&p, None);
            let _ = std::mem::ManuallyDrop::into_inner(p.geometricMask);
            Ok(())
        }
    }
    /// Everything until `unclip_round` is drawn together with this opacity.
    pub fn faded(&self, q: R, opacity: f32) {
        let p = D2D1_LAYER_PARAMETERS { contentBounds: q.d(), maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, maskTransform: Matrix3x2::identity(), opacity, ..Default::default() };
        unsafe { self.t().PushLayer(&p, None); }
    }
    pub fn unclip_round(&self) { unsafe { self.t().PopLayer() } }

    fn geometry(&self, path: &[Seg]) -> Result<ID2D1PathGeometry> {
        unsafe {
            let g = self.d2d.CreatePathGeometry()?;
            let s = g.Open()?;
            s.SetFillMode(D2D1_FILL_MODE_WINDING);
            let mut open = false;
            for (i, seg) in path.iter().enumerate() {
                match *seg {
                    Seg::M(a) => { if open { s.EndFigure(D2D1_FIGURE_END_OPEN); } s.BeginFigure(v(a), D2D1_FIGURE_BEGIN_FILLED); open = true; }
                    Seg::L(a) => s.AddLine(v(a)),
                    Seg::C(a, b, c) => s.AddBezier(&D2D1_BEZIER_SEGMENT { point1: v(a), point2: v(b), point3: v(c) }),
                    Seg::Z => {
                        s.EndFigure(D2D1_FIGURE_END_CLOSED); open = false;
                        // drawing may go on from the start point
                        if !matches!(path.get(i + 1), None | Some(Seg::M(_))) {
                            if let Some(Seg::M(a)) = path[..i].iter().rev().find(|x| matches!(x, Seg::M(_))) { s.BeginFigure(v(*a), D2D1_FIGURE_BEGIN_FILLED); open = true; }
                        }
                    }
                }
            }
            if open { s.EndFigure(D2D1_FIGURE_END_OPEN); }
            s.Close()?;
            Ok(g)
        }
    }
    fn draw(&self, t: &ID2D1RenderTarget, d: &Drawing) -> Result<()> {
        unsafe {
            let b = t.CreateSolidColorBrush(&d2c([0.; 4]), None)?;
            for s in &d.shapes {
                let g = self.geometry(&s.path)?;
                if let Some(c) = s.fill { b.SetColor(&d2c(c)); t.FillGeometry(&g, &b, None); }
                if let Some(k) = &s.stroke {
                    b.SetColor(&d2c(k.color));
                    let dash: Vec<f32> = k.dash.iter().map(|d| d / k.width).collect();
                    let cap = if k.round_cap { D2D1_CAP_STYLE_ROUND } else { D2D1_CAP_STYLE_FLAT };
                    let p = D2D1_STROKE_STYLE_PROPERTIES { startCap: cap, endCap: cap, dashCap: cap, lineJoin: if k.round_join { D2D1_LINE_JOIN_ROUND } else { D2D1_LINE_JOIN_MITER }, miterLimit: 4., dashStyle: if dash.is_empty() { D2D1_DASH_STYLE_SOLID } else { D2D1_DASH_STYLE_CUSTOM }, dashOffset: 0. };
                    let st = self.d2d.CreateStrokeStyle(&p, (!dash.is_empty()).then_some(&dash[..]))?;
                    t.DrawGeometry(&g, &b, k.width, &st);
                }
            }
            Ok(())
        }
    }

    pub fn icon(&self, name: &'static str, q: R, c: Color) {
        let mut all = self.icons.borrow_mut();
        if !all.contains_key(name) {
            let Some(i) = ICONS.find(&format!("id=\"i-{name}\"")) else { return };
            let d = svg::parse(&format!("<svg {}", ICONS[i..].split("</symbol>").next().unwrap_or("")));
            let Ok(g) = self.geometry(&d.shapes.iter().flat_map(|s| s.path.iter().copied()).collect::<Vec<_>>()) else { return };
            all.insert(name, (g, d.w));
        }
        let (g, w) = &all[name];
        self.scaled(q.x, q.y, q.w / w, |t| unsafe { t.FillGeometry(g, self.ink(c), None) });
    }
    fn scaled(&self, x: f32, y: f32, k: f32, f: impl FnOnce(&ID2D1RenderTarget)) {
        let t = self.t();
        unsafe {
            let mut old = Matrix3x2::identity();
            t.GetTransform(&mut old);
            t.SetTransform(&(Matrix3x2 { M11: k, M12: 0., M21: 0., M22: k, M31: x, M32: y } * old));
            f(&t);
            t.SetTransform(&old);
        }
    }

    // ---------- pictures ----------
    fn cached(&self, key: String, w: f32, h: f32, solid: bool, make: impl FnOnce(&ID2D1RenderTarget) -> Result<()>) -> Option<ID2D1Bitmap> {
        if let Some(a) = self.art.borrow_mut().get_mut(&key) { a.1 = self.frame; return Some(a.0.clone()); }
        let b = unsafe {
            let size = D2D_SIZE_F { width: w, height: h };
            // without transparency, text keeps the same smoothing as on the window
            let format = D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_IGNORE };
            let t = self.t().CreateCompatibleRenderTarget(Some(&size), None, solid.then_some(&format as *const _), D2D1_COMPATIBLE_RENDER_TARGET_OPTIONS_NONE).ok()?;
            t.BeginDraw();
            t.Clear(None);
            let made = make(&t.cast().ok()?);
            t.EndDraw(None, None).ok()?;
            made.ok()?;
            t.GetBitmap().ok()?
        };
        self.art.borrow_mut().insert(key, (b.clone(), self.frame));
        Some(b)
    }
    fn put(&self, b: &ID2D1Bitmap, q: R) { unsafe { self.t().DrawBitmap(b, Some(&q.d()), 1., D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None) } }

    /// Draws once into a bitmap and shows that from then on, for things that are slow to draw such as round corners over a picture.
    /// `key` must name all that changes the look, besides the box.
    /// `back`: the plain colour behind it, None when it is seen through.
    pub fn baked(&self, key: &str, q: R, back: Option<Color>, f: impl FnOnce(R)) {
        // whole pixels of the screen, so that the copy stays sharp
        let k = self.dpi();
        let (x, y) = ((q.x * k + 0.01).floor() / k, (q.y * k + 0.01).floor() / k);
        let b = r(x, y, ((q.x + q.w - x) * k - 0.01).ceil() / k, ((q.y + q.h - y) * k - 0.01).ceil() / k);
        let own = r(q.x - x, q.y - y, q.w, q.h);
        let made = self.cached(format!("{key}|{:.2}|{:.2}|{:.2}|{:.2}", own.x, own.y, q.w, q.h), b.w, b.h, back.is_some(), |t| {
            let screen = self.t.replace(Some(t.clone()));
            if let Some(c) = back { self.fill(r(0., 0., b.w, b.h), c); }
            f(own);
            self.t.replace(screen);
            Ok(())
        });
        if let Some(m) = made { self.put(&m, b); }
    }

    /// Forgets the copies whose name starts with `key`.
    pub fn unbake(&self, key: &str) { self.art.borrow_mut().retain(|k, _| !k.starts_with(key)); }

    /// An illustrated cover: a plain colour, a repeated tile as high as the box and the drawing in the middle.
    pub fn art_cover(&self, name: &str, drawing: &str, tile: &str, back: Color, q: R) {
        self.fill(q, back);
        self.clip(q);
        if let Some(b) = self.cached(format!("tile:{name}:{}", q.h), q.h, q.h, false, |t| self.fit(t, tile, q.h)) {
            let mut x = q.x + (q.w - q.h) / 2.;
            while x > q.x { x -= q.h; }
            while x < q.x + q.w { self.put(&b, r(x, q.y, q.h, q.h)); x += q.h; }
        }
        let h = q.h * 0.88;
        if let Some(b) = self.cached(format!("art:{name}:{h}"), h * 2., h, false, |t| self.fit(t, drawing, h)) { self.put(&b, r(q.x + q.w / 2. - h, q.y + q.h * 0.06, h * 2., h)); }
        self.unclip();
    }
    fn fit(&self, t: &ID2D1RenderTarget, svg: &str, h: f32) -> Result<()> {
        let d = svg::parse(svg);
        let k = h / d.h;
        unsafe { t.SetTransform(&Matrix3x2 { M11: k, M12: 0., M21: 0., M22: k, M31: 0., M32: 0. }); }
        self.draw(t, &d)
    }
    /// A repeated paper pattern, `shift` is how far the page is scrolled.
    pub fn tiles(&self, name: &str, svg: &str, (w, h): (f32, f32), q: R, shift: f32) {
        let Some(b) = self.cached(format!("pattern:{name}"), w, h, false, |t| self.fit(t, svg, h)) else { return };
        self.clip(q);
        let mut y = q.y - shift.rem_euclid(h);
        while y < q.y + q.h { let mut x = q.x; while x < q.x + q.w { self.put(&b, r(x, y, w, h)); x += w; } y += h; }
        self.unclip();
    }
    /// CSS `radial-gradient(rx% ry% at x% y%, color, transparent stop)`.
    pub fn glow(&self, q: R, rx: f32, ry: f32, x: f32, y: f32, c: Color, stop: f32) {
        unsafe {
            let t = self.t();
            let stops = [D2D1_GRADIENT_STOP { position: 0., color: d2c(c) }, D2D1_GRADIENT_STOP { position: stop, color: d2c([c[0], c[1], c[2], 0.]) }];
            let Ok(s) = t.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) else { return };
            let p = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES { center: v((q.x + q.w * x, q.y + q.h * y)), gradientOriginOffset: v((0., 0.)), radiusX: q.w * rx, radiusY: q.h * ry };
            if let Ok(b) = t.CreateRadialGradientBrush(&p, None, &s) { t.FillRectangle(&q.d(), &b); }
        }
    }
    fn open_picture(&self, file: &Path) -> Result<IWICBitmapFrameDecode> {
        unsafe { self.wic.CreateDecoderFromFilename(&HSTRING::from(file), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?.GetFrame(0) }
    }
    /// The points of a picture at the size `w` x `h`: red, green, blue, opacity, multiplied by it.
    pub fn points(&self, file: &Path, w: u32, h: u32) -> Option<Vec<u8>> {
        unsafe {
            let s = self.wic.CreateBitmapScaler().ok()?;
            s.Initialize(&self.open_picture(file).ok()?, w, h, WICBitmapInterpolationModeFant).ok()?;
            let c = self.wic.CreateFormatConverter().ok()?;
            c.Initialize(&s, &GUID_WICPixelFormat32bppPRGBA, WICBitmapDitherTypeNone, None, 0., WICBitmapPaletteTypeCustom).ok()?;
            let mut px = vec![0; (w * h * 4) as usize];
            c.CopyPixels(std::ptr::null(), w * 4, &mut px).ok()?;
            Some(px)
        }
    }
    /// Shows points (red, green, blue, opacity) with their corner at `x`, `y`.
    pub fn points_at(&self, px: &[u8], w: usize, h: usize, x: f32, y: f32) {
        let look = D2D1_BITMAP_PROPERTIES { pixelFormat: D2D1_PIXEL_FORMAT { format: windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_R8G8B8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 96., dpiY: 96. };
        let k = self.dpi();
        unsafe { if let Ok(b) = self.t().CreateBitmap(D2D_SIZE_U { width: w as u32, height: h as u32 }, Some(px.as_ptr() as _), w as u32 * 4, &look) { self.put(&b, r(x, y, w as f32 / k, h as f32 / k)); } }
    }
    pub fn picture_size(&self, file: &Path) -> Option<(f32, f32)> {
        let (mut w, mut h) = (0, 0);
        unsafe { self.open_picture(file).ok()?.GetSize(&mut w, &mut h).ok()?; }
        Some((w as f32, h as f32))
    }
    /// Decodes at the size it is shown, so a large photo costs no more memory than its place on screen.
    /// `cut`: the part of the picture that is needed, once it is `w` x `h`.
    fn decode(&self, f: &IWICBitmapSource, w: f32, h: f32, cut: Option<R>) -> Result<ID2D1Bitmap> {
        unsafe {
            let (mut nw, mut nh) = (0, 0);
            f.GetSize(&mut nw, &mut nh)?;
            let (w, h) = (((w * self.dpi()).round() as u32).clamp(1, nw), ((h * self.dpi()).round() as u32).clamp(1, nh));
            let s = self.wic.CreateBitmapScaler()?;
            s.Initialize(f, w, h, WICBitmapInterpolationModeFant)?;
            let mut s: IWICBitmapSource = s.cast()?;
            if let Some(q) = cut {
                let k = self.dpi();
                let (cw, ch) = (((q.w * k).round() as i32).clamp(1, w as i32), ((q.h * k).round() as i32).clamp(1, h as i32));
                let c = self.wic.CreateBitmapClipper()?;
                c.Initialize(&s, &WICRect { X: ((q.x * k).round() as i32).clamp(0, w as i32 - cw), Y: ((q.y * k).round() as i32).clamp(0, h as i32 - ch), Width: cw, Height: ch })?;
                s = c.cast()?;
            }
            let c = self.wic.CreateFormatConverter()?;
            c.Initialize(&s, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0., WICBitmapPaletteTypeCustom)?;
            self.t().CreateBitmapFromWicBitmap(&c, None)
        }
    }
    /// Fills the box like `background: x% y% / cover`.
    pub fn picture(&self, file: &Path, q: R, px: f32, py: f32) {
        // a strip of a large photo is all that a cover keeps
        let cut = !self.moving.get();
        let key = if cut { format!("{}|{}|{}|{px}|{py}", file.display(), q.w, q.h) } else { format!("{}|{}|{}", file.display(), q.w, q.h) };
        let hit = self.art.borrow_mut().get_mut(&key).map(|a| { a.1 = self.frame; a.0.clone() });
        let b = match hit {
            Some(b) => b,
            None => {
                let Some((nw, nh)) = self.picture_size(file) else { return };
                let k = (q.w / nw).max(q.h / nh);
                let (w, h) = (nw * k, nh * k);
                let part = (cut && k * self.dpi() <= 1.).then(|| r((w - q.w) * px, (h - q.h) * py, q.w, q.h));
                let Ok(b) = self.open_picture(file).and_then(|f| self.decode(&f.cast()?, w, h, part)) else { return };
                self.art.borrow_mut().insert(key, (b.clone(), self.frame));
                b
            }
        };
        let s = unsafe { b.GetPixelSize() };
        let k = (q.w / s.width as f32).max(q.h / s.height as f32);
        let (w, h) = (s.width as f32 * k, s.height as f32 * k);
        self.clip(q);
        self.put(&b, r(q.x + (q.w - w) * px, q.y + (q.h - h) * py, w, h));
        self.unclip();
    }
    pub fn embedded(&self, name: &str, png: &[u8], q: R) {
        let hit = self.art.borrow_mut().get_mut(name).map(|a| { a.1 = self.frame; a.0.clone() });
        let b = hit.or_else(|| unsafe {
            let s = self.wic.CreateStream().ok()?;
            s.InitializeFromMemory(png).ok()?;
            let f = self.wic.CreateDecoderFromStream(&s, std::ptr::null(), WICDecodeMetadataCacheOnDemand).ok()?.GetFrame(0).ok()?;
            let b = self.decode(&f.cast().ok()?, q.w, q.h, None).ok()?;
            self.art.borrow_mut().insert(name.into(), (b.clone(), self.frame));
            Some(b)
        });
        if let Some(b) = b { self.put(&b, q); }
    }

    // ---------- text ----------
    /// Names of the fonts on this computer.
    pub fn families(&self) -> Vec<String> {
        let mut out = vec![];
        unsafe {
            let mut set = None;
            if self.dw.GetSystemFontCollection(&mut set, false).is_err() { return out }
            let Some(set) = set else { return out };
            for i in 0..set.GetFontFamilyCount() {
                let Ok(names) = set.GetFontFamily(i).and_then(|f| f.GetFamilyNames()) else { continue };
                let (mut at, mut ok) = (0, Default::default());
                let _ = names.FindLocaleName(w!("en-us"), &mut at, &mut ok);
                if !ok.as_bool() { at = 0; }
                let mut u = [0u16; 128];
                if names.GetString(at, &mut u).is_ok() { out.push(String::from_utf16_lossy(&u[..u.iter().position(|c| *c == 0).unwrap_or(0)])); }
            }
        }
        out.sort_by_key(|n| n.to_lowercase());
        out
    }
    pub fn set_note_font(&mut self, family: &str) {
        self.note = (family != "TN Plex Arabic" && has_family(&self.system, family)).then(|| family.into());
        self.note_arabic = self.note.as_ref().is_some_and(|f| has_letter(&self.system, f, 0x0628));
        if self.plex.is_none() && !(self.note.is_some() && self.note_arabic) { self.plex = self.load_plex().ok(); }
        self.texts.borrow_mut().clear(); self.formats.borrow_mut().clear(); self.metrics.borrow_mut().clear();
    }
    fn load_plex(&self) -> Result<IDWriteFontCollection1> {
        unsafe {
            let f: IDWriteFactory5 = self.dw.cast()?;
            let loader = f.CreateInMemoryFontFileLoader()?;
            f.RegisterFontFileLoader(&loader)?;
            let set: IDWriteFontSetBuilder1 = f.CreateFontSetBuilder()?;
            for (_, _, data) in FONTS {
                // the owner says that the bytes stay valid, so they are read from the program file and not copied
                set.AddFontFile(&loader.CreateInMemoryFontFileReference(&f, data.as_ptr() as _, data.len() as u32, &f)?)?;
            }
            f.CreateFontCollectionFromFontSet(&set.CreateFontSet()?)
        }
    }
    fn family(&self, face: Face) -> (HSTRING, Option<IDWriteFontCollection>) {
        match face {
            Face::Ui => (self.ui.clone(), None),
            Face::Emoji => ("Segoe UI Emoji".into(), None),
            Face::Mono => (if has_family(&self.system, "Cascadia Code") { "Cascadia Code" } else { "Consolas" }.into(), None),
            Face::Note => match (&self.note, &self.plex) {
                (Some(f), _) => (f.clone(), None),
                (None, Some(p)) => ("TN Latin".into(), p.cast().ok()),
                (None, None) => (self.ui.clone(), None),
            },
        }
    }
    /// Ascent and content height for a size of 1.
    fn metric(&self, face: Face) -> (f32, f32) {
        *self.metrics.borrow_mut().entry(face).or_insert_with(|| unsafe {
            let (name, col) = self.family(face);
            let get = || -> Result<(f32, f32)> {
                let col = col.unwrap_or(self.system.clone());
                let (mut i, mut ok) = (0, Default::default());
                col.FindFamilyName(&name, &mut i, &mut ok)?;
                let f = col.GetFontFamily(i)?.GetFirstMatchingFont(DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL)?;
                let mut m = DWRITE_FONT_METRICS::default();
                f.GetMetrics(&mut m);
                let e = m.designUnitsPerEm as f32;
                Ok((m.ascent as f32 / e, (m.ascent + m.descent) as f32 / e))
            };
            get().unwrap_or((1.079, 1.33))
        })
    }
    /// Height of the text itself, without the extra space of a tall line.
    pub fn content(&self, face: Face, size: f32) -> f32 { self.metric(face).1 * size }

    /// Lines are `line` high, like CSS line-height; `line` 0 means the font's own height.
    pub fn layout(&self, s: &[u16], face: Face, size: f32, weight: u16, line: f32, w: f32, rtl: bool) -> Result<IDWriteTextLayout> {
        unsafe {
            let mut formats = self.formats.borrow_mut();
            let key = (face, (size * 8.) as u32, weight);
            if !formats.contains_key(&key) {
                let (name, col) = self.family(face);
                formats.insert(key, self.dw.CreateTextFormat(&name, col.as_ref(), DWRITE_FONT_WEIGHT(weight as i32), DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, w!("ar"))?);
            }
            let l = self.dw.CreateTextLayout(s, &formats[&key], w.max(1.), 1e6)?;
            l.SetReadingDirection(if rtl { DWRITE_READING_DIRECTION_RIGHT_TO_LEFT } else { DWRITE_READING_DIRECTION_LEFT_TO_RIGHT })?;
            let (a, c) = self.metric(face);
            let line = if line > 0. { line } else { c * size };
            l.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, line, (line - c * size) / 2. + a * size)?;
            // Arabic letters come from the next font of the same CSS list
            let arabic: Option<(HSTRING, Option<IDWriteFontCollection>)> = match face {
                Face::Ui => Some(("Segoe UI".into(), None)),
                Face::Note if !(self.note.is_some() && self.note_arabic) => self.plex.as_ref().map(|p| ("TN Arabic".into(), p.cast().ok())),
                _ => None,
            };
            if let Some((name, col)) = arabic {
                let mut i = 0;
                while i < s.len() {
                    if !is_arabic(s[i]) { i += 1; continue }
                    let from = i;
                    while i < s.len() && is_arabic(s[i]) { i += 1; }
                    let range = DWRITE_TEXT_RANGE { startPosition: from as u32, length: (i - from) as u32 };
                    if let Some(c) = &col { l.SetFontCollection(c, range)?; }
                    l.SetFontFamilyName(&name, range)?;
                }
            }
            Ok(l)
        }
    }
    /// A layout that is kept while it is in use, with its measure. `extra` tells apart what `f` sets.
    fn kept(&self, k: (&[u16], Face, f32, u16, f32, f32, bool, u8), f: impl FnOnce(&IDWriteTextLayout)) -> Option<(IDWriteTextLayout, (f32, f32))> {
        let (s, face, size, weight, line, w, rtl, extra) = k;
        let mut h = std::hash::DefaultHasher::new();
        (s, face, size.to_bits(), weight, line.to_bits(), w.to_bits(), rtl, extra).hash(&mut h);
        let mut all = self.texts.borrow_mut();
        if let Some(a) = all.get_mut(&h.finish()) { a.2 = self.frame; return Some((a.0.clone(), a.1)) }
        let l = self.layout(s, face, size, weight, line, w, rtl).ok()?;
        f(&l);
        let m = measure(&l);
        all.insert(h.finish(), (l.clone(), m, self.frame));
        Some((l, m))
    }
    /// A paragraph of interface text and its height.
    pub fn paragraph(&self, s: &[u16], size: f32, line: f32, w: f32, rtl: bool) -> Option<(IDWriteTextLayout, f32)> {
        self.kept((s, Face::Ui, size, 400, line, w, rtl, 8), |_| ()).map(|l| (l.0, l.1.1))
    }
    pub fn width(&self, s: &str, size: f32, weight: u16) -> f32 {
        let u: Vec<u16> = s.encode_utf16().collect();
        self.kept((&u, Face::Ui, size, weight, 0., 1e5, false, 9), |_| ()).map_or(0., |l| l.1.0)
    }
    /// One line of interface text in the middle of the box's height, cut with "…" when it does not fit.
    pub fn text(&self, s: &str, face: Face, size: f32, weight: u16, c: Color, q: R, align: Align) {
        let u: Vec<u16> = s.encode_utf16().collect();
        let rtl = crate::doc::direction(&u).unwrap_or(align == Align::Right);
        let Some((l, _)) = self.kept((&u, face, size, weight, 0., q.w, rtl, align as u8), |l| unsafe {
            let _ = l.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
            if let Ok(dots) = self.dw.CreateEllipsisTrimmingSign(l) { let _ = l.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() }, &dots); }
            let _ = l.SetTextAlignment(match (align, rtl) { (Align::Center, _) => DWRITE_TEXT_ALIGNMENT_CENTER, (Align::Left, false) | (Align::Right, true) => DWRITE_TEXT_ALIGNMENT_LEADING, _ => DWRITE_TEXT_ALIGNMENT_TRAILING });
        }) else { return };
        self.text_at(&l, q.x, q.y + (q.h - self.content(face, size)) / 2., c);
    }
    pub fn text_at(&self, l: &IDWriteTextLayout, x: f32, y: f32, c: Color) {
        unsafe { self.t().DrawTextLayout(v((x, y)), l, self.ink(c), D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT) }
    }
    pub fn emoji(&self, s: &str, size: f32, q: R) {
        let u: Vec<u16> = s.encode_utf16().collect();
        let Some((l, m)) = self.kept((&u, Face::Emoji, size, 400, 0., q.w.max(size * 3.), false, 7), |_| ()) else { return };
        let (x, y) = (q.x + (q.w - m.0) / 2., q.y + (q.h - self.content(Face::Emoji, size)) / 2.);
        if self.flat_emoji(s, size, x, y + self.metric(Face::Emoji).0 * size).is_none() { self.text_at(&l, x, y, [0., 0., 0., 1.]); }
    }
    /// The flat drawing of an emoji, as browsers show it; Direct2D alone picks the shaded one.
    /// None for joined emoji (families, flags), which need the full text layout.
    fn flat_emoji(&self, s: &str, size: f32, x: f32, y: f32) -> Option<()> {
        let mut it = s.chars().filter(|c| *c != '\u{fe0f}');
        let (c, None) = (it.next()? as u32, it.next()) else { return None };
        unsafe {
            let face = self.emoji_face.get_or_init(|| {
                let mut set = None;
                self.dw.GetSystemFontCollection(&mut set, false).ok()?;
                let (set, mut i, mut ok) = (set?, 0, Default::default());
                set.FindFamilyName(w!("Segoe UI Emoji"), &mut i, &mut ok).ok()?;
                set.GetFontFamily(i).ok()?.GetFirstMatchingFont(DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL).ok()?.CreateFontFace().ok()
            }).as_ref()?;
            let mut glyph = 0;
            face.GetGlyphIndices(&c, 1, &mut glyph).ok()?;
            if glyph == 0 { return None }
            let mut run = DWRITE_GLYPH_RUN { fontFace: std::mem::ManuallyDrop::new(Some(face.clone())), fontEmSize: size, glyphCount: 1, glyphIndices: &glyph, ..Default::default() };
            let layers = self.dw.cast::<IDWriteFactory2>().and_then(|f| f.TranslateColorGlyphRun(x, y, &run, None, DWRITE_MEASURING_MODE_NATURAL, None, 0));
            std::mem::ManuallyDrop::drop(&mut run.fontFace);
            let layers = layers.ok()?;
            while layers.MoveNext().ok()?.as_bool() {
                let l = &*layers.GetCurrentRun().ok()?;
                let k = l.runColor;
                let ink = self.ink(if l.paletteIndex == 0xffff { [0., 0., 0., 1.] } else { [k.r, k.g, k.b, k.a] });
                self.t().DrawGlyphRun(v((l.baselineOriginX, l.baselineOriginY)), &l.glyphRun, ink, DWRITE_MEASURING_MODE_NATURAL);
            }
        }
        Some(())
    }
}
/// The boxes around some letters of a layout drawn at `x`, `y`.
pub fn boxes(l: &IDWriteTextLayout, from: usize, len: usize, x: f32, y: f32) -> Vec<R> {
    let mut n = 0;
    unsafe {
        let _ = l.HitTestTextRange(from as u32, len as u32, x, y, None, &mut n);
        let mut m = vec![DWRITE_HIT_TEST_METRICS::default(); n as usize];
        if n == 0 || l.HitTestTextRange(from as u32, len as u32, x, y, Some(&mut m), &mut n).is_err() { return vec![] }
        m[..n as usize].iter().map(|q| r(q.left, q.top, q.width, q.height)).collect()
    }
}
pub fn measure(l: &IDWriteTextLayout) -> (f32, f32) {
    let mut m = DWRITE_TEXT_METRICS::default();
    unsafe { let _ = l.GetMetrics(&mut m); }
    (m.widthIncludingTrailingWhitespace, m.height)
}
fn v(p: (f32, f32)) -> Vector2 { Vector2 { X: p.0, Y: p.1 } }
fn has_family(c: &IDWriteFontCollection, name: &str) -> bool {
    let (mut i, mut ok) = (0, Default::default());
    unsafe { c.FindFamilyName(&HSTRING::from(name), &mut i, &mut ok).is_ok() && windows::core::BOOL::as_bool(ok) }
}
fn has_letter(c: &IDWriteFontCollection, name: &HSTRING, letter: u32) -> bool {
    let (mut i, mut ok) = (0, Default::default());
    unsafe {
        c.FindFamilyName(PCWSTR(name.as_ptr()), &mut i, &mut ok).is_ok()
            && c.GetFontFamily(i).and_then(|f| f.GetFirstMatchingFont(DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL)).and_then(|f| f.HasCharacter(letter)).is_ok_and(|b| b.as_bool())
    }
}

/// Turns any picture file that Windows can read into a PNG.
pub fn to_png(from: &Path, to: &Path) -> Result<()> {
    unsafe {
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let f = wic.CreateDecoderFromFilename(&HSTRING::from(from), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
        let (mut w, mut h) = (0, 0);
        f.GetSize(&mut w, &mut h)?;
        encode(&wic, to, w, h, |o| o.WriteSource(&f, std::ptr::null()))
    }
}
/// Writes a PNG of `w` x `h` points: red, green, blue, opacity, one byte each.
pub fn write_png(to: &Path, w: u32, h: u32, points: &[u8]) -> Result<()> {
    unsafe {
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let b = wic.CreateBitmapFromMemory(w, h, &GUID_WICPixelFormat32bppRGBA, w * 4, points)?;
        encode(&wic, to, w, h, |o| o.WriteSource(&b, std::ptr::null()))
    }
}
unsafe fn encode(wic: &IWICImagingFactory, to: &Path, w: u32, h: u32, f: impl FnOnce(&IWICBitmapFrameEncode) -> Result<()>) -> Result<()> {
    unsafe {
        let s = wic.CreateStream()?;
        s.InitializeFromFilename(&HSTRING::from(to), windows::Win32::Foundation::GENERIC_WRITE.0)?;
        let e = wic.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        e.Initialize(&s, WICBitmapEncoderNoCache)?;
        let (mut o, mut bag) = (None, None);
        e.CreateNewFrame(&mut o, &mut bag)?;
        let Some(o) = o else { return Err(windows::Win32::Foundation::E_FAIL.into()) };
        o.Initialize(bag.as_ref())?;
        o.SetSize(w, h)?;
        f(&o)?;
        o.Commit()?;
        e.Commit()
    }
}
