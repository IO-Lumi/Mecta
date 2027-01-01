//! Pointer-only recognizer. Never register a hit target over an app control.
//! Only explicit artwork and heading regions are eligible for gestures.
use super::{Egg, Spot};
use rust_glass::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Action {
    Open(Egg),
    Album,
}

#[derive(Default)]
pub(super) struct Gestures {
    start: Option<(Spot, f64)>,
    last: f64,
    taps: [Option<Spot>; 4],
    arc: Option<(Spot, Vec2, f32, f64)>,
    page: Option<(usize, usize)>,
    visited: [usize; 4],
    visit_time: f64,
}

impl Gestures {
    pub fn navigation(&mut self, ctx: &Context, tab: usize, section: usize) -> Option<Action> {
        let page = (tab, section);
        if self.page.replace(page).is_some_and(|p| p.0 == tab) {
            return None;
        }
        if ctx.time - self.visit_time > 1.15 || !ctx.input.modifiers.shift {
            self.visited.fill(usize::MAX);
        }
        self.visit_time = ctx.time;
        self.visited.rotate_left(1);
        self.visited[3] = tab;
        match self.visited {
            [0, 1, 2, 0] | [2, 1, 0, 2] => Some(Action::Open(Egg::Aurora)),
            [0, 2, 0, 2] => Some(Action::Open(Egg::Glider)),
            _ => None,
        }
    }

    fn circle(&mut self, spot: Spot, area: Rect, pos: Vec2, time: f64) -> Option<Action> {
        let d = pos - area.center();
        let r = d.length() / area.width().min(area.height()).max(1.);
        if !(0.18..0.56).contains(&r) {
            self.arc = None;
            return None;
        }
        // Unwrap direction at the pointer. Reject jumps across the circle and
        // backtracking, so straight passes over the power control never count.
        let dir = d.normalized();
        let mut turn = 0.;
        if let Some((prev, a, total, at)) = self.arc
            && prev == spot
            && time - at < 0.35
            && a.dot(dir) > 0.28
        {
            turn = total + (a.x * dir.y - a.y * dir.x).atan2(a.dot(dir));
        }
        self.arc = Some((spot, dir, turn, time));
        let egg = match spot {
            Spot::Dial if turn.abs() > 5.85 => Egg::Compass,
            Spot::Sample if turn.abs() > 5.85 => Egg::Iris,
            Spot::Logo if turn.abs() > 6.1 => Egg::Cube,
            Spot::Knot if turn.abs() > 7. => Egg::Rings,
            _ => return None,
        };
        self.arc = None;
        Some(Action::Open(egg))
    }

    pub fn sample(&mut self, ctx: &Context, spot: Spot, area: Rect) -> Option<Action> {
        use Action::*;
        use Egg::*;
        use Spot::*;
        let input = &ctx.input;
        if input.pressed {
            self.start = Some((spot, ctx.time));
        }
        if !input.down
            && !input.released
            && !input.secondary_clicked
            && matches!(spot, Dial | Sample | Knot | Logo)
            && input.delta != Vec2::ZERO
        {
            return self.circle(spot, area, input.pointer?, ctx.time);
        }
        if spot == Dial {
            return None;
        }
        if input.secondary_clicked {
            self.start = None;
            self.taps.fill(None);
            return match (spot, input.modifiers.shift) {
                (Controls, _) => Some(Open(Chimes)),
                (Dedication, _) => Some(Open(Firefly)),
                (Logo, true) => Some(Open(Beam)),
                (Heart, true) => Some(Open(Tide)),
                (Version, true) => Some(Open(Lens)),
                (Knot, true) => Some(Open(Glider)),
                (Sample, _) => Some(Open(Iris)),
                (Mark, _) => Some(Open(Rain)),
                (Star, _) => Some(Open(Peaks)),
                (Soon, _) => Some(Open(Sand)),
                (Heart | Brand, _) => Some(Album),
                (Version, _) => Some(Open(History)),
                (Knot, _) => Some(Open(Fish)),
                (Logo, _) => Some(Open(Peek)),
                _ => None,
            };
        }
        if !input.released || !area.contains(input.press_origin) {
            return None;
        }
        let (origin, start) = self.start.take()?;
        if spot != origin {
            return None;
        }
        if spot == Masthead
            && ctx.time - start < 1.4
            && (input.pointer?.x - input.press_origin.x).abs() > area.width() * 0.55
        {
            self.taps.fill(None);
            return Some(Open(Prism));
        }
        if ctx.time - start >= 0.86 {
            self.taps.fill(None);
            return match spot {
                Logo | Version => Some(Album),
                Heart => Some(Open(Spring)),
                Star => Some(Open(Lanterns)),
                Mark => Some(Open(Stamps)),
                Knot => Some(Open(Maze)),
                Soon => Some(Open(Bloom)),
                Brand => Some(Open(Plane)),
                Sample => Some(Open(Bounce)),
                Caption => Some(Open(Skiff)),
                Dial | Masthead | Counter | Controls | Wordmark | Dedication => None,
            };
        }
        if input.modifiers.shift {
            self.taps.fill(None);
            return match spot {
                Heart => Some(Open(Memory)),
                Mark => Some(Open(Box)),
                Star => Some(Open(Comet)),
                Version => Some(Open(Atlas)),
                Logo => Some(Open(Plane)),
                Knot => Some(Open(Thread)),
                Brand => Some(Open(Aurora)),
                Soon => Some(Open(Vine)),
                Sample => Some(Open(Iris)),
                Wordmark => Some(Open(Ligature)),
                Dial | Masthead | Counter | Controls | Caption | Dedication => None,
            };
        }
        self.tap(spot, ctx.time)
    }

    fn tap(&mut self, spot: Spot, time: f64) -> Option<Action> {
        use Egg::*;
        use Spot::*;
        if time - self.last > 1.25 {
            self.taps.fill(None);
        }
        self.last = time;
        self.taps.rotate_left(1);
        self.taps[3] = Some(spot);
        let egg = match self.taps {
            [_, _, Some(Counter), Some(Counter)] => Parade,
            [_, Some(Wordmark), Some(Version), Some(Wordmark)] => Ligature,
            [_, Some(Masthead), Some(Masthead), Some(Masthead)] => Prism,
            [Some(Soon), Some(Soon), Some(Soon), Some(Soon)] => Bloom,
            [_, Some(Brand), Some(Brand), Some(Brand)] => Plane,
            [_, Some(Star), Some(Star), Some(Star)] => Comet,
            [_, Some(Version), Some(Version), Some(Version)] => Atlas,
            [_, Some(Knot), Some(Knot), Some(Knot)] => Thread,
            [_, _, Some(Logo), Some(Logo)] => Peek,
            [_, Some(Logo), Some(Version), Some(Logo)] => Eclipse,
            [_, Some(Star), Some(Heart), Some(Star)] => Catch,
            [_, Some(Heart), Some(Soon), Some(Heart)] => Vine,
            [_, Some(Knot), Some(Mark), Some(Knot)] => Mirror,
            [_, Some(Mark), Some(Knot), Some(Mark)] => Ascii,
            [_, Some(Logo), Some(Mark), Some(Logo)] => Bounce,
            [Some(Version), Some(Mark), Some(Knot), Some(Version)] => Cube,
            [Some(Knot), Some(Version), Some(Logo), Some(Knot)] => Rings,
            _ => return None,
        };
        self.taps.fill(None);
        Some(Action::Open(egg))
    }
}
