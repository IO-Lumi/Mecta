//! Pointer instruments. All coordinates are local to the aperture.
use super::{Egg, Input, painting::*};
use rust_glass::prelude::*;
use std::f32::consts::TAU;

#[derive(Default)]
pub(super) struct Studio {
    marks: Vec<Vec2>,
    count: usize,
    phase: f32,
}

impl Studio {
    pub fn moving(&self, egg: Egg) -> bool {
        matches!(egg, Egg::Infinity | Egg::Vine)
            || egg == Egg::Sand && self.phase > 0. && self.phase < 1.
    }

    pub fn frame(&mut self, egg: Egg, b: &mut Board, i: Input) -> bool {
        let Input {
            pointer: p,
            t,
            dt,
            held,
            click,
            still,
        } = i;
        match egg {
            Egg::Vine => {
                if click && self.marks.len() < 9 {
                    self.marks.push(p);
                }
                for (j, &tip) in self.marks.iter().enumerate() {
                    let root = vec2(tip.x * 0.68, 123.);
                    let mut last = root;
                    for k in 1..=12 {
                        let f = k as f32 / 12.;
                        let at = root.lerp(tip, f)
                            + vec2(13. * (f * TAU + t + j as f32).sin() * (1. - f), 0.);
                        b.line(last, at, 2.1, MINT.fade(0.73));
                        if k % 3 == 1 {
                            b.line(
                                at,
                                at + vec2(if k % 2 == 0 { 10. } else { -10. }, -8.),
                                5.,
                                MINT,
                            );
                        }
                        last = at;
                    }
                    for k in 0..6 {
                        b.orb(
                            tip + radial(k as f32 * TAU / 6. + 0.3 * t, 8.),
                            5.,
                            [ICE, ROSE, LILAC][j % 3],
                        );
                    }
                    b.dot(tip, 4., GOLD);
                }
                b.line(vec2(-198., 123.), vec2(198., 123.), 1., MINT.fade(0.4));
                b.ring(p, 13., 1., ROSE);
                self.marks.len() == 6
            }
            Egg::Mirror => {
                if (held || click)
                    && self.marks.last().is_none_or(|v| (*v - p).length() > 7.)
                    && self.marks.len() < 64
                {
                    self.marks.push(p);
                }
                for k in 0..10 {
                    for (n, q) in self.marks.iter().chain([&p]).enumerate() {
                        let a =
                            k as f32 * TAU / 10. + q.y * 0.005 * if k % 2 == 0 { 1. } else { -1. };
                        b.dot(
                            radial(a, 8. + q.length() * 0.43),
                            3. + 2. * (n as f32 * 0.4).sin(),
                            ICE.lerp(ROSE, (n % 17) as f32 / 16.),
                        );
                    }
                }
                self.marks.len() >= 32
            }
            Egg::Ascii => {
                // Stamp five pixel letters into the printing bed.
                const GLYPHS: [[u8; 5]; 5] = [
                    [17, 27, 21, 17, 17],
                    [31, 16, 30, 16, 31],
                    [15, 16, 16, 16, 15],
                    [31, 4, 4, 4, 4],
                    [14, 17, 31, 17, 17],
                ];
                for (j, letter) in GLYPHS.iter().enumerate() {
                    let x = (j as f32 - 2.) * 79.;
                    if click && (x - p.x).abs() < 37. {
                        self.count ^= 1 << j;
                    }
                    let on = self.count & (1 << j) != 0;
                    for (y, row) in letter.iter().enumerate() {
                        for col in 0..5 {
                            let at = vec2(x + (col as f32 - 2.) * 12., (y as f32 - 2.) * 19.);
                            let ink = if on {
                                MINT
                            } else {
                                ICE.fade((1. - (p - at).length() / 180.).max(0.3))
                            };
                            b.text(
                                at,
                                if row & (16 >> col) != 0 {
                                    if on { "#" } else { "+" }
                                } else {
                                    "·"
                                },
                                16.,
                                ink,
                            );
                        }
                    }
                    b.line(
                        vec2(x - 30., 70.),
                        vec2(x + 30., 70.),
                        2.,
                        if on { MINT } else { LILAC.fade(0.38) },
                    );
                }
                self.count == 31
            }
            Egg::Sand => {
                if click && (self.phase == 0. || self.phase >= 1.) {
                    self.phase = 0.001;
                    self.count += 1;
                }
                if self.phase > 0. {
                    self.phase = if still {
                        1.
                    } else {
                        (self.phase + dt * 0.38).min(1.)
                    };
                }
                for sign in [-1., 1.] {
                    b.line(vec2(-88., 110. * sign), vec2(88., 110. * sign), 4., ICE);
                    for side in [-1., 1.] {
                        b.line(
                            vec2(82. * side, 106. * sign),
                            vec2(3. * side, 0.),
                            2.,
                            ICE.fade(0.52),
                        );
                    }
                }
                for n in 0..189 {
                    let f = n as f32 / 189.;
                    let u = ((self.phase - f) * 9.).clamp(0., 1.);
                    let y = (20. + 80. * f.sqrt()) * (2. * u - 1.);
                    let x = (n as f32 * 2.39).sin() * y * 0.66;
                    b.dot(
                        vec2(x, y * if self.count % 2 == 0 { -1. } else { 1. }),
                        1.75,
                        GOLD,
                    );
                }
                self.count >= 2 && self.phase >= 1.
            }
            Egg::History => {
                let entries = [
                    ("1.0", "Mecta"),
                    ("1.2", "Infinity"),
                    ("1.2.1", "Fushiguro megumi"),
                ];
                for (j, (v, word)) in entries.iter().enumerate() {
                    let x = (j as f32 - 1.) * 135.;
                    let near = (p.x - x).abs() < 62.;
                    if near && click {
                        self.count |= 1 << j;
                    }
                    let lit = self.count & (1 << j) != 0;
                    let c = [GOLD, ICE, MINT][j];
                    if j != 2 {
                        b.line(vec2(x, 0.), vec2(x + 135., 0.), 1., LILAC.fade(0.45));
                    }
                    b.orb(vec2(x, 0.), if near { 19. } else { 13. }, c);
                    b.text(vec2(x, -53.), v, 22., c);
                    if lit {
                        b.text(vec2(x, 50.), word, 16., Color::WHITE);
                    }
                }
                self.count == 7
            }
            Egg::Peaks => {
                for j in 0..5 {
                    let f = j as f32 / 5.;
                    let ridge = |x: f32| {
                        -54. + 146. * f
                            - 32. * (x * 0.026 + f * 10. + p.x * f * 0.008).cos().abs()
                            - 9. * (x * 0.12 + f * 4.).sin()
                    };
                    for n in -69..69 {
                        let x = n as f32 * 3.;
                        b.line(
                            vec2(x, ridge(x)),
                            vec2(x, 125.),
                            3.2,
                            ICE.lerp(NIGHT, 0.22 + f * 0.86),
                        );
                    }
                }
                for (j, x) in [-121., 0., 121.].into_iter().enumerate() {
                    let v = vec2(x, -93.);
                    if click && (p - v).length() < 20. {
                        self.count |= 1 << j;
                    }
                    if self.count & (1 << j) != 0 {
                        b.glow(v, 22., GOLD);
                        b.line(v, v + vec2(0., 16.), 1.8, GOLD);
                    }
                    b.orb(v, 6., GOLD);
                }
                self.count == 7
            }
            Egg::Cube => {
                if click {
                    self.phase += 0.71;
                    self.count += 1;
                }
                let point = |k: usize| {
                    let d = |mask| if k & mask == 0 { -1. } else { 1. };
                    let (u, v) = (p.x * 0.011 + self.phase).sin_cos();
                    let (s, c) = (p.y * 0.014 + 0.53).sin_cos();
                    let (x, w) = (d(1) * v - d(8) * u, d(1) * u + d(8) * v);
                    let (y, z) = (d(2) * c - d(4) * s, d(2) * s + d(4) * c);
                    vec2(x + z * 0.43, y + w * 0.25) * (49. / (1. - w * 0.17))
                };
                for k in 0..16 {
                    let at = point(k);
                    for m in [1, 2, 4, 8] {
                        if k & m == 0 {
                            b.line(
                                at,
                                point(k | m),
                                1.6,
                                if m == 8 { GOLD } else { ICE.fade(0.66) },
                            );
                        }
                    }
                    b.orb(at, 4., LILAC);
                }
                self.count >= 4
            }
            Egg::Infinity => {
                let stars = super::COUNT - 1;
                let path = |a: f32| vec2(169. * a.sin(), 83. * (a * 2.).sin());
                for n in 0..stars {
                    let v = path(TAU * n as f32 / stars as f32 + t * 0.1);
                    let d = (p - v).length();
                    if click && d < 21. {
                        self.count |= 1usize << (n % 5);
                    }
                    let color = [ICE, ROSE, MINT, GOLD, LILAC][n % 5];
                    let lit = self.count & (1 << (n % 5)) != 0;
                    if lit {
                        b.glow(v, 16., color.fade(0.6));
                    }
                    b.orb(v, if d < 21. { 9. } else { 5. }, color);
                }
                for n in 0..180 {
                    let a = n as f32 * TAU / 180. + t * 0.5;
                    b.line(path(a), path(a + TAU / 180.), 1.3, ICE.fade(0.28));
                    if self.count == 31 {
                        let radius = 30. + (n * 57 % 101) as f32;
                        let at = radial(a, radius);
                        b.dot(vec2(at.x * 1.52, at.y), 1.7, GOLD.fade(0.66));
                    }
                }
                if self.count == 31 {
                    b.text(vec2(0., 106.), "Mecta   ∞   Infinity", 18., Color::WHITE);
                }
                self.count == 31
            }
            _ => unreachable!("non-studio scene"),
        }
    }
}
