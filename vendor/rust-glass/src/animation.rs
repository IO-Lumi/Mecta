//! Springs. Everything that moves in the framework runs on a spring, so a
//! motion can be interrupted or retargeted at any time without a jump.
//!
//! Most code animates through [`Context::animate`](crate::Context::animate),
//! which stores the spring for you. Use [`Spring`] directly when you keep the
//! state yourself.

use std::cell::Cell;

use crate::geometry::{Rect, Vec2, vec2};

/// Precision for positions and sizes in points: under three hundredths of a
/// pixel at any scale.
pub(crate) const POINTS: f32 = 0.01;

thread_local! {
    /// Set for each frame from `Theme::reduce_motion`. When true, springs snap
    /// straight to their target so the UI has no motion.
    static REDUCE_MOTION: Cell<bool> = const { Cell::new(false) };
}

/// Enables or disables instant spring snapping for the current thread.
pub(crate) fn set_reduce_motion(on: bool) {
    REDUCE_MOTION.with(|flag| flag.set(on));
}

fn reduce_motion() -> bool {
    REDUCE_MOTION.with(Cell::get)
}

/// How a spring moves, in the SwiftUI convention.
///
/// `response` is the period of the undamped spring in seconds: smaller is
/// faster. `damping` is the damping ratio: 1 arrives without overshoot, lower
/// values bounce.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tuning {
    /// Period of the undamped spring, in seconds.
    pub response: f32,
    /// Damping ratio. 1 is critically damped.
    pub damping: f32,
}

impl Tuning {
    /// Creates a tuning from a response in seconds and a damping ratio.
    pub const fn new(response: f32, damping: f32) -> Self {
        Self { response, damping }
    }
    /// Fast and without overshoot. For color and opacity.
    pub const SNAP: Tuning = Tuning::new(0.22, 1.0);
    /// The default for position and size.
    pub const SMOOTH: Tuning = Tuning::new(0.38, 0.86);
    /// Lifts, presses and stretches.
    pub const PRESS: Tuning = Tuning::new(0.36, 0.62);
    /// A clear wobble, for menus and drops.
    pub const BOUNCY: Tuning = Tuning::new(0.48, 0.68);
}

/// Parameters in physical units. A spring follows
/// `mass * x'' + damping * x' + stiffness * (x-target) = 0`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Physics {
    /// Force per unit displacement.
    pub stiffness: f32,
    /// Viscous damping coefficient.
    pub damping: f32,
    /// Inertial mass.
    pub mass: f32,
}

impl Physics {
    /// Recover physical coefficients without changing the original response.
    pub fn from_tuning(tuning: Tuning, mass: f32) -> Self {
        let w = std::f32::consts::TAU / tuning.response.max(0.01);
        let mass = mass.max(0.001);
        Self { stiffness: w * w * mass, damping: 2. * mass * w * tuning.damping, mass }
    }

    /// Convert to a tuning, preserving overdamped springs.
    pub fn tuning(self) -> Tuning {
        let mass = self.mass.max(0.001);
        let w = (self.stiffness.max(0.001) / mass).sqrt();
        Tuning::new(std::f32::consts::TAU / w, self.damping.max(0.) / (2. * mass * w))
    }
}

/// Smooth, clamped values between sorted keyframes. Time uses the caller's
/// units, so a curve can equally describe seconds or normalized progress.
pub fn keyframes(keys: &[(f32, f32)], time: f32) -> f32 {
    let Some(&(first, value)) = keys.first() else {
        return 0.;
    };
    if time <= first {
        return value;
    }
    for p in keys.windows(2) {
        let [(t0, x0), (t1, x1)] = [p[0], p[1]];
        if time <= t1 && t1 > t0 {
            let t = (time - t0) / (t1 - t0);
            return x0 + (x1 - x0) * t * t * (3. - 2. * t);
        }
    }
    keys[keys.len() - 1].1
}

/// An independent visual timeline. Input, clipboard, networking and the
/// monotonic app clock are never delayed by inspection or frame stepping.
#[derive(Clone, Copy, Debug)]
pub struct Timeline {
    /// Seconds along the visual timeline.
    pub time: f64,
    rate: f32,
    step: f32,
}

impl Default for Timeline {
    fn default() -> Self {
        Self { time: 0., rate: 1., step: 0. }
    }
}

impl Timeline {
    /// Current multiplier, or zero when paused.
    pub fn rate(&self) -> f32 {
        self.rate
    }
    /// Set a safe speed for visual inspection. Zero pauses playback.
    pub fn set_rate(&mut self, rate: f32) {
        self.rate = if rate.is_finite() { rate.clamp(0., 4.) } else { 1. };
        self.step = 0.;
    }
    /// Pause and advance exactly one frame on the next distinct host tick.
    pub fn step_once(&mut self, hz: u16) {
        self.rate = 0.;
        self.step = 1. / f32::from(hz.clamp(1, 360));
    }
    #[cfg(not(target_os = "android"))]
    pub(crate) fn step_pending(&self) -> bool {
        self.step > 0.
    }
    pub(crate) fn advance(&mut self, elapsed: f64) -> f32 {
        if elapsed <= 0. {
            return 0.;
        }
        let delta = if self.rate == 0. {
            f64::from(std::mem::take(&mut self.step))
        } else {
            elapsed * f64::from(self.rate)
        };
        self.time += delta;
        // Exact integration handles long frames. Decouple a genuine idle gap
        // from the first press that wakes the window.
        if elapsed > 0.25 && self.rate > 0. { (1. / 60.) * self.rate } else { delta as f32 }
    }
}

thread_local! {
    static SPRING_COUNTER: Cell<Option<u32>> = const { Cell::new(None) };
}

pub(crate) fn start_counting(enabled: bool) {
    SPRING_COUNTER.with(|n| n.set(enabled.then_some(0)));
}

pub(crate) fn spring_count() -> u32 {
    SPRING_COUNTER.with(Cell::get).unwrap_or_default()
}

/// A value that follows its target like a damped spring.
///
/// # Examples
///
/// ```
/// use rust_glass::prelude::*;
///
/// let mut width = Spring::new(100.0);
/// // Called once per frame with the frame time.
/// let moving = width.step(240.0, Tuning::SMOOTH, 1.0 / 60.0);
/// assert!(moving && width.value > 100.0);
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Spring {
    /// Current value.
    pub value: f32,
    /// Current velocity, in units per second.
    pub velocity: f32,
    started: bool,
}

impl Spring {
    /// How close [`Self::step`] comes to the target before it stops: half a
    /// step of an 8 bit color for values from 0 to 1, such as opacity, and a
    /// few thousandths of a pixel for positions in points.
    pub const PRECISION: f32 = 0.002;

    /// Creates a spring resting at `value`.
    pub fn new(value: f32) -> Self {
        Self { value, velocity: 0.0, started: true }
    }

    /// Moves towards `target` by `dt` seconds and returns `true` while still
    /// moving.
    ///
    /// The first step of a [`Default`] spring jumps straight to the target,
    /// so a widget never animates in from zero by accident.
    ///
    /// The step uses the exact solution of the damped oscillator, so the
    /// result is the same at any frame rate and a long frame cannot make it
    /// unstable. The spring stops once the rest of its motion stays within
    /// [`Self::PRECISION`] of the target.
    pub fn step(&mut self, target: f32, tuning: Tuning, dt: f32) -> bool {
        self.step_within(target, tuning, dt, Self::PRECISION)
    }

    /// Like [`Self::step`], but stops once the rest of the motion stays
    /// within `precision` of the target, in the units of the value. Use it
    /// for values whose units are large, such as a speed in points per
    /// second, so the window goes idle as soon as nothing visible moves.
    ///
    /// ```
    /// use rust_glass::prelude::*;
    ///
    /// // A speed in points per second: a tenth makes no visible difference.
    /// let mut speed = Spring::new(800.0);
    /// let mut frames = 0;
    /// while speed.step_within(0.0, Tuning::SMOOTH, 1.0 / 60.0, 0.1) {
    ///     frames += 1;
    /// }
    /// assert_eq!(speed.value, 0.0);
    /// assert!(frames < 60);
    /// ```
    pub fn step_within(&mut self, target: f32, tuning: Tuning, dt: f32, precision: f32) -> bool {
        if reduce_motion() || !self.started {
            *self = Spring::new(target);
            return false;
        }
        let w = std::f32::consts::TAU / tuning.response.max(0.01);
        let z = tuning.damping.clamp(0.05, 8.0);
        let dt = dt.max(0.);
        let x0 = self.value - target;
        let v0 = self.velocity;
        if x0 == 0. && v0 == 0. {
            return false;
        }
        let (x, v, reach) = if z > 1.001 {
            // Sum of two decaying exponentials, stable for large dt.
            let r = (z * z - 1.).sqrt();
            let slow = -w / (z + r);
            let fast = -w * (z + r);
            let a = (v0 - fast * x0) / (slow - fast);
            let x1 = a * (slow * dt).exp();
            let x2 = (x0 - a) * (fast * dt).exp();
            (x1 + x2, x1 * slow + x2 * fast, x1.abs() + x2.abs())
        } else if z > 0.999 {
            let c = v0 + w * x0;
            let e = (-w * dt).exp();
            let (x, v) = ((x0 + c * dt) * e, (v0 - w * c * dt) * e);
            // From here x(t) = (x + c t) e^(-w t), and t e^(-w t) peaks at
            // 1 / (e w).
            (x, v, x.abs() + (v + w * x).abs() / (std::f32::consts::E * w))
        } else {
            let wd = w * (1.0 - z * z).sqrt();
            let e = (-z * w * dt).exp();
            let (s, c) = (wd * dt).sin_cos();
            let b = (v0 + z * w * x0) / wd;
            let (x, v) = (e * (x0 * c + b * s), e * (v0 * c - (z * w * b + wd * x0) * s));
            // The envelope of the oscillation from here on.
            (x, v, x.hypot((v + z * w * x) / wd))
        };
        self.value = target + x;
        self.velocity = v;
        if reach < precision {
            self.value = target;
            self.velocity = 0.0;
            return false;
        }
        SPRING_COUNTER.with(|n| {
            if let Some(count) = n.get() {
                n.set(Some(count + 1))
            }
        });
        true
    }

    /// Transfer an impulse without losing the current position or velocity.
    pub fn impulse(&mut self, force_seconds: f32, mass: f32) {
        if !reduce_motion() {
            self.started = true;
            self.velocity += force_seconds / mass.max(0.001);
        }
    }

    /// Jumps to `value` and stops.
    pub fn set(&mut self, value: f32) {
        *self = Spring::new(value);
    }
}

/// Two springs, one per axis.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Spring2d {
    /// Spring of the x axis.
    pub x: Spring,
    /// Spring of the y axis.
    pub y: Spring,
}

impl Spring2d {
    /// Creates a spring resting at `value`.
    pub fn new(value: Vec2) -> Self {
        Self { x: Spring::new(value.x), y: Spring::new(value.y) }
    }
    /// Current value.
    pub fn value(&self) -> Vec2 {
        vec2(self.x.value, self.y.value)
    }
    /// Current velocity, in units per second.
    pub fn velocity(&self) -> Vec2 {
        vec2(self.x.velocity, self.y.velocity)
    }
    /// Moves towards `target` and returns `true` while still moving. See
    /// [`Spring::step`].
    pub fn step(&mut self, target: Vec2, tuning: Tuning, dt: f32) -> bool {
        self.x.step(target.x, tuning, dt) | self.y.step(target.y, tuning, dt)
    }
    /// Like [`Self::step`], with a precision. See [`Spring::step_within`].
    pub fn step_within(&mut self, target: Vec2, tuning: Tuning, dt: f32, precision: f32) -> bool {
        self.x.step_within(target.x, tuning, dt, precision)
            | self.y.step_within(target.y, tuning, dt, precision)
    }
    /// Jumps to `value` and stops.
    pub fn set(&mut self, value: Vec2) {
        *self = Self::new(value);
    }
}

/// A rectangle whose center and size move on separate springs. Surfaces that
/// change shape use it, which gives them their liquid look.
#[derive(Clone, Copy, Debug, Default)]
pub struct SpringRect {
    /// Spring of the center.
    pub center: Spring2d,
    /// Spring of the size.
    pub size: Spring2d,
}

impl SpringRect {
    /// Creates a spring resting at `rect`.
    pub fn new(rect: Rect) -> Self {
        Self { center: Spring2d::new(rect.center()), size: Spring2d::new(rect.size()) }
    }
    /// Moves towards `target` and returns `true` while still moving.
    pub fn step(&mut self, target: Rect, center: Tuning, size: Tuning, dt: f32) -> bool {
        self.center.step(target.center(), center, dt) | self.size.step(target.size(), size, dt)
    }
    /// Like [`Self::step`], with a precision in points. See
    /// [`Spring::step_within`].
    pub fn step_within(
        &mut self,
        target: Rect,
        center: Tuning,
        size: Tuning,
        dt: f32,
        precision: f32,
    ) -> bool {
        self.center.step_within(target.center(), center, dt, precision)
            | self.size.step_within(target.size(), size, dt, precision)
    }
    /// Current rectangle.
    pub fn rect(&self) -> Rect {
        Rect::from_center_size(self.center.value(), self.size.value().max(Vec2::splat(1.0)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_step_snaps() {
        let mut s = Spring::default();
        assert!(!s.step(5.0, Tuning::PRESS, 0.016));
        assert_eq!(s.value, 5.0);
    }

    #[test]
    fn frame_rate_independent() {
        let run = |dt: f32, n: usize| {
            let mut s = Spring::new(0.0);
            for _ in 0..n {
                s.step(1.0, Tuning::PRESS, dt);
            }
            s.value
        };
        assert!((run(1.0 / 60.0, 12) - run(1.0 / 240.0, 48)).abs() < 1e-3);
    }

    #[test]
    fn settles_and_overshoots_only_when_underdamped() {
        let peak = |t: Tuning| {
            let mut s = Spring::new(0.0);
            let mut peak: f32 = 0.0;
            for _ in 0..400 {
                s.step(1.0, t, 1.0 / 120.0);
                peak = peak.max(s.value);
            }
            assert_eq!(s.value, 1.0);
            peak
        };
        assert!(peak(Tuning::PRESS) > 1.02);
        assert!(peak(Tuning::SNAP) <= 1.0001);
    }

    #[test]
    fn stops_when_the_rest_is_invisible() {
        // Every frame after a spring stops would have moved it by less than
        // its precision.
        for tuning in [Tuning::SNAP, Tuning::SMOOTH, Tuning::PRESS, Tuning::BOUNCY] {
            let mut s = Spring::new(0.0);
            let mut frames = 0;
            while s.step(1.0, tuning, 1.0 / 60.0) {
                frames += 1;
            }
            assert!(frames < 120, "{tuning:?} took {frames} frames");
            let mut free = Spring::new(0.0);
            let mut worst: f32 = 0.0;
            for i in 0..600 {
                free.step_within(1.0, tuning, 1.0 / 60.0, 0.0);
                if i >= frames {
                    worst = worst.max((free.value - 1.0).abs());
                }
            }
            assert!(worst < Spring::PRECISION, "{tuning:?} still moves {worst}");
        }
    }

    #[test]
    fn survives_huge_frames() {
        let mut s = Spring::new(0.0);
        s.step(100.0, Tuning::BOUNCY, 5.0);
        assert!((s.value - 100.0).abs() < 1.0);
    }
}

#[cfg(test)]
mod physics_tests {
    use super::*;
    #[test]
    fn retarget_is_continuous_across_refresh_rates() {
        set_reduce_motion(false);
        for damping in [0.65, 1.0, 1.6] {
            let t = Tuning::new(0.49, damping);
            let derived = Physics::from_tuning(t, 2.4).tuning();
            assert!((derived.response - t.response).abs() < 0.00001);
            assert!((derived.damping - damping).abs() < 0.00001);
            let mut base = Spring::new(0.);
            base.step(42., t, 0.12);
            let velocity = base.velocity;
            base.step(-14., t, 0.);
            assert!((base.velocity - velocity).abs() < 0.01);
            let mut exact = base;
            exact.step(-14., t, 0.25);
            for hz in [30, 60, 120, 144, 165] {
                let mut s = base;
                for _ in 0..hz {
                    s.step(-14., t, 0.25 / hz as f32);
                }
                assert!((s.value - exact.value).abs() < 0.002);
                assert!((s.velocity - exact.velocity).abs() < 0.025);
            }
        }
    }

    #[test]
    fn one_step_does_not_repeat_during_relayout() {
        let mut clock = Timeline::default();
        clock.set_rate(0.25);
        clock.advance(0.2);
        clock.step_once(120);
        assert_eq!(clock.advance(0.), 0.);
        assert!((clock.advance(0.2) - 1. / 120.).abs() < 1e-6);
        assert_eq!(clock.advance(0.2), 0.);
        assert!((clock.time - 0.05 - 1. / 120.).abs() < 1e-6);
        let keys = [(0., 1.), (0.5, 2.), (1., 0.4)];
        assert_eq!(keyframes(&keys, -1.), 1.);
        assert_eq!(keyframes(&keys, 0.25), 1.5);
        assert_eq!(keyframes(&keys, 2.), 0.4);
    }
}
