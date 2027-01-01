//! Spring entrance choreography shared by pages, settings, the shell and
//! onboarding. Sections call [`reveal`] in draw order and get a staggered
//! spring value from 0 to (slightly past) 1. [`reset`] starts a fresh wave on
//! tab changes, launch, window show and step changes.

use std::hash::Hash;

use rust_glass::prelude::*;

use crate::state::UiPrefs;

/// Time between neighbouring elements in the same wave.
const STAGGER: f32 = 0.045;
/// Longest delay a single element can wait for its turn.
const MAX_DELAY: f32 = 0.36;
/// How far below its resting place an element starts.
const RISE: f32 = 18.0;

const ORDER_KEY: &str = "motion-order";
const EPOCH_KEY: &str = "motion-epoch";
const TUNING_KEY: &str = "motion-tuning";

#[derive(Clone, Copy)]
struct RevealState {
    spring: Spring,
    delay: f32,
    started: bool,
    moving: bool,
}

impl Default for RevealState {
    fn default() -> Self {
        Self {
            spring: Spring::new(0.0),
            delay: 0.0,
            started: false,
            moving: true,
        }
    }
}

/// Starts a reveal wave: resets the draw-order counter and remembers the
/// spring tuning of this frame.
pub fn begin(ctx: &mut Context, prefs: &UiPrefs) {
    ctx.set(Id::new(ORDER_KEY), 0u32);
    ctx.set(Id::new(TUNING_KEY), prefs.effects.spring());
}

/// Starts a fresh wave on the next frame. Elements animate in again with
/// their stagger.
pub fn reset(ctx: &mut Context) {
    let epoch: u64 = ctx.try_get(Id::new(EPOCH_KEY)).unwrap_or(0);
    ctx.set(Id::new(EPOCH_KEY), epoch.wrapping_add(1));
    ctx.request_repaint();
}

/// Advances the next element in the wave and returns its spring value.
pub fn reveal(ctx: &mut Context, key: impl Hash) -> f32 {
    if ctx.theme.reduce_motion {
        return 1.0;
    }
    let epoch: u64 = ctx.try_get(Id::new(EPOCH_KEY)).unwrap_or(0);
    let order: u32 = ctx.try_get(Id::new(ORDER_KEY)).unwrap_or(0);
    ctx.set(Id::new(ORDER_KEY), order.wrapping_add(1));
    let id = Id::new(("motion-reveal", epoch, key));
    let mut state: RevealState = ctx.try_get(id).unwrap_or_default();
    if !state.started {
        state.started = true;
        state.delay = (order as f32 * STAGGER).min(MAX_DELAY);
        state.spring = Spring::new(0.0);
        state.moving = true;
    }
    if ctx.time < state.delay as f64 {
        ctx.request_repaint();
    } else if state.moving {
        let tuning = ctx
            .try_get::<Tuning>(Id::new(TUNING_KEY))
            .unwrap_or(Tuning::SMOOTH);
        state.moving = state.spring.step(1.0, tuning, ctx.dt);
        if state.moving {
            ctx.request_repaint();
        }
    }
    ctx.set(id, state);
    state.spring.value
}

/// Opacity for a reveal value: fades in during the first half of the spring
/// and snaps to opaque once it arrives.
pub fn fade(k: f32) -> f32 {
    k.clamp(0.0, 1.0)
}

/// Vertical offset for a reveal value. The spring overshoot gives a small
/// upward bounce before the element settles.
pub fn rise(k: f32) -> f32 {
    (1.0 - k) * RISE
}

/// Runs `f` with the painter faded by `k` and translates `rect` by the reveal
/// rise, so panels, glass and their contents move as one piece.
pub fn with_fade<R>(ui: &mut Ui, k: f32, f: impl FnOnce(&mut Ui) -> R) -> R {
    let saved = ui.opacity;
    ui.opacity = saved * fade(k);
    let out = f(ui);
    ui.opacity = saved;
    out
}
