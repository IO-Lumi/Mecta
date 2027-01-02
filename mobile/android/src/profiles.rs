use super::*;
use crate::routes::{line, surface, tap};
use mecta_shared::{i18n::Language, scene::SCHEMES, widgets::display_style};

fn avatar(ui: &mut Ui, area: Rect, name: &str, active: bool) {
    let first = name
        .chars()
        .find(|c| c.is_alphanumeric())
        .map(|c| c.to_uppercase().collect::<String>())
        .unwrap_or_else(|| "M".into());
    let l = ui.layout_text(&first, &display_style(17.));
    let color = ui
        .ctx
        .theme
        .accent
        .lerp(Color::hex(0x7c3aed), if active { 0.25 } else { 0.55 });
    let mut glass = Glass::new(
        area,
        Corner::Capsule,
        ui.ctx.theme.lens.tinted(color.fade(0.52)),
    );
    let id = ui.make_id(("initial", area.min.y as i32));
    ui.ctx.prepare_glass(id, &mut glass, false);
    let mut p = ui.painter();
    p.glass(&glass);
    p.fill(area, Corner::Capsule, color.fade(0.38));
    p.text_centered(area, &l, Color::WHITE, 1.);
}

impl Phone {
    pub fn profile_button(&mut self, ui: &mut Ui, r: Rect) {
        let (click, held) = tap(ui, ui.make_id("profiles"), r, tr("Профили", "Profiles"));
        avatar(ui, r.shrink(2. + held * 2.), &self.data.profile_name, true);
        if click && !self.busy && self.switch_after_stop.is_none() {
            self.picker = true;
            ui.ctx.request_repaint();
        }
    }

    pub fn profiles(&mut self, ctx: &mut Context) {
        let w = (ctx.screen.width() - 24.).min(520.);
        let h = (238. + 64. * self.data.inactive.len() as f32).min(ctx.screen.height() - 32.);
        let mut open = self.picker;
        let mut switch = None;
        let mut close = false;
        sheet(ctx, Id::new("profile-picker"), &mut open, w, h, |ui| {
            let ink = ui.surface.text_color();
            let width = ui.available_width();
            ui.spacing = 4.;
            let head = ui.allocate(vec2(width, 44.));
            line(ui, head, tr("Профили", "Profiles"), 22., ink, true);
            let x = rect(head.max.x - 44., head.min.y, 44., 44.);
            if tap(ui, ui.make_id("close"), x, tr("Закрыть", "Close")).0 {
                close = true;
            }
            ui.painter().icon(x.center(), 21., Icon::Close, ink);
            ui.caption(tr(
                "При смене профиля VPN отключится",
                "Switching profiles disconnects VPN",
            ));
            let height = (ui.available_height() - 56.).max(42.);
            ScrollArea::new()
                .height(height)
                .id("profiles")
                .show(ui, |ui| {
                    ui.spacing = 4.;
                    for i in 0..=self.data.inactive.len() {
                        let active = i == 0;
                        let (name, count) = if active {
                            (&self.data.profile_name, self.data.profiles.len())
                        } else {
                            let p = &self.data.inactive[i - 1];
                            (&p.name, p.subscriptions.len())
                        };
                        let r = ui.allocate(vec2(width, 60.));
                        let id = ui.make_id(("profile", i));
                        let mut pick = r;
                        pick.max.x -= 46.;
                        let (click, held) = tap(ui, id, pick, name);
                        if click {
                            if active {
                                close = true;
                            } else {
                                switch = Some(i - 1);
                            }
                        }
                        let color = ui.ctx.theme.accent;
                        if active || held > 0. {
                            ui.painter().fill(pick, 17., color.fade(0.20 + 0.12 * held));
                            ui.painter().stroke(pick, 17., 1., color.fade(0.65));
                        }
                        avatar(
                            ui,
                            rect(r.min.x + 9., r.min.y + 12., 36., 36.),
                            name,
                            active,
                        );
                        let title = rect(
                            r.min.x + 54.,
                            r.min.y + 9.,
                            pick.width() - if active { 90. } else { 60. },
                            22.,
                        );
                        line(ui, title, name, 15., ink, true);
                        line(
                            ui,
                            title.translate(vec2(0., 20.)),
                            &format!("{} {count}", tr("Подписок", "Subscriptions")),
                            12.,
                            ink.fade(0.76),
                            false,
                        );
                        if active {
                            ui.painter().icon(
                                vec2(pick.max.x - 18., pick.center().y),
                                19.,
                                Icon::Check,
                                ink,
                            );
                        }
                        let edit = rect(pick.max.x, r.min.y, 46., 60.);
                        let label = if active {
                            tr("Имя профиля", "Profile name")
                        } else {
                            tr("Удалить профиль", "Delete profile")
                        };
                        if tap(ui, id.with("edit"), edit, label).0 {
                            self.action = Some(if active {
                                json!({"cmd":"edit","code":25,"title":label,"value":name})
                            } else {
                                json!({"cmd":"delete","code":26,"index":i-1})
                            });
                            close = true;
                        }
                        ui.painter().icon(
                            edit.center(),
                            19.,
                            if active { Icon::Pencil } else { Icon::Trash },
                            ink.fade(0.8),
                        );
                    }
                });
            ui.surface = Surface::Content {
                dark: ui.ctx.theme.dark,
            };
            if ui
                .add(
                    Button::new(tr("Новый профиль", "New profile"))
                        .icon(Icon::Plus)
                        .width(width),
                )
                .clicked()
            {
                self.action = Some(
                    json!({"cmd":"edit","code":24,"title":tr("Новый профиль","New profile"),"value":""}),
                );
                close = true;
            }
        });
        self.picker = open && !close;
        if let Some(i) = switch {
            self.switch_profile(i);
        }
    }

    pub fn welcome(&mut self, ctx: &mut Context) {
        let screen = ctx.screen;
        let w = (screen.width() - 32.).min(480.);
        let h = screen.height();
        let area = rect((screen.width() - w) * 0.5, 12., w, h - 24.);
        region(ctx, "welcome", area, |ui| {
            ScrollArea::new().id("welcome-scroll").show(ui, |ui| {
                ui.spacing = 0.;
                let ink = ui.surface.text_color();
                let top = ui.allocate(vec2(w, 46.));
                if let Some(id) = self.welcome_logo {
                    ui.painter().image(
                        rect(top.min.x, top.min.y + 6., 34., 34.),
                        9.,
                        id,
                        rect(0., 0., 1., 1.),
                        Color::WHITE,
                    );
                }
                line(
                    ui,
                    rect(top.min.x + 43., top.min.y, 80., 46.),
                    "Mecta",
                    20.,
                    ink,
                    true,
                );
                let mut lang = self.data.prefs.language.index();
                let width = (w - 126.).min(188.);
                if ui
                    .in_rect(
                        "lang",
                        rect(top.max.x - width, top.min.y, width, 46.),
                        |ui| {
                            ui.add(
                                Segmented::new(&mut lang, &Language::LABELS)
                                    .width(width)
                                    .fit(),
                            )
                        },
                    )
                    .changed()
                {
                    self.data.prefs.language = Language::from_index(lang);
                    self.started = None;
                    self.save();
                }
                let space = ((h - 505.) / 4.).clamp(12., 112.);
                ui.space(space * 1.65);
                self.intro(ui);
                ui.space(space * 0.6);
                centered(
                    ui,
                    tr("Настройте Mecta под себя", "Make Mecta yours"),
                    20.,
                    ink,
                );
                ui.space(space * 0.7);
                let cols = if w < 352. { 4 } else { 8 };
                let d = (w / cols as f32).min(48.);
                let palette = ui.allocate(vec2(w, d * (8 / cols) as f32 + 12.));
                let panel = Rect::from_center_size(
                    palette.center(),
                    vec2(d * cols as f32, palette.height()),
                );
                surface(ui, ui.make_id("colors"), panel, 27.);
                for (i, s) in SCHEMES.into_iter().enumerate() {
                    let hit = Rect::from_min_size(
                        panel.min + vec2((i % cols) as f32 * d, 6. + (i / cols) as f32 * d),
                        Vec2::splat(d),
                    );
                    let id = ui.make_id(("scheme", i));
                    let (click, press) = tap(ui, id, hit, s.name());
                    if click {
                        s.apply(&mut self.data.prefs);
                        self.save();
                    }
                    let active = s.selected(&self.data.prefs);
                    let r = hit.shrink(8. + press * 2.);
                    let [a, b] = s.inks();
                    let mut p = ui.painter();
                    p.gradient(r, Corner::Capsule, a, b, vec2(0.3, 1.));
                    if active {
                        p.stroke(r.expand(3.), Corner::Capsule, 2., ink);
                    }
                }
                ui.space(space);
                let label = if self.replay {
                    tr("Готово", "Done")
                } else {
                    tr("Начать", "Get started")
                };
                if ui
                    .horizontal_centered(|ui| {
                        ui.add(
                            Button::new(label)
                                .icon(Icon::ChevronRight)
                                .width(206.)
                                .clear(),
                        )
                    })
                    .clicked()
                {
                    self.data.greeted = true;
                    self.started = None;
                    if !self.replay {
                        self.tab = 0;
                        self.picker = true;
                    }
                    self.replay = false;
                    self.save();
                    ui.ctx.request_relayout();
                }
            });
        });
    }
}
