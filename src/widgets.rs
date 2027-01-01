//! Shared custom widgets: subscription rows, glass buttons, color choices
//! and text helpers.

use std::rc::Rc;
use std::time::Duration;

use rust_glass::Painter;
use rust_glass::accessibility::{Action, Role};
use rust_glass::context::Cursor;
use rust_glass::prelude::*;
use rust_glass::text::{TextLayout, TextStyle};
use rust_glass::widgets::button::tinted;
use rust_glass::widgets::press::PressEffect;

use crate::blocks;
use crate::i18n::{self, tr};
use crate::state::{Server, Subscription, TileSize};

/// Family name of the bundled Apple-like interface font.
pub const UI_FONT: &str = "Inter";

/// Display cut of the interface face. Keep smaller text at its native spacing.
pub fn display_style(size: f32) -> TextStyle {
    TextStyle::new(size)
        .weight(Weight::Bold)
        .tracking(if size >= 26. { -0.035 } else { -0.022 })
}

/// Registers the bundled fonts and switches the interface to Inter.
/// Safe to call once during app setup.
pub fn load_fonts(ctx: &mut Context) {
    for bytes in [
        &include_bytes!("../assets/fonts/Inter-Regular.ttf")[..],
        &include_bytes!("../assets/fonts/Inter-Medium.ttf")[..],
        &include_bytes!("../assets/fonts/Inter-SemiBold.ttf")[..],
        &include_bytes!("../assets/fonts/Inter-Bold.ttf")[..],
        &include_bytes!("../assets/fonts/Emoji.ttf")[..],
        &include_bytes!("../assets/fonts/Pacifico-Regular.ttf")[..],
    ] {
        ctx.text.add_font(bytes.to_vec());
    }
    ctx.text.sans = UI_FONT.to_string();
}

/// The surface of a [`GlassButton`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GlassButtonKind {
    /// Neutral liquid glass that adapts to what is behind it.
    Glass,
    /// Accent colored glass for the main action.
    Prominent,
    /// Glass tinted with a color, for destructive actions.
    Tinted(Color),
}

/// A button that is always drawn as its own piece of liquid glass, even on
/// top of a glass panel. The stock `Button` falls back to a flat fill there,
/// which turned icon actions and sheet footers into plain discs; this one
/// swells, refracts and catches the rim light wherever it sits.
pub struct GlassButton<'a> {
    label: &'a str,
    icon: Option<Icon>,
    kind: GlassButtonKind,
    height_scale: f32,
    font: f32,
    icon_size: f32,
    pad: f32,
    width: Option<f32>,
    label_scale: f32,
    label_alpha: f32,
}

impl<'a> GlassButton<'a> {
    /// Creates a neutral glass button with a label.
    pub fn new(label: &'a str) -> Self {
        Self {
            label,
            icon: None,
            kind: GlassButtonKind::Glass,
            height_scale: 1.0,
            font: 14.0,
            icon_size: 17.0,
            pad: 15.0,
            width: None,
            label_scale: 1.0,
            label_alpha: 1.0,
        }
    }

    /// Round button that only shows an icon.
    pub fn icon_only(icon: Icon) -> Self {
        Self {
            icon: Some(icon),
            ..Self::new("")
        }
    }

    /// Shows `icon` before the label.
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Uses the accent color, for the main action.
    pub fn prominent(mut self) -> Self {
        self.kind = GlassButtonKind::Prominent;
        self
    }

    /// Uses glass tinted with `color`.
    pub fn tinted(mut self, color: Color) -> Self {
        self.kind = GlassButtonKind::Tinted(color);
        self
    }

    /// Uses the small size.
    pub fn small(mut self) -> Self {
        self.height_scale = 0.8;
        self.font = 12.0;
        self.icon_size = 14.0;
        self.pad = 11.0;
        self
    }

    /// Uses the large size.
    pub fn large(mut self) -> Self {
        self.height_scale = 1.36;
        self.font = 16.0;
        self.icon_size = 21.0;
        self.pad = 22.0;
        self
    }

    /// Makes the button exactly `width` points wide.
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// Scales and fades only the label, for animated status text inside a
    /// stable button capsule.
    pub fn label_motion(mut self, scale: f32, alpha: f32) -> Self {
        self.label_scale = scale;
        self.label_alpha = alpha;
        self
    }
}

impl Widget for GlassButton<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let h = ui.ctx.theme.control_height * self.height_scale;
        let st = TextStyle::new(self.font).weight(Weight::Semibold);
        let text = (!self.label.is_empty()).then(|| ui.layout_text(self.label, &st));
        let tw = text.as_ref().map_or(0.0, |t| t.size.x);
        let gap = if self.icon.is_some() && text.is_some() {
            7.0
        } else {
            0.0
        };
        let iw = if self.icon.is_some() {
            self.icon_size
        } else {
            0.0
        };
        let w = if text.is_none() {
            h
        } else {
            tw + gap + iw + self.pad * 2.0
        };
        let w = self.width.unwrap_or(w);
        let rect = ui.allocate(vec2(w, h));
        let id = ui.next_id();
        let r = ui.interact(id, rect, Sense::Click);
        if let Some(n) = ui.access(id, Role::Button, rect) {
            n.label(if self.label.is_empty() {
                self.icon.map_or("", Icon::name)
            } else {
                self.label
            });
        }
        if ui.enabled {
            ui.ctx.focusable(id);
        }
        if r.hovered && ui.enabled {
            ui.ctx.cursor = Cursor::Pointer;
        }

        let strength = if ui.enabled { 1.0 } else { 0.0 };
        let gel = PressEffect::update(ui.ctx, &r, strength);
        let on_glass = ui.surface.is_glass();
        let accent = ui.ctx.theme.accent;
        let fills = ui.ctx.theme.color_fills;
        let fill = match self.kind {
            GlassButtonKind::Prominent if fills => Some(accent),
            GlassButtonKind::Tinted(c) if fills => Some(c),
            _ => None,
        };
        // With colored fills turned off, semantic buttons stay readable
        // through their label and icon ink instead of a colored surface.
        let semantic_ink = if fills {
            None
        } else {
            match self.kind {
                GlassButtonKind::Prominent => Some(accent),
                GlassButtonKind::Tinted(c) => Some(c),
                GlassButtonKind::Glass => None,
            }
        };

        // Start from the button material of the theme. On a glass panel the
        // drop shadow is softened so it does not smear across the panel, and
        // the rim gets a touch brighter so the button still reads as glass.
        let mut m = ui.ctx.theme.regular;
        if on_glass {
            m.shadow *= 0.55;
            m.shadow_radius *= 0.72;
            m.shadow_y *= 0.6;
            m.rim *= 1.08;
        }
        if let Some(c) = fill {
            m = tinted(m, c);
            m.shadow *= 0.75;
        }
        let mut g = Glass::new(gel.rect, Corner::Capsule, m);
        let a = ui.ctx.prepare_glass(id, &mut g, true);
        gel.apply(&mut g);
        // A soft hover light, so clear glass answers the pointer too.
        let hover_light = 0.018 * gel.hover;
        g.brightness = (g.brightness + hover_light).min(1.0);
        let color = fill
            .map(crate::appearance::on_color)
            .or(semantic_ink)
            .unwrap_or_else(|| a.surface().text_color());

        let c = gel.rect.center();
        let face = if ui.enabled && ui.ctx.quality != Quality::Low {
            gel.face_lens(&ui.ctx.theme)
        } else {
            None
        };
        let total = (tw + gap + iw) * gel.scale;
        let mut x = c.x - total * 0.5;
        let mut p = ui.painter();
        p.glass(&g);
        if let Some(i) = self.icon {
            p.icon(
                vec2(x + iw * gel.scale * 0.5, c.y),
                self.icon_size * gel.scale,
                i,
                color,
            );
            x += (iw + gap) * gel.scale;
        }
        if let Some(t) = &text {
            let tr = Rect::from_center_size(vec2(x + tw * gel.scale * 0.5, c.y), t.size);
            p.text_centered(
                tr,
                t,
                color.alpha(self.label_alpha),
                gel.scale * self.label_scale,
            );
        }

        if let Some(face) = face {
            p.glass(&face);
        }
        ui.focus_ring(id, gel.rect, Corner::Capsule);
        r
    }
}

/// Draws the moving selection ring of a single-choice group around the
/// chosen item. `target` is the rectangle the ring surrounds. The ring glides
/// on a spring, so jumping from the first choice to the last (or back) still
/// crosses every choice in between.
pub fn selection_ring(ui: &mut Ui, id: Id, target: Rect, corner: Corner, color: Color) {
    let spring = ui
        .ctx
        .animate_vec2(id, target.center(), Tuning::new(0.42, 0.68));
    let v = spring.velocity();
    // Stretch a little along the path so the ring feels liquid on the way.
    let k = (v.x.abs() / 1600.0).min(0.22);
    let size = vec2(
        target.width() * (1.0 + k),
        target.height() * (1.0 - k * 0.35),
    );
    let ring = Rect::from_center_size(spring.value(), size);
    let mut p = ui.painter();
    p.stroke(ring, corner, 2.0, color);
    if k > 0.01 {
        p.stroke(
            ring.expand(k * 2.5),
            corner,
            1.0,
            color.fade(0.20 * (k / 0.22)),
        );
    }
}

/// Alert in the middle of the window whose buttons are drawn as glass on top
/// of the dialog. Returns the index of the clicked button; the last one is
/// the primary action. Mirrors [`rust_glass::widgets::dialog::alert`], which
/// paints its buttons as flat fills on the dialog glass.
pub fn glass_alert(
    ctx: &mut Context,
    id: Id,
    open: &mut bool,
    title: &str,
    message: &str,
    buttons: &[&str],
) -> Option<usize> {
    let mut out = None;
    let interactive = *open;
    modal(ctx, id, open, 374.0, |ui| {
        ui.align = Align::Center;
        let badge = ui.allocate(Vec2::splat(46.0));
        let danger = blocks::danger_color(ui);
        let badge_fill = ui.ctx.theme.fill(danger.alpha(0.13));
        ui.painter().fill(badge, Corner::Capsule, badge_fill);
        ui.painter()
            .icon(badge.center(), 24.0, Icon::Warning, danger);
        ui.subheading(title);
        let c = ui.surface.secondary_color();
        let st = TextStyle::new(ui.ctx.theme.body_size).align(TextAlign::Center);
        ui.styled_text(message, st, c);
        ui.space(8.0);
        let n = buttons.len().max(1);
        let gap = 10.0;
        let bw = (ui.available_width() - gap * (n as f32 - 1.0)) / n as f32;
        ui.spacing = gap;
        ui.horizontal(|ui| {
            for (i, b) in buttons.iter().enumerate() {
                let button = if i + 1 == n {
                    GlassButton::new(b).tinted(Color::hex(0xd83346)).width(bw)
                } else {
                    GlassButton::new(b).width(bw)
                };
                if ui.add(button).clicked() && interactive {
                    out = Some(i);
                }
            }
        });
    });
    if out.is_some() {
        *open = false;
    }
    out
}

/// Height of a one-row subscription block.
pub const TILE_HEIGHT: f32 = 144.0;
/// How long a block has to be held to open the size control, in seconds.
const HOLD_SECONDS: f64 = 0.45;
/// How far the pointer may wander while holding, in points.
const HOLD_SLOP: f32 = 9.0;

/// What the user asked to do with a subscription block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TileAction {
    /// Nothing happened.
    None,
    /// Make this subscription active.
    Select,
    /// Download its servers again.
    Refresh,
    /// Open the editor for this subscription.
    Edit,
    /// Ask to delete this subscription.
    Delete,
    /// The block was held long enough to open the size control.
    LongPress,
    /// Pick a new size for the block.
    Resize(TileSize),
    /// Leave the size control without changing anything.
    CancelResize,
}

/// Progress of a press that is turning into a long press.
#[derive(Clone, Copy, Default)]
struct HoldState {
    started: Option<f64>,
    fired: bool,
    origin: Vec2,
}

#[derive(Clone, Copy)]
pub struct TileState<'a> {
    pub active: bool,
    pub live: bool,
    pub loading: bool,
    pub error: Option<&'a str>,
    pub resizing: bool,
    pub prefs: &'a crate::state::UiPrefs,
    pub timings: &'a crate::latency::Timings,
}

/// One subscription as its own glass block in the home grid.
pub fn subscription_tile(
    ui: &mut Ui,
    sub: &Subscription,
    rect: Rect,
    state: TileState<'_>,
) -> TileAction {
    let TileState {
        active,
        live,
        loading,
        error,
        resizing,
        prefs,
        timings,
    } = state;
    let fx = &prefs.effects;
    let id = ui.make_id(("subscription", sub.id));
    let resp = ui.interact(id, rect, Sense::Click);
    if resp.hovered {
        ui.ctx.cursor = Cursor::Pointer;
    }
    ui.ctx.focusable(id);
    if let Some(node) = ui.access(id, Role::RadioButton, rect) {
        node.label(sub.name.clone()).selected(active);
    }

    // Long press: hold still for HOLD_SECONDS to open the size control.
    let now = ui.ctx.time;
    let mut hold: HoldState = ui.ctx.get(id.with("hold"));
    if resp.pressed && !resizing {
        hold.started = Some(now);
        hold.fired = false;
        hold.origin = resp.pointer.unwrap_or(rect.center());
    }
    let was_fired = hold.fired;
    let mut progress = 0.0f32;
    if !resizing
        && resp.held
        && let Some(t0) = hold.started
    {
        if resp
            .pointer
            .is_some_and(|p| (p - hold.origin).length() > HOLD_SLOP)
        {
            hold.started = None;
        } else {
            progress = (((now - t0) / HOLD_SECONDS) as f32).clamp(0.0, 1.0);
            if progress >= 1.0 {
                hold.fired = true;
            }
            if !hold.fired {
                ui.ctx.request_repaint_after(Duration::from_millis(16));
            }
        }
    }
    let fired_now = hold.fired && !was_fired;
    let release_after_hold = resp.released && hold.fired;
    if resp.released {
        hold.started = None;
        hold.fired = false;
    }
    ui.ctx.set(id.with("hold"), hold);

    // Glass, with a soft lift on hover and press.
    let hover = ui
        .ctx
        .animate_bool(id.with("hover"), resp.hovered && !resizing, Tuning::SNAP);
    let press = ui
        .ctx
        .animate_bool(id.with("press"), resp.held && !resizing, fx.spring());
    let bid = ui.make_id(("block", "subscription", sub.id));
    let mut m = ui.ctx.theme.thick;
    m.shadow *= 0.5;
    m.rim *= 0.68;
    let mut glass = Glass::new(rect, fx.radius, m);
    glass.brightness =
        (glass.brightness + 0.018 * hover + 0.02 * press + if resizing { 0.025 } else { 0.0 })
            .min(1.0);
    let a = ui.ctx.prepare_glass(bid, &mut glass, false);
    ui.painter().glass(&glass);
    let surface = a.surface();
    let dark = surface.darkness() > 0.5;
    let accent = ui.ctx.theme.accent;
    let accent_fill = ui.ctx.theme.fill(accent);
    let text_color = surface.text_color();
    let secondary = surface.secondary_color();
    let danger = blocks::danger(dark);

    ui.focus_ring(id, rect, fx.radius);
    let selected = ui
        .ctx
        .animate_bool(id.with("selected"), active, fx.spring())
        .clamp(0.0, 1.0);
    // Tint and outline of the block.
    {
        let mut p = ui.painter();
        if selected > 0.0 {
            p.gradient(
                rect,
                fx.radius,
                accent_fill.alpha(selected * if dark { 0.25 } else { 0.16 }),
                accent_fill.alpha(0.04 * selected),
                vec2(0.7, 1.0),
            );
        } else if hover > 0.001 {
            p.fill(
                rect,
                fx.radius,
                if dark {
                    Color::white(0.055 * hover)
                } else {
                    Color::white(0.22 * hover)
                },
            );
        }
        if resizing {
            p.fill(
                rect,
                fx.radius,
                accent_fill.alpha(if dark { 0.08 } else { 0.06 }),
            );
            p.stroke(rect.shrink(1.0), fx.radius, 2.0, accent.alpha(0.92));
        } else if active {
            p.stroke(rect.shrink(0.75), fx.radius, 1.5, accent.alpha(0.78));
        } else if hover > 0.01 {
            p.stroke(
                rect.shrink(0.75),
                fx.radius,
                1.0,
                if dark {
                    Color::white(0.16 * hover)
                } else {
                    Color::white(0.55 * hover)
                },
            );
        }
    }

    let (status, status_color, status_a11y) = if loading {
        (
            tr("Загрузка серверов…", "Loading servers…").to_string(),
            accent,
            tr("Загрузка серверов", "Loading servers").to_string(),
        )
    } else if let Some(err) = error {
        let msg = if i18n::is_english() {
            format!("Update error: {err}")
        } else {
            format!("Ошибка обновления: {err}")
        };
        (msg.clone(), danger, msg)
    } else if sub.servers.is_empty() {
        (
            tr(
                "Серверы не загружены — нажмите «Обновить»",
                "Servers not loaded — press “Refresh”",
            )
            .to_string(),
            secondary.fade(0.85),
            tr("Серверы не загружены", "Servers not loaded").to_string(),
        )
    } else {
        let server = sub
            .selected_server()
            .map(|s| server_name_without_country(&s.name));
        let status = match (server, i18n::is_english()) {
            (Some(server), true) => format!("Servers: {} · {}", sub.servers.len(), server),
            (Some(server), false) => format!("Серверов: {} · {}", sub.servers.len(), server),
            (None, true) => format!("Servers: {}", sub.servers.len()),
            (None, false) => format!("Серверов: {}", sub.servers.len()),
        };
        let status =
            if let Some(value) = sub.selected_server.and_then(|id| timings.get((sub.id, id))) {
                format!("{status} · {}", value.label())
            } else {
                status
            };
        let a11y = if i18n::is_english() {
            format!("Servers: {}", sub.servers.len())
        } else {
            format!("Серверов: {}", sub.servers.len())
        };
        (status, secondary, a11y)
    };
    let detail = sub
        .selected_server()
        .and_then(|s| server_details(s, prefs.home.protocol, fx.show_details));
    let flag = sub
        .selected_server()
        .filter(|_| prefs.home.flags && !loading && error.is_none())
        .and_then(|s| country_code_prefix(&s.name));

    let large = sub.size == TileSize::Large;
    let mut action = TileAction::None;

    blocks::body(ui, ("subscription", sub.id), rect, surface, |ui| {
        ui.spacing = 0.0;
        let width = ui.available_width();
        let inner = ui.max_rect;

        // Header: badge, name and either the action buttons or the size
        // choices' header.
        let head = ui.allocate(vec2(width, 32.0));
        let badge_c = vec2(head.min.x + 16.0, head.center().y);
        blocks::icon_badge(ui, badge_c, 32.0, Icon::Layers, accent_fill);
        if active {
            let dot =
                Rect::from_center_size(vec2(badge_c.x + 12.0, badge_c.y + 12.0), Vec2::splat(15.0));
            let mut p = ui.painter();
            p.fill(dot, Corner::Capsule, accent_fill);
            p.stroke(
                dot,
                Corner::Capsule,
                1.5,
                if dark {
                    Color::hex(0x1B1530)
                } else {
                    Color::WHITE
                },
            );
            p.icon(
                dot.center(),
                9.0,
                Icon::Check,
                crate::appearance::on_color(accent_fill),
            );
        }
        let buttons_w = if resizing {
            22.0
        } else {
            let bh = ui.ctx.theme.control_height * 0.8;
            bh * 3.0 + 5.0 * 2.0
        };
        let live_w = if live { 14.0 } else { 0.0 };
        let name_max = (width - 40.0 - buttons_w - 16.0 - live_w).max(40.0);
        let name = fit_text(
            ui,
            &sub.name,
            &TextStyle::new(16.0).weight(Weight::Semibold),
            name_max,
        );
        let name_y = head.center().y - name.size.y * 0.5;
        {
            let mut p = ui.painter();
            p.text(vec2(head.min.x + 40.0, name_y), &name, text_color);
            if live {
                let dot = Rect::from_center_size(
                    vec2(head.min.x + 40.0 + name.size.x + 9.0, head.center().y),
                    Vec2::splat(8.0),
                );
                p.fill(dot, Corner::Capsule, Color::GREEN);
            }
        }
        if resizing {
            let circle =
                Rect::from_center_size(vec2(head.max.x - 11.0, head.center().y), Vec2::splat(22.0));
            let mut p = ui.painter();
            if active {
                p.fill(circle, Corner::Capsule, accent_fill);
                p.icon(
                    circle.center(),
                    14.0,
                    Icon::Check,
                    crate::appearance::on_color(accent_fill),
                );
            } else {
                p.stroke(circle, Corner::Capsule, 1.6, secondary.alpha(0.75));
            }
        } else {
            let actions_rect = Rect::from_min_size(
                vec2(head.max.x - buttons_w, head.min.y),
                vec2(buttons_w, head.height()),
            );
            ui.in_rect(("tile-actions", sub.id), actions_rect, |ui| {
                ui.spacing = 5.0;
                ui.horizontal_centered(|ui| {
                    ui.enabled = !loading;
                    let refresh = ui
                        .add(GlassButton::icon_only(Icon::Download).small())
                        .on_hover_text(ui, tr("Обновить серверы", "Refresh servers"));
                    ui.ctx
                        .access_label(refresh.id, tr("Обновить подписку", "Refresh subscription"));
                    if refresh.clicked() && !loading {
                        action = TileAction::Refresh;
                    }
                    ui.enabled = true;
                    let edit = ui
                        .add(GlassButton::icon_only(Icon::Pencil).small())
                        .on_hover_text(ui, tr("Изменить", "Edit"));
                    ui.ctx
                        .access_label(edit.id, tr("Изменить подписку", "Edit subscription"));
                    if edit.clicked() {
                        action = TileAction::Edit;
                    }
                    let delete = ui
                        .add(GlassButton::icon_only(Icon::Trash).small())
                        .on_hover_text(ui, tr("Удалить", "Delete"));
                    ui.ctx
                        .access_label(delete.id, tr("Удалить подписку", "Delete subscription"));
                    if delete.clicked() {
                        action = TileAction::Delete;
                    }
                });
            });
        }

        if resizing {
            // Size choices sit right under the header so they stay in reach.
            ui.space(6.0);
            let chips = Rect::from_min_size(ui.cursor, vec2(width, 36.0));
            ui.space(36.0 + 6.0);
            let picked = size_chips(ui, id, chips, sub.size, text_color, accent_fill);
            if picked != TileAction::None {
                action = picked;
            }
            let hint = fit_text(
                ui,
                tr("Выберите размер блока", "Choose block size"),
                &TextStyle::new(12.5),
                width,
            );
            let hr = ui.allocate(hint.size);
            ui.painter()
                .text(vec2(hr.min.x + 1.0, hr.min.y), &hint, secondary);
        } else {
            ui.space(8.0);
            // Status line, also exposed to screen readers.
            let indent = if flag.is_some() { 27.0 } else { 1.0 };
            let status_l = fit_text(ui, &status, &TextStyle::new(12.5), width - indent);
            let status_rect = ui.allocate(vec2(width, status_l.size.y.max(15.0)));
            if let Some(code) = flag.as_deref() {
                draw_server_flag(
                    &mut ui.painter(),
                    code,
                    Rect::from_center_size(
                        vec2(status_rect.min.x + 10.5, status_rect.center().y),
                        vec2(21.0, 14.0),
                    ),
                );
            }
            ui.painter().text(
                vec2(status_rect.min.x + indent, status_rect.min.y),
                &status_l,
                status_color,
            );
            if let Some(node) = ui.access(id.with("status"), Role::Label, status_rect) {
                node.label(status_a11y);
            }
            ui.space(3.0);
            if let Some(d) = &detail {
                let dl = fit_text(ui, d, &TextStyle::new(13.0).weight(Weight::Medium), width);
                let dr = ui.allocate(dl.size);
                ui.painter().text(dr.min, &dl, text_color.fade(0.92));
                ui.space(2.0);
            }
        }

        if large {
            let label_room = if resizing { 0.0 } else { 24.0 };
            let well_top = ui.cursor.y + 10.0;
            let well_bottom = inner.max.y - label_room;
            let well = Rect::from_min_size(
                vec2(inner.min.x, well_top),
                vec2(width, (well_bottom - well_top).max(40.0)),
            );
            server_preview(ui, well, sub, state);
        }

        if !resizing {
            let label = TileSize::LABELS[sub.size.index()];
            let l = ui.layout_text(label, &TextStyle::new(11.5).weight(Weight::Semibold));
            let y = inner.max.y - l.size.y + if fx.compact { 6.0 } else { 0.0 };
            let size_rect = Rect::from_min_size(vec2(inner.min.x - 4.0, y - 3.0), vec2(56.0, 21.0));
            let size_id = id.with("resize-action");
            let pick = ui.interact(size_id, size_rect, Sense::Click);
            if let Some(n) = ui.access(size_id, Role::Button, size_rect) {
                n.label(tr("Изменить размер", "Resize"));
            }
            ui.ctx.focusable(size_id);
            ui.focus_ring(size_id, size_rect, 6.0);
            if pick.hovered {
                ui.ctx.cursor = Cursor::Pointer;
            }
            if pick.clicked {
                action = TileAction::LongPress;
            }
            if active {
                let tag = ui.layout_text(
                    if live {
                        tr("Движок запущен", "Engine running")
                    } else {
                        tr("Выбрана", "Selected")
                    },
                    &TextStyle::new(11.5).weight(Weight::Semibold),
                );
                ui.painter().text(
                    vec2(inner.max.x - tag.size.x, y),
                    &tag,
                    if dark {
                        accent.lerp(Color::WHITE, 0.54)
                    } else {
                        accent.lerp(Color::BLACK, 0.38)
                    },
                );
            }
            blocks::size_glyph(
                ui,
                vec2(inner.min.x + 7.0, y + l.size.y * 0.5),
                sub.size,
                secondary.fade(0.75),
            );
            ui.painter()
                .text(vec2(inner.min.x + 21.0, y), &l, secondary.fade(0.8));
        }
    });

    // Hold progress along the top edge while the press is still building up.
    if !resizing && progress > 0.02 && !fired_now {
        let track = Rect::from_min_size(
            vec2(rect.min.x + 22.0, rect.min.y + 8.0),
            vec2(rect.width() - 44.0, 3.0),
        );
        let mut p = ui.painter();
        p.fill(
            track,
            Corner::Capsule,
            if dark {
                Color::white(0.14)
            } else {
                Color::black(0.10)
            },
        );
        let mut fill = track;
        fill.max.x = track.min.x + track.width() * progress.clamp(0.0, 1.0);
        if fill.width() > 0.5 {
            p.fill(fill, Corner::Capsule, accent_fill);
        }
    }

    if fired_now {
        return TileAction::LongPress;
    }
    if action != TileAction::None {
        return action;
    }
    if resizing {
        if resp.clicked && !release_after_hold {
            return TileAction::CancelResize;
        }
        return TileAction::None;
    }
    if resp.double_clicked && !release_after_hold {
        return TileAction::Edit;
    }
    if resp.clicked && !release_after_hold {
        return TileAction::Select;
    }
    TileAction::None
}

/// Three glass chips to pick the block size while resizing.
fn size_chips(
    ui: &mut Ui,
    tile_id: Id,
    row: Rect,
    current: TileSize,
    text_color: Color,
    accent: Color,
) -> TileAction {
    let mut action = TileAction::None;
    let accent_fill = ui.ctx.theme.fill(accent);
    let selected_ink = if ui.ctx.theme.color_fills {
        Color::WHITE
    } else {
        crate::appearance::on_color(accent_fill)
    };
    let gap = 8.0;
    let n = TileSize::ALL.len();
    let w = ((row.width() - gap * (n as f32 - 1.0)) / n as f32).max(40.0);
    let fill = blocks::inset_fill(ui);
    let stroke = blocks::inset_stroke(ui);
    let dark = ui.surface.darkness() > 0.5;
    let fill_hover = if dark {
        Color::white(0.12)
    } else {
        Color::black(0.085)
    };
    for (i, size) in TileSize::ALL.into_iter().enumerate() {
        let r = Rect::from_min_size(
            vec2(row.min.x + i as f32 * (w + gap), row.min.y),
            vec2(w, row.height()),
        );
        let cid = tile_id.with(("size", i));
        let resp = ui.interact(cid, r, Sense::Click);
        if resp.hovered {
            ui.ctx.cursor = Cursor::Pointer;
        }
        if let Some(node) = ui.access(cid, Role::RadioButton, r) {
            node.label(TileSize::localized_names()[i])
                .selected(current == size);
        }
        let hv = ui
            .ctx
            .animate_bool(cid.with("hover"), resp.hovered, Tuning::SNAP);
        let selected = current == size;
        let label = ui.layout_text(
            TileSize::LABELS[i],
            &TextStyle::new(12.5).weight(Weight::Semibold),
        );
        let color = if selected { selected_ink } else { text_color };
        let total = 13.0 + 7.0 + label.size.x;
        let x0 = r.center().x - total * 0.5;
        {
            let mut p = ui.painter();
            if selected {
                p.shadow(
                    r.translate(vec2(0.0, 2.0)),
                    12.0,
                    8.0,
                    accent_fill.alpha(0.35),
                );
                p.fill(r, 12.0, accent_fill);
                p.stroke(r, 12.0, 1.0, Color::white(0.28));
            } else {
                p.fill(r, 12.0, fill.lerp(fill_hover, hv));
                p.stroke(r, 12.0, 1.0, stroke);
            }
        }
        blocks::size_glyph(ui, vec2(x0 + 6.5, r.center().y), size, color);
        ui.painter().text(
            vec2(x0 + 20.0, r.center().y - label.size.y * 0.5),
            &label,
            color,
        );
        if resp.clicked {
            action = TileAction::Resize(size);
        }
    }
    action
}

/// Server list preview of the large subscription block.
fn server_preview(ui: &mut Ui, well: Rect, sub: &Subscription, state: TileState<'_>) {
    let TileState {
        loading,
        error,
        prefs,
        timings,
        ..
    } = state;
    let accent = ui.ctx.theme.accent;
    let accent_fill = ui.ctx.theme.fill(accent);
    let danger = blocks::danger_color(ui);
    let text_color = ui.surface.text_color();
    let secondary = ui.surface.secondary_color();
    let dark = ui.surface.darkness() > 0.5;
    let fill = blocks::inset_fill(ui);
    let stroke = blocks::inset_stroke(ui);
    {
        let mut p = ui.painter();
        p.fill(well, 16.0, fill);
        p.stroke(well, 16.0, 1.0, stroke);
    }
    let inner = well.shrink2(vec2(12.0, 10.0));
    let n = sub.servers.len();
    if n == 0 {
        let (text, color) = if loading {
            (
                tr("Загрузка серверов…", "Loading servers…").to_string(),
                accent,
            )
        } else if let Some(err) = error {
            let msg = if i18n::is_english() {
                format!("Error: {err}")
            } else {
                format!("Ошибка: {err}")
            };
            (msg, danger)
        } else {
            (
                tr(
                    "Нажмите «Обновить», чтобы загрузить серверы",
                    "Press “Refresh” to load servers",
                )
                .to_string(),
                secondary.fade(0.85),
            )
        };
        let l = fit_text(ui, &text, &TextStyle::new(12.5), inner.width());
        ui.painter().text(
            vec2(
                inner.center().x - l.size.x * 0.5,
                inner.center().y - l.size.y * 0.5,
            ),
            &l,
            color,
        );
        return;
    }

    let title = if i18n::is_english() {
        format!("Servers · {n}")
    } else {
        format!("Серверы · {n}")
    };
    let tl = ui.layout_text(&title, &TextStyle::new(11.5).weight(Weight::Semibold));
    {
        let mut p = ui.painter();
        p.text(
            vec2(inner.min.x + 2.0, inner.min.y),
            &tl,
            secondary.fade(0.85),
        );
    }
    let selected_idx = sub.selected_index().unwrap_or(0);
    let selected_id = sub.selected_server;
    let title_h = tl.size.y;
    let list_h = inner.height() - title_h - 4.0;
    let fits = ((list_h + 2.0) / 30.0).floor().max(1.0) as usize;
    let with_more = n > fits;
    let rows = if with_more && fits > 1 {
        fits - 1
    } else {
        fits
    }
    .min(n);
    let start = if n > rows {
        selected_idx.saturating_sub(1).min(n - rows)
    } else {
        0
    };
    let row_step = 30.0;
    let row_h = 28.0;
    let mut y = inner.min.y + title_h + 4.0;
    for server in sub.servers.iter().skip(start).take(rows) {
        let row = Rect::from_min_size(vec2(inner.min.x, y), vec2(inner.width(), row_h));
        let selected = selected_id == Some(server.id);
        let code = country_code_prefix(&server.name).filter(|_| prefs.home.flags);
        let flag_shift = if code.is_some() { 28.0 } else { 0.0 };
        let room = (row.width() - 37.0 - flag_shift).max(0.0);
        // Keep measured latency legible even when the protocol name is long.
        let info = if let Some(value) = timings.get((sub.id, server.id)) {
            Some(value.label())
        } else {
            server_details(server, prefs.home.protocol, prefs.effects.show_details)
        };
        let addr =
            info.map(|value| fit_text(ui, &value, &TextStyle::new(11.5), (room * 0.46).min(168.0)));
        let name_max = room - addr.as_ref().map_or(0.0, |line| line.size.x + 8.0);
        let name = fit_text(
            ui,
            server_name_without_country(&server.name),
            &TextStyle::new(13.0).weight(Weight::Semibold),
            name_max,
        );
        {
            let mut p = ui.painter();
            if selected {
                p.fill(row, 9.0, accent_fill.alpha(if dark { 0.22 } else { 0.14 }));
                p.stroke(row, 9.0, 1.0, accent.alpha(0.55));
            }
            let circle =
                Rect::from_center_size(vec2(row.min.x + 15.0, row.center().y), Vec2::splat(14.0));
            if selected {
                p.fill(circle, Corner::Capsule, accent_fill);
                p.icon(
                    circle.center(),
                    9.0,
                    Icon::Check,
                    crate::appearance::on_color(accent_fill),
                );
            } else {
                p.stroke(circle, Corner::Capsule, 1.4, secondary.alpha(0.65));
            }
            if let Some(code) = code.as_deref() {
                draw_server_flag(
                    &mut p,
                    code,
                    Rect::from_center_size(
                        vec2(row.min.x + 40.0, row.center().y),
                        vec2(22.0, 14.0),
                    ),
                );
            }
            p.text(
                vec2(
                    row.min.x + 29.0 + flag_shift,
                    row.center().y - name.size.y * 0.5,
                ),
                &name,
                if selected {
                    text_color
                } else {
                    text_color.fade(0.88)
                },
            );
            if let Some(addr) = addr {
                p.text(
                    vec2(
                        row.max.x - 8.0 - addr.size.x,
                        row.center().y - addr.size.y * 0.5,
                    ),
                    &addr,
                    secondary.fade(0.82),
                );
            }
        }
        y += row_step;
    }
    let hidden = n.saturating_sub(rows);
    if hidden > 0 && y + 16.0 <= inner.max.y + 1.0 {
        let more = if i18n::is_english() {
            format!("+ {hidden} more")
        } else {
            format!("+ ещё {hidden}")
        };
        let l = ui.layout_text(&more, &TextStyle::new(11.5).weight(Weight::Medium));
        ui.painter()
            .text(vec2(inner.min.x + 29.0, y), &l, secondary.fade(0.85));
    }
}

/// Lays out `text` in `style`, shortening it with an ellipsis when it is
/// wider than `max_width`.
pub fn fit_text(ui: &mut Ui, text: &str, style: &TextStyle, max_width: f32) -> Rc<TextLayout> {
    let full = ui.layout_text(text, style);
    if full.size.x <= max_width || text.is_empty() {
        return full;
    }
    let ellipsis = ui.layout_text("…", style);
    let room = max_width - ellipsis.size.x;
    if room <= 0. {
        return ellipsis;
    }
    // Reuse the text shaper's caret stops. Usually this only needs one
    // extra layout, regardless of the length or UTF-8 width of the name.
    let mut end = full.hit(vec2(room, 0.)).min(text.len());
    let mut out = String::with_capacity(end + '…'.len_utf8());
    for _ in 0..3 {
        if end == 0 || !text.is_char_boundary(end) {
            return ellipsis;
        }
        out.clear();
        out.push_str(text[..end].trim_end());
        out.push('…');
        let layout = ui.layout_text(&out, style);
        if layout.size.x <= max_width {
            return layout;
        }
        let x = full.caret(end).0;
        end = full.hit(vec2(
            (x - (layout.size.x - max_width).max(style.size * 0.55)).max(0.),
            0.,
        ));
    }
    ellipsis
}

/// Returns the two-letter country prefix used by the subscription provider.
/// The prefix is kept out of the text layout because Windows emoji fonts vary
/// between machines and can turn country flags into two plain letters.
pub fn country_code_prefix(name: &str) -> Option<String> {
    let (_, first, second) = leading_country_prefix(name)?;
    Some(format!("{first}{second}"))
}

/// Leave a country-only name visible even when the flag is switched off.
pub fn server_name_without_country(name: &str) -> &str {
    let Some((end, _, _)) = leading_country_prefix(name) else {
        return name;
    };
    let trimmed = name.trim_start();
    let title = trimmed[end..].trim_start();
    if title.is_empty() {
        trimmed.trim_end()
    } else {
        title
    }
}

fn leading_country_prefix(name: &str) -> Option<(usize, char, char)> {
    let trimmed = name.trim_start();
    let (_, first) = trimmed.char_indices().next()?;
    let (second_start, second) = trimmed.char_indices().nth(1)?;
    let mut end = second_start + second.len_utf8();

    // Some subscription providers already put a regional-indicator flag in
    // the remark. Windows may show that pair as the plain letters FI or DE.
    let regional = |ch: char| ('\u{1F1E6}'..='\u{1F1FF}').contains(&ch);
    let (first, second) = if first.is_ascii_alphabetic() && second.is_ascii_alphabetic() {
        (first.to_ascii_uppercase(), second.to_ascii_uppercase())
    } else if regional(first) && regional(second) {
        (
            char::from_u32('A' as u32 + first as u32 - 0x1F1E6)?,
            char::from_u32('A' as u32 + second as u32 - 0x1F1E6)?,
        )
    } else {
        return None;
    };

    // Accept an optional variation selector and require a real separator
    // after the two-letter prefix. This avoids treating names such as WIFI as
    // country-coded names.
    if let Some((selector_start, selector)) = trimmed.char_indices().nth(2)
        && selector == '\u{FE0F}'
    {
        end = selector_start + selector.len_utf8();
    }
    if let Some(next) = trimmed[end..].chars().next()
        && !next.is_whitespace()
    {
        return None;
    }
    Some((end, first, second))
}

fn horizontal_stripes(p: &mut Painter<'_>, rect: Rect, colors: &[Color]) {
    let height = rect.height() / colors.len() as f32;
    for (index, color) in colors.iter().copied().enumerate() {
        let stripe = Rect::from_min_size(
            vec2(rect.min.x, rect.min.y + height * index as f32),
            vec2(
                rect.width(),
                if index + 1 == colors.len() {
                    rect.max.y - (rect.min.y + height * index as f32)
                } else {
                    height + 0.2
                },
            ),
        );
        p.fill(stripe, 0.0, color);
    }
}

fn vertical_stripes(p: &mut Painter<'_>, rect: Rect, colors: &[Color]) {
    let width = rect.width() / colors.len() as f32;
    for (index, color) in colors.iter().copied().enumerate() {
        let stripe = Rect::from_min_size(
            vec2(rect.min.x + width * index as f32, rect.min.y),
            vec2(
                if index + 1 == colors.len() {
                    rect.max.x - (rect.min.x + width * index as f32)
                } else {
                    width + 0.2
                },
                rect.height(),
            ),
        );
        p.fill(stripe, 0.0, color);
    }
}

fn flag_cross(p: &mut Painter<'_>, rect: Rect, background: Color, cross: Color) {
    p.fill(rect, 2.5, background);
    let vertical = Rect::from_min_size(
        vec2(rect.min.x + rect.width() * 0.36, rect.min.y),
        vec2(rect.width() * 0.22, rect.height()),
    );
    let horizontal = Rect::from_min_size(
        vec2(rect.min.x, rect.min.y + rect.height() * 0.36),
        vec2(rect.width(), rect.height() * 0.22),
    );
    p.fill(vertical, 0.0, cross);
    p.fill(horizontal, 0.0, cross);
}

/// Paints a small country flag without relying on Unicode emoji support.
pub fn draw_server_flag(p: &mut Painter<'_>, code: &str, rect: Rect) {
    let frame = rect.shrink(0.6);
    let white = Color::hex(0xF7F7F7);
    let black = Color::hex(0x161616);
    let red = Color::hex(0xD92332);
    let dark_red = Color::hex(0x8E1B2A);
    let blue = Color::hex(0x1769AA);
    let dark_blue = Color::hex(0x123C78);
    let yellow = Color::hex(0xF4C542);
    let green = Color::hex(0x1E9B50);
    let orange = Color::hex(0xF28C28);

    match code {
        "RU" => horizontal_stripes(p, frame, &[white, blue, red]),
        "NL" => horizontal_stripes(p, frame, &[red, white, blue]),
        "DE" => horizontal_stripes(p, frame, &[black, red, yellow]),
        "EE" => horizontal_stripes(p, frame, &[blue, black, white]),
        "LT" => horizontal_stripes(p, frame, &[yellow, green, red]),
        "LV" => {
            p.fill(frame, 0.0, dark_red);
            p.fill(
                Rect::from_min_size(
                    vec2(frame.min.x, frame.min.y + frame.height() * 0.38),
                    vec2(frame.width(), frame.height() * 0.24),
                ),
                0.0,
                white,
            );
        }
        "FI" => flag_cross(p, frame, white, blue),
        "SE" => flag_cross(p, frame, blue, yellow),
        "DK" => flag_cross(p, frame, red, white),
        "NO" => {
            flag_cross(p, frame, red, white);
            flag_cross(
                p,
                frame.shrink2(vec2(frame.width() * 0.16, frame.height() * 0.16)),
                red,
                blue,
            );
        }
        "IS" => {
            flag_cross(p, frame, blue, white);
            flag_cross(
                p,
                frame.shrink2(vec2(frame.width() * 0.16, frame.height() * 0.16)),
                blue,
                red,
            );
        }
        "FR" => vertical_stripes(p, frame, &[blue, white, red]),
        "IT" => vertical_stripes(p, frame, &[green, white, red]),
        "BE" => vertical_stripes(p, frame, &[black, yellow, red]),
        "IE" => vertical_stripes(p, frame, &[green, white, orange]),
        "MX" => vertical_stripes(p, frame, &[green, white, red]),
        "PL" => horizontal_stripes(p, frame, &[white, red]),
        "AT" => horizontal_stripes(p, frame, &[red, white, red]),
        "HU" => horizontal_stripes(p, frame, &[red, white, green]),
        "BG" => horizontal_stripes(p, frame, &[white, green, red]),
        "RO" | "MD" => vertical_stripes(p, frame, &[blue, yellow, red]),
        "UA" => horizontal_stripes(p, frame, &[blue, yellow]),
        "ES" => horizontal_stripes(p, frame, &[red, yellow, red]),
        "GR" => horizontal_stripes(
            p,
            frame,
            &[blue, white, blue, white, blue, white, blue, white, blue],
        ),
        "PT" => vertical_stripes(p, frame, &[green, red]),
        "CH" => {
            p.fill(frame, 2.5, red);
            p.fill(
                Rect::from_center_size(
                    frame.center(),
                    vec2(frame.width() * 0.22, frame.height() * 0.66),
                ),
                0.0,
                white,
            );
            p.fill(
                Rect::from_center_size(
                    frame.center(),
                    vec2(frame.width() * 0.58, frame.height() * 0.22),
                ),
                0.0,
                white,
            );
        }
        "CZ" => {
            horizontal_stripes(p, frame, &[white, red]);
            p.fill(
                Rect::from_min_size(frame.min, vec2(frame.width() * 0.45, frame.height())),
                0.0,
                dark_blue,
            );
        }
        "GB" => flag_cross(p, frame, dark_blue, white),
        "GE" => {
            p.fill(frame, 2.5, white);
            flag_cross(p, frame, white, red);
            let small = frame.shrink2(vec2(frame.width() * 0.5, frame.height() * 0.5));
            flag_cross(p, small, white, red);
        }
        "TR" | "HK" => {
            p.fill(frame, 2.5, red);
            let disc = Rect::from_center_size(
                vec2(frame.center().x - frame.width() * 0.08, frame.center().y),
                Vec2::splat(frame.height() * 0.56),
            );
            p.fill(disc, Corner::Capsule, white);
            let cut = Rect::from_center_size(
                vec2(
                    disc.center().x + frame.width() * 0.12,
                    disc.center().y - frame.height() * 0.03,
                ),
                Vec2::splat(frame.height() * 0.46),
            );
            p.fill(cut, Corner::Capsule, red);
        }
        "JP" => {
            p.fill(frame, 2.5, white);
            let disc = Rect::from_center_size(frame.center(), Vec2::splat(frame.height() * 0.60));
            p.fill(disc, Corner::Capsule, red);
        }
        "KR" => {
            p.fill(frame, 2.5, white);
            let disc = Rect::from_center_size(frame.center(), Vec2::splat(frame.height() * 0.60));
            p.fill(disc, Corner::Capsule, red);
            p.fill(
                Rect::from_center_size(
                    disc.center() + vec2(1.3, 0.0),
                    Vec2::splat(frame.height() * 0.60),
                ),
                Corner::Capsule,
                blue,
            );
        }
        "CN" | "VN" => {
            p.fill(frame, 2.5, red);
            let star = Rect::from_center_size(
                vec2(
                    frame.min.x + frame.width() * 0.30,
                    frame.min.y + frame.height() * 0.35,
                ),
                Vec2::splat(frame.height() * 0.24),
            );
            p.fill(star, Corner::Capsule, yellow);
        }
        "US" => {
            horizontal_stripes(p, frame, &[red, white, red, white, red, white, red]);
            p.fill(
                Rect::from_min_size(frame.min, vec2(frame.width() * 0.46, frame.height() * 0.54)),
                0.0,
                dark_blue,
            );
        }
        "CA" => {
            vertical_stripes(p, frame, &[red, white, red]);
            p.fill(
                Rect::from_center_size(frame.center(), Vec2::splat(frame.height() * 0.34)),
                Corner::Capsule,
                red,
            );
        }
        "AU" | "NZ" => {
            p.fill(frame, 2.5, dark_blue);
            flag_cross(p, frame, dark_blue, white);
            p.fill(
                Rect::from_min_size(frame.min, vec2(frame.width() * 0.43, frame.height() * 0.55)),
                0.0,
                blue,
            );
        }
        "IN" => horizontal_stripes(p, frame, &[orange, white, green]),
        "SG" => horizontal_stripes(p, frame, &[red, white]),
        "TH" => horizontal_stripes(p, frame, &[red, white, blue, white, red]),
        "AE" => {
            horizontal_stripes(p, frame, &[green, white, black]);
            p.fill(
                Rect::from_min_size(frame.min, vec2(frame.width() * 0.25, frame.height())),
                0.0,
                red,
            );
        }
        "IL" => {
            p.fill(frame, 2.5, white);
            p.fill(
                Rect::from_min_size(frame.min, vec2(frame.width(), frame.height() * 0.18)),
                0.0,
                blue,
            );
            p.fill(
                Rect::from_min_size(
                    vec2(frame.min.x, frame.max.y - frame.height() * 0.18),
                    vec2(frame.width(), frame.height() * 0.18),
                ),
                0.0,
                blue,
            );
        }
        "KZ" => {
            p.fill(frame, 2.5, blue);
            p.fill(
                Rect::from_min_size(
                    vec2(frame.min.x, frame.max.y - frame.height() * 0.14),
                    vec2(frame.width(), frame.height() * 0.14),
                ),
                0.0,
                yellow,
            );
        }
        "BR" => {
            p.fill(frame, 2.5, green);
            p.fill(
                Rect::from_center_size(frame.center(), Vec2::splat(frame.height() * 0.58)),
                0.0,
                yellow,
            );
            p.fill(
                Rect::from_center_size(frame.center(), Vec2::splat(frame.height() * 0.28)),
                Corner::Capsule,
                dark_blue,
            );
        }
        _ => {
            // Unknown provider codes still get a visible, consistent marker.
            let first = code.as_bytes().first().copied().unwrap_or(b'A');
            let second = code.as_bytes().get(1).copied().unwrap_or(b'B');
            let colors = [
                Color::hex(0x2563EB + ((first as u32) & 0x1F) * 0x010000),
                Color::hex(0xF59E0B + ((second as u32) & 0x0F) * 0x000500),
                Color::hex(0x16A34A),
            ];
            vertical_stripes(p, frame, &colors);
        }
    }
    p.stroke(rect, 3.0, 0.6, Color::white(0.25));
}

fn server_details(server: &Server, protocol: bool, address: bool) -> Option<String> {
    match (protocol, address) {
        (true, true) => Some(format!("{} · {}", server.kind.label(), server.address())),
        (true, false) => Some(server.kind.label().into()),
        (false, true) => Some(server.address()),
        (false, false) => None,
    }
}

pub enum RowAction {
    None,
    Choose,
    Measure,
    Favorite,
}

/// Home supplies the favorite state. The searchable sheet reserves that
/// space for the server name and uses its own fixed virtual row height.
pub fn server_row(
    ui: &mut Ui,
    key: crate::latency::Key,
    server: &Server,
    selected: bool,
    reading: Option<crate::latency::Reading>,
    prefs: &crate::state::UiPrefs,
    inline_favorite: Option<bool>,
) -> RowAction {
    let fx = &prefs.effects;
    let inline = inline_favorite.is_some();
    let height = if inline {
        prefs.home.row_height
    } else {
        fx.server_height()
    };
    let row = ui.allocate(vec2(ui.available_width(), height));
    let cy = row.center().y;
    let narrow = row.width() < 400.0;
    let ping_w = if narrow { 88.0 } else { 98.0 };
    let button =
        Rect::from_center_size(vec2(row.max.x - 7.0 - ping_w * 0.5, cy), vec2(ping_w, 38.0));
    let star = Rect::from_center_size(vec2(button.min.x - 21.0, cy), Vec2::splat(38.0));
    let end = if inline { star.min.x } else { button.min.x };
    let area = Rect::from_min_size(row.min, vec2(end - row.min.x - 2.0, height));
    let id = ui.make_id(("server-row", key));
    let resp = ui.interact(id, area, Sense::Click);
    let title = server_name_without_country(&server.name);
    if let Some(node) = ui.access(id, Role::RadioButton, area) {
        let label = if inline {
            format!("{} · {title}", tr("Сервер", "Server"))
        } else {
            server.name.clone()
        };
        node.label(label).selected(selected);
    }
    ui.ctx.focusable(id);
    if resp.hovered {
        ui.ctx.cursor = Cursor::Pointer;
    }
    let dark = ui.surface.darkness() > 0.5;
    let accent = ui.ctx.theme.accent;
    let accent_fill = ui.ctx.theme.fill(accent);
    let fg = ui.surface.text_color();
    let secondary = fg.fade(if prefs.increase_contrast { 0.88 } else { 0.72 });
    let radius = (fx.radius * 0.62).clamp(7.0, 20.0);
    let flags = if inline { prefs.home.flags } else { !narrow };
    let code = country_code_prefix(&server.name).filter(|_| flags);
    let x = row.min.x + if code.is_some() { 68.0 } else { 35.0 };
    let room = (area.max.x - x - 4.0).max(0.0);
    let name_style = TextStyle::new(fx.text_size + 1.0).weight(if selected {
        Weight::Bold
    } else {
        Weight::Semibold
    });
    let name = fit_text(ui, title, &name_style, room);
    let detail =
        server_details(server, !inline || prefs.home.protocol, fx.show_details).map(|info| {
            let size = (fx.text_size - 2.0).clamp(11.5, 13.0);
            fit_text(
                ui,
                &info,
                &TextStyle::new(size).weight(Weight::Medium),
                room,
            )
        });
    let name_top = cy - (name.size.y + detail.as_ref().map_or(0.0, |d| d.size.y + 1.0)) * 0.5;
    let select = ui
        .ctx
        .animate_bool(id.with("choice"), selected, Tuning::SNAP)
        .clamp(0., 1.);
    let hover = ui
        .ctx
        .animate_bool(id.with("hover"), resp.hovered, Tuning::SNAP);
    {
        let mut p = ui.painter();
        if select > 0.001 {
            p.fill(
                row,
                radius,
                accent_fill.alpha(select * if dark { 0.26 } else { 0.13 }),
            );
            if prefs.increase_contrast {
                p.stroke(row.shrink(0.6), radius, 1.2, accent.alpha(select));
            }
        } else if !inline {
            p.fill(row, radius, fg.fade(0.045));
        }
        if hover > 0. {
            p.fill(row, radius, fg.fade(0.063 * hover));
        }
        let circle = Rect::from_center_size(vec2(row.min.x + 18.0, cy), Vec2::splat(18.0));
        if selected {
            p.fill(circle, Corner::Capsule, accent_fill);
            p.icon(
                circle.center(),
                13.0,
                Icon::Check,
                crate::appearance::on_color(accent_fill),
            );
        } else {
            p.stroke(circle, Corner::Capsule, 1.4, secondary.fade(0.62));
        }
        if let Some(code) = code {
            draw_server_flag(
                &mut p,
                &code,
                Rect::from_center_size(vec2(row.min.x + 47.0, cy), vec2(25.0, 17.0)),
            );
        }
        p.text(vec2(x, name_top), &name, fg);
        if let Some(detail) = detail {
            p.text(vec2(x, name_top + name.size.y + 1.0), &detail, secondary);
        }
    }
    ui.focus_ring(id, area, radius);
    if resp.hovered && ui.layout_text(title, &name_style).size.x > room {
        resp.on_hover_text(ui, title);
    }
    let favorite_clicked =
        inline_favorite.is_some_and(|favorite| favorite_button(ui, key, star, title, favorite));
    let label = if inline { title } else { &server.name };
    if ping_button(
        ui,
        key,
        button,
        label,
        inline,
        server.is_valid(),
        reading,
        fx.spring(),
    ) {
        RowAction::Measure
    } else if favorite_clicked {
        RowAction::Favorite
    } else if resp.clicked() {
        RowAction::Choose
    } else {
        RowAction::None
    }
}

fn favorite_button(
    ui: &mut Ui,
    key: crate::latency::Key,
    rect: Rect,
    title: &str,
    favorite: bool,
) -> bool {
    let id = ui.make_id(("server-favorite", key));
    let hint = if favorite {
        tr("Убрать из избранного", "Remove from favorites")
    } else {
        tr("Добавить в избранное", "Add to favorites")
    };
    let resp = ui.interact(id, rect, Sense::Click).on_hover_text(ui, hint);
    ui.ctx.focusable(id);
    if let Some(node) = ui.access(id, Role::Button, rect) {
        node.label(format!("{} · {title}", tr("Избранное", "Favorite")))
            .selected(favorite);
    }
    let gold = if ui.surface.darkness() > 0.5 {
        Color::hex(0xFFD05D)
    } else {
        Color::hex(0xA65A00)
    };
    let amount = ui
        .ctx
        .animate_bool(id.with("amount"), favorite, Tuning::new(0.35, 0.63));
    let hover = ui
        .ctx
        .animate_bool(id.with("over"), resp.hovered, Tuning::SNAP);
    let press = ui
        .ctx
        .animate_bool(id.with("press"), resp.held, Tuning::SNAP);
    let ink = ui
        .surface
        .text_color()
        .fade(0.40 + 0.29 * hover)
        .lerp(gold, amount.clamp(0., 1.));
    if resp.hovered {
        ui.ctx.cursor = Cursor::Pointer;
    }
    if hover > 0. {
        let hover_fill = ui.ctx.theme.fill(gold.alpha(0.14 * hover));
        ui.painter()
            .fill(rect.shrink(3.0), Corner::Capsule, hover_fill);
    }
    let lift = (amount * (1. - amount)).max(0.);
    ui.painter().icon(
        rect.center() - vec2(0., 6. * lift),
        19. + 4. * amount + 14. * lift - 2. * press,
        Icon::Star,
        ink,
    );
    ui.focus_ring(id, rect, Corner::Capsule);
    resp.clicked()
}

/// Testing a server must never change the selection, even mid-connection.
#[allow(clippy::too_many_arguments)]
fn ping_button(
    ui: &mut Ui,
    key: crate::latency::Key,
    button: Rect,
    title: &str,
    inline: bool,
    valid: bool,
    reading: Option<crate::latency::Reading>,
    tuning: Tuning,
) -> bool {
    use crate::latency::Reading;
    let enabled = valid && reading != Some(Reading::Pending);
    let hint = if valid {
        reading.unwrap_or(Reading::Pending).hint()
    } else {
        Reading::Config.hint()
    };
    let ping = crate::latency::label(
        ui.ctx,
        ("row", key),
        valid.then_some(reading).flatten(),
        tuning,
    );
    let text = if !valid {
        "—".to_string()
    } else {
        ping.text.clone()
    };
    let id = ui.make_id(("measure", key));
    let resp = ui
        .interact(
            id,
            button,
            if enabled { Sense::Click } else { Sense::Hover },
        )
        .on_hover_text(ui, hint);
    if enabled {
        ui.ctx.focusable(id);
        if resp.hovered {
            ui.ctx.cursor = Cursor::Pointer;
        }
    }
    if let Some(node) = ui.access(id, if enabled { Role::Button } else { Role::Label }, button) {
        let label = if inline {
            format!("{} · {title} · {text}", tr("Замер", "Test"))
        } else {
            format!("{title} · {text}")
        };
        node.label(label);
    }
    let fg = ui.surface.text_color();
    let base_ink = match reading {
        Some(Reading::Ms(_)) if ui.surface.darkness() > 0.5 => Color::hex(0x71FBD1),
        Some(Reading::Ms(_)) => Color::hex(0x005742),
        Some(Reading::Pending) => fg.fade(0.72 + 0.24 * ping.pulse),
        Some(_) => blocks::danger_color(ui),
        None if valid => fg,
        None => fg.fade(0.55),
    };
    let ink = if valid {
        base_ink.alpha(ping.alpha.clamp(0.0, 1.0))
    } else {
        base_ink
    };
    let label = fit_text(
        ui,
        &text,
        &TextStyle::new(12.5).weight(Weight::Semibold),
        button.width() - 10.0,
    );
    let pill_fill = valid.then(|| {
        let fill = if enabled && resp.hovered { 0.19 } else { 0.09 }
            + if reading == Some(Reading::Pending) {
                0.035 * ping.pulse
            } else {
                0.0
            };
        ui.ctx.theme.fill(ink.fade(fill))
    });
    let mut p = ui.painter();
    if let Some(pill_fill) = pill_fill {
        // Keep a generous hit target around the compact pill. Pending tests
        // breathe softly so the label feels alive while the probe runs.
        p.fill(button.shrink2(vec2(0.0, 3.0)), Corner::Capsule, pill_fill);
    }
    let center = vec2(button.center().x, button.center().y + ping.dy);
    if valid && label.size.x + 29.0 <= button.width() {
        let x = button.center().x - (label.size.x + 20.0) * 0.5;
        let icon_size = if reading == Some(Reading::Pending) {
            16.0 * (1.0 + 0.08 * ping.pulse)
        } else {
            16.0 * ping.scale
        };
        p.icon(vec2(x + 8.0, center.y), icon_size, Icon::Wifi, ink);
        let text_pos = vec2(x + 20.0, center.y - label.size.y * 0.5 * ping.scale);
        let origin = vec2(x + 20.0 + label.size.x * 0.5, center.y);
        p.text_scaled(text_pos, &label, ink, ping.scale, origin);
    } else {
        let rect = Rect::from_center_size(center, button.size());
        p.text_centered(rect, &label, ink, ping.scale);
    }
    if enabled {
        ui.focus_ring(id, button, Corner::Capsule);
    }
    enabled && resp.clicked()
}

/// A round accent color swatch. Returns its rectangle and whether it was
/// clicked. The moving selection ring is drawn separately by the group with
/// [`selection_ring`].
pub fn swatch(ui: &mut Ui, color: Color, name: &str, selected: bool) -> (Rect, bool) {
    let resp = ui.allocate_response(vec2(24.0, 24.0), Sense::Click);
    if resp.hovered {
        ui.ctx.cursor = Cursor::Pointer;
    }
    if let Some(node) = ui.access(resp.id, Role::RadioButton, resp.rect) {
        node.label(name).selected(selected);
    }
    let light = color.luma() > 0.62;
    let check = if light {
        Color::black(0.72)
    } else {
        Color::WHITE
    };
    {
        let mut p = ui.painter();
        p.fill(resp.rect, Corner::Capsule, color);
        p.stroke(resp.rect, Corner::Capsule, 1.0, Color::black(0.16));
        if selected {
            p.icon(resp.rect.center(), 14.0, Icon::Check, check);
        }
    }
    (resp.rect, resp.clicked())
}

/// A small gradient preview chip used to pick a ready-made background
/// gradient. Returns its chip rectangle and whether it was clicked. The
/// moving selection ring is drawn separately by the group with
/// [`selection_ring`].
pub fn gradient_chip(ui: &mut Ui, from: u32, to: u32, name: &str, selected: bool) -> (Rect, bool) {
    let resp = ui.allocate_response(vec2(48.0, 34.0), Sense::Click);
    if resp.hovered {
        ui.ctx.cursor = Cursor::Pointer;
    }
    if let Some(node) = ui.access(resp.id, Role::RadioButton, resp.rect) {
        node.label(name).selected(selected);
    }
    let chip = Rect::from_center_size(resp.rect.center(), vec2(38.0, 24.0));
    {
        let mut p = ui.painter();
        p.shadow(chip.translate(vec2(0.0, 1.5)), 8.0, 5.0, Color::black(0.28));
        p.gradient(
            chip,
            8.0,
            Color::hex(from & 0x00FF_FFFF),
            Color::hex(to & 0x00FF_FFFF),
            vec2(0.85, 1.0),
        );
        // A soft highlight so the chip reads as a tiny piece of glass.
        p.gradient(
            chip,
            8.0,
            Color::white(0.22),
            Color::white(0.0),
            vec2(0.3, 0.7),
        );
        p.stroke(chip, 8.0, 1.0, Color::white(0.26));
        if selected {
            p.icon(
                chip.center() + vec2(0.0, 0.8),
                13.0,
                Icon::Check,
                Color::black(0.30),
            );
            p.icon(chip.center(), 13.0, Icon::Check, Color::WHITE);
        }
    }
    (chip, resp.clicked())
}

/// A color well that opens a picker popup when clicked. Returns `true` on
/// frames where `color` changed.
pub fn color_well(ui: &mut Ui, color: &mut Color, label: &str) -> bool {
    let resp = ui.allocate_response(vec2(46.0, 30.0), Sense::Click);
    ui.ctx.focusable(resp.id);
    if let Some(node) = ui.access(resp.id, Role::ColorWell, resp.rect) {
        node.label(label.to_string())
            .value(format!("#{:06X}", color.to_hex()));
    }
    if ui.ctx.access_requested(resp.id, &Action::Click) {
        ui.ctx.toggle_popup(resp.id);
    }
    if resp.hovered {
        ui.ctx.cursor = Cursor::Pointer;
    }
    if resp.clicked {
        ui.ctx.toggle_popup(resp.id);
    }
    let hover = ui
        .ctx
        .animate_bool(resp.id.with("hover"), resp.hovered, Tuning::SNAP);
    let press = ui
        .ctx
        .animate_bool(resp.id.with("press"), resp.held, Tuning::SNAP);
    let r = resp.rect.shrink(1.0 + 1.5 * press);
    {
        let mut p = ui.painter();
        p.shadow(
            r.translate(vec2(0.0, 2.0)),
            Corner::Capsule,
            7.0,
            Color::black(0.26),
        );
        p.gradient(
            r,
            Corner::Capsule,
            color.lerp(Color::WHITE, 0.14),
            color.lerp(Color::BLACK, 0.10),
            vec2(0.25, 1.0),
        );
        p.stroke(r, Corner::Capsule, 1.2, Color::white(0.30 + 0.30 * hover));
        p.stroke(r.shrink(2.2), Corner::Capsule, 0.8, Color::white(0.12));
    }
    ui.focus_ring(resp.id, r, Corner::Capsule);

    #[derive(Clone, Copy, Default)]
    struct Hue {
        h: f32,
        hex: u32,
    }
    let mut hs: Hue = ui.ctx.get(resp.id);
    if hs.hex != color.to_hex() {
        let (h, s, _) = color.to_hsv();
        // Keep the hue while the color is gray.
        if s > 0.01 {
            hs.h = h;
        }
    }

    let before = color.to_hex();
    let c = &mut *color;
    let pad_w = 212.0;
    popup(ui.ctx, resp.id, r, 244.0, |ui| {
        let (_, mut s, mut v) = c.to_hsv();
        let pad = ui.allocate_response(vec2(pad_w, 140.0), Sense::Drag);
        if let Some(n) = ui.access(pad.id, Role::Slider, pad.rect) {
            n.label(tr("Насыщенность и яркость", "Saturation and brightness"));
        }
        if pad.hovered || pad.held {
            ui.ctx.cursor = Cursor::Pointer;
        }
        if pad.held
            && let Some(p) = pad.pointer
        {
            s = ((p.x - pad.rect.min.x) / pad.rect.width()).clamp(0.0, 1.0);
            v = 1.0 - ((p.y - pad.rect.min.y) / pad.rect.height()).clamp(0.0, 1.0);
        }
        let lift = ui.ctx.animate_bool(pad.id, pad.held, Tuning::PRESS);
        let base = Color::from_hsv(hs.h, 1.0, 1.0);
        let dot = pad.rect.min + vec2(s * pad.rect.width(), (1.0 - v) * pad.rect.height());
        {
            let mut p = ui.painter();
            p.fill(pad.rect, 14.0, base);
            p.gradient(
                pad.rect,
                14.0,
                Color::WHITE,
                Color::white(0.0),
                vec2(1.0, 0.0),
            );
            p.gradient(
                pad.rect,
                14.0,
                Color::black(0.0),
                Color::BLACK,
                vec2(0.0, 1.0),
            );
            p.stroke(pad.rect, 14.0, 1.0, Color::white(0.14));
            let d = Rect::from_center_size(dot, Vec2::splat(20.0 + 8.0 * lift));
            p.fill(d, Corner::Capsule, Color::from_hsv(hs.h, s, v));
            p.stroke(d, Corner::Capsule, 2.5, Color::WHITE);
            p.stroke(d.expand(1.2), Corner::Capsule, 1.0, Color::black(0.35));
        }

        let bar = ui.allocate_response(vec2(pad_w, 22.0), Sense::Drag);
        if let Some(n) = ui.access(bar.id, Role::Slider, bar.rect) {
            n.label(tr("Оттенок", "Hue"));
        }
        if bar.hovered || bar.held {
            ui.ctx.cursor = Cursor::Pointer;
        }
        if bar.held
            && let Some(p) = bar.pointer
        {
            hs.h = ((p.x - bar.rect.min.x - 8.0) / (bar.rect.width() - 16.0)).clamp(0.0, 0.999);
        }
        let lift = ui.ctx.animate_bool(bar.id, bar.held, Tuning::PRESS);
        {
            let mut p = ui.painter();
            let track = bar.rect.shrink2(vec2(0.0, 6.0));
            let n = 6;
            for i in 0..n {
                let w = track.width() / n as f32;
                let seg = Rect::from_min_size(
                    track.min + vec2(w * i as f32, 0.0),
                    vec2(w + 0.5, track.height()),
                );
                let a = Color::from_hsv(i as f32 / n as f32, 0.95, 1.0);
                let b = Color::from_hsv((i + 1) as f32 / n as f32, 0.95, 1.0);
                p.gradient(seg, 0.0, a, b, vec2(1.0, 0.0));
            }
            let x = bar.rect.min.x + 8.0 + hs.h * (bar.rect.width() - 16.0);
            let d = Rect::from_center_size(
                vec2(x, bar.rect.center().y),
                vec2(24.0 + 6.0 * lift, 20.0 + 4.0 * lift),
            );
            p.fill(d, Corner::Capsule, Color::WHITE);
            p.stroke(d, Corner::Capsule, 1.0, Color::black(0.35));
        }

        if pad.held || bar.held {
            *c = Color::from_hsv(hs.h, s, v);
        }
        let hex = format!("#{:06X}", c.to_hex());
        let style = TextStyle::new(12.0).weight(Weight::Semibold);
        let text = ui.layout_text(&hex, &style);
        let row = ui.allocate(vec2(ui.available_width(), text.size.y));
        let c_text = ui.surface.text_color();
        let mut p = ui.painter();
        // Small preview dot before the hex code.
        let dot = Rect::from_center_size(vec2(row.min.x + 8.0, row.center().y), Vec2::splat(12.0));
        p.fill(dot, Corner::Capsule, *c);
        p.stroke(dot, Corner::Capsule, 1.0, Color::white(0.30));
        p.text(
            vec2(row.min.x + 20.0, row.center().y - text.size.y * 0.5),
            &text,
            c_text,
        );
    });
    hs.hex = color.to_hex();
    ui.ctx.set(resp.id, hs);
    before != color.to_hex()
}

#[cfg(test)]
mod country_flag_tests {
    use super::{Server, country_code_prefix, server_details, server_name_without_country};

    #[test]
    fn address_and_protocol_can_be_hidden_independently() {
        let server = Server {
            host: "2001:db8::1".into(),
            port: 443,
            ..Default::default()
        };
        assert_eq!(server_details(&server, false, false), None);
        assert_eq!(
            server_details(&server, false, true).as_deref(),
            Some("[2001:db8::1]:443")
        );
        assert_eq!(
            server_details(&server, true, false).as_deref(),
            Some("VLESS")
        );
        assert_eq!(
            server_details(&server, true, true).as_deref(),
            Some("VLESS · [2001:db8::1]:443")
        );
    }

    #[test]
    fn recognizes_ascii_and_regional_indicator_prefixes() {
        assert_eq!(
            country_code_prefix("FI 🔗 Финляндия").as_deref(),
            Some("FI")
        );
        assert_eq!(
            country_code_prefix("🇫🇮 🔗 Финляндия").as_deref(),
            Some("FI")
        );
        assert_eq!(
            server_name_without_country("FI 🔗 Финляндия"),
            "🔗 Финляндия"
        );
        assert_eq!(server_name_without_country("🇩🇪 🔗 Германия"), "🔗 Германия");
        assert_eq!(server_name_without_country(" DE  "), "DE");
        assert_eq!(country_code_prefix("WIFI АВТО"), None);
        assert_eq!(country_code_prefix("se ♾️ Швеция").as_deref(), Some("SE"));
    }
}
