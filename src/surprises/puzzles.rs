//! Deterministic, untimed puzzles. A touch or click advances one move. All
//! states, including impossible positions, can be reset from the same header.
use super::{Egg, painting::*};
use rust_glass::{input::Key, prelude::*};
use std::f32::consts::{FRAC_PI_2, TAU};

pub(super) enum Puzzle {
    Maze(usize),
    Lamps(u16),
    Stamps([u8; 5], Option<usize>),
    Pairs {
        first: Option<usize>,
        second: Option<usize>,
        done: u16,
    },
    Push {
        actor: usize,
        block: usize,
    },
    Beam([bool; 4]),
    Lock([u8; 3]),
    Pegs(u32, Option<usize>),
    Loop(usize),
}

const MAZE: &[u8] = b"...#...##.#.#....#.#..###.#......#.";
const BLOCKED: &[usize] = &[5, 13, 16, 19];
const PAIRS: [usize; 12] = [2, 0, 1, 3, 5, 4, 0, 1, 5, 2, 3, 4];
const MIRRORS: [usize; 4] = [11, 1, 3, 18];

fn adjacent(i: usize, j: usize, w: usize) -> bool {
    (i % w).abs_diff(j % w) + (i / w).abs_diff(j / w) == 1
}

fn step(from: usize, d: (i32, i32), w: usize, h: usize) -> Option<usize> {
    let x = (from % w) as i32 + d.0;
    let y = (from / w) as i32 + d.1;
    (x >= 0 && x < w as i32 && y >= 0 && y < h as i32).then_some((y * w as i32 + x) as usize)
}

fn cross(i: usize) -> u16 {
    (0..9)
        .filter(|j| i == *j || adjacent(*j, i, 3))
        .fold(0, |bits, j| bits | (1 << j))
}

fn beam(mirrors: &[bool; 4], mut line: impl FnMut(usize, Option<usize>, (i32, i32))) -> bool {
    let mut at = 10;
    let mut dir = (1, 0);
    // Finite bound even if a future board introduces a closed light path.
    for _ in 0..80 {
        let next = step(at, dir, 5, 4);
        line(at, next, dir);
        let Some(next) = next else {
            return at == 19 && dir == (1, 0);
        };
        at = next;
        if let Some(idx) = MIRRORS.iter().position(|&x| x == at) {
            dir = if mirrors[idx] {
                (-dir.1, -dir.0)
            } else {
                (dir.1, dir.0)
            };
        }
    }
    false
}

impl Puzzle {
    pub fn new(egg: Egg) -> Option<Self> {
        Some(match egg {
            Egg::Maze => Self::Maze(0),
            Egg::Lanterns => Self::Lamps(cross(0) ^ cross(4) ^ cross(7) ^ cross(8)),
            Egg::Stamps => Self::Stamps(*b"CTAME", None),
            Egg::Memory => Self::Pairs {
                first: None,
                second: None,
                done: 0,
            },
            Egg::Box => Self::Push {
                actor: 10,
                block: 11,
            },
            Egg::Beam => Self::Beam([false, true, false, true]),
            Egg::Rings => Self::Lock([6, 3, 5]),
            Egg::Tide => Self::Pegs(
                [8, 11, 13, 15, 16, 17, 20]
                    .iter()
                    .fold(0, |bits, i| bits | (1 << i)),
                None,
            ),
            Egg::Gate => Self::Loop(0),
            _ => return None,
        })
    }

    fn advance(&mut self, hit: usize) -> bool {
        match self {
            Self::Maze(pos) => {
                if adjacent(*pos, hit, 7) && MAZE[hit] == b'.' {
                    *pos = hit;
                }
                *pos == 34
            }
            Self::Lamps(bits) => {
                *bits ^= cross(hit);
                *bits == 0
            }
            Self::Stamps(letters, selected) => {
                if let Some(first) = selected.take() {
                    letters.swap(first, hit);
                } else {
                    *selected = Some(hit);
                }
                letters == b"MECTA"
            }
            Self::Pairs {
                first,
                second,
                done,
            } => {
                if *done & (1 << hit) == 0 {
                    if second.take().is_some() {
                        *first = None;
                    }
                    match *first {
                        Some(i) if i == hit => {}
                        Some(i) if PAIRS[i] == PAIRS[hit] => {
                            *done |= (1 << hit) | (1 << i);
                            *first = None;
                        }
                        Some(_) => *second = Some(hit),
                        None => *first = Some(hit),
                    }
                }
                *done == 0xfff
            }
            Self::Push { actor, block } => {
                if !adjacent(*actor, hit, 5) || BLOCKED.contains(&hit) {
                    return false;
                }
                if hit == *block {
                    let Some(to) = hit.checked_add_signed(hit as isize - *actor as isize) else {
                        return false;
                    };
                    if to >= 25 || !adjacent(hit, to, 5) || BLOCKED.contains(&to) {
                        return false;
                    }
                    *block = to;
                }
                *actor = hit;
                *block == 8
            }
            Self::Beam(mirrors) => {
                if let Some(i) = MIRRORS.iter().position(|&m| m == hit) {
                    mirrors[i] = !mirrors[i];
                }
                beam(mirrors, |_, _, _| {})
            }
            Self::Lock(steps) => {
                steps[hit] = (steps[hit] + 1) % 8;
                *steps == [0, 0, 0]
            }
            Self::Pegs(board, selected) => {
                if *board & (1 << hit) != 0 {
                    *selected = Some(hit);
                } else if let Some(i) = selected.take() {
                    let mid = (i + hit) / 2;
                    if ((i % 5 == hit % 5 && hit.abs_diff(i) == 10)
                        || (i / 5 == hit / 5 && i.abs_diff(hit) == 2))
                        && *board & (1 << mid) != 0
                    {
                        *board ^= (1 << mid) | (1 << hit) | (1 << i);
                    }
                }
                board.count_ones() == 1
            }
            Self::Loop(next) => {
                if *next == hit {
                    *next += 1;
                }
                *next == 16
            }
        }
    }

    pub fn frame(
        &mut self,
        b: &mut Board,
        pointer: Vec2,
        click: bool,
        held: bool,
        solved: bool,
    ) -> bool {
        let (w, h, pitch) = match self {
            Self::Maze(_) => (7, 5, 48.),
            Self::Lamps(_) => (3, 3, 75.),
            Self::Stamps(..) => (5, 1, 72.),
            Self::Pairs { .. } => (4, 3, 76.),
            Self::Beam(_) => (5, 4, 59.),
            _ => (5, 5, 49.),
        };
        let cell = |i: usize| {
            vec2(
                (i % w) as f32 - (w - 1) as f32 * 0.5,
                (i / w) as f32 - (h - 1) as f32 * 0.5,
            ) * pitch
        };
        let over = (0..w * h).find(|&i| {
            let d = (pointer - cell(i)).abs();
            d.x < pitch * 0.48 && d.y < pitch * 0.48
        });
        let keys = &b.ui.ctx.input;
        let arrow = [
            (Key::Up, (0, -1)),
            (Key::Down, (0, 1)),
            (Key::Left, (-1, 0)),
            (Key::Right, (1, 0)),
        ]
        .into_iter()
        .find(|&(key, _)| keys.key(key))
        .map(|(_, d)| d);
        let mut hit = click.then_some(over).flatten();
        if let Self::Maze(pos) | Self::Push { actor: pos, .. } = self
            && let Some(d) = arrow
        {
            hit = step(*pos, d, w, h);
        }
        let loop_pt = |i: usize| {
            let t = TAU * (i as f32 + 0.5) / 16.;
            vec2(154. * t.sin(), 86. * (2. * t).sin())
        };
        if let Self::Loop(_) = self {
            hit = if held || click {
                (0..16).find(|&j| (pointer - loop_pt(j)).length() < 21.)
            } else {
                None
            };
        }
        let ring_radius = |i: usize| 42. + i as f32 * 33.;
        if let Self::Lock(_) = self {
            hit = (0..3).find(|&i| click && (pointer.length() - ring_radius(i)).abs() < 16.);
        }
        let won = !solved && hit.is_some_and(|i| self.advance(i));

        match self {
            Self::Maze(pos) => {
                for (i, &tile) in MAZE.iter().enumerate() {
                    if tile != b'.' {
                        continue;
                    }
                    for d in [(1, 0), (0, 1)] {
                        if let Some(j) = step(i, d, w, h)
                            && MAZE[j] == b'.'
                        {
                            b.line(cell(i), cell(j), 9., ICE.fade(0.13));
                        }
                    }
                    b.dot(
                        cell(i),
                        if adjacent(i, *pos, w) { 6. } else { 3. },
                        ICE.fade(if Some(i) == over { 1. } else { 0.6 }),
                    );
                }
                b.ring(cell(34), 15., 2., GOLD);
                b.dot(cell(34), 5., GOLD);
                b.glow(cell(*pos), 22., MINT.fade(0.32));
                b.orb(cell(*pos), 12., MINT);
            }
            Self::Lamps(bits) => {
                for i in 0..9 {
                    let on = *bits & (1 << i) != 0;
                    let lit = over.is_some_and(|j| adjacent(i, j, 3) || i == j);
                    let c = cell(i);
                    b.panel(
                        c,
                        Vec2::splat(63.),
                        16.,
                        ICE.fade(if lit { 0.17 } else { 0.065 }),
                    );
                    if on {
                        b.glow(c, 28., GOLD.fade(0.48));
                        b.orb(c, 14., GOLD);
                    } else {
                        b.ring(c, 13., 1.4, ICE.fade(0.52));
                    }
                }
            }
            Self::Stamps(letters, selected) => {
                for (i, &v) in letters.iter().enumerate() {
                    let pick = *selected == Some(i);
                    let at = cell(i) - vec2(0., if pick { 12. } else { 0. });
                    let correct = b"MECTA"[i] == v;
                    b.panel(
                        at,
                        vec2(62., 85.),
                        11.,
                        if pick {
                            GOLD
                        } else {
                            ICE.fade(if over == Some(i) { 0.22 } else { 0.14 })
                        },
                    );
                    b.text(
                        at,
                        &(v as char).to_string(),
                        36.,
                        if pick { NIGHT } else { Color::WHITE },
                    );
                    b.dot(
                        cell(i) + vec2(0., 65.),
                        3.8,
                        if correct { MINT } else { Color::white(0.24) },
                    );
                }
            }
            Self::Pairs {
                first,
                second,
                done,
            } => {
                for (i, &index) in PAIRS.iter().enumerate() {
                    let icon = [
                        Icon::Heart,
                        Icon::Star,
                        Icon::Drop,
                        Icon::Moon,
                        Icon::Flash,
                        Icon::Plane,
                    ][index];
                    let matched = *done & (1 << i) != 0;
                    let open = matched || *first == Some(i) || *second == Some(i);
                    let ink = if matched { MINT } else { LILAC };
                    b.panel(
                        cell(i),
                        Vec2::splat(65.),
                        15.,
                        ink.fade(if open || over == Some(i) { 0.23 } else { 0.1 }),
                    );
                    if open {
                        b.icon(cell(i), 29., icon, ink)
                    } else {
                        b.ring(cell(i), 8., 2., LILAC.fade(0.52))
                    }
                }
            }
            Self::Push { actor, block } => {
                for i in 0..w * h {
                    let filled = BLOCKED.contains(&i);
                    b.panel(
                        cell(i),
                        Vec2::splat(46.),
                        8.,
                        ICE.fade(if filled { 0.31 } else { 0.066 }),
                    );
                    if !filled && adjacent(i, *actor, w) {
                        b.dot(cell(i), 3.7, ICE);
                    }
                }
                b.ring(cell(8), 16., 2., GOLD);
                b.icon(cell(8), 17., Icon::Star, GOLD);
                b.orb(cell(*actor), 13., ICE);
                b.panel(cell(*block), Vec2::splat(35.), 9., GOLD);
                b.panel(cell(*block), Vec2::splat(19.), 4., NIGHT.fade(0.57));
            }
            Self::Beam(mirrors) => {
                let origin = cell(10) - vec2(49., 0.);
                b.orb(origin, 11., GOLD);
                b.line(origin, cell(10), 2., GOLD);
                let dest = cell(19) + vec2(49., 0.);
                b.ring(dest, 12., 2., MINT);
                b.dot(dest, 4., MINT);
                beam(mirrors, |i, j, d| {
                    let a = cell(i);
                    let to = j
                        .map(cell)
                        .unwrap_or(a + vec2(d.0 as f32, d.1 as f32) * 49.);
                    b.line(a, to, 8., GOLD.fade(0.095));
                    b.line(a, to, 2., GOLD);
                });
                for (i, &k) in MIRRORS.iter().enumerate() {
                    let d = vec2(15., if mirrors[i] { -15. } else { 15. });
                    b.ring(
                        cell(k),
                        25.,
                        1.2,
                        ICE.fade(if over == Some(k) { 0.9 } else { 0.3 }),
                    );
                    b.line(cell(k) - d, cell(k) + d, 5., ICE);
                }
            }
            Self::Lock(steps) => {
                b.line(vec2(0., -23.), vec2(0., -118.), 1.8, GOLD);
                for (i, &n) in steps.iter().enumerate() {
                    let r = ring_radius(i);
                    let ink = if n == 0 { GOLD } else { [ICE, LILAC, MINT][i] };
                    b.ring(
                        Vec2::ZERO,
                        r,
                        19.,
                        ink.fade(if (pointer.length() - r).abs() < 15. {
                            0.22
                        } else {
                            0.105
                        }),
                    );
                    for j in 0..8 {
                        let at = radial(j as f32 * TAU / 8. - FRAC_PI_2, r);
                        if j == n {
                            b.orb(at, 8., ink);
                        } else {
                            b.dot(at, 2., ink.fade(0.64));
                        }
                    }
                }
            }
            Self::Pegs(board, selected) => {
                for i in 0..25 {
                    b.ring(
                        cell(i),
                        15.,
                        1.2,
                        ICE.fade(if over == Some(i) { 0.9 } else { 0.19 }),
                    );
                    if *board & (1 << i) != 0 {
                        b.orb(cell(i), 13., if *selected == Some(i) { GOLD } else { ICE });
                    }
                }
            }
            Self::Loop(next) => {
                for i in 0..16 {
                    let active = i == *next;
                    let lit = i < *next;
                    b.line(
                        loop_pt((i + 15) % 16),
                        loop_pt(i),
                        2.,
                        if lit && i != 0 || *next == 16 {
                            MINT
                        } else {
                            LILAC.fade(0.23)
                        },
                    );
                    if active {
                        b.glow(loop_pt(i), 21., GOLD.fade(0.44));
                    }
                    b.orb(
                        loop_pt(i),
                        if active { 12. } else { 7. },
                        if active {
                            GOLD
                        } else if lit {
                            MINT
                        } else {
                            LILAC
                        },
                    );
                }
            }
        }
        won
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_puzzle_has_a_solution() {
        let solutions: &[(Egg, &[usize])] = &[
            (
                Egg::Maze,
                &[
                    1, 2, 9, 16, 15, 14, 21, 28, 29, 30, 31, 32, 25, 18, 11, 4, 5, 6, 13, 20, 27,
                    34,
                ],
            ),
            (Egg::Lanterns, &[0, 4, 7, 8]),
            (Egg::Stamps, &[0, 3, 1, 4, 2, 3, 3, 4]),
            (Egg::Memory, &[0, 9, 1, 6, 2, 7, 3, 10, 4, 8, 5, 11]),
            (Egg::Box, &[11, 10, 15, 20, 21, 22, 17, 12, 11, 6, 7]),
            (Egg::Beam, &[11, 18]),
            (Egg::Rings, &[0, 0, 1, 1, 1, 1, 1, 2, 2, 2]),
            (Egg::Tide, &[8, 18, 11, 21, 18, 16, 21, 11, 20, 10, 10, 12]),
            (
                Egg::Gate,
                &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15],
            ),
        ];
        for &(egg, inputs) in solutions {
            let mut puzzle = Puzzle::new(egg).unwrap();
            let count = inputs.iter().position(|&i| puzzle.advance(i));
            assert_eq!(count, Some(inputs.len() - 1), "{egg:?}");
        }
    }
}
