//! Reads the small SVG drawings of TakeNote (covers, icons, paper patterns) into plain curves.

pub type P = (f32, f32);
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Seg { M(P), L(P), C(P, P, P), Z }
#[derive(Clone, Debug)]
pub struct Stroke { pub color: [f32; 4], pub width: f32, pub round_cap: bool, pub round_join: bool, pub dash: Vec<f32> }
#[derive(Clone, Debug)]
pub struct Shape { pub path: Vec<Seg>, pub fill: Option<[f32; 4]>, pub stroke: Option<Stroke> }
pub struct Drawing { pub shapes: Vec<Shape>, pub w: f32, pub h: f32 }

type M = [f32; 6];
fn mul(a: M, b: M) -> M {
    [a[0] * b[0] + a[2] * b[1], a[1] * b[0] + a[3] * b[1], a[0] * b[2] + a[2] * b[3], a[1] * b[2] + a[3] * b[3], a[0] * b[4] + a[2] * b[5] + a[4], a[1] * b[4] + a[3] * b[5] + a[5]]
}
fn at(m: &M, p: P) -> P { (m[0] * p.0 + m[2] * p.1 + m[4], m[1] * p.0 + m[3] * p.1 + m[5]) }

#[derive(Clone)]
struct State { m: M, fill: String, stroke: String, width: f32, opacity: f32, fill_opacity: f32, stroke_opacity: f32, cap: bool, join: bool, dash: Vec<f32> }

fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let mut from = 0;
    while let Some(i) = tag[from..].find(name) {
        let (a, b) = (from + i, from + i + name.len());
        let rest = &tag[b..];
        if tag[..a].ends_with([' ', '\n']) && (rest.starts_with("=\"") || rest.starts_with("='")) {
            let q = rest.as_bytes()[1] as char;
            return rest[2..].split(q).next();
        }
        from = b;
    }
    None
}
fn numbers(s: &str) -> Vec<f32> {
    let (mut out, b, mut i) = (vec![], s.as_bytes(), 0);
    while i < b.len() {
        let from = i;
        if matches!(b[i], b'-' | b'+') { i += 1; }
        let mut dot = false;
        while i < b.len() && (b[i].is_ascii_digit() || (b[i] == b'.' && !dot)) { dot |= b[i] == b'.'; i += 1; }
        if i < b.len() && b[i] == b'e' && i > from { i += 1; if matches!(b[i], b'-' | b'+') { i += 1; } while i < b.len() && b[i].is_ascii_digit() { i += 1; } }
        match s[from..i].parse() { Ok(n) => out.push(n), Err(_) => i = from + 1 }
    }
    out
}
/// `#rgb`, `#rrggbb`, `rgb()`, `rgba()` and a few names.
pub fn color(s: &str) -> Option<[f32; 4]> {
    let s = s.trim();
    if let Some(h) = s.strip_prefix('#') {
        let h = if h.len() == 3 { h.chars().flat_map(|c| [c, c]).collect() } else { h.to_string() };
        let n = u32::from_str_radix(h.get(..6)?, 16).ok()?;
        return Some([(n >> 16) as f32 / 255., (n >> 8 & 255) as f32 / 255., (n & 255) as f32 / 255., 1.]);
    }
    if s.starts_with("rgb") {
        let n = numbers(s);
        return (n.len() >= 3).then(|| [n[0] / 255., n[1] / 255., n[2] / 255., n.get(3).copied().unwrap_or(1.)]);
    }
    match s { "white" => Some([1.; 4]), "black" | "currentColor" => Some([0., 0., 0., 1.]), "red" => Some([1., 0., 0., 1.]), _ => None }
}
fn transform(s: &str) -> M {
    let mut m = [1., 0., 0., 1., 0., 0.];
    for part in s.split(')').filter(|p| p.contains('(')) {
        let (name, args) = part.split_once('(').unwrap();
        let n = numbers(args);
        let g = |i: usize| n.get(i).copied().unwrap_or(0.);
        let t = match name.trim().trim_start_matches(',') {
            "translate" => [1., 0., 0., 1., g(0), g(1)],
            "scale" => [g(0), 0., 0., n.get(1).copied().unwrap_or(g(0)), 0., 0.],
            "rotate" => {
                let (s, c) = g(0).to_radians().sin_cos();
                let (x, y) = (g(1), g(2));
                [c, s, -s, c, x - c * x + s * y, y - s * x - c * y]
            }
            "matrix" if n.len() == 6 => [n[0], n[1], n[2], n[3], n[4], n[5]],
            _ => continue,
        };
        m = mul(m, t);
    }
    m
}

const K: f32 = 0.5522848;
pub fn ellipse(cx: f32, cy: f32, rx: f32, ry: f32) -> Vec<Seg> {
    let (kx, ky) = (rx * K, ry * K);
    vec![
        Seg::M((cx + rx, cy)),
        Seg::C((cx + rx, cy + ky), (cx + kx, cy + ry), (cx, cy + ry)), Seg::C((cx - kx, cy + ry), (cx - rx, cy + ky), (cx - rx, cy)),
        Seg::C((cx - rx, cy - ky), (cx - kx, cy - ry), (cx, cy - ry)), Seg::C((cx + kx, cy - ry), (cx + rx, cy - ky), (cx + rx, cy)), Seg::Z,
    ]
}
/// Corners in the order top-left, top-right, bottom-right, bottom-left.
pub fn rounded(x: f32, y: f32, w: f32, h: f32, r: [f32; 4]) -> Vec<Seg> {
    let k = 1. - K;
    let (x2, y2) = (x + w, y + h);
    vec![
        Seg::M((x + r[0], y)), Seg::L((x2 - r[1], y)), Seg::C((x2 - r[1] * k, y), (x2, y + r[1] * k), (x2, y + r[1])),
        Seg::L((x2, y2 - r[2])), Seg::C((x2, y2 - r[2] * k), (x2 - r[2] * k, y2), (x2 - r[2], y2)),
        Seg::L((x + r[3], y2)), Seg::C((x + r[3] * k, y2), (x, y2 - r[3] * k), (x, y2 - r[3])),
        Seg::L((x, y + r[0])), Seg::C((x, y + r[0] * k), (x + r[0] * k, y), (x + r[0], y)), Seg::Z,
    ]
}

/// An SVG arc as curves (SVG 1.1, appendix F.6).
fn arc(out: &mut Vec<Seg>, a: P, mut rx: f32, mut ry: f32, rot: f32, large: bool, sweep: bool, b: P) {
    if rx == 0. || ry == 0. || a == b { return out.push(Seg::L(b)); }
    (rx, ry) = (rx.abs(), ry.abs());
    let (s, c) = rot.to_radians().sin_cos();
    let (dx, dy) = ((a.0 - b.0) / 2., (a.1 - b.1) / 2.);
    let (x, y) = (c * dx + s * dy, -s * dx + c * dy);
    let l = (x / rx).powi(2) + (y / ry).powi(2);
    if l > 1. { rx *= l.sqrt(); ry *= l.sqrt(); }
    let d = (rx * y).powi(2) + (ry * x).powi(2);
    let q = (((rx * ry).powi(2) - d) / d).max(0.).sqrt() * if large == sweep { -1. } else { 1. };
    let (cx1, cy1) = (q * rx * y / ry, -q * ry * x / rx);
    let (cx, cy) = (c * cx1 - s * cy1 + (a.0 + b.0) / 2., s * cx1 + c * cy1 + (a.1 + b.1) / 2.);
    let t0 = ((y - cy1) / ry).atan2((x - cx1) / rx);
    let mut dt = ((-y - cy1) / ry).atan2((-x - cx1) / rx) - t0;
    let full = std::f32::consts::TAU;
    if sweep && dt < 0. { dt += full } else if !sweep && dt > 0. { dt -= full }
    let n = (dt.abs() / (full / 4.) - 1e-3).ceil().max(1.);
    let (step, k) = (dt / n, 4. / 3. * (dt / n / 4.).tan());
    let pt = |u: f32, v: f32| (cx + c * rx * u - s * ry * v, cy + s * rx * u + c * ry * v);
    for i in 0..n as i32 {
        let (s1, c1) = (t0 + step * i as f32).sin_cos();
        let (s2, c2) = (t0 + step * (i + 1) as f32).sin_cos();
        let end = if i + 1 == n as i32 { b } else { pt(c2, s2) };
        out.push(Seg::C(pt(c1 - k * s1, s1 + k * c1), pt(c2 + k * s2, s2 - k * c2), end));
    }
}

pub fn path(d: &str) -> Vec<Seg> {
    let b = d.as_bytes();
    let mut i = 0;
    let mut out = vec![];
    let (mut cur, mut start, mut ctrl, mut last): (P, P, Option<P>, u8) = ((0., 0.), (0., 0.), None, 0);
    // arc flags may be written without separators: "a1 1 0 01.5.5"
    let skip = |i: &mut usize| while *i < b.len() && matches!(b[*i], b' ' | b',' | b'\n' | b'\t') { *i += 1; };
    let num = |i: &mut usize| -> f32 {
        skip(i);
        let from = *i;
        if *i < b.len() && matches!(b[*i], b'-' | b'+') { *i += 1; }
        let mut dot = false;
        while *i < b.len() && (b[*i].is_ascii_digit() || (b[*i] == b'.' && !dot)) { dot |= b[*i] == b'.'; *i += 1; }
        if *i + 1 < b.len() && b[*i] == b'e' { *i += 2; while *i < b.len() && b[*i].is_ascii_digit() { *i += 1; } }
        if *i == from { *i += 1; }
        d.get(from..*i).and_then(|s| s.parse().ok()).unwrap_or(0.)
    };
    let mut cmd = 0u8;
    loop {
        skip(&mut i);
        if i >= b.len() { break }
        if b[i].is_ascii_alphabetic() { cmd = b[i]; i += 1; } else if cmd == b'M' { cmd = b'L' } else if cmd == b'm' { cmd = b'l' }
        let rel = cmd.is_ascii_lowercase();
        let o = if rel { cur } else { (0., 0.) };
        let pt = |i: &mut usize| { let x = num(i); let y = num(i); (o.0 + x, o.1 + y) };
        let mut next = None;
        match cmd.to_ascii_uppercase() {
            b'M' => { cur = pt(&mut i); start = cur; out.push(Seg::M(cur)); }
            b'L' => { cur = pt(&mut i); out.push(Seg::L(cur)); }
            b'H' => { cur.0 = o.0 + num(&mut i); out.push(Seg::L(cur)); }
            b'V' => { cur.1 = o.1 + num(&mut i); out.push(Seg::L(cur)); }
            c @ (b'C' | b'S') => {
                let c1 = if c == b'C' { pt(&mut i) } else { ctrl.filter(|_| matches!(last, b'C' | b'S')).map_or(cur, |k| (2. * cur.0 - k.0, 2. * cur.1 - k.1)) };
                let (c2, e) = (pt(&mut i), pt(&mut i));
                out.push(Seg::C(c1, c2, e)); next = Some(c2); cur = e;
            }
            c @ (b'Q' | b'T') => {
                let q = if c == b'Q' { pt(&mut i) } else { ctrl.filter(|_| matches!(last, b'Q' | b'T')).map_or(cur, |k| (2. * cur.0 - k.0, 2. * cur.1 - k.1)) };
                let e = pt(&mut i);
                let mix = |a: P| (a.0 + (q.0 - a.0) * 2. / 3., a.1 + (q.1 - a.1) * 2. / 3.);
                out.push(Seg::C(mix(cur), mix(e), e)); next = Some(q); cur = e;
            }
            b'A' => {
                let (rx, ry, rot) = (num(&mut i), num(&mut i), num(&mut i));
                let flag = |i: &mut usize| { skip(i); *i += 1; b.get(*i - 1) == Some(&b'1') };
                let (large, sweep) = (flag(&mut i), flag(&mut i));
                let e = pt(&mut i);
                arc(&mut out, cur, rx, ry, rot, large, sweep, e); cur = e;
            }
            b'Z' => { out.push(Seg::Z); cur = start; }
            _ => break,
        }
        ctrl = next; last = cmd.to_ascii_uppercase();
    }
    out
}

pub fn parse(svg: &str) -> Drawing {
    let mut stack = vec![State { m: [1., 0., 0., 1., 0., 0.], fill: "black".into(), stroke: "none".into(), width: 1., opacity: 1., fill_opacity: 1., stroke_opacity: 1., cap: false, join: false, dash: vec![] }];
    let mut d = Drawing { shapes: vec![], w: 20., h: 20. };
    for part in svg.split('<').skip(1) {
        let Some(tag) = part.split('>').next() else { continue };
        let name = tag.split([' ', '/']).next().unwrap_or("");
        if tag.starts_with("/g") { stack.pop(); continue }
        if let Some(v) = attr(tag, "viewBox") { let n = numbers(v); if n.len() == 4 { (d.w, d.h) = (n[2], n[3]); } }
        let mut s = stack.last().unwrap().clone();
        let n = |a: &str| attr(tag, a).and_then(|v| v.parse::<f32>().ok());
        if let Some(t) = attr(tag, "transform") { s.m = mul(s.m, transform(t)); }
        if let Some(v) = attr(tag, "fill") { s.fill = v.into(); }
        if let Some(v) = attr(tag, "stroke") { s.stroke = v.into(); }
        if let Some(v) = n("stroke-width") { s.width = v; }
        if let Some(v) = n("opacity") { s.opacity *= v; }
        if let Some(v) = n("fill-opacity") { s.fill_opacity = v; }
        if let Some(v) = n("stroke-opacity") { s.stroke_opacity = v; }
        if let Some(v) = attr(tag, "stroke-linecap") { s.cap = v == "round"; }
        if let Some(v) = attr(tag, "stroke-linejoin") { s.join = v == "round"; }
        if let Some(v) = attr(tag, "stroke-dasharray") { s.dash = numbers(v); }
        let z = |a: &str| n(a).unwrap_or(0.);
        let p = match name {
            "g" if !tag.ends_with('/') => { stack.push(s); continue }
            "path" => path(attr(tag, "d").unwrap_or("")),
            "circle" => ellipse(z("cx"), z("cy"), z("r"), z("r")),
            "ellipse" => ellipse(z("cx"), z("cy"), z("rx"), z("ry")),
            "rect" => { let r = n("rx").or(n("ry")).unwrap_or(0.).min(z("width") / 2.).min(z("height") / 2.); rounded(z("x"), z("y"), z("width"), z("height"), [r; 4]) }
            _ => continue,
        };
        let m = &s.m;
        let path = p.iter().map(|g| match *g { Seg::M(a) => Seg::M(at(m, a)), Seg::L(a) => Seg::L(at(m, a)), Seg::C(a, b, c) => Seg::C(at(m, a), at(m, b), at(m, c)), Seg::Z => Seg::Z }).collect();
        let ink = |c: &str, o: f32| color(c).map(|[r, g, b, a]| [r, g, b, a * o * s.opacity]);
        let zoom = (m[0] * m[3] - m[1] * m[2]).abs().sqrt();
        d.shapes.push(Shape {
            path, fill: ink(&s.fill, s.fill_opacity),
            stroke: ink(&s.stroke, s.stroke_opacity).map(|color| Stroke { color, width: s.width * zoom, round_cap: s.cap, round_join: s.join, dash: s.dash.clone() }),
        });
    }
    d
}

#[cfg(test)]
mod tests {
    use super::*;
    fn bounds(p: &[Seg]) -> (f32, f32, f32, f32) {
        let mut b = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for q in p.iter().filter_map(|s| match s { Seg::M(a) | Seg::L(a) | Seg::C(_, _, a) => Some(a), Seg::Z => None }) { b = (b.0.min(q.0), b.1.min(q.1), b.2.max(q.0), b.3.max(q.1)); }
        b
    }
    #[test]
    fn paths() {
        assert_eq!(path("M1 2h3v4l-1-1z"), [Seg::M((1., 2.)), Seg::L((4., 2.)), Seg::L((4., 6.)), Seg::L((3., 5.)), Seg::Z]);
        // flags glued to the next number, half circle of radius .5
        let p = path("M17 9.5a.5.5 0 010 1");
        assert!(matches!(p.last(), Some(Seg::C(_, _, (17., 10.5)))));
        assert_eq!(path("m.5.5 1 1"), [Seg::M((0.5, 0.5)), Seg::L((1.5, 1.5))]);
    }
    #[test]
    fn every_cover_and_icon_stays_in_its_box() {
        for f in std::fs::read_dir("../renderer/covers").unwrap().flatten() {
            let d = parse(&std::fs::read_to_string(f.path()).unwrap());
            assert!(d.shapes.len() > 3 && d.w >= 240., "{:?}", f.path());
            for s in &d.shapes { let b = bounds(&s.path); assert!(b.0 > -60. && b.1 > -60. && b.2 < d.w + 60. && b.3 < d.h + 60., "{:?} {b:?}", f.path()); }
        }
        let icons = std::fs::read_to_string("../renderer/icons.js").unwrap();
        for sym in icons.split("<symbol ").skip(1) {
            let d = parse(&format!("<svg {sym}"));
            for s in &d.shapes { let b = bounds(&s.path); assert!(b.0 >= -0.1 && b.1 >= -0.1 && b.2 <= d.w + 0.1 && b.3 <= d.h + 0.1, "{} {b:?}", &sym[..30]); }
        }
    }
}
