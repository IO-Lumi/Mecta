use super::*;
use mecta_shared::{
    appearance,
    hello_paths::{HELLO_VECTORS, Lettering},
    identity, motion,
    state::{BackgroundMode, NavLayout},
    surprises::{self, Spot},
    wallpaper,
};

pub fn cover(ratio: f32, dest: Rect) -> Rect {
    let crop = dest.width() / dest.height() / ratio;
    Rect::from_center_size(vec2(0.5, 0.5), vec2(crop.min(1.), (1. / crop).min(1.)))
}

impl Phone {
    fn background(&mut self, ctx: &mut Context, info: &FrameInfo) {
        if self.reload {
            for (i, name) in ["wall.png", "power.png"].iter().enumerate() {
                if let Some((id, _)) = self.photos[i].take() {
                    ctx.remove_image(id);
                }
                if i == 1 && self.data.prefs.power_photo.is_empty() {
                    continue;
                }
                if let Ok(img) = image::open(self.dir.join(name)) {
                    let (w, h) = (img.width(), img.height());
                    self.photos[i] = Some((
                        ctx.add_image(w, h, img.into_rgba8().into_raw()),
                        w as f32 / h as f32,
                    ));
                }
            }
            self.reload = false;
        }
        let p = &self.data.prefs;
        let r = ctx.screen;
        match p.background {
            BackgroundMode::Live => {
                ctx.set(Id::new("wallpaper-quality"), info.gpu.quality);
                let field = wallpaper::background(ctx, p);
                ctx.background().procedural(r, 0., field, 1.);
            }
            BackgroundMode::Photo if self.photos[0].is_some() => {
                let (id, ratio) = self.photos[0].unwrap();
                ctx.background()
                    .image(r, 0., id, cover(ratio, r), Color::WHITE);
            }
            BackgroundMode::Gradient => ctx.background().gradient(
                r,
                0.,
                Color::hex(p.gradient_from),
                Color::hex(p.gradient_to),
                vec2(0.34, 1.),
            ),
            _ => ctx.background().fill(r, 0., Color::hex(p.solid())),
        }
        let amount = if p.increase_contrast {
            0.8
        } else if p.background == BackgroundMode::Live {
            0.27
        } else {
            0.46
        };
        let tone = if p.dark {
            Color::hex(0x040919)
        } else {
            Color::WHITE
        };
        ctx.background().fill(r, 0., tone.fade(amount));
    }

    pub fn intro(&mut self, ui: &mut Ui) {
        let now = ui.ctx.motion.time;
        let elapsed = (now - *self.started.get_or_insert(now)) as f32;
        let p = &self.data.prefs;
        let t = if !p.effects.launch || p.reduce_motion {
            1.
        } else {
            let mut spring = Spring::new(0.);
            if spring.step(1., p.effects.spring(), (elapsed * p.effects.speed).max(0.)) {
                ui.ctx.request_repaint();
            }
            spring.value.clamp(0., 1.)
        };
        let area = ui.allocate(vec2(ui.available_width(), 130.));
        let ink = ui.surface.text_color();
        let accent = ui.ctx.theme.accent;
        let style = p.effects.launch_style;
        if t < 1. {
            ui.ctx.request_repaint();
        }
        if ui
            .interact(ui.make_id("intro"), area, Sense::Click)
            .clicked()
        {
            self.started = None;
        }
        match style {
            0 => {
                let calm = p.reduce_motion || !p.effects.launch || p.effects.quality == 3;
                let local = if calm { 1.5 } else { elapsed * p.effects.speed };
                let mut i = (local / 3.) as usize % HELLO_VECTORS.len();
                if i < 2 && !mecta_shared::i18n::is_english() {
                    i = 1 - i;
                }
                if self.word_index != i || self.greeting.is_none() {
                    self.greeting = Some(Lettering::new(&HELLO_VECTORS[i]));
                    self.word_index = i;
                }
                let ease = |v: f32| {
                    let a = v.clamp(0., 1.);
                    a * a * (3. - 2. * a)
                };
                let sec = local % 3.;
                let leave = ease((sec - 2.58) / 0.42);
                self.greeting.as_ref().unwrap().draw(
                    &mut ui.painter(),
                    area.shrink(12.).translate(vec2(0., -12. * leave)),
                    ease(sec / 1.14),
                    ink.fade(1. - leave),
                    accent.fade(0.55 * p.effects.glow),
                );
                if !calm {
                    let wait = if sec < 1.14 || sec >= 2.58 {
                        0.016
                    } else {
                        (2.58 - sec) / p.effects.speed
                    };
                    ui.ctx
                        .request_repaint_after(std::time::Duration::from_secs_f32(wait));
                }
            }
            1 => identity::wordmark(ui, area, ink, t),
            _ => identity::draw_knot(ui, area, t * 3., accent, self.wire),
        }
        surprises::observe(ui, Spot::Wordmark, area);
    }

    pub fn view(&mut self, ctx: &mut Context, info: &FrameInfo) {
        if self.data.prefs.system_theme {
            self.data.prefs.dark = self.system_dark;
        }
        mecta_shared::i18n::set(self.data.prefs.language);
        appearance::apply(ctx, &self.data.prefs);
        // Phone controls are seen at arm's length. Give the optical edge a
        // slightly wider shoulder without flattening the user's material.
        if !ctx.theme.reduce_transparency && !ctx.theme.increase_contrast {
            let m = &mut ctx.theme.regular;
            m.rim_width *= 1.32;
            m.rim *= 1.24;
            m.outer_refraction *= 1.35;
            m.light_spill *= 1.35;
            m.dark_range.1 = (m.dark_range.1 + 0.19).min(1.);
            m.magnify = 1.035;
        }
        ctx.theme.control_height = 45.;
        ctx.theme.title_size = 23.;
        self.background(ctx, info);
        if self.replay
            || (!self.locked
                && !self.data.greeted
                && self.data.profiles.is_empty()
                && !matches!(self.status, 1 | 2))
        {
            self.welcome(ctx);
            self.sheet.paint(ctx);
            return;
        }
        if self.eggs.is_open() {
            if self.eggs.show(ctx, &mut self.data.secrets) {
                self.save();
            }
            return;
        }
        let screen = ctx.screen;
        let first = self.started.is_none();
        let start = *self.started.get_or_insert(ctx.motion.time);
        let launch = self.data.prefs.effects.launch && !self.data.prefs.reduce_motion;
        let entry = if launch {
            motion::chrome(ctx, Some(start), &self.data.prefs)
        } else {
            1.
        };
        if first && launch && self.data.prefs.effects.morph {
            motion::reset(ctx);
            motion::reset_detail(ctx);
        }
        if self.tab != self.last_tab {
            self.profile_menu = false;
            self.last_tab = self.tab;
            self.notice.clear();
            self.section = 0;
            self.last_section = 0;
            motion::reset(ctx);
            motion::reset_detail(ctx);
            ctx.request_relayout();
        } else if self.section != self.last_section {
            self.last_section = self.section;
            motion::reset_detail(ctx);
            ctx.request_relayout();
        }
        let width = (screen.width() - 32.).clamp(150., 540.);
        let mut area = rect(
            (screen.width() - width) * 0.5,
            12.,
            width,
            screen.height() - 26.,
        );
        let sidebar = !self.data.top_tabs && self.data.prefs.nav_layout == NavLayout::Sidebar;
        let dock = !self.data.top_tabs && !sidebar;
        let prior = self.tab;
        if sidebar {
            let right = self.data.prefs.home.sidebar_right;
            if !right {
                area.min.x += 59.;
            } else {
                area.max.x -= 59.;
            }
            let x = if right {
                area.max.x + 9.
            } else {
                area.min.x - 59.
            };
            region(
                ctx,
                "rail",
                rect(x, area.center().y - 90., 50., 180.),
                |ui| {
                    for (i, icon) in [Icon::Home, Icon::Layers, Icon::Gear].iter().enumerate() {
                        if ui
                            .add(
                                Button::icon_only(*icon)
                                    .width(46.)
                                    .corner(14.)
                                    .selected(i == self.tab),
                            )
                            .clicked()
                        {
                            self.tab = i;
                        }
                    }
                },
            );
        } else if self.data.top_tabs {
            let y = area.min.y + 52.;
            region(ctx, "nav", rect(area.min.x, y, width, 49.), |ui| {
                ui.add(
                    Segmented::new(&mut self.tab, &tabs())
                        .width(width)
                        .fit()
                        .scale(1.12),
                );
            });
        } else {
            // Leave room for the floating bottom dock drawn after the page.
            area.max.y -= 86.;
        }
        if self.tab != prior {
            self.profile_menu = false;
            self.last_tab = self.tab;
            self.notice.clear();
            self.section = 0;
            self.last_section = 0;
            motion::reset(ctx);
            motion::reset_detail(ctx);
            ctx.request_relayout();
        }
        motion::begin(ctx, &self.data.prefs);
        let offset = motion::page_offset(ctx, self.tab, &self.data.prefs);
        region(ctx, "phone", area, |ui| {
            ui.spacing = 10.;
            self.page_header(ui);
            if self.locked {
                ui.label(tr(
                    "Файл профилей сохранён без изменений. Проверьте версию приложения.",
                    "Profile data cannot be read. Check the app version.",
                ));
                return;
            }
            if self.data.top_tabs {
                ui.space(60.);
            }
            if !self.notice.is_empty() {
                self.show_notice(ui);
            }
            if self.busy {
                ui.caption(tr("Загрузка…", "Loading…"));
            }
            let bounds = Rect {
                min: ui.cursor + vec2(0., 8.),
                max: ui.max_rect.max,
            }
            .translate(offset + vec2(0., motion::rise(entry)));
            ui.in_rect(("page", self.tab, self.section), bounds, |ui| {
                ui.opacity = motion::fade(entry);
                match self.tab {
                    0 => ScrollArea::new()
                        .id("home")
                        .show(ui, |ui| self.main_page(ui)),
                    1 => self.servers(ui),
                    _ => ScrollArea::new()
                        .id("settings")
                        .show(ui, |ui| self.settings(ui, info)),
                }
            });
        });
        if dock && !self.sheet.visible() {
            let visible_y = screen.max.y - 50.0;
            let hidden_y = screen.max.y + 76.0;
            let center = vec2(screen.center().x, hidden_y + (visible_y - hidden_y) * entry);
            let items = dock_tabs();
            if TabBar::new(&mut self.tab, &items).show_at(ctx, Id::new("dock-tabs"), center) {
                motion::reset(ctx);
                ctx.request_relayout();
            }
        }
        self.profiles(ctx);
        self.sheet.paint(ctx);
        if self
            .eggs
            .finish(ctx, &mut self.data.secrets, self.tab, self.section, false)
        {
            self.dirty = true;
        }
        if self.dirty && !ctx.input.down {
            self.dirty = false;
            self.save();
        }
    }
}
