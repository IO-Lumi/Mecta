//! Entrance waves, with a clock for the active page and a separate one for
//! the settings detail. Relayout passes at the same time give identical poses.

use rust_glass::prelude::*;
use std::hash::Hash;
use std::time::Duration;

use crate::state::UiPrefs;

const PAGE: &str = "motion-page-start";
const SECTION: &str = "motion-section-start";
const WAVE: &str = "motion-wave";

#[derive(Clone, Copy)]
struct Wave {
    start: f64,
    order: u32,
    delay: f32,
    tuning: Tuning,
    enabled: bool,
}

pub fn page_offset(ctx: &mut Context, tab: usize, prefs: &UiPrefs) -> Vec2 {
    let target = tab as f32;
    let id = Id::new("page-position");
    if ctx.theme.reduce_motion || !prefs.effects.morph {
        ctx.set(id, Spring::new(target));
        return Vec2::ZERO;
    }
    let position = ctx.animate(id, target, prefs.effects.spring());
    let delta = (target - position).clamp(-1., 1.);
    vec2(21. * delta, 3. * delta.abs())
}

pub fn begin(ctx: &mut Context, prefs: &UiPrefs) {
    let start = ctx.try_get(Id::new(PAGE)).unwrap_or(f64::NEG_INFINITY);
    let fx = &prefs.effects;
    ctx.set(
        Id::new(WAVE),
        Wave {
            start,
            order: 0,
            delay: 0.031 * fx.stagger / fx.speed,
            tuning: fx.spring(),
            enabled: fx.morph && !prefs.reduce_motion,
        },
    );
}

/// Keep the tabs and page title in place when only the detail changes.
pub fn detail(ctx: &mut Context) {
    let Some(mut wave) = ctx.try_get::<Wave>(Id::new(WAVE)) else {
        return;
    };
    let section = ctx.try_get(Id::new(SECTION)).unwrap_or(f64::NEG_INFINITY);
    if section > wave.start {
        wave.start = section;
        wave.order = 0;
        ctx.set(Id::new(WAVE), wave);
    }
}

pub fn reset(ctx: &mut Context) {
    ctx.set(Id::new(PAGE), ctx.motion.time);
    ctx.request_repaint();
}

pub fn reset_detail(ctx: &mut Context) {
    ctx.set(Id::new(SECTION), ctx.motion.time);
    ctx.request_repaint();
}

#[derive(Clone, Copy)]
struct Cue {
    wave: f64,
    at: f64,
    tuning: Tuning,
}

/// Measure from the triggering event, never from process startup. A cue keeps
/// its original slot when other controls collapse or appear mid-transition.
pub fn reveal(ctx: &mut Context, key: impl Hash) -> f32 {
    let Some(mut wave) = ctx.try_get::<Wave>(Id::new(WAVE)) else {
        return 1.0;
    };
    if !wave.enabled || !wave.start.is_finite() || ctx.motion.time - wave.start > 2.5 {
        return 1.0;
    }
    let id = Id::new(("motion-cue", key));
    let cue = ctx
        .try_get::<Cue>(id)
        .filter(|c| c.wave == wave.start)
        .unwrap_or_else(|| {
            let delay = wave.order.min(6) as f32 * wave.delay;
            let cue = Cue {
                wave: wave.start,
                at: wave.start + f64::from(delay),
                tuning: wave.tuning,
            };
            ctx.set(id, cue);
            cue
        });
    wave.order += 1;
    ctx.set(Id::new(WAVE), wave);
    let elapsed = ctx.motion.time - cue.at;
    if elapsed < 0.0 {
        ctx.request_repaint_after(Duration::from_secs_f64(-elapsed));
        return 0.0;
    }
    spring_at(ctx, elapsed as f32, cue.tuning)
}

fn spring_at(ctx: &mut Context, seconds: f32, tuning: Tuning) -> f32 {
    let mut spring = Spring::new(0.0);
    if spring.step(1.0, tuning, seconds.max(0.0)) {
        ctx.request_repaint();
    }
    spring.value
}

/// Chrome only enters on window show. It remains stable while switching tabs.
pub fn chrome(ctx: &mut Context, app: &crate::Mecta) -> f32 {
    match app.launch_at {
        Some(at) if app.state.prefs.effects.morph && !ctx.theme.reduce_motion => spring_at(
            ctx,
            (ctx.motion.time - at) as f32,
            app.state.prefs.effects.spring(),
        ),
        _ => 1.0,
    }
}

/// A retargetable colour spring. Channels share the same tuning and begin
/// at the requested colour on first use, including cold launch.
pub fn color(ctx: &mut Context, id: Id, to: Color, speed: f32) -> Color {
    let tuning = Tuning::new(0.33 / speed, 1.0);
    let mut channels: [Spring; 3] = ctx.get(id);
    for (s, target) in channels.iter_mut().zip([to.r, to.g, to.b]) {
        if ctx.theme.reduce_motion {
            s.set(target);
        } else if s.step(target, tuning, ctx.dt) {
            ctx.request_repaint();
        }
    }
    ctx.set(id, channels);
    Color::rgba(
        channels[0].value,
        channels[1].value,
        channels[2].value,
        to.a,
    )
}

pub fn fade(k: f32) -> f32 {
    // Let the surface be visible early, before the spring comes to rest.
    1.0 - (1.0 - k.clamp(0.0, 1.0)).powi(2)
}

pub fn rise(k: f32) -> f32 {
    (1.0 - k) * 15.0
}

pub fn with_fade<R>(ui: &mut Ui, k: f32, f: impl FnOnce(&mut Ui) -> R) -> R {
    let saved = ui.opacity;
    ui.opacity = saved * fade(k);
    let out = f(ui);
    ui.opacity = saved;
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn late_waves_keep_stagger_and_do_not_restart_the_header() {
        let mut ctx = Context::new();
        let prefs = UiPrefs::default();
        ctx.begin_frame(vec2(800., 600.), 1., 90., &[]);
        reset(&mut ctx);
        begin(&mut ctx, &prefs);
        assert_eq!(reveal(&mut ctx, "title"), 0.);
        assert_eq!(reveal(&mut ctx, "body"), 0.);
        ctx.end_frame();
        ctx.begin_frame(vec2(800., 600.), 1., 90.02, &[]);
        begin(&mut ctx, &prefs);
        assert!(reveal(&mut ctx, "title") > 0.);
        assert_eq!(reveal(&mut ctx, "body"), 0.);
        ctx.end_frame();
        ctx.begin_frame(vec2(800., 600.), 1., 98., &[]);
        reset_detail(&mut ctx);
        begin(&mut ctx, &prefs);
        assert_eq!(reveal(&mut ctx, "title"), 1.);
        detail(&mut ctx);
        assert_eq!(reveal(&mut ctx, "body"), 0.);
        ctx.end_frame();
    }

    #[test]
    fn motion_off_skips_delays() {
        let mut ctx = Context::new();
        let prefs = UiPrefs {
            reduce_motion: true,
            ..Default::default()
        };
        reset(&mut ctx);
        begin(&mut ctx, &prefs);
        assert_eq!(reveal(&mut ctx, 0), 1.);
        assert_eq!(reveal(&mut ctx, 1), 1.);
    }
}
