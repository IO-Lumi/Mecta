//! First-launch tour inspired by the macOS setup assistant: real Apple Hello
//! single-line vector lettering animated via `resvg` + `stroke-dashoffset`,
//! followed by a clean frosted glass setup card for choosing the mode and
//! naming the first profile.

use std::cell::RefCell;
use std::time::Duration;

use rust_glass::accessibility::Role;
use rust_glass::context::Cursor;
use rust_glass::geometry::smoothstep;
use rust_glass::input::Key;
use rust_glass::prelude::*;

use crate::hello_paths::{self, HELLO_VECTORS, VIEW_H, VIEW_W};
use crate::i18n::tr;
use crate::state::{APP_NAME, Experience, Persisted, Profile};
use crate::widgets::GlassButton;
use crate::Mecta;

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

/// Animated hand-off between two onboarding steps.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Transition {
    from: u8,
    to: u8,
    start: f64,
}

#[derive(Default)]
struct HelloCache {
    image: Option<ImageId>,
    index: usize,
    step: u32,
    w: u32,
    h: u32,
}

thread_local! {
    static HELLO_CACHE: RefCell<HelloCache> = RefCell::new(HelloCache::default());
}

/// Screen shown while onboarding is not finished.
pub fn screen(ctx: &mut Context, app: &mut Mecta) {
    let screen = ctx.screen;
    let now = ctx.time;

    // Finish a step hand-off once its timer ran out.
    if let Some(t) = app.onboarding_transition
        && now - t.start >= STEP_TRANSITION as f64
    {
        app.onboarding_step = t.to;
        app.onboarding_transition = None;
        ctx.request_relayout();
    }

    // Finish the closing dissolve: commit the profile, then let the app
    // appear underneath the fading veil.
    if let Some(start) = app.onboarding_exit_at
        && now - start >= EXIT_TIME
    {
        complete_finish(app, now);
        app.onboarding_exit_at = None;
        ctx.set(Id::new("page-appear"), Spring::new(0.0));
        ctx.request_relayout();
        return;
    }

    let layer = ctx.layer(Id::new("onboarding"), Order::Modal);

    // Subtle frosted backdrop wash so the vector lettering and glass card stay crisp.
    {
        let dark = ctx.theme.dark;
        let mut p = ctx.painter(layer, screen);
        p.fill(
            screen,
            0.0,
            Color::black(if dark { 0.36 } else { 0.55 }),
        );
        p.gradient(
            screen,
            0.0,
            Color::black(if dark { 0.14 } else { 0.04 }),
            Color::black(if dark { 0.52 } else { 0.32 }),
            vec2(0.0, 1.0),
        );
    }

    // Work out what to draw: a stable step, or one side of a cross-fade.
    let (step, opacity, dy, interactive) = if let Some(t) = app.onboarding_transition {
        let elapsed = ((now - t.start) as f32).clamp(0.0, STEP_TRANSITION);
        if elapsed < STEP_FADE_OUT {
            let p = elapsed / STEP_FADE_OUT;
            let ease = smoothstep(0.0, 1.0, p);
            (t.from, 1.0 - ease, -14.0 * ease, false)
        } else {
            let p = ((elapsed - STEP_FADE_OUT) / (STEP_TRANSITION - STEP_FADE_OUT))
                .clamp(0.0, 1.0);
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
    if step == 0 {
        hello_step(&mut ui, app, interactive);
    } else {
        mode_step(&mut ui, app, interactive);
    }

    if app.onboarding_transition.is_some() || app.onboarding_exit_at.is_some() {
        ctx.request_repaint_after(Duration::from_millis(16));
    }
}

fn begin_transition(app: &mut Mecta, now: f64, to: u8) {
    if to == 0 {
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

/// Step 1: Apple Hello vector animation drawn stroke by stroke.
/// Click, Enter or Space continues.
fn hello_step(ui: &mut Ui, app: &mut Mecta, interactive: bool) {
    let screen = ui.max_rect;
    let now = ui.ctx.time;
    let local = (now - app.onboarding_hello_at).max(0.0);
    let index = ((local / GREETING_STEP).floor() as usize) % HELLO_VECTORS.len();
    let phase = (local / GREETING_STEP).fract() as f32;
    let step_secs = phase as f64 * GREETING_STEP;
    let vec_data = &HELLO_VECTORS[index];
    let accent = ui.ctx.theme.accent;

    // Repaint only while the word is being drawn or fading; sleep while it is held.
    let leave_at = 0.82 * GREETING_STEP;
    let wait = if step_secs < DRAW_TIME || step_secs >= leave_at {
        Duration::from_millis(16)
    } else {
        Duration::from_secs_f64(leave_at - step_secs)
    };
    ui.ctx.request_repaint_after(wait);

    let compact = screen.width() < 760.0 || screen.height() < 620.0;

    // Smooth pen progress: draw in, hold, fade out.
    let raw_draw = (step_secs / DRAW_TIME).clamp(0.0, 1.0) as f32;
    let draw_p = smoothstep(0.0, 1.0, raw_draw);
    let enter = smoothstep(0.0, 0.08, phase);
    let leave = 1.0 - smoothstep(0.82, 1.0, phase);
    let alpha = (enter * leave).clamp(0.0, 1.0);

    let target_w = (screen.width() * if compact { 0.86 } else { 0.72 }).clamp(280.0, 960.0);
    let target_h = target_w * (VIEW_H / VIEW_W);
    let drift = (1.0 - leave) * 14.0;
    let word_center = vec2(
        screen.center().x,
        screen.center().y - if compact { 20.0 } else { 36.0 } - drift,
    );
    let word_rect = Rect::from_center_size(word_center, vec2(target_w, target_h));

    // Cap the raster size so software SVG rendering stays snappy.
    let px_w = target_w.round().clamp(1.0, 768.0) as u32;
    let px_h = ((px_w as f32) * (VIEW_H / VIEW_W)).round().clamp(1.0, 496.0) as u32;
    let quant_step = (draw_p * 60.0).round() as u32;

    HELLO_CACHE.with(|cell| {
        let mut cache = cell.borrow_mut();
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
    });

    // Language tag and app name under the lettering.
    let caption = format!("{}  ·  {APP_NAME}", vec_data.lang);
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
                    accent.alpha(0.28 * alpha),
                );
            }
            p.fill(
                Rect::from_center_size(c, Vec2::splat(if selected { 5.5 } else { 4.0 })),
                Corner::Capsule,
                if selected {
                    Color::WHITE.alpha(0.95 * alpha)
                } else {
                    Color::white(0.28)
                },
            );
        }
    }

    // Hint at the bottom: click anywhere or press Enter.
    let hint = ui.layout_text(
        tr("Нажмите, чтобы продолжить", "Click to continue"),
        &TextStyle::new(if compact { 13.0 } else { 15.0 }).weight(Weight::Medium),
    );
    let pulse = 0.72;
    let hint_rect = Rect::from_center_size(
        vec2(
            screen.center().x,
            screen.max.y - if compact { 32.0 } else { 54.0 },
        ),
        hint.size,
    );
    ui.painter()
        .text_centered(hint_rect, &hint, Color::white(pulse), 1.0);

    // The whole window is one large button.
    let id = ui.make_id("onboarding-hello");
    let resp = ui.interact(id, screen, Sense::Click);
    if interactive && resp.hovered {
        ui.ctx.cursor = Cursor::Pointer;
    }
    if interactive {
        ui.ctx.focusable(id);
    }
    if let Some(node) = ui.access(id, Role::Button, screen) {
        node.label(tr("Начать знакомство", "Start the tour"));
    }
    let advance = interactive
        && (resp.clicked()
            || ui.ctx.input.take_key(Key::Enter)
            || ui.ctx.input.take_key(Key::Space));
    if advance && app.onboarding_transition.is_none() && app.onboarding_exit_at.is_none() {
        let now = ui.ctx.time;
        begin_transition(app, now, 1);
        ui.ctx.set_focus(None);
        ui.ctx.request_relayout();
    }
}

/// Small brand tile shown at the top of the setup card.
fn draw_app_icon(ui: &mut Ui, app: &Mecta, area: Rect) {
    let accent = ui.ctx.theme.accent;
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
            accent.lerp(Color::WHITE, 0.26),
            Color::hex(0x7C3AED),
            vec2(0.25, 1.0),
        );
        p.stroke(area, radius, 1.0, Color::white(0.32));
        p.icon(area.center(), area.width() * 0.50, Icon::Flash, Color::WHITE);
    }
}

/// Step 2: macOS-style setup card for the mode, profile name and start.
fn mode_step(ui: &mut Ui, app: &mut Mecta, interactive: bool) {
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
    let gap_cards = if compact { 10.0 } else { 18.0 };
    let gap_field = if compact { 10.0 } else { 18.0 };
    let card_gap = 8.0;
    let card_h = if compact { 64.0 } else { 124.0 };
    let field_h = if compact { 38.0 } else { 44.0 };
    let footer_h = 49.0;

    let title_style = TextStyle::new(if compact { 21.0 } else { 28.0 }).weight(Weight::Bold);
    let title = ui.layout_text(
        tr("Добро пожаловать в Mecta", "Welcome to Mecta"),
        &title_style,
    );
    let sub_text = tr(
        "Выберите, как вам удобнее подключаться. Режим и профиль можно изменить в любой момент.",
        "Choose how you prefer to connect. You can change the mode and profile at any time.",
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
        + gap_cards
        + cards_h
        + gap_field
        + label.size.y
        + 5.0
        + field_h
        + gap_field
        + footer_h;
    let card_h_total = content_h + pad_y * 2.0;
    let strip_room = if compact { 12.0 } else { 30.0 };
    let top = ((screen.height() - strip_room - card_h_total) * 0.5).max(8.0);
    let card_rect = Rect::from_min_size(
        vec2(screen.center().x - card_w * 0.5, top),
        vec2(card_w, card_h_total),
    );

    // Liquid-glass setup card.
    let card_id = ui.make_id("onboarding-card");
    let _ = ui.glass(card_id, card_rect, 30.0, Material::THICK, false);
    {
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

    let cx = card_rect.center().x;
    let left = card_rect.min.x + pad_x;
    let mut y = card_rect.min.y + pad_y;

    let icon_rect = Rect::from_center_size(vec2(cx, y + icon_size * 0.5), Vec2::splat(icon_size));
    draw_app_icon(ui, app, icon_rect);
    y += icon_size + gap_title;

    let title_rect = Rect::from_center_size(vec2(cx, y + title.size.y * 0.5), title.size);
    ui.painter()
        .text_centered(title_rect, &title, Color::WHITE, 1.0);
    y += title.size.y + gap_sub;
    let sub_rect = Rect::from_center_size(vec2(cx, y + sub.size.y * 0.5), sub.size);
    ui.painter()
        .text(sub_rect.min, &sub, Color::white(0.68));
    y += sub.size.y + gap_cards;

    if side_by_side {
        let gap = 12.0;
        let cw = (content_w - gap) * 0.5;
        for (i, mode) in Experience::ALL.into_iter().enumerate() {
            let r = Rect::from_min_size(
                vec2(left + i as f32 * (cw + gap), y),
                vec2(cw, card_h),
            );
            mode_card(ui, app, mode, r, false, interactive);
        }
    } else {
        for (i, mode) in Experience::ALL.into_iter().enumerate() {
            let r = Rect::from_min_size(
                vec2(left, y + i as f32 * (card_h + card_gap)),
                vec2(content_w, card_h),
            );
            mode_card(ui, app, mode, r, true, interactive);
        }
    }
    y += cards_h + gap_field;

    ui.painter()
        .text(vec2(left, y), &label, Color::white(0.72));
    y += label.size.y + 5.0;
    let field_w = if side_by_side {
        (content_w * 0.72).min(520.0)
    } else {
        content_w
    };
    let field_rect = Rect::from_min_size(
        vec2(cx - field_w * 0.5, y),
        vec2(field_w, field_h),
    );
    ui.in_rect("onboarding-profile-name", field_rect, |ui| {
        ui.add(
            TextEdit::new(&mut app.onboarding_name)
                .hint(tr(
                    "Например, «Основной» или «Домашний»",
                    "For example, “Main” or “Home”",
                ))
                .width(field_w),
        );
    });
    y += field_h + gap_field;

    let back_w = if compact { 104.0 } else { 122.0 };
    let start_w = if compact { 152.0 } else { 196.0 };
    let back_rect = Rect::from_min_size(vec2(left, y), vec2(back_w, footer_h));
    let back_clicked = ui.in_rect("onboarding-back", back_rect, |ui| {
        ui.align = Align::Center;
        ui.add(GlassButton::new(tr("Назад", "Back")).large().width(back_w))
            .clicked()
    });
    let start_rect = Rect::from_min_size(
        vec2(card_rect.max.x - pad_x - start_w, y),
        vec2(start_w, footer_h),
    );
    let start_clicked = ui.in_rect("onboarding-start", start_rect, |ui| {
        ui.align = Align::Center;
        ui.add(
            GlassButton::new(tr("Начать", "Start"))
                .icon(Icon::ChevronRight)
                .prominent()
                .large()
                .width(start_w),
        )
        .clicked()
    });

    if !compact {
        let words: Vec<&str> = HELLO_VECTORS.iter().map(|v| v.label).collect();
        let strip = words.join("  ·  ");
        let strip_l = ui.layout_text(&strip, &TextStyle::new(11.5));
        let sr = Rect::from_center_size(
            vec2(screen.center().x, screen.max.y - 22.0),
            strip_l.size,
        );
        ui.painter()
            .text_centered(sr, &strip_l, Color::white(0.32), 1.0);
    }

    let enter = interactive && ui.ctx.input.take_key(Key::Enter);
    if interactive && back_clicked {
        let now = ui.ctx.time;
        begin_transition(app, now, 0);
        ui.ctx.set_focus(None);
        ui.ctx.request_relayout();
    } else if interactive && (start_clicked || enter) {
        if app.onboarding_transition.is_none() && app.onboarding_exit_at.is_none() {
            app.onboarding_exit_at = Some(ui.ctx.time);
            ui.ctx.set_focus(None);
            ui.ctx.request_relayout();
        }
    }
}

/// One of the two mode cards on the setup screen.
fn mode_card(
    ui: &mut Ui,
    app: &mut Mecta,
    mode: Experience,
    r: Rect,
    compact: bool,
    interactive: bool,
) {
    let id = ui.make_id(("onboarding-mode", mode.index()));
    let resp = ui.interact(id, r, Sense::Click);
    if interactive && resp.hovered {
        ui.ctx.cursor = Cursor::Pointer;
    }
    let selected = app.state.experience == mode;
    if let Some(node) = ui.access(id, Role::RadioButton, r) {
        node.label(Experience::localized_labels()[mode.index()])
            .selected(selected);
    }
    if interactive {
        ui.ctx.focusable(id);
    }
    let accent = ui.ctx.theme.accent;
    let hover = ui
        .ctx
        .animate_bool(id.with("hover"), interactive && resp.hovered, Tuning::SNAP);
    let on = ui.ctx.animate_bool(id.with("on"), selected, Tuning::SNAP);

    let fill = Color::white(0.055)
        .lerp(Color::white(0.11), hover)
        .lerp(accent.alpha(0.20), on);
    let border = Color::white(0.12)
        .lerp(Color::white(0.26), hover * (1.0 - on))
        .lerp(accent.alpha(0.92), on);
    let icon = match mode {
        Experience::Simple => Icon::Flash,
        Experience::Pro => Icon::Sliders,
    };
    let icon_color = match mode {
        Experience::Simple => Color::hex(0x22C55E),
        Experience::Pro => Color::hex(0x7C3AED),
    };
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
            icon_color.lerp(Color::WHITE, 0.20),
            icon_color,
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
            p.fill(circle, Corner::Capsule, accent);
            p.icon(circle.center(), 12.0, Icon::Check, Color::WHITE);
        }
    } else {
        let size = 38.0;
        let b = Rect::from_min_size(vec2(r.min.x + 18.0, r.min.y + 16.0), Vec2::splat(size));
        p.gradient(
            b,
            11.0,
            icon_color.lerp(Color::WHITE, 0.20),
            icon_color,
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
            let circle = Rect::from_center_size(
                vec2(r.max.x - 26.0, r.max.y - 24.0),
                Vec2::splat(20.0),
            );
            p.fill(circle, Corner::Capsule, accent);
            p.icon(circle.center(), 12.0, Icon::Check, Color::WHITE);
        }
    }
    drop(p);
    if interactive && resp.clicked {
        app.state.experience = mode;
        app.pro_mode_toggle = mode.is_pro();
        ui.ctx.request_relayout();
    }
}

/// Commits the chosen mode and profile name after the closing animation.
fn complete_finish(app: &mut Mecta, now: f64) {
    let name = app.onboarding_name.trim().to_string();
    let name = if name.is_empty() {
        tr("Мой профиль", "My profile").to_string()
    } else {
        name
    };
    let id = app.state.next_profile_id();
    app.state = Persisted {
        experience: app.state.experience,
        onboarded: true,
        ..Persisted::default()
    };
    app.state.profiles = vec![Profile {
        id,
        name,
        ..Profile::default()
    }];
    let first = app.state.profiles[0].clone();
    app.state.adopt_profile(&first);
    app.onboarding_step = 0;
    app.onboarding_transition = None;
    app.onboarding_name.clear();
    app.pro_mode_toggle = app.state.experience.is_pro();
    app.profile_name_draft = app
        .state
        .active_profile()
        .map(|p| p.name.clone())
        .unwrap_or_else(|| tr("Мой профиль", "My profile").into());
    app.state.save();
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