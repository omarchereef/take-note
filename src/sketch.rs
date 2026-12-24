//! The drawing pad: strokes and the picture they make. Points hold red, green, blue and opacity, already multiplied by it.

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tool { Pen, Marker, Eraser }
#[derive(Clone)]
pub struct Stroke { tool: Tool, color: [f32; 3], width: f32, points: Vec<(f32, f32)>,
    /// how hard the pen pressed at each point, 0.5 for a mouse
    hard: Vec<f32> }
/// A part of the picture: left, top, right, bottom.
pub type Area = (usize, usize, usize, usize);

pub struct Pad {
    pub w: usize, pub h: usize,
    /// the lines of the picture; one that holds nothing is empty
    rows: Vec<Vec<u8>>,
    /// the picture under the strokes, when an older drawing goes on
    ground: Vec<Vec<u8>>, strokes: Vec<Option<Stroke>>, undone: Vec<Option<Stroke>>,
    /// the stroke being drawn, and for each line it touches how much it covers each point and what was there before
    now: Option<(Stroke, Vec<Option<(Vec<u8>, Vec<u8>)>>)>,
}

fn join(a: Area, b: Area) -> Area { (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)) }

impl Pad {
    pub fn new(w: usize, h: usize, ground: Vec<u8>) -> Pad {
        let ground: Vec<Vec<u8>> = ground.chunks(w * 4).map(|l| if l.iter().all(|x| *x == 0) { vec![] } else { l.to_vec() }).collect();
        Pad { w, h, rows: if ground.is_empty() { vec![vec![]; h] } else { ground.clone() }, ground, strokes: vec![], undone: vec![], now: None }
    }
    /// The points of a part of the picture, line after line.
    pub fn part(&self, a: Area) -> Vec<u8> {
        let mut out = vec![0; (a.2 - a.0) * (a.3 - a.1) * 4];
        for (l, to) in self.rows[a.1..a.3].iter().zip(out.chunks_mut(((a.2 - a.0) * 4).max(1))) { if !l.is_empty() { to.copy_from_slice(&l[a.0 * 4..a.2 * 4]); } }
        out
    }
    /// The lines that hold something.
    pub fn used(&self) -> Area { let some = |l: &Vec<u8>| !l.is_empty(); match (self.rows.iter().position(some), self.rows.iter().rposition(some)) { (Some(a), Some(b)) => (0, a, self.w, b + 1), _ => (0, 0, 0, 0) } }
    pub fn all(&self) -> Area { (0, 0, self.w, self.h) }
    pub fn touched(&self) -> bool { !self.ground.is_empty() || !self.strokes.is_empty() }
    pub fn can(&self, redo: bool) -> bool { !(if redo { &self.undone } else { &self.strokes }).is_empty() }

    /// Starts a stroke. `width` in points of the picture.
    pub fn down(&mut self, tool: Tool, color: [f32; 3], width: f32, at: (f32, f32), hard: f32) -> Area {
        let s = Stroke { tool, color, width: match tool { Tool::Pen => width.max(1.), Tool::Marker => width * 4., Tool::Eraser => width * 3. }, points: vec![at], hard: vec![hard] };
        self.now = Some((s, vec![None; self.h]));
        self.line(at, at)
    }
    /// Goes on to `at`: a curve through the middles of the points, as smooth as the hand meant it.
    pub fn go(&mut self, at: (f32, f32), hard: f32) -> Area {
        let Some((s, ..)) = &mut self.now else { return (0, 0, 0, 0) };
        let n = s.points.len();
        let last = s.points[n - 1];
        if (last.0 - at.0).abs() + (last.1 - at.1).abs() < 0.5 { return (0, 0, 0, 0) }
        s.points.push(at); s.hard.push(hard);
        let mid = |a: (f32, f32), b: (f32, f32)| ((a.0 + b.0) / 2., (a.1 + b.1) / 2.);
        let (from, to) = (if n > 1 { mid(s.points[n - 2], last) } else { last }, mid(last, at));
        let long = (from.0 - to.0).abs() + (from.1 - to.1).abs();
        let steps = (long / 4.).ceil().clamp(1., 32.) as usize;
        let (mut area, mut p) = ((self.w, self.h, 0, 0), from);
        for i in 1..=steps {
            let t = i as f32 / steps as f32;
            let k = |a: f32, b: f32, c: f32| (1. - t) * (1. - t) * a + 2. * t * (1. - t) * b + t * t * c;
            let q = (k(from.0, last.0, to.0), k(from.1, last.1, to.1));
            area = join(area, self.line(p, q));
            p = q;
        }
        area
    }
    pub fn up(&mut self) -> Area {
        // the last half step to where the hand stopped
        let mut area = (0, 0, 0, 0);
        if let Some((s, ..)) = &self.now { let n = s.points.len(); if n > 1 { let (a, b) = (s.points[n - 2], s.points[n - 1]); area = self.line(((a.0 + b.0) / 2., (a.1 + b.1) / 2.), b); } }
        if let Some((s, ..)) = self.now.take() { self.strokes.push(Some(s)); self.undone.clear(); }
        area
    }
    /// Covers the points near the line from `a` to `b` and puts the stroke over what was there.
    fn line(&mut self, a: (f32, f32), b: (f32, f32)) -> Area {
        let Some((s, lines)) = &mut self.now else { return (0, 0, 0, 0) };
        let half = if s.tool == Tool::Pen { (s.width * (0.55 + s.hard.last().unwrap() * 0.9)).max(1.) } else { s.width } / 2.;
        let edge = |v: f32, most: usize| (v.max(0.) as usize).min(most);
        let area = (edge(a.0.min(b.0) - half - 1., self.w), edge(a.1.min(b.1) - half - 1., self.h), edge(a.0.max(b.0) + half + 2., self.w), edge(a.1.max(b.1) + half + 2., self.h));
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let long = dx * dx + dy * dy;
        for y in area.1..area.3 {
            let row = &mut self.rows[y];
            let (cover, before) = lines[y].get_or_insert_with(|| (vec![0; self.w], row.clone()));
            for x in area.0..area.2 {
            let (px, py) = (x as f32 + 0.5 - a.0, y as f32 + 0.5 - a.1);
            let t = if long > 0. { ((px * dx + py * dy) / long).clamp(0., 1.) } else { 0. };
            let far = ((px - t * dx).powi(2) + (py - t * dy).powi(2)).sqrt();
            let k = ((half + 0.5 - far).clamp(0., 1.) * 255.) as u8;
            if k <= cover[x] { continue }
            cover[x] = k;
            if row.is_empty() { if s.tool == Tool::Eraser { continue } row.resize(self.w * 4, 0); }
            let old: [f32; 4] = std::array::from_fn(|c| before.get(x * 4 + c).map_or(0., |b| *b as f32 / 255.));
            let new = blend(s.tool, s.color, k as f32 / 255., old);
            for c in 0..4 { row[x * 4 + c] = (new[c] * 255. + 0.5) as u8; }
        } }
        area
    }
    /// Empties the pad. It can be taken back like a stroke.
    pub fn clear(&mut self) { self.now = None; self.strokes.push(None); self.undone.clear(); self.rows.fill(vec![]); }
    pub fn undo(&mut self, redo: bool) {
        self.now = None;
        let Some(s) = (if redo { &mut self.undone } else { &mut self.strokes }).pop() else { return };
        (if redo { &mut self.strokes } else { &mut self.undone }).push(s);
        self.again();
    }
    /// Another size: what lies at the top left stays there.
    pub fn resize(&mut self, w: usize, h: usize) {
        if !self.ground.is_empty() {
            self.ground.resize(h, vec![]);
            for l in self.ground.iter_mut().filter(|l| !l.is_empty()) { l.resize(w * 4, 0); }
        }
        self.now = None;
        (self.w, self.h, self.rows) = (w, h, vec![vec![]; h]);
        self.again();
    }
    /// Draws every stroke again.
    fn again(&mut self) {
        if self.ground.is_empty() { self.rows.fill(vec![]) } else { self.rows.clone_from(&self.ground) }
        let all = std::mem::take(&mut self.strokes);
        let undone = std::mem::take(&mut self.undone);
        // what was cleared away need not be drawn
        let from = all.iter().rposition(Option::is_none).map_or(0, |i| { self.rows.fill(vec![]); i + 1 });
        for s in all[from..].iter().flatten() {
            self.down(s.tool, s.color, match s.tool { Tool::Pen => s.width, Tool::Marker => s.width / 4., Tool::Eraser => s.width / 3. }, s.points[0], s.hard[0]);
            for (p, k) in s.points.iter().zip(&s.hard).skip(1) { self.go(*p, *k); }
            self.up();
        }
        (self.strokes, self.undone) = (all, undone);
    }
    /// The drawn part with a margin of `pad` points: width, height, points for a PNG. None when nothing is drawn.
    /// `back`: 0 seen through, 1 white, 2 squared paper with lines every `step` points.
    pub fn picture(&self, pad: usize, back: u8, step: f32) -> Option<(usize, usize, Vec<u8>)> {
        let (mut x0, mut y0, mut x1, mut y1) = (self.w, self.h, 0, 0);
        for (y, l) in self.rows.iter().enumerate() { for x in 0..l.len() / 4 { if l[x * 4 + 3] > 8 { x0 = x0.min(x); x1 = x1.max(x + 1); y0 = y0.min(y); y1 = y1.max(y + 1); } } }
        if x1 == 0 { return None }
        (x0, y0, x1, y1) = (x0.saturating_sub(pad), y0.saturating_sub(pad), (x1 + pad).min(self.w), (y1 + pad).min(self.h));
        let mut out = Vec::with_capacity((x1 - x0) * (y1 - y0) * 4);
        let thick = (step / 24.).max(1.);
        for y in y0..y1 { for x in x0..x1 {
            let p = self.rows[y].get(x * 4..x * 4 + 4).unwrap_or(&[0; 4]);
            let a = p[3] as f32 / 255.;
            let paper = match back { 0 => None, 2 if x as f32 % step < thick || y as f32 % step < thick => Some([230., 233., 239.]), _ => Some([255.; 3]) };
            match paper {
                Some(k) => { for c in 0..3 { out.push((p[c] as f32 + k[c] * (1. - a) + 0.5).min(255.) as u8); } out.push(255); }
                None => { for c in 0..3 { out.push(if a > 0. { (p[c] as f32 / a + 0.5).min(255.) as u8 } else { 0 }); } out.push(p[3]); }
            }
        } }
        Some((x1 - x0, y1 - y0, out))
    }
}
/// One point: the stroke covers `k` of it.
fn blend(tool: Tool, color: [f32; 3], k: f32, old: [f32; 4]) -> [f32; 4] {
    let b = old[3];
    match tool {
        Tool::Eraser => old.map(|v| v * (1. - k)),
        Tool::Pen => std::array::from_fn(|c| if c < 3 { color[c] * k + old[c] * (1. - k) } else { k + b * (1. - k) }),
        // darkens what lies below, like a real marker
        Tool::Marker => { let k = k * 0.35; std::array::from_fn(|c| if c < 3 { k * (1. - b) * color[c] + k * color[c] * old[c] + (1. - k) * old[c] } else { k + b * (1. - k) }) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn at(p: &Pad, x: usize, y: usize) -> [u8; 4] { p.part((x, y, x + 1, y + 1)).try_into().unwrap() }

    #[test]
    fn draws_erases_and_takes_back() {
        let mut p = Pad::new(100, 60, vec![]);
        assert!(p.picture(4, 0, 24.).is_none());
        p.down(Tool::Pen, [1., 0., 0.], 6., (10., 30.), 0.5);
        for x in 11..80 { p.go((x as f32, 30.), 0.5); }
        p.up();
        assert_eq!((at(&p, 40, 30), at(&p, 40, 40), at(&p, 78, 30)[3]), ([255, 0, 0, 255], [0; 4], 255));
        let one = p.part(p.all());
        p.down(Tool::Marker, [1., 1., 0.], 4., (40., 10.), 0.5);
        p.go((40., 50.), 0.5);
        p.up();
        // yellow over red stays red, over nothing it is a thin yellow
        assert_eq!(at(&p, 40, 30), [255, 0, 0, 255]);
        assert!((85..=93).contains(&at(&p, 40, 18)[3]));
        p.down(Tool::Eraser, [0.; 3], 10., (40., 30.), 0.5);
        p.up();
        assert_eq!(at(&p, 40, 30)[3], 0);
        let three = p.part(p.all());
        p.undo(false); p.undo(false);
        assert_eq!(p.part(p.all()), one);
        p.undo(true); p.undo(true);
        assert_eq!(p.part(p.all()), three);
        p.clear();
        assert!(p.part(p.all()).iter().all(|x| *x == 0));
        p.undo(false);
        assert_eq!(p.part(p.all()), three);
        while p.can(false) { p.undo(false); }
        assert!(p.part(p.all()).iter().all(|x| *x == 0));
    }
    #[test]
    fn picture_is_cut_to_the_drawing() {
        let mut p = Pad::new(200, 200, vec![]);
        p.down(Tool::Pen, [0.; 3], 10., (100., 100.), 0.5);
        p.up();
        let (w, h, px) = p.picture(16, 1, 24.).unwrap();
        assert!((40..46).contains(&w) && w == h && px.len() == w * h * 4);
        assert_eq!((&px[..4], &px[(h / 2 * w + w / 2) * 4..][..4]), (&[255u8, 255, 255, 255][..], &[0u8, 0, 0, 255][..]));
        // an older drawing goes on
        let q = Pad::new(200, 200, p.part(p.all()));
        assert!(q.touched() && q.picture(0, 0, 24.).unwrap().2[3] < 255);
    }
}
