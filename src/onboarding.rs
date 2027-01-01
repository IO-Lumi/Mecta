//! First-launch tour in the spirit of the macOS setup assistant: a full-black
//! stage, the animated Apple Hello lettering with a language switcher, a
//! spring-staggered profile prompt, an optional Pro connection setup and a
//! calm loading hand-off into the app.

use std::f32::consts::TAU;
use std::net::IpAddr;
use std::time::Duration;

use rust_glass::accessibility::Role;
use rust_glass::context::Cursor;
use rust_glass::geometry::smoothstep;
use rust_glass::input::Key;
use rust_glass::prelude::*;

use crate::Mecta;
use crate::blocks;
use crate::hello_paths::{self, HELLO_VECTORS, VIEW_H, VIEW_W};
use crate::i18n::{self, Language, tr};
use crate::motion;
use crate::state::{APP_NAME, ConnectionMode, DnsMode, Engine, Experience, Persisted, Profile};
use crate::widgets::GlassButton;

/// Seconds each greeting stays on screen.
const GREETING_STEP: f64 = 3.0;
/// Seconds spent drawing the strokes of one greeting.
const DRAW_TIME: f64 = 1.45;

/// Cross-fade between onboarding steps: outgoing fade, then incoming fade.
const STEP_FADE_OUT: f32 = 0.22;
const STEP_TRANSITION: f32 = 0.56;
/// Closing dissolve of the tour into the app.
const EXIT_TIME: f64 = 0.72;
/// Fade-out of the overlay that carries the onboarding wash into the app.
pub const APP_VEIL_TIME: f64 = 0.55;
/// Time the loading ring and progress bar take to fill.
const LOAD_TIME: f64 = 1.6;

const STEP_HELLO: u8 = 0;
const STEP_PROFILE: u8 = 1;
const STEP_SETUP: u8 = 2;
const STEP_LOADING: u8 = 3;

/// Animated hand-off between two onboarding steps.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Transition {
    from: u8,
    to: u8,
    start: f64,
}

#[derive(Default)]
pub(crate) struct HelloCache {
    image: Option<ImageId>,
    index: usize,
    step: u32,
    w: u32,
    h: u32,
}

/// Screen shown while onboarding is not finished.
pub fn screen(ctx: &mut Context, app: &mut Mecta) {
    let screen = ctx.screen;
    let now = ctx.time;
    motion::begin(ctx, &app.state.prefs);

    // Finish a step hand-off once its timer ran out.
    if let Some(t) = app.onboarding_transition
        && (ctx.theme.reduce_motion || now - t.start >= STEP_TRANSITION as f64)
    {
        app.onboarding_step = t.to;
        app.onboarding_transition = None;
        if t.to == STEP_HELLO {
            app.onboarding_hello_at = now;
        }
        if t.to == STEP_SETUP {
            app.port_draft = app.state.connection.port.to_string();
            app.port_error = None;
            app.dns_error = None;
            app.dns_draft = (app.state.connection.dns == DnsMode::Custom)
                .then(|| app.state.connection.dns_custom.clone());
        }
        if t.to == STEP_LOADING {
            app.onboarding_load_at = Some(now);
        }
        motion::reset(ctx);
        ctx.request_relayout();
    }

    // Finish the closing dissolve: commit the profile, then let the app
    // appear underneath the fading veil.
    if let Some(start) = app.onboarding_exit_at
        && (ctx.theme.reduce_motion || now - start >= EXIT_TIME)
    {
        complete_finish(app, now);
        if ctx.theme.reduce_motion {
            app.onboarding_veil_at = None;
        }
        if let Some(img) = app.hello_cache.image.take() {
            ctx.remove_image(img);
        }
        app.onboarding_exit_at = None;
        ctx.set(Id::new("page-appear"), Spring::new(0.0));
        motion::reset(ctx);
        ctx.request_relayout();
        return;
    }

    // The loading step fills over `LOAD_TIME` and then dissolves into the app.
    if app.onboarding_step == STEP_LOADING
        && app.onboarding_transition.is_none()
        && app.onboarding_exit_at.is_none()
        && let Some(start) = app.onboarding_load_at
        && (ctx.theme.reduce_motion || now - start >= LOAD_TIME)
    {
        app.onboarding_exit_at = Some(now);
        ctx.request_relayout();
    }

    let layer = ctx.layer(Id::new("onboarding"), Order::Modal);

    // Pure black stage: the onboarding flow owns the entire window.
    {
        let mut p = ctx.painter(layer, screen);
        p.fill(screen, 0.0, Color::BLACK);
    }

    // Work out what to draw: a stable step, or one side of a cross-fade.
    let (step, opacity, dy, interactive) = if let Some(t) = app.onboarding_transition {
        let elapsed = ((now - t.start) as f32).clamp(0.0, STEP_TRANSITION);
        if elapsed < STEP_FADE_OUT {
            let p = elapsed / STEP_FADE_OUT;
            let ease = smoothstep(0.0, 1.0, p);
            (t.from, 1.0 - ease, -14.0 * ease, false)
        } else {
            let p = ((elapsed - STEP_FADE_OUT) / (STEP_TRANSITION - STEP_FADE_OUT)).clamp(0.0, 1.0);
            let ease = smoothstep(0.0, 1.0, p);
            (t.to, ease, 16.0 * (1.0 - ease), false)
        }
    } else if let Some(start) = app.onboarding_exit_at {
        let p = (((now - start) / EXIT_TIME) as f32).clamp(0.0, 1.0);
        let ease = smoothstep(0.0, 1.0, p);
        (app.onboarding_step, 1.0 - ease, -24.0 * ease, false)
    } else {
        (app.onboarding_step, 1.0, 0.0, true)
    };

    let mut ui = Ui::new(
        ctx,
        layer,
        Id::new("onboarding-ui"),
        screen.translate(vec2(0.0, dy)),
    );
    ui.spacing = 0.0;
    ui.opacity = opacity;
    match step {
        STEP_HELLO => hello_step(&mut ui, app, interactive),
        STEP_PROFILE => profile_step(&mut ui, app, interactive),
        STEP_SETUP => setup_step(&mut ui, app, interactive),
        _ => loading_step(&mut ui, app, interactive),
    }

    if app.onboarding_transition.is_some()
        || app.onboarding_exit_at.is_some()
        || app.onboarding_step == STEP_LOADING
    {
        ctx.request_repaint_after(Duration::from_millis(16));
    }
}

fn begin_transition(app: &mut Mecta, now: f64, to: u8) {
    if to == STEP_HELLO {
        app.onboarding_hello_at = now;
    }
    app.onboarding_transition = Some(Transition {
        from: app.onboarding_step,
        to,
        start: now,
    });
}

/// Rasterizes the current greeting SVG frame via `resvg` into an RGBA buffer.
fn render_hello_svg(svg: &str, out_w: u32, out_h: u32) -> Option<Vec<u8>> {
    let opt = resvg::usvg::Options::default();
    let tree = resvg::usvg::Tree::from_str(svg, &opt).ok()?;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(out_w, out_h)?;
    let sx = out_w as f32 / VIEW_W;
    let sy = out_h as f32 / VIEW_H;
    let transform = resvg::tiny_skia::Transform::from_scale(sx, sy);
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    Some(pixmap.data().to_vec())
}

/// Step 1: Apple Hello vector animation drawn stroke by stroke with the
/// interface language picker. Click, Enter or Space continues.
fn hello_step(ui: &mut Ui, app: &mut Mecta, interactive: bool) {
    let screen = ui.max_rect;
    let now = ui.ctx.time;
    let local = if ui.ctx.theme.reduce_motion {
        DRAW_TIME + 0.1
    } else {
        (now - app.onboarding_hello_at).max(0.0)
    };
    let index = ((local / GREETING_STEP).floor() as usize) % HELLO_VECTORS.len();
    let phase = (local / GREETING_STEP).fract() as f32;
    let step_secs = phase as f64 * GREETING_STEP;
    let vec_data = &HELLO_VECTORS[index];
    let accent_fill = ui.ctx.theme.fill(ui.ctx.theme.accent);

    // Repaint only while the word is being drawn or fading; sleep while it is held.
    let leave_at = 0.82 * GREETING_STEP;
    let wait = if step_secs < DRAW_TIME || step_secs >= leave_at {
        Duration::from_millis(16)
    } else {
        Duration::from_secs_f64(leave_at - step_secs)
    };
    if !ui.ctx.theme.reduce_motion {
        ui.ctx.request_repaint_after(wait);
    }

    let compact = screen.width() < 760.0 || screen.height() < 620.0;

    // The whole window is one large button, registered before the controls so
    // the language picker sits on top of it.
    let id = ui.make_id("onboarding-hello");
    let resp = if interactive {
        let r = ui.interact(id, screen, Sense::Click);
        ui.ctx.focusable(id);
        if let Some(node) = ui.access(id, Role::Button, screen) {
            node.label(tr("Начать знакомство", "Start the tour"));
        }
        Some(r)
    } else {
        None
    };
    if interactive && resp.as_ref().is_some_and(|r| r.hovered) {
        ui.ctx.cursor = Cursor::Pointer;
    }

    // Stagger the entrance: mark, lettering, language picker, hint.
    let k_mark = if interactive {
        motion::reveal(ui.ctx, "hello-mark")
    } else {
        1.0
    };
    let k_word = if interactive {
        motion::reveal(ui.ctx, "hello-word")
    } else {
        1.0
    };
    let k_lang = if interactive {
        motion::reveal(ui.ctx, "hello-language")
    } else {
        1.0
    };
    let k_hint = if interactive {
        motion::reveal(ui.ctx, "hello-hint")
    } else {
        1.0
    };

    let size = if compact { 50.0 } else { 68.0 };
    let mark = Rect::from_center_size(
        vec2(screen.center().x, screen.min.y + screen.height() * 0.16),
        Vec2::splat(size),
    )
    .translate(vec2(0.0, motion::rise(k_mark)));
    motion::with_fade(ui, k_mark, |ui| draw_app_icon(ui, app, mark));
    if let Some(t) = app.launch_at.filter(|_| app.state.prefs.effects.morph) {
        let progress = (now - t) as f32 * app.state.prefs.effects.speed / 0.62;
        crate::feedback::drops(ui.ctx, mark.center(), size, progress, false);
    }

    // Smooth pen progress: draw in, hold, fade out.
    let raw_draw = (step_secs / DRAW_TIME).clamp(0.0, 1.0) as f32;
    let draw_p = smoothstep(0.0, 1.0, raw_draw);
    let enter = smoothstep(0.0, 0.08, phase);
    let leave = 1.0 - smoothstep(0.82, 1.0, phase);
    let alpha = (enter * leave * motion::fade(k_word)).clamp(0.0, 1.0);

    let target_w = (screen.width() * if compact { 0.86 } else { 0.72 }).clamp(280.0, 960.0);
    let target_h = target_w * (VIEW_H / VIEW_W);
    let drift = (1.0 - leave) * 14.0;
    let word_center = vec2(
        screen.center().x,
        screen.center().y - if compact { 20.0 } else { 36.0 } - drift + motion::rise(k_word) * 0.5,
    );
    let word_rect = Rect::from_center_size(word_center, vec2(target_w, target_h));

    // Cap the raster size so software SVG rendering stays snappy.
    let px_w = target_w.round().clamp(1.0, 768.0) as u32;
    let px_h = ((px_w as f32) * (VIEW_H / VIEW_W))
        .round()
        .clamp(1.0, 496.0) as u32;
    let quant_step = (draw_p * 60.0).round() as u32;

    {
        let cache = &mut app.hello_cache;
        let needs_update = cache.image.is_none()
            || cache.index != index
            || cache.step != quant_step
            || cache.w != px_w
            || cache.h != px_h;

        if needs_update {
            let quantized_p = quant_step as f32 / 60.0;
            let svg = hello_paths::build_hello_svg(vec_data, quantized_p, "#FFFFFF");
            if let Some(rgba) = render_hello_svg(&svg, px_w, px_h) {
                if let Some(old) = cache.image.take() {
                    ui.ctx.remove_image(old);
                }
                cache.image = Some(ui.ctx.add_image(px_w, px_h, rgba));
                cache.index = index;
                cache.step = quant_step;
                cache.w = px_w;
                cache.h = px_h;
            }
        }

        if let Some(img) = cache.image {
            let uv = rust_glass::geometry::rect(0.0, 0.0, 1.0, 1.0);
            ui.painter()
                .image(word_rect, 0.0, img, uv, Color::WHITE.alpha(alpha));
        }
    }

    // Greeting word, language tag and app name under the lettering.
    let caption = format!(
        "{}  ·  {}  ·  {APP_NAME}",
        vec_data.label,
        vec_data.lang.to_uppercase()
    );
    let cap_style = TextStyle::new(if compact { 12.0 } else { 13.5 }).weight(Weight::Medium);
    let cap_l = ui.layout_text(&caption, &cap_style);
    let cap_y = word_center.y + target_h * 0.24 + if compact { 14.0 } else { 20.0 };
    let cap_rect = Rect::from_center_size(vec2(screen.center().x, cap_y), cap_l.size);
    ui.painter()
        .text_centered(cap_rect, &cap_l, Color::white(0.60 * alpha), 1.0);

    // Quiet progress dots.
    let dots_y = cap_rect.max.y + if compact { 18.0 } else { 24.0 };
    let spacing = 14.0;
    let total_w = (HELLO_VECTORS.len().saturating_sub(1)) as f32 * spacing;
    {
        let mut p = ui.painter();
        for i in 0..HELLO_VECTORS.len() {
            let c = vec2(
                screen.center().x - total_w * 0.5 + i as f32 * spacing,
                dots_y,
            );
            let selected = i == index;
            if selected {
                p.fill(
                    Rect::from_center_size(c, Vec2::splat(15.0)),
                    Corner::Capsule,
                    accent_fill.alpha(0.28 * alpha),
                );
            }
            p.fill(
                Rect::from_center_size(c, Vec2::splat(if selected { 5.5 } else { 4.0 })),
                Corner::Capsule,
                if selected {
                    Color::WHITE.alpha(0.95 * alpha)
                } else {
                    Color::white(0.28 * alpha)
                },
            );
        }
    }

    // Hint at the bottom: click anywhere or press Enter.
    let hint = ui.layout_text(
        tr("Нажмите, чтобы продолжить", "Click to continue"),
        &TextStyle::new(if compact { 13.0 } else { 15.0 }).weight(Weight::Medium),
    );
    let hint_rect = Rect::from_center_size(
        vec2(
            screen.center().x,
            screen.max.y - if compact { 40.0 } else { 64.0 },
        ),
        vec2(hint.size.x + 52.0, 48.0),
    );
    let lang_rect = Rect::from_center_size(
        vec2(
            screen.center().x,
            hint_rect.min.y - if compact { 46.0 } else { 58.0 },
        ),
        vec2(if compact { 188.0 } else { 220.0 }, 40.0),
    );
    let shown_lang = lang_rect.translate(vec2(0.0, motion::rise(k_lang)));
    let lang_surface = motion::with_fade(ui, k_lang, |ui| {
        let glass_id = ui.make_id("onboarding-lang-glass");
        ui.glass(
            glass_id,
            shown_lang,
            Corner::Capsule,
            ui.ctx.theme.thick,
            false,
        )
    });
    let mut lang_changed = false;
    motion::with_fade(ui, k_lang, |ui| {
        let inner = Rect::from_center_size(shown_lang.center(), shown_lang.size() - vec2(6.0, 4.0));
        ui.in_rect("onboarding-language", inner, |ui| {
            ui.surface = lang_surface;
            ui.spacing = 0.0;
            let mut idx = app.state.prefs.language.index();
            let r = ui.add(
                Segmented::new(&mut idx, &Language::LABELS)
                    .width(inner.width())
                    .scale(1.06),
            );
            if r.changed() {
                let lang = Language::from_index(idx);
                app.state.prefs.language = lang;
                i18n::set(lang);
                lang_changed = true;
            }
        });
    });
    if lang_changed {
        app.save();
        ui.ctx.request_relayout();
    }

    let shown_hint = hint_rect.translate(vec2(0.0, motion::rise(k_hint)));
    let glass_id = ui.make_id("continue-lens");
    motion::with_fade(ui, k_hint, |ui| {
        let surface = ui.glass(
            glass_id,
            shown_hint,
            Corner::Capsule,
            ui.ctx.theme.thick,
            false,
        );
        ui.painter()
            .text_centered(shown_hint, &hint, surface.text_color(), 1.0);
    });
    if interactive {
        ui.focus_ring(glass_id, shown_hint, Corner::Capsule);
    }

    let advance = interactive
        && (resp.as_ref().is_some_and(|r| r.clicked())
            || ui.ctx.input.take_key(Key::Enter)
            || ui.ctx.input.take_key(Key::Space));
    if advance
        && !lang_changed
        && app.onboarding_transition.is_none()
        && app.onboarding_exit_at.is_none()
    {
        let now = ui.ctx.time;
        begin_transition(app, now, STEP_PROFILE);
        ui.ctx.set_focus(None);
        ui.ctx.request_relayout();
    }
}

/// Small brand tile shown at the top of the setup cards.
fn draw_app_icon(ui: &mut Ui, app: &Mecta, area: Rect) {
    let accent_fill = ui.ctx.theme.fill(ui.ctx.theme.accent);
    let brand_end = ui.ctx.theme.fill(Color::hex(0x7C3AED));
    let brand_ink = if ui.ctx.theme.color_fills {
        Color::WHITE
    } else {
        crate::appearance::on_color(accent_fill)
    };
    let radius = area.width() * 0.25;
    let mut p = ui.painter();
    p.shadow(
        area.translate(vec2(0.0, 7.0)),
        radius,
        22.0,
        Color::black(0.34),
    );
    if let Some(image) = app.brand.logo {
        let uv = rust_glass::geometry::rect(0.0, 0.0, 1.0, 1.0);
        p.image(area, radius, image, uv, Color::WHITE);
        p.gradient(
            area,
            radius,
            Color::white(0.18),
            Color::white(0.0),
            vec2(0.3, 0.7),
        );
        p.stroke(area, radius, 1.1, Color::white(0.32));
    } else {
        p.gradient(
            area,
            radius,
            accent_fill.lerp(Color::WHITE, 0.26),
            brand_end,
            vec2(0.25, 1.0),
        );
        p.stroke(area, radius, 1.0, Color::white(0.32));
        p.icon(area.center(), area.width() * 0.50, Icon::Flash, brand_ink);
    }
}

fn draw_glass_card(ui: &mut Ui, card_rect: Rect, key: &str) {
    let card_id = ui.make_id(key);
    let _ = ui.glass(card_id, card_rect, 30.0, ui.ctx.theme.thick, false);
    let mut p = ui.painter();
    p.fill(card_rect, 30.0, Color::white(0.055));
    p.stroke(card_rect.shrink(0.75), 30.0, 1.0, Color::white(0.20));
    p.gradient(
        card_rect.shrink(1.0),
        29.0,
        Color::white(0.07),
        Color::white(0.0),
        vec2(0.0, 0.45),
    );
}

/// Step 2: name the first profile and pick how much of Mecta to show.
fn profile_step(ui: &mut Ui, app: &mut Mecta, interactive: bool) {
    let screen = ui.max_rect;
    let compact = screen.width() < 760.0 || screen.height() < 640.0;
    let side_by_side = !compact;

    let card_w = (screen.width() - if compact { 28.0 } else { 56.0 }).clamp(320.0, 780.0);
    let pad_x = if compact { 22.0 } else { 36.0 };
    let pad_y = if compact { 18.0 } else { 28.0 };
    let content_w = card_w - pad_x * 2.0;

    let icon_size = if compact { 40.0 } else { 52.0 };
    let gap_title = if compact { 8.0 } else { 12.0 };
    let gap_sub = if compact { 3.0 } else { 6.0 };
    let gap_section = if compact { 12.0 } else { 18.0 };
    let gap_label = 5.0;
    let gap_cards = if compact { 12.0 } else { 16.0 };
    let gap_footer = if compact { 12.0 } else { 18.0 };
    let card_gap = 8.0;
    let card_h = if compact { 64.0 } else { 118.0 };
    let field_h = 38.0;
    let footer_h = 49.0;

    let title_style = TextStyle::new(if compact { 21.0 } else { 28.0 }).weight(Weight::Bold);
    let title = ui.layout_text(
        tr("Создайте первый профиль", "Make your first profile"),
        &title_style,
    );
    let sub_text = tr(
        "Дайте профилю имя и выберите, как вы хотите подключаться. Это можно изменить позже.",
        "Name your profile and choose how you want to connect. You can change this later.",
    );
    let sub_style = TextStyle::new(if compact { 12.5 } else { 14.5 })
        .wrap(content_w * 0.86)
        .align(TextAlign::Center);
    let sub = ui.layout_text(sub_text, &sub_style);
    let label = ui.layout_text(
        tr("Название профиля", "Profile name"),
        &TextStyle::new(if compact { 11.5 } else { 12.5 }).weight(Weight::Semibold),
    );

    let cards_h = if side_by_side {
        card_h
    } else {
        card_h * 2.0 + card_gap
    };
    let content_h = icon_size
        + gap_title
        + title.size.y
        + gap_sub
        + sub.size.y
        + gap_section
        + label.size.y
        + gap_label
        + field_h
        + gap_cards
        + cards_h
        + gap_footer
        + footer_h;
    let card_h_total = content_h + pad_y * 2.0;
    let strip_room = if compact { 10.0 } else { 28.0 };
    let top = ((screen.height() - strip_room - card_h_total) * 0.5).max(8.0);
    let base_card = Rect::from_min_size(
        vec2(screen.center().x - card_w * 0.5, top),
        vec2(card_w, card_h_total),
    );

    let k_card = if interactive {
        motion::reveal(ui.ctx, "onboarding-profile-card")
    } else {
        1.0
    };
    let card_rect = base_card.translate(vec2(0.0, motion::rise(k_card)));

    let mut pick: Option<Experience> = None;
    let mut back_clicked = false;
    let selected = app.state.experience;

    motion::with_fade(ui, k_card, |ui| {
        draw_glass_card(ui, card_rect, "onboarding-card");
        let cx = card_rect.center().x;
        let left = card_rect.min.x + pad_x;
        let mut y = card_rect.min.y + pad_y;

        let k_icon = if interactive {
            motion::reveal(ui.ctx, "profile-icon")
        } else {
            1.0
        };
        let icon_rect = Rect::from_center_size(
            vec2(cx, y + icon_size * 0.5 + motion::rise(k_icon)),
            Vec2::splat(icon_size),
        );
        motion::with_fade(ui, k_icon, |ui| draw_app_icon(ui, app, icon_rect));
        y += icon_size + gap_title;

        let k_title = if interactive {
            motion::reveal(ui.ctx, "profile-title")
        } else {
            1.0
        };
        let title_rect = Rect::from_center_size(
            vec2(cx, y + title.size.y * 0.5 + motion::rise(k_title)),
            title.size,
        );
        motion::with_fade(ui, k_title, |ui| {
            ui.painter()
                .text_centered(title_rect, &title, Color::WHITE, 1.0);
        });
        y += title.size.y + gap_sub;

        let k_sub = if interactive {
            motion::reveal(ui.ctx, "profile-sub")
        } else {
            1.0
        };
        let sub_rect = Rect::from_center_size(
            vec2(cx, y + sub.size.y * 0.5 + motion::rise(k_sub)),
            sub.size,
        );
        motion::with_fade(ui, k_sub, |ui| {
            ui.painter().text(sub_rect.min, &sub, Color::white(0.68));
        });
        y += sub.size.y + gap_section;

        let k_label = if interactive {
            motion::reveal(ui.ctx, "profile-label")
        } else {
            1.0
        };
        motion::with_fade(ui, k_label, |ui| {
            ui.painter().text(
                vec2(left, y + motion::rise(k_label)),
                &label,
                Color::white(0.72),
            );
        });
        y += label.size.y + gap_label;

        let k_field = if interactive {
            motion::reveal(ui.ctx, "profile-field")
        } else {
            1.0
        };
        let field_w = if side_by_side {
            (content_w * 0.72).min(520.0)
        } else {
            content_w
        };
        let field_rect = Rect::from_min_size(
            vec2(cx - field_w * 0.5, y + motion::rise(k_field)),
            vec2(field_w, field_h),
        );
        motion::with_fade(ui, k_field, |ui| {
            ui.in_rect("onboarding-profile-name", field_rect, |ui| {
                ui.spacing = 0.0;
                let resp = ui.add(
                    TextEdit::new(&mut app.onboarding_name)
                        .hint(tr(
                            "Например, «Основной» или «Домашний»",
                            "For example, “Main” or “Home”",
                        ))
                        .width(field_w),
                );
                ui.ctx
                    .access_label(resp.id, tr("Название профиля", "Profile name"));
            });
        });
        y += field_h + gap_cards;

        if side_by_side {
            let gap = 12.0;
            let cw = (content_w - gap) * 0.5;
            for (i, mode) in Experience::ALL.into_iter().enumerate() {
                let r =
                    Rect::from_min_size(vec2(left + i as f32 * (cw + gap), y), vec2(cw, card_h));
                let k = if interactive {
                    motion::reveal(ui.ctx, ("profile-mode", mode.index()))
                } else {
                    1.0
                };
                let shown = r.translate(vec2(0.0, motion::rise(k)));
                let clicked = motion::with_fade(ui, k, |ui| {
                    mode_card(ui, mode, mode == selected, shown, false, interactive)
                });
                if clicked {
                    pick = Some(mode);
                }
            }
        } else {
            for (i, mode) in Experience::ALL.into_iter().enumerate() {
                let r = Rect::from_min_size(
                    vec2(left, y + i as f32 * (card_h + card_gap)),
                    vec2(content_w, card_h),
                );
                let k = if interactive {
                    motion::reveal(ui.ctx, ("profile-mode", mode.index()))
                } else {
                    1.0
                };
                let shown = r.translate(vec2(0.0, motion::rise(k)));
                let clicked = motion::with_fade(ui, k, |ui| {
                    mode_card(ui, mode, mode == selected, shown, true, interactive)
                });
                if clicked {
                    pick = Some(mode);
                }
            }
        }
        y += cards_h + gap_footer;

        let back_w = if compact { 104.0 } else { 122.0 };
        let k_back = if interactive {
            motion::reveal(ui.ctx, "profile-back")
        } else {
            1.0
        };
        let back_rect =
            Rect::from_min_size(vec2(left, y + motion::rise(k_back)), vec2(back_w, footer_h));
        back_clicked = motion::with_fade(ui, k_back, |ui| {
            ui.in_rect("onboarding-back", back_rect, |ui| {
                ui.spacing = 0.0;
                ui.align = Align::Center;
                ui.add(GlassButton::new(tr("Назад", "Back")).large().width(back_w))
                    .clicked()
            })
        });
    });

    if interactive {
        let now = ui.ctx.time;
        if back_clicked && app.onboarding_transition.is_none() && app.onboarding_exit_at.is_none() {
            begin_transition(app, now, STEP_HELLO);
            ui.ctx.set_focus(None);
            ui.ctx.request_relayout();
        } else if let Some(mode) = pick
            && app.onboarding_transition.is_none()
            && app.onboarding_exit_at.is_none()
        {
            app.state.experience = mode;
            app.pro_mode_toggle = mode.is_pro();
            let next = if mode.is_pro() {
                STEP_SETUP
            } else {
                STEP_LOADING
            };
            begin_transition(app, now, next);
            ui.ctx.set_focus(None);
            ui.ctx.request_relayout();
        }
    }
}

/// One of the two experience cards on the profile screen. Returns true when
/// the user picked it.
fn mode_card(
    ui: &mut Ui,
    mode: Experience,
    selected: bool,
    r: Rect,
    compact: bool,
    interactive: bool,
) -> bool {
    let id = ui.make_id(("onboarding-mode", mode.index()));
    let resp = ui.interact(id, r, Sense::Click);
    if interactive && resp.hovered {
        ui.ctx.cursor = Cursor::Pointer;
    }
    if let Some(node) = ui.access(id, Role::RadioButton, r) {
        node.label(Experience::localized_labels()[mode.index()])
            .selected(selected);
    }
    if interactive {
        ui.ctx.focusable(id);
    }
    let accent = ui.ctx.theme.accent;
    let accent_fill = ui.ctx.theme.fill(accent);
    let hover = ui
        .ctx
        .animate_bool(id.with("hover"), interactive && resp.hovered, Tuning::SNAP);
    let on = ui.ctx.animate_bool(id.with("on"), selected, Tuning::SNAP);

    let fill = Color::white(0.055)
        .lerp(Color::white(0.11), hover)
        .lerp(accent_fill.alpha(0.20), on);
    let border = Color::white(0.12)
        .lerp(Color::white(0.26), hover * (1.0 - on))
        .lerp(accent.alpha(0.92), on);
    let icon = match mode {
        Experience::Simple => Icon::Flash,
        Experience::Pro => Icon::Sliders,
    };
    let icon_fill = ui.ctx.theme.fill(match mode {
        Experience::Simple => Color::hex(0x22C55E),
        Experience::Pro => Color::hex(0x7C3AED),
    });
    let title = ui.layout_text(
        Experience::localized_labels()[mode.index()],
        &TextStyle::new(if compact { 16.0 } else { 18.5 }).weight(Weight::Semibold),
    );
    let detail_style = TextStyle::new(if compact { 11.5 } else { 12.5 })
        .wrap(r.width() - if compact { 96.0 } else { 74.0 });
    let detail = ui.layout_text(Experience::localized_details()[mode.index()], &detail_style);
    let badge = if mode == Experience::Simple {
        tr("Быстрый старт", "Quick start")
    } else {
        tr("Полный контроль", "Full control")
    };
    let badge_l = ui.layout_text(badge, &TextStyle::new(10.5).weight(Weight::Semibold));

    let mut p = ui.painter();
    p.shadow(
        r.translate(vec2(0.0, 4.0)),
        20.0,
        16.0,
        Color::black(0.14 + 0.10 * on),
    );
    p.fill(r, 20.0, fill);
    p.stroke(r.shrink(0.75), 20.0, 1.0 + on * 0.5, border);

    if compact {
        let size = 34.0;
        let b = Rect::from_center_size(
            vec2(r.min.x + 14.0 + size * 0.5, r.center().y),
            Vec2::splat(size),
        );
        p.gradient(
            b,
            10.0,
            icon_fill.lerp(Color::WHITE, 0.20),
            icon_fill,
            vec2(0.0, 1.0),
        );
        p.icon(b.center(), 18.0, icon, Color::WHITE);
        let tx = b.max.x + 12.0;
        let total_h = title.size.y + 2.0 + detail.size.y;
        let ty = r.center().y - total_h * 0.5;
        p.text(vec2(tx, ty), &title, Color::WHITE);
        p.text(
            vec2(tx, ty + title.size.y + 2.0),
            &detail,
            Color::white(0.68),
        );
        if selected {
            let circle =
                Rect::from_center_size(vec2(r.max.x - 22.0, r.center().y), Vec2::splat(20.0));
            p.fill(circle, Corner::Capsule, accent_fill);
            p.icon(
                circle.center(),
                12.0,
                Icon::Check,
                crate::appearance::on_color(accent_fill),
            );
        }
    } else {
        let size = 38.0;
        let b = Rect::from_min_size(vec2(r.min.x + 18.0, r.min.y + 16.0), Vec2::splat(size));
        p.gradient(
            b,
            11.0,
            icon_fill.lerp(Color::WHITE, 0.20),
            icon_fill,
            vec2(0.0, 1.0),
        );
        p.icon(b.center(), 20.0, icon, Color::WHITE);
        p.text(
            vec2(b.max.x + 12.0, b.center().y - title.size.y * 0.5),
            &title,
            Color::WHITE,
        );
        let pill_w = badge_l.size.x + 16.0;
        let pill = Rect::from_min_size(
            vec2(r.max.x - 18.0 - pill_w, b.center().y - 11.0),
            vec2(pill_w, 22.0),
        );
        p.fill(pill, Corner::Capsule, Color::white(0.10));
        p.text_centered(pill, &badge_l, Color::white(0.76), 1.0);
        let detail_y = r.min.y + 16.0 + size + 10.0;
        p.text(vec2(r.min.x + 18.0, detail_y), &detail, Color::white(0.68));
        if selected {
            let circle =
                Rect::from_center_size(vec2(r.max.x - 26.0, r.max.y - 24.0), Vec2::splat(20.0));
            p.fill(circle, Corner::Capsule, accent_fill);
            p.icon(
                circle.center(),
                12.0,
                Icon::Check,
                crate::appearance::on_color(accent_fill),
            );
        }
    }

    interactive && resp.clicked
}

/// One labeled segmented control in the Pro setup card, aligned to the right.
fn segment_row(
    ui: &mut Ui,
    area: Rect,
    label: &str,
    compact: bool,
    width: f32,
    selected: &mut usize,
    labels: &[&str],
) -> bool {
    let label_l = ui.layout_text(
        label,
        &TextStyle::new(if compact { 13.0 } else { 14.0 }).weight(Weight::Medium),
    );
    let control = Rect::from_center_size(
        vec2(area.max.x - width * 0.5, area.center().y),
        vec2(width, 34.0),
    );
    ui.painter().text(
        vec2(area.min.x + 2.0, area.center().y - label_l.size.y * 0.5),
        &label_l,
        Color::white(0.92),
    );
    let before = *selected;
    ui.in_rect(("onboarding-seg", label), control, |ui| {
        ui.spacing = 0.0;
        ui.add(Segmented::new(selected, labels).width(width));
    });
    *selected != before
}

/// Step 3: engine, mode, DNS and local proxy port for people who want the
/// full connection surface right away.
fn setup_step(ui: &mut Ui, app: &mut Mecta, interactive: bool) {
    let screen = ui.max_rect;
    let compact = screen.width() < 760.0 || screen.height() < 640.0;

    let card_w = (screen.width() - if compact { 28.0 } else { 56.0 }).clamp(320.0, 760.0);
    let pad_x = if compact { 20.0 } else { 34.0 };
    let pad_y = if compact { 16.0 } else { 24.0 };
    let content_w = card_w - pad_x * 2.0;

    let icon_size = if compact { 32.0 } else { 42.0 };
    let gap_title = if compact { 6.0 } else { 10.0 };
    let gap_sub = if compact { 2.0 } else { 4.0 };
    let gap_section = if compact { 10.0 } else { 18.0 };
    let row_h = if compact { 38.0 } else { 44.0 };
    let gap_row = if compact { 6.0 } else { 8.0 };
    let custom_h = if compact { 36.0 } else { 38.0 };
    let note_h = if compact { 30.0 } else { 34.0 };
    let gap_note = if compact { 4.0 } else { 6.0 };
    let gap_footer = if compact { 10.0 } else { 14.0 };
    let footer_h = 49.0;

    let title = ui.layout_text(
        tr("Настройте подключение", "Set up your connection"),
        &TextStyle::new(if compact { 21.0 } else { 28.0 }).weight(Weight::Bold),
    );
    let sub = ui.layout_text(
        tr(
            "Движок, режим, DNS и порт. Всё это можно изменить позже в настройках.",
            "Engine, mode, DNS and port. You can change these later in Settings.",
        ),
        &TextStyle::new(if compact { 12.5 } else { 14.5 })
            .wrap(content_w * 0.88)
            .align(TextAlign::Center),
    );

    let content_h = icon_size
        + gap_title
        + title.size.y
        + gap_sub
        + sub.size.y
        + gap_section
        + row_h
        + gap_row
        + row_h
        + gap_row
        + row_h
        + custom_h
        + gap_row
        + row_h
        + gap_note
        + note_h
        + gap_footer
        + footer_h;
    let card_h_total = content_h + pad_y * 2.0;
    let strip_room = if compact { 10.0 } else { 26.0 };
    let top = ((screen.height() - strip_room - card_h_total) * 0.5).max(8.0);
    let base_card = Rect::from_min_size(
        vec2(screen.center().x - card_w * 0.5, top),
        vec2(card_w, card_h_total),
    );

    let k_card = if interactive {
        motion::reveal(ui.ctx, "onboarding-setup-card")
    } else {
        1.0
    };
    let card_rect = base_card.translate(vec2(0.0, motion::rise(k_card)));

    let engine_w = (content_w - 120.0).clamp(160.0, 260.0);
    let mode_w = (content_w - 100.0).clamp(180.0, 330.0);
    let dns_w = (content_w - 84.0).clamp(220.0, 430.0);

    let mut back_clicked = false;
    let mut continue_clicked = false;

    motion::with_fade(ui, k_card, |ui| {
        draw_glass_card(ui, card_rect, "onboarding-setup");
        let cx = card_rect.center().x;
        let left = card_rect.min.x + pad_x;
        let mut y = card_rect.min.y + pad_y;

        let k_icon = if interactive {
            motion::reveal(ui.ctx, "setup-icon")
        } else {
            1.0
        };
        let icon_rect = Rect::from_center_size(
            vec2(cx, y + icon_size * 0.5 + motion::rise(k_icon)),
            Vec2::splat(icon_size),
        );
        motion::with_fade(ui, k_icon, |ui| draw_app_icon(ui, app, icon_rect));
        y += icon_size + gap_title;

        let k_title = if interactive {
            motion::reveal(ui.ctx, "setup-title")
        } else {
            1.0
        };
        let title_rect = Rect::from_center_size(
            vec2(cx, y + title.size.y * 0.5 + motion::rise(k_title)),
            title.size,
        );
        motion::with_fade(ui, k_title, |ui| {
            ui.painter()
                .text_centered(title_rect, &title, Color::WHITE, 1.0);
        });
        y += title.size.y + gap_sub;

        let k_sub = if interactive {
            motion::reveal(ui.ctx, "setup-sub")
        } else {
            1.0
        };
        let sub_rect = Rect::from_center_size(
            vec2(cx, y + sub.size.y * 0.5 + motion::rise(k_sub)),
            sub.size,
        );
        motion::with_fade(ui, k_sub, |ui| {
            ui.painter().text(sub_rect.min, &sub, Color::white(0.68));
        });
        y += sub.size.y + gap_section;

        // Engine.
        let mut engine_idx = app.state.connection.engine.index();
        let k_engine = if interactive {
            motion::reveal(ui.ctx, "setup-engine")
        } else {
            1.0
        };
        let row = Rect::from_min_size(
            vec2(left, y + motion::rise(k_engine)),
            vec2(content_w, row_h),
        );
        let changed = motion::with_fade(ui, k_engine, |ui| {
            segment_row(
                ui,
                row,
                tr("Движок", "Engine"),
                compact,
                engine_w,
                &mut engine_idx,
                &Engine::LABELS,
            )
        });
        if changed {
            app.state.connection.engine = Engine::from_index(engine_idx);
            app.runner.clear_error();
            ui.ctx.request_relayout();
        }
        y += row_h + gap_row;

        // Connection mode.
        let mut mode_idx = app.state.connection.mode.index();
        let mode_labels = ConnectionMode::localized_labels();
        let k_mode = if interactive {
            motion::reveal(ui.ctx, "setup-mode")
        } else {
            1.0
        };
        let row = Rect::from_min_size(vec2(left, y + motion::rise(k_mode)), vec2(content_w, row_h));
        let changed = motion::with_fade(ui, k_mode, |ui| {
            segment_row(
                ui,
                row,
                tr("Режим", "Mode"),
                compact,
                mode_w,
                &mut mode_idx,
                &mode_labels,
            )
        });
        if changed {
            app.state.connection.mode = ConnectionMode::from_index(mode_idx);
            app.runner.clear_error();
            ui.ctx.request_relayout();
        }
        y += row_h + gap_row;

        // DNS server.
        let dns_current = if app.dns_draft.is_some() {
            DnsMode::Custom
        } else {
            app.state.connection.dns
        };
        let mut dns_idx = dns_current.index();
        let dns_labels = DnsMode::localized_labels();
        let k_dns = if interactive {
            motion::reveal(ui.ctx, "setup-dns")
        } else {
            1.0
        };
        let row = Rect::from_min_size(vec2(left, y + motion::rise(k_dns)), vec2(content_w, row_h));
        let changed = motion::with_fade(ui, k_dns, |ui| {
            segment_row(ui, row, "DNS", compact, dns_w, &mut dns_idx, &dns_labels)
        });
        if changed {
            app.dns_error = None;
            let selected = DnsMode::from_index(dns_idx);
            if selected == DnsMode::Custom {
                app.state.connection.dns = DnsMode::Custom;
                if app.dns_draft.is_none() {
                    app.dns_draft = Some(app.state.connection.dns_custom.clone());
                }
            } else {
                app.state.connection.dns = selected;
                app.dns_draft = None;
            }
            ui.ctx.request_relayout();
        }
        y += row_h;

        // Custom DNS field, or a quiet summary for the built-in resolvers.
        let k_custom = if interactive {
            motion::reveal(ui.ctx, "setup-dns-extra")
        } else {
            1.0
        };
        let custom_rect = Rect::from_min_size(
            vec2(left, y + motion::rise(k_custom)),
            vec2(content_w, custom_h),
        );
        let custom_dns = app.state.connection.dns == DnsMode::Custom;
        motion::with_fade(ui, k_custom, |ui| {
            if custom_dns {
                let field_w = dns_w.min(content_w);
                let field_rect = Rect::from_center_size(
                    vec2(custom_rect.max.x - field_w * 0.5, custom_rect.center().y),
                    vec2(field_w, 36.0),
                );
                let default_custom = app.state.connection.dns_custom.clone();
                let changed_draft = {
                    let draft = app.dns_draft.get_or_insert(default_custom);
                    let resp = ui.in_rect("onboarding-dns", field_rect, |ui| {
                        ui.spacing = 0.0;
                        ui.add(
                            TextEdit::new(draft)
                                .hint(tr("IP-адрес DNS", "DNS IP address"))
                                .icon(Icon::Link)
                                .width(field_w),
                        )
                    });
                    ui.ctx.access_label(resp.id, tr("Адрес DNS", "DNS address"));
                    resp.changed()
                };
                if changed_draft {
                    app.dns_error = None;
                }
            } else {
                let info = format!(
                    "{}  ·  {}",
                    tr("DNS через прокси", "DNS via proxy"),
                    app.state.connection.dns_server()
                );
                let info_l =
                    ui.layout_text(&info, &TextStyle::new(if compact { 12.0 } else { 12.5 }));
                let pos = vec2(
                    custom_rect.max.x - info_l.size.x - 2.0,
                    custom_rect.center().y - info_l.size.y * 0.5,
                );
                ui.painter().text(pos, &info_l, Color::white(0.48));
            }
        });
        y += custom_h + gap_row;

        // Local proxy port.
        let k_port = if interactive {
            motion::reveal(ui.ctx, "setup-port")
        } else {
            1.0
        };
        let port_row =
            Rect::from_min_size(vec2(left, y + motion::rise(k_port)), vec2(content_w, row_h));
        let port_label = ui.layout_text(
            tr("Порт", "Port"),
            &TextStyle::new(if compact { 13.0 } else { 14.0 }).weight(Weight::Medium),
        );
        let field_w: f32 = if compact { 132.0 } else { 168.0 };
        let field_w = field_w.min((content_w - port_label.size.x - 24.0).max(90.0));
        motion::with_fade(ui, k_port, |ui| {
            ui.painter().text(
                vec2(
                    port_row.min.x + 2.0,
                    port_row.center().y - port_label.size.y * 0.5,
                ),
                &port_label,
                Color::white(0.92),
            );
            let field_rect = Rect::from_center_size(
                vec2(port_row.max.x - field_w * 0.5, port_row.center().y),
                vec2(field_w, 36.0),
            );
            let changed_draft = {
                let resp = ui.in_rect("onboarding-port", field_rect, |ui| {
                    ui.spacing = 0.0;
                    ui.add(
                        TextEdit::new(&mut app.port_draft)
                            .hint("7890")
                            .icon(Icon::Sliders)
                            .width(field_w),
                    )
                });
                ui.ctx.access_label(resp.id, tr("Порт", "Port"));
                resp.changed()
            };
            if changed_draft {
                app.port_error = None;
            }
        });
        y += row_h + gap_note;

        // One quiet line for a hint or a validation message.
        let k_note = if interactive {
            motion::reveal(ui.ctx, "setup-note")
        } else {
            1.0
        };
        let note_rect = Rect::from_min_size(
            vec2(left + 2.0, y + motion::rise(k_note)),
            vec2(content_w - 4.0, note_h),
        );
        motion::with_fade(ui, k_note, |ui| {
            let error = match (&app.port_error, &app.dns_error) {
                (Some(a), Some(b)) => Some(format!("{a}  ·  {b}")),
                (Some(a), None) => Some(a.clone()),
                (None, Some(b)) => Some(b.clone()),
                (None, None) => None,
            };
            let is_error = error.is_some();
            let (text, color) = if let Some(err) = error {
                let danger = blocks::danger_color(ui);
                (err, danger)
            } else {
                let hint = match app.state.connection.engine {
                    Engine::Xray => tr(
                        "Xray занимает порт и порт + 1 для SOCKS и HTTP.",
                        "Xray uses port and port + 1 for SOCKS and HTTP.",
                    ),
                    Engine::SingBox => tr(
                        "Локальный SOCKS/HTTP-прокси на 127.0.0.1.",
                        "Local SOCKS/HTTP proxy on 127.0.0.1.",
                    ),
                };
                (hint.to_string(), Color::white(0.48))
            };
            let style = TextStyle::new(if compact { 11.5 } else { 12.0 })
                .weight(if is_error {
                    Weight::Medium
                } else {
                    Weight::Regular
                })
                .wrap(note_rect.width());
            let layout = ui.layout_text(&text, &style);
            ui.painter().text(
                vec2(note_rect.min.x, note_rect.center().y - layout.size.y * 0.5),
                &layout,
                color,
            );
        });
        y += note_h + gap_footer;

        // Footer: Back and Continue.
        let back_w = if compact { 104.0 } else { 122.0 };
        let continue_w = if compact { 150.0 } else { 178.0 };
        let k_back = if interactive {
            motion::reveal(ui.ctx, "setup-back")
        } else {
            1.0
        };
        let back_rect =
            Rect::from_min_size(vec2(left, y + motion::rise(k_back)), vec2(back_w, footer_h));
        back_clicked = motion::with_fade(ui, k_back, |ui| {
            ui.in_rect("onboarding-setup-back", back_rect, |ui| {
                ui.spacing = 0.0;
                ui.align = Align::Center;
                ui.add(GlassButton::new(tr("Назад", "Back")).large().width(back_w))
                    .clicked()
            })
        });
        let k_continue = if interactive {
            motion::reveal(ui.ctx, "setup-continue")
        } else {
            1.0
        };
        let continue_rect = Rect::from_min_size(
            vec2(
                card_rect.max.x - pad_x - continue_w,
                y + motion::rise(k_continue),
            ),
            vec2(continue_w, footer_h),
        );
        continue_clicked = motion::with_fade(ui, k_continue, |ui| {
            ui.in_rect("onboarding-setup-continue", continue_rect, |ui| {
                ui.spacing = 0.0;
                ui.align = Align::Center;
                ui.add(
                    GlassButton::new(tr("Продолжить", "Continue"))
                        .icon(Icon::ChevronRight)
                        .prominent()
                        .large()
                        .width(continue_w),
                )
                .clicked()
            })
        });
    });

    if interactive {
        let now = ui.ctx.time;
        if back_clicked && app.onboarding_transition.is_none() && app.onboarding_exit_at.is_none() {
            begin_transition(app, now, STEP_PROFILE);
            ui.ctx.set_focus(None);
            ui.ctx.request_relayout();
        } else if continue_clicked
            && app.onboarding_transition.is_none()
            && app.onboarding_exit_at.is_none()
        {
            if validate_setup(app) {
                begin_transition(app, now, STEP_LOADING);
                ui.ctx.set_focus(None);
            }
            ui.ctx.request_relayout();
        }
    }
}

/// Checks the Pro setup fields and stores them into the connection prefs.
fn validate_setup(app: &mut Mecta) -> bool {
    let mut ok = true;
    let port = app
        .port_draft
        .trim()
        .parse::<u16>()
        .ok()
        .filter(|port| (1024..=65534).contains(port));
    match port {
        Some(_) => app.port_error = None,
        None => {
            app.port_error = Some(
                tr(
                    "Порт должен быть числом от 1024 до 65534.",
                    "Port must be a number from 1024 to 65534.",
                )
                .into(),
            );
            ok = false;
        }
    }
    let mut custom_dns = None;
    if app.state.connection.dns == DnsMode::Custom {
        let draft = app
            .dns_draft
            .clone()
            .unwrap_or_else(|| app.state.connection.dns_custom.clone());
        match draft.trim().parse::<IpAddr>() {
            Ok(ip) => {
                app.dns_error = None;
                custom_dns = Some(ip.to_string());
            }
            Err(_) => {
                app.dns_error = Some(
                    tr(
                        "Введите адрес IPv4 или IPv6.",
                        "Enter an IPv4 or IPv6 address.",
                    )
                    .into(),
                );
                ok = false;
            }
        }
    } else {
        app.dns_error = None;
    }
    if !ok {
        return false;
    }
    if let Some(port) = port {
        app.state.connection.port = port;
    }
    if app.state.connection.dns == DnsMode::Custom
        && let Some(ip) = custom_dns
    {
        app.state.connection.dns_custom = ip;
        app.dns_draft = None;
    }
    app.runner.clear_error();
    app.save();
    true
}

/// Step 4: animated ring and progress bar while the first profile comes
/// together, then a soft dissolve into the app.
fn loading_step(ui: &mut Ui, app: &Mecta, interactive: bool) {
    let screen = ui.max_rect;
    let now = ui.ctx.time;
    let compact = screen.width() < 760.0 || screen.height() < 560.0;
    let start = app.onboarding_load_at.unwrap_or(now);
    let raw = if ui.ctx.theme.reduce_motion {
        1.0
    } else {
        ((now - start) / LOAD_TIME).clamp(0.0, 1.0) as f32
    };
    let eased = 1.0 - (1.0 - raw).powi(3);
    let accent = ui.ctx.theme.accent;
    let accent_fill = ui.ctx.theme.fill(accent);

    let ring_d = if compact { 122.0 } else { 154.0 };
    let ring_w = if compact { 4.5 } else { 5.5 };
    let status_h = if compact { 24.0 } else { 28.0 };
    let sub_h = 18.0;
    let gap_ring_status = if compact { 20.0 } else { 28.0 };
    let gap_status_sub = if compact { 4.0 } else { 6.0 };
    let gap_bar = if compact { 16.0 } else { 22.0 };
    let bar_h = 6.0;
    let bar_w = (screen.width() * 0.48).clamp(220.0, 340.0);

    let group_h = ring_d + gap_ring_status + status_h + gap_status_sub + sub_h + gap_bar + bar_h;
    let top = ((screen.height() - group_h) * 0.5).max(18.0);
    let cx = screen.center().x;

    let k_ring = if interactive {
        motion::reveal(ui.ctx, "loading-ring")
    } else {
        1.0
    };
    let k_status = if interactive {
        motion::reveal(ui.ctx, "loading-status")
    } else {
        1.0
    };
    let k_sub = if interactive {
        motion::reveal(ui.ctx, "loading-sub")
    } else {
        1.0
    };
    let k_bar = if interactive {
        motion::reveal(ui.ctx, "loading-bar")
    } else {
        1.0
    };

    let reduce_motion = ui.ctx.theme.reduce_motion;
    let ring_center = vec2(cx, top + ring_d * 0.5 + motion::rise(k_ring));
    motion::with_fade(ui, k_ring, |ui| {
        let pulse = 0.5 + 0.5 * (now as f32 * 3.4).sin();
        {
            let mut p = ui.painter();
            p.arc(
                ring_center,
                ring_d * 0.5,
                ring_w,
                0.0,
                TAU,
                Color::white(0.11),
                Color::white(0.11),
            );
            if eased > 0.001 {
                let radius = ring_d * 0.5;
                let cap = ring_w / (radius - ring_w * 0.5);
                let sweep = (eased * TAU).min(TAU - cap * 0.35);
                p.arc(
                    ring_center,
                    radius,
                    ring_w,
                    -TAU / 4.0,
                    sweep,
                    accent.lerp(Color::WHITE, 0.35),
                    accent,
                );
            }
            if !reduce_motion {
                let spin = now as f32 * 1.9;
                p.arc(
                    ring_center,
                    ring_d * 0.5 - ring_w * 1.2,
                    ring_w * 0.55,
                    spin,
                    0.75,
                    Color::white(0.0),
                    Color::white(0.26),
                );
            }
            let logo = ring_d * 0.40 * (1.0 + 0.04 * pulse);
            let glow = Rect::from_center_size(ring_center, Vec2::splat(logo * 1.4));
            p.shadow(
                glow,
                logo * 0.3,
                26.0 + 8.0 * pulse,
                accent_fill.alpha(0.14 + 0.12 * pulse),
            );
        }
        let logo = ring_d * 0.40 * (1.0 + 0.04 * pulse);
        let logo_rect = Rect::from_center_size(ring_center, Vec2::splat(logo));
        draw_app_icon(ui, app, logo_rect);
    });

    let dots = if ui.ctx.theme.reduce_motion {
        0
    } else {
        1 + ((now * 2.8) as usize % 3)
    };
    let status = match raw {
        x if x < 0.34 => tr("Готовим профиль", "Preparing your profile"),
        x if x < 0.70 => tr("Настраиваем подключение", "Setting up the connection"),
        _ => tr("Почти готово", "Almost ready"),
    };
    let status_text = format!("{status}{}", ".".repeat(dots));
    let status_layout = ui.layout_text(
        &status_text,
        &TextStyle::new(if compact { 17.0 } else { 20.0 }).weight(Weight::Semibold),
    );
    let status_center = vec2(
        cx,
        top + ring_d + gap_ring_status + status_h * 0.5 + motion::rise(k_status),
    );
    let status_rect = Rect::from_center_size(status_center, status_layout.size);
    motion::with_fade(ui, k_status, |ui| {
        ui.painter()
            .text_centered(status_rect, &status_layout, Color::white(0.96), 1.0);
    });

    let sub_layout = ui.layout_text(
        tr("Это займёт пару секунд", "This will only take a moment"),
        &TextStyle::new(if compact { 12.5 } else { 13.5 }),
    );
    let sub_center = vec2(
        cx,
        top + ring_d
            + gap_ring_status
            + status_h
            + gap_status_sub
            + sub_h * 0.5
            + motion::rise(k_sub),
    );
    let sub_rect = Rect::from_center_size(sub_center, sub_layout.size);
    motion::with_fade(ui, k_sub, |ui| {
        ui.painter()
            .text_centered(sub_rect, &sub_layout, Color::white(0.55), 1.0);
    });

    let bar_center = vec2(
        cx,
        top + ring_d
            + gap_ring_status
            + status_h
            + gap_status_sub
            + sub_h
            + gap_bar
            + bar_h * 0.5
            + motion::rise(k_bar),
    );
    let bar_rect = Rect::from_center_size(bar_center, vec2(bar_w, bar_h));
    motion::with_fade(ui, k_bar, |ui| {
        let mut p = ui.painter();
        p.fill(bar_rect, Corner::Capsule, Color::white(0.12));
        if eased > 0.001 {
            let fill_w = (bar_w * eased).max(bar_h);
            let fill = Rect::from_min_size(bar_rect.min, vec2(fill_w, bar_h));
            p.gradient(
                fill,
                Corner::Capsule,
                accent_fill.lerp(Color::WHITE, 0.25),
                accent_fill,
                vec2(1.0, 0.0),
            );
        }
    });
    let progress_id = ui.make_id("onboarding-loading-progress");
    if let Some(node) = ui.access(progress_id, Role::ProgressIndicator, bar_rect) {
        node.label(tr("Настройка Mecta", "Setting up Mecta"))
            .numeric(eased as f64, 0.0, 1.0, None);
    }

    if !ui.ctx.theme.reduce_motion && app.onboarding_exit_at.is_none() {
        ui.ctx.request_repaint_after(Duration::from_millis(16));
    }
}

/// Commits the chosen mode, profile name, language and connection settings
/// after the closing animation.
fn complete_finish(app: &mut Mecta, now: f64) {
    let name = app.onboarding_name.trim().to_string();
    let name = if name.is_empty() {
        tr("Мой профиль", "My profile").to_string()
    } else {
        name
    };
    let id = app.state.next_profile_id();
    let experience = app.state.experience;
    let prefs = app.state.prefs.clone();
    let connection = app.state.connection.clone();
    app.state = Persisted {
        experience,
        onboarded: true,
        prefs,
        connection: connection.clone(),
        ..Persisted::default()
    };
    app.state.profiles = vec![Profile {
        id,
        name,
        connection,
        ..Profile::default()
    }];
    let first = app.state.profiles[0].clone();
    app.state.adopt_profile(&first);
    app.onboarding_step = STEP_HELLO;
    app.onboarding_transition = None;
    app.onboarding_load_at = None;
    app.onboarding_name.clear();
    app.port_error = None;
    app.dns_error = None;
    app.dns_draft = None;
    app.pro_mode_toggle = app.state.experience.is_pro();
    app.profile_name_draft = app
        .state
        .active_profile()
        .map(|p| p.name.clone())
        .unwrap_or_else(|| tr("Мой профиль", "My profile").into());
    app.save();
    app.port_draft = app.state.connection.port.to_string();
    app.tab = 0;
    app.onboarding_hello_at = now;
    app.onboarding_veil_at = Some(now);
}

/// Applies the chosen mode and profile name immediately.
#[allow(dead_code)]
pub fn finish(app: &mut Mecta) {
    let now = 0.0;
    complete_finish(app, now);
}
