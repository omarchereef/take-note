//! Movement: the same transitions as the CSS of the web interface, and smooth scrolling.
use std::{cell::{Cell, RefCell}, collections::HashMap, time::Instant};

struct Step { from: f32, to: f32, at: Instant, ms: f32 }
#[derive(Default)]
pub struct Motion {
    steps: RefCell<HashMap<String, Step>>,
    /// Something still moves: another frame is needed.
    pub busy: Cell<bool>,
    /// Off when Windows is told to show no animations.
    pub off: bool,
}
impl Motion {
    pub fn new(on: bool) -> Motion { Motion { off: !on, ..Default::default() } }
    /// The value on its way to `to`, like a CSS transition of `ms`. A key never seen before rests at 0.
    pub fn ease(&self, key: &str, to: f32, ms: f32) -> f32 {
        if self.off { return to }
        let mut all = self.steps.borrow_mut();
        let Some(s) = all.get_mut(key) else {
            if to == 0. { return 0. }
            all.insert(key.into(), Step { from: 0., to, at: Instant::now(), ms });
            self.busy.set(true);
            return 0.;
        };
        let now = s.now();
        if s.to != to { *s = Step { from: now, to, at: Instant::now(), ms }; }
        if s.done() { if to == 0. { all.remove(key); } return to }
        self.busy.set(true);
        now
    }
}
impl Step {
    fn part(&self) -> f32 { self.at.elapsed().as_secs_f32() * 1000. / self.ms }
    fn done(&self) -> bool { self.part() >= 1. }
    fn now(&self) -> f32 { self.from + (self.to - self.from) * curve(self.part()) }
}
/// CSS `ease`: cubic-bezier(.25, .1, .25, 1).
fn curve(x: f32) -> f32 {
    if x <= 0. { return 0. }
    if x >= 1. { return 1. }
    let at = |t: f32, a: f32, b: f32| { let u = 1. - t; 3. * u * u * t * a + 3. * u * t * t * b + t * t * t };
    let (mut lo, mut hi) = (0f32, 1f32);
    for _ in 0..14 { let t = (lo + hi) / 2.; if at(t, 0.25, 0.25) < x { lo = t } else { hi = t } }
    at((lo + hi) / 2., 0.1, 1.)
}

/// A wheel step does not jump: the page glides to `to`.
#[derive(Clone, Copy)]
pub struct Glide { pub to: f32, last: Instant }
impl Glide {
    pub fn new(to: f32) -> Glide { Glide { to, last: Instant::now() } }
    /// The next position after `y`, None once arrived.
    pub fn step(&mut self, y: f32) -> Option<f32> {
        let dt = self.last.elapsed().as_secs_f32().clamp(0.004, 0.05);
        self.last = Instant::now();
        let next = y + (self.to - y) * (1. - (-dt / 0.045).exp());
        ((self.to - next).abs() > 0.5).then_some(next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{thread::sleep, time::Duration};
    #[test]
    fn curve_like_css() {
        assert_eq!((curve(0.), curve(1.)), (0., 1.));
        assert!((curve(0.5) - 0.8024).abs() < 0.002, "{}", curve(0.5));
    }
    #[test]
    fn goes_and_comes_back() {
        let m = Motion::default();
        assert_eq!(m.ease("a", 0., 20.), 0.);
        assert!(!m.busy.get() && m.steps.borrow().is_empty());
        assert_eq!(m.ease("a", 1., 20.), 0.);
        assert!(m.busy.get());
        sleep(Duration::from_millis(25));
        assert_eq!(m.ease("a", 1., 20.), 1.);
        assert!(m.ease("a", 0., 20.) > 0.9);
        sleep(Duration::from_millis(25));
        assert_eq!(m.ease("a", 0., 20.), 0.);
        assert!(m.steps.borrow().is_empty());
    }
    #[test]
    fn glide_arrives() {
        let (mut g, mut y, mut n) = (Glide::new(100.), 0., 0);
        while let Some(next) = g.step(y) { assert!(next > y); y = next; n += 1; assert!(n < 200); }
        assert!(y > 95.);
    }
}
