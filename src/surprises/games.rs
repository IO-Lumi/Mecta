//! Short, self-contained games. The board clock advances only while visible.
//! Reduced Motion uses an untimed variant for moving targets.
use super::{Egg, Input, painting::*};
use rust_glass::prelude::*;
use std::f32::consts::{PI, TAU};

pub(super) enum Game {
    Eclipse(u8),
    Catch {
        round: u8,
        stars: u8,
        age: f32,
        running: bool,
    },
    Bounce {
        pos: Vec2,
        vel: Vec2,
        hits: u8,
    },
    Spring(u8),
    Glider {
        pos: f32,
        speed: f32,
        distance: f32,
        running: bool,
    },
    Fish {
        pos: Vec2,
        food: Option<Vec2>,
        fed: u8,
    },
    Lens(bool),
}

const ECLIPSES: [Vec2; 3] = [vec2(-52., -17.), vec2(91., 34.), vec2(-8., 20.)];
const BEACONS: [Vec2; 4] = [
    vec2(-160., -85.),
    vec2(160., -85.),
    vec2(160., 85.),
    vec2(-160., 85.),
];
const CRYSTALS: [f32; 3] = [-90., 116., -48.];
const GATES: [f32; 4] = [10., -50., 31., -23.];

fn star_x(index: u8) -> f32 {
    ((u32::from(index) * 193 + 127) % 348) as f32 - 174.
}

fn star(i: usize) -> Vec2 {
    let line = i % 13;
    let col = i / 13;
    vec2((line as f32 - 6.) * 31., (col as f32 - 3.) * 32.) + radial(i as f32 * 2.412, 6.)
}

fn score(b: &mut Board, got: u8, goal: u8) {
    for i in 0..goal {
        let c = vec2(14. * (i as f32 - (goal - 1) as f32 * 0.5), 122.);
        if i < got {
            b.dot(c, 3.8, GOLD);
        } else {
            b.ring(c, 3., 1., Color::white(0.42));
        }
    }
}

impl Game {
    pub fn new(egg: Egg) -> Option<Self> {
        Some(match egg {
            Egg::Eclipse => Self::Eclipse(0),
            Egg::Catch => Self::Catch {
                round: 0,
                stars: 0,
                age: 0.,
                running: false,
            },
            Egg::Bounce => Self::Bounce {
                pos: Vec2::ZERO,
                vel: Vec2::ZERO,
                hits: 0,
            },
            Egg::Spring => Self::Spring(0),
            Egg::Glider => Self::Glider {
                pos: 0.,
                speed: 0.,
                distance: 0.,
                running: false,
            },
            Egg::Fish => Self::Fish {
                pos: vec2(-100., 0.),
                food: None,
                fed: 0,
            },
            Egg::Lens => Self::Lens(false),
            _ => return None,
        })
    }

    pub fn moving(&self) -> bool {
        match self {
            Self::Catch { running, .. } | Self::Glider { running, .. } => *running,
            Self::Bounce { vel, .. } => vel.length() > 0.,
            Self::Spring(_) | Self::Fish { .. } | Self::Eclipse(_) => true,
            Self::Lens(_) => false,
        }
    }

    pub fn frame(&mut self, b: &mut Board, input: Input) -> bool {
        let Input {
            pointer: p,
            click,
            held,
            t,
            dt,
            still,
        } = input;
        match self {
            Self::Eclipse(aligned) => {
                let sun = ECLIPSES[(*aligned as usize).min(2)];
                let near = (p - sun).length() < 8.;
                for i in 0..34 {
                    let v = TAU * i as f32 / 34. + t * 0.078;
                    b.line(
                        sun + radial(v, 50.),
                        sun + radial(v, 56. + 3. * (i as f32 * 1.72 + t).sin()),
                        1.2,
                        GOLD.fade(0.65),
                    );
                }
                b.glow(sun, 71., GOLD.fade(if near { 0.72 } else { 0.34 }));
                b.dot(sun, 44., GOLD);
                b.dot(p, 43., NIGHT);
                b.ring(p, 43., 1., ICE.fade(0.6));
                if near {
                    b.ring(sun, 47., 2., MINT);
                    if click {
                        *aligned += 1;
                    }
                }
                score(b, *aligned, 3);
                *aligned >= 3
            }
            Self::Catch {
                round,
                stars,
                age,
                running,
            } => {
                let tray = p.x.clamp(-170., 170.);
                if click {
                    *running = true;
                }
                let x = star_x(*round);
                if still {
                    if click && (x - tray).abs() < 38. {
                        *stars += 1;
                        *round = round.wrapping_add(1);
                    }
                } else if *running {
                    *age += dt * (0.63 + 0.07 * (*stars as f32));
                    if *age >= 1. {
                        if (tray - x).abs() < 43. {
                            *stars += 1;
                        }
                        *round = round.wrapping_add(1);
                        *age -= 1.;
                    }
                }
                for i in 0..4 {
                    let q = (*age - i as f32 * 0.058).max(0.);
                    let y = if still { 30. } else { -90. + 171. * q * q };
                    b.icon(
                        vec2(star_x(*round), y),
                        26. - 4. * i as f32,
                        Icon::Star,
                        GOLD.fade(if i == 0 { 1. } else { 0.32 / i as f32 }),
                    );
                }
                let c = vec2(tray, 95.);
                b.line(c - vec2(41., 0.), c + vec2(41., 0.), 9., MINT);
                b.line(c - vec2(40., 2.), c + vec2(40., -2.), 2., Color::WHITE);
                score(b, *stars, 5);
                *stars >= 5
            }
            Self::Bounce { pos, vel, hits } => {
                if click {
                    if still {
                        *pos = p;
                    } else {
                        *vel = (p - *pos).normalized() * 284.;
                    }
                }
                // Calculate the swept path in small bounded substeps so the
                // orb cannot skip an entire target between two slow frames.
                let n = ((dt * 120.).ceil() as i32).max(1);
                for _ in 0..n {
                    *pos += *vel * (dt / n as f32);
                    if pos.x.abs() > 205. {
                        pos.x = pos.x.signum() * 205.;
                        vel.x = -vel.x;
                    }
                    if pos.y.abs() > 117. {
                        pos.y = pos.y.signum() * 117.;
                        vel.y = -vel.y;
                    }
                    for (i, &target) in BEACONS.iter().enumerate() {
                        if (*pos - target).length() < 28. {
                            *hits |= 1 << i;
                        }
                    }
                }
                for (i, target) in BEACONS.into_iter().enumerate() {
                    let lit = *hits & (1 << i) != 0;
                    b.ring(target, 23., 2., if lit { MINT } else { GOLD });
                    if lit {
                        b.icon(target, 21., Icon::Check, MINT);
                    } else {
                        b.dot(target, 4., GOLD);
                    }
                }
                for j in 1..16 {
                    let q = j as f32 / 16.;
                    b.dot(*pos + (p - *pos) * q, 1.2, ICE.fade(q * 0.7));
                }
                b.orb(*pos, 12., ICE);
                *hits == 0b1111
            }
            Self::Spring(count) => {
                let target = CRYSTALS[(*count as usize).min(2)];
                let x = if still { p.x } else { 153. * (t * 2.22).sin() };
                let near = (target - x).abs() < 29.;
                b.line(vec2(-192., 0.), vec2(192., 0.), 2., ICE.fade(0.27));
                for j in -8..=8 {
                    let x = j as f32 * 22.;
                    b.line(vec2(x, 46.), vec2(x, 52.), 1.4, ICE.fade(0.49));
                }
                b.ring(vec2(target, 0.), 29., 2.8, if near { MINT } else { GOLD });
                b.ring(vec2(target, 0.), 35., 1., GOLD.fade(0.3));
                for side in [-1., 1.] {
                    let hook = side * 192.;
                    let pt = |i: f32| vec2(hook + (x - hook) * i / 84., (i * TAU / 7.).sin() * 9.);
                    for i in 0..84 {
                        b.line(pt(i as f32), pt(i as f32 + 1.), 1.4, LILAC.fade(0.83));
                    }
                }
                b.orb(vec2(x, 0.), 15., ICE);
                if click && near {
                    *count += 1;
                }
                score(b, *count, 3);
                *count >= 3
            }
            Self::Glider {
                pos,
                speed,
                distance,
                running,
            } => {
                let round = ((*distance / 172.).floor() as usize).min(3);
                if still {
                    *pos = p.y;
                    if click && (*pos - GATES[round]).abs() < 40. {
                        *distance += 172.;
                    }
                } else {
                    if click {
                        *running = true;
                    }
                    if *running {
                        let desired = if held { -94. } else { 82. };
                        *pos += desired * dt + (*speed - desired) * (1. - (-9. * dt).exp()) / 9.;
                        *speed += (desired - *speed) * (1. - (-9. * dt).exp());
                        *pos = pos.clamp(-110., 110.);
                        *distance += dt * 116.;
                        let gate = 172. * (round + 1) as f32;
                        if *distance >= gate && (*pos - GATES[round]).abs() > 44. {
                            *distance = 0.;
                            *speed = 0.;
                            *pos = 0.;
                            *running = false;
                        }
                    }
                }
                for (i, &y) in GATES.iter().enumerate() {
                    let x = 172. * (i + 1) as f32 - *distance - 107.;
                    if x.abs() > 206. {
                        continue;
                    }
                    for side in [-1., 1.] {
                        let inner = y + side * 54.;
                        b.line(vec2(x, side * 124.), vec2(x, inner), 13., ICE.fade(0.42));
                        b.dot(vec2(x, inner), 6., if i == round { GOLD } else { MINT });
                    }
                }
                b.icon(vec2(-107., *pos), 27., Icon::Plane, Color::WHITE);
                b.line(vec2(-142., *pos), vec2(-124., *pos), 2., GOLD);
                score(b, (*distance / 172.) as u8, 4);
                *distance >= 172. * 4.
            }
            Self::Fish { pos, food, fed } => {
                if click {
                    *food = Some(p);
                }
                let target = food.unwrap_or(vec2((t * 0.78).sin() * 109., (t * 1.21).cos() * 48.));
                let dir = (target - *pos).normalized();
                if still {
                    if food.is_some() {
                        *pos = target;
                    }
                } else {
                    *pos += dir * (dt * 87.).min((target - *pos).length());
                }
                if let Some(at) = *food {
                    if (at - *pos).length() < 9. {
                        *fed += 1;
                        *food = None;
                    }
                    b.orb(at, 5., GOLD);
                }
                for i in 0..17 {
                    let x = i as f32;
                    b.ring(
                        vec2(
                            -189. + x * 23.,
                            110. - (x * 151. + t * 14.).rem_euclid(220.),
                        ),
                        1. + x % 5.,
                        1.,
                        ICE.fade(0.34),
                    );
                }
                let dir = if dir == Vec2::ZERO { vec2(1., 0.) } else { dir };
                let normal = vec2(-dir.y, dir.x);
                let scale = 1. + *fed as f32 * 0.15;
                for i in 0..32 {
                    let u = i as f32 / 31.;
                    let mid = *pos
                        + (-dir * (u * 46.) + normal * ((9. * u - t * 6.).sin() * u * 7.)) * scale;
                    let wing = (1. + (u * PI).sin().powf(1.7) * 16. + u.powi(9) * 10.) * scale;
                    b.line(
                        mid - normal * wing,
                        mid + normal * wing,
                        3.,
                        MINT.lerp(ICE, u),
                    );
                }
                b.dot(*pos - dir * (6. * scale) + normal * 2., 2., NIGHT);
                score(b, *fed, 3);
                *fed >= 3
            }
            Self::Lens(found) => {
                let lens = p.max(vec2(-172., -90.)).min(vec2(172., 90.));
                b.dot(lens, 41., ICE.fade(0.11));
                b.ring(lens, 41., 1.4, ICE);
                for i in 0..91 {
                    let point = star(i);
                    let d = point - lens;
                    if d.length() < 18. {
                        let at = lens + d * 1.68;
                        b.dot(at, 4., ICE);
                        if i == 33 {
                            b.dot(at + vec2(6., -5.), 3., ROSE);
                        }
                    } else if d.length() > 40. {
                        b.dot(point, 1. + (i % 4) as f32 * 0.33, ICE);
                    }
                }
                if click && (lens - star(33)).length() < 18. {
                    *found = true;
                }
                *found
            }
        }
    }
}
