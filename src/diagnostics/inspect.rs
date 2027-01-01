use super::*;
use rust_glass::input::Key;

#[derive(Default)]
pub(super) struct Inspect {
    pub overlay: usize,
    boxes: Vec<Rect>,
    target: f32,
    spring: Spring,
    needs_tick: bool,
}

fn step_hz(ctx: &Context) -> u16 {
    if ctx.frame_limit == 0 {
        60
    } else {
        ctx.frame_limit
    }
}

impl Inspect {
    fn step(&mut self, ctx: &mut Context) {
        ctx.motion.step_once(step_hz(ctx));
        self.needs_tick = true;
        // A paused host ignores animation repaints, but honors explicit deadlines.
        ctx.request_repaint_after(Duration::ZERO);
    }

    pub fn shortcuts(&mut self, ctx: &mut Context) {
        if ctx.input.modifiers.ctrl && ctx.input.modifiers.alt {
            if ctx.input.take_key(Key::Space) {
                ctx.motion
                    .set_rate(if ctx.motion.rate() > 0. { 0. } else { 1. });
                ctx.request_repaint();
            }
            if ctx.input.take_key(Key::Right) {
                self.step(ctx);
            }
        }
        // Keep the explicit deadline through a second layout pass at the same time.
        if self.needs_tick {
            if ctx.dt > 0. {
                self.needs_tick = false;
            } else {
                ctx.request_repaint_after(Duration::ZERO);
            }
        }
    }

    pub fn panel(&mut self, ui: &mut Ui, app: &Mecta) {
        let width = ui.available_width();
        let hz = step_hz(ui.ctx);
        ui.strong(tr("Время интерфейса", "Visual timeline"));
        let rates = [1., 0.5, 0.25, 0.1, 0.];
        let mut selected = rates
            .iter()
            .position(|v| *v == ui.ctx.motion.rate())
            .unwrap_or_default();
        let labels = ["1×", "0.5×", "0.25×", "0.1×", tr("Стоп", "Hold")];
        if ui
            .add(Segmented::new(&mut selected, &labels).width(width))
            .changed()
        {
            ui.ctx.motion.set_rate(rates[selected]);
            ui.ctx.request_repaint();
        }
        let label = format!("{}  ·  1/{} {}", tr("Шаг", "Step"), hz, tr("с", "s"));
        if ui
            .add(
                GlassButton::new(&label)
                    .icon(Icon::Forward)
                    .small()
                    .width(width),
            )
            .clicked()
        {
            self.step(ui.ctx);
        }
        ui.caption(tr("Ctrl + Alt + Пробел — пауза и продолжение. Ctrl + Alt + → — кадр. Часы сетевого ядра идут как обычно.","Ctrl + Alt + Space to pause or resume. Ctrl + Alt + → to step. Network timers keep running."));
        pair(
            ui,
            tr("Пружины / переходы", "Springs / morphs"),
            &format!("{} / {}", ui.ctx.moving_springs, ui.ctx.moving_morphs()),
        );
        let t = ui.ctx.motion.time;
        pair(
            ui,
            tr("Время / шаг", "Time / step"),
            &format!("{t:.3} s  ·  {:.2} ms", ui.ctx.dt * 1000.),
        );
        ui.separator();
        ui.strong(tr("Пружина интерфейса", "Interface spring"));
        let physics = app.state.prefs.effects.physics();
        let tuning = physics.tuning();
        let response = ui.allocate_response(vec2(width, 60.), Sense::Drag);
        let area = response.rect;
        let range = (width - 64.).max(1.);
        if (response.held || response.pressed)
            && let Some(pos) = response.pointer
        {
            self.target = ((pos.x - area.min.x - 32.) / range).clamp(0., 1.);
        }
        if self.spring.step(self.target, tuning, ui.ctx.dt)
            && ui.ctx.motion.rate() > 0.
            && area.intersects(&ui.clip)
        {
            ui.ctx.request_repaint();
        }
        let track = ui.surface.text_color().fade(0.12);
        let accent = ui.ctx.theme.accent;
        let origin = vec2(area.min.x + 32., area.center().y);
        let target = origin + vec2(self.target * range, 0.);
        let position = origin + vec2(self.spring.value * range, 0.);
        let mut p = ui.painter();
        p.fill(area, 14., track.fade(0.48));
        p.line(origin, origin + vec2(range, 0.), 2., track);
        p.fill(Rect::from_center_size(target, vec2(4., 28.)), 2., accent);
        p.fill(
            Rect::from_center_size(position, vec2(19., 19.)),
            9.5,
            accent,
        );
        let lens = Rect::from_center_size(position, vec2(44., 44.));
        ui.glass(response.id, lens, 22., ui.ctx.theme.lens, true);
        ui.caption(if ui.ctx.theme.reduce_motion {
            tr(
                "Уменьшение движения включено. Значение меняется сразу.",
                "Reduced motion is on. The spring snaps to its target.",
            )
        } else {
            tr(
                "Нажмите на шкалу или перетащите цель.",
                "Press the track or drag the target.",
            )
        });
        pair(
            ui,
            tr(
                "Жёсткость / демпфирование / масса",
                "Stiffness / damping / mass",
            ),
            &format!(
                "{:.1} / {:.2} / {:.2}",
                physics.stiffness, physics.damping, physics.mass
            ),
        );
        pair(
            ui,
            tr("Позиция / скорость", "Position / velocity"),
            &format!(
                "{:.3} / {:+.3} s⁻¹",
                self.spring.value, self.spring.velocity
            ),
        );
        ui.separator();
        ui.strong(tr("Инспектор", "Inspector"));
        let labels = [
            tr("Выкл.", "Off"),
            tr("Виджеты", "Widgets"),
            tr("Макет", "Layout"),
            tr("Кадр", "Damage"),
        ];
        ui.add(Segmented::new(&mut self.overlay, &labels).width(width));
        ui.caption(match self.overlay{
            1=>tr("Бирюзовый контур показывает область ввода. Наведите указатель, чтобы узнать размер.","Teal outlines mark hit targets. Hover to measure a target."),
            2=>tr("Сиреневые границы показывают размещение элементов с учётом отсечения.","Violet outlines show clipped layout allocations."),
            3=>tr("Оранжевая рамка отмечает перерисовку предыдущего кадра, включая инструменты.","The amber outline marks damage in the preceding frame, including these tools."),
            _=>tr("Наложение доступно на всех экранах.","Inspect any screen with an overlay."),
        });
    }

    /// Does not register any hit targets. Bounds are clipped in logical points;
    /// renderer damage is in device pixels, so convert it exactly once.
    pub fn draw(&mut self, ctx: &mut Context, frames: &Frames) {
        if self.overlay == 0 {
            return;
        }
        self.boxes.clear();
        let color = match self.overlay {
            1 => {
                self.boxes.extend(ctx.hit_bounds());
                Color::hex(0x20deba)
            }
            2 => {
                self.boxes.extend_from_slice(&ctx.layout_rects);
                Color::hex(0xbb8cff)
            }
            _ => {
                if let Some(bounds) = frames.info.gpu.dirty {
                    self.boxes.push(damage(bounds, ctx.pixels_per_point));
                }
                Color::hex(0xff9f0a)
            }
        };
        let screen = ctx.screen;
        let pointer = ctx.input.pointer;
        let layer = ctx.layer(Id::new("dev-outline"), Order::Tooltip);
        let mut focus: Option<Rect> = None;
        let ppp = ctx.pixels_per_point;
        {
            let mut p = ctx.painter(layer, screen);
            for &r in &self.boxes {
                let r = r.intersect(screen);
                if r.width() < 1. || r.height() < 1. {
                    continue;
                }
                let stroke = if self.overlay == 3 { 2. } else { 1. / ppp };
                p.stroke(r.shrink(0.5 * stroke), 0., stroke, color.fade(0.85));
                if pointer.is_some_and(|pos| r.contains(pos))
                    && focus.is_none_or(|old| old.width() * old.height() > r.width() * r.height())
                {
                    focus = Some(r);
                }
            }
        }
        if let Some(r) = focus {
            let label = format!("{:.1} × {:.1} pt", r.width(), r.height());
            let text = ctx.text.layout(&label, &TextStyle::new(11.5).mono());
            let size = text.size + vec2(16., 8.);
            let mut pos = r.min - vec2(0., size.y + 5.);
            if pos.y < 5. {
                pos.y = (r.max.y + 5.).min(screen.max.y - size.y - 5.);
            }
            pos.x = pos.x.min(screen.max.x - size.x - 5.).max(5.);
            let tag = Rect::from_min_size(pos, size);
            let mut p = ctx.painter(layer, screen);
            p.stroke(r.shrink(1.), 0., 2., color);
            p.fill(tag, 7., Color::black(0.92));
            p.text_centered(tag, &text, Color::WHITE, 1.);
        }
    }

    /// Always reachable while the app timeline is paused, even if a navigation
    /// transition has left the settings panel behind a different page.
    pub fn transport(&mut self, ctx: &mut Context, frames: &Frames, pin: bool) {
        let slower = ctx.motion.rate() != 1.;
        if !pin && !slower {
            return;
        }
        if pin && ctx.motion.rate() > 0. {
            ctx.request_repaint();
        }
        let layer = ctx.layer(Id::new("dev-controls"), Order::Tooltip);
        let width = if slower { 196. } else { 132. };
        let screen = ctx.screen;
        let mut panel = Rect::from_min_size(screen.max - vec2(width + 12., 54.), vec2(width, 42.));
        // A graphical-only readout moves out of the way of the pointer.
        if !slower
            && ctx
                .input
                .pointer
                .is_some_and(|p| panel.expand(4.).contains(p))
        {
            panel = panel.translate(vec2(0., -56.));
        }
        let mut ui = Ui::new(ctx, layer, Id::new("dev-hud"), panel);
        let surface = ui.glass(
            Id::new("dev-hud-material"),
            panel,
            21.,
            ui.ctx.theme.thick,
            true,
        );
        let status = if !slower {
            format!(
                "{} FPS  ·  {}",
                frames.fps(),
                frames
                    .latest
                    .map_or_else(|| "—".into(), |ms| format!("{ms:.1} ms"))
            )
        } else if pin {
            format!("{} FPS  {:.2}×", frames.fps(), ui.ctx.motion.rate())
        } else {
            format!("{:.3} s", ui.ctx.motion.time)
        };
        let mut label = panel;
        if slower {
            label.max.x -= 80.;
        }
        let text = fit_text(
            &mut ui,
            &status,
            &TextStyle::new(11.5).mono(),
            label.width() - 8.,
        );
        ui.painter()
            .text_centered(label, &text, surface.text_color(), 1.);
        if slower {
            let mut actions = panel.shrink2(vec2(6., 4.));
            actions.min.x = panel.max.x - 79.;
            ui.row_in_rect("actions", actions, |ui| {
                ui.spacing = 5.;
                ui.surface = surface;
                let step = ui.add(GlassButton::icon_only(Icon::Forward).small().width(33.));
                ui.ctx
                    .access_label(step.id, tr("Следующий кадр", "Next frame"));
                if step.clicked() {
                    self.step(ui.ctx);
                }
                let play = ui.add(GlassButton::icon_only(Icon::Play).small().width(33.));
                ui.ctx
                    .access_label(play.id, tr("Обычная скорость", "Resume at full speed"));
                if play.clicked() {
                    ui.ctx.motion.set_rate(1.);
                    ui.ctx.request_repaint();
                }
            });
        }
    }
}

pub(super) fn damage([x, y, w, h]: [u32; 4], ppp: f32) -> Rect {
    Rect::from_min_size(
        vec2(x as f32, y as f32) / ppp,
        vec2(w as f32, h as f32) / ppp,
    )
}
