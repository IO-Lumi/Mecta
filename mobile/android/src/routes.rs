use super::*;
use mecta_shared::{
    state::Server,
    widgets::{
        country_code_prefix, display_style, draw_server_flag, fit_text, server_name_without_country,
    },
};
use rust_glass::accessibility::Role;
use std::f32::consts::TAU;

pub(super) fn tap(ui: &mut Ui, id: Id, area: Rect, title: &str) -> (bool, f32) {
    let r = ui.interact(id, area, Sense::Click);
    if let Some(node) = ui.access(id, Role::Button, area) {
        node.label(title);
    }
    let press = ui
        .ctx
        .animate_bool(id.with("held"), r.held, Tuning::PRESS)
        .clamp(0., 1.);
    (r.clicked(), press)
}

pub(super) fn line(ui: &mut Ui, area: Rect, label: &str, size: f32, ink: Color, bold: bool) {
    let st = if bold {
        display_style(size)
    } else {
        TextStyle::new(size)
    };
    let l = fit_text(ui, label, &st, area.width().max(0.));
    ui.painter()
        .text(vec2(area.min.x, area.center().y - l.size.y * 0.5), &l, ink);
}

pub(super) fn surface(ui: &mut Ui, id: Id, r: Rect, radius: f32) {
    let mut glass = Glass::new(r, radius, ui.ctx.theme.regular);
    ui.ctx.prepare_glass(id, &mut glass, false);
    let dark = ui.ctx.theme.dark;
    let mut p = ui.painter();
    p.glass(&glass);
    p.fill(
        r,
        radius,
        if dark {
            Color::hex(0x0b1020).fade(0.07)
        } else {
            Color::white(0.20)
        },
    );
}

fn count(n: usize) -> String {
    let ru = match (n % 100, n % 10) {
        (11..=14, _) => "серверов",
        (_, 1) => "сервер",
        (_, 2..=4) => "сервера",
        _ => "серверов",
    };
    format!("{n} {}", tr(ru, if n == 1 { "server" } else { "servers" }))
}

fn server_text(ui: &mut Ui, server: &Server, area: Rect, flags: bool, subtitle: bool, size: f32) {
    let ink = ui.surface.text_color();
    let mut x = area.min.x;
    let cy = area.center().y;
    if let Some(code) = country_code_prefix(&server.name).filter(|_| flags) {
        let flag = rect(x, cy - 9., 27., 18.);
        let mut p = ui.painter();
        draw_server_flag(&mut p, &code, flag);
        p.stroke(flag.expand(0.4), 1., 0.6, ink.fade(0.24));
        x += 39.;
    }
    let width = area.max.x - x;
    let title = if flags {
        server_name_without_country(&server.name)
    } else {
        &server.name
    };
    line(
        ui,
        rect(x, cy - if subtitle { 21. } else { 11. }, width, 22.),
        title,
        size,
        ink,
        true,
    );
    if subtitle {
        line(
            ui,
            rect(x, cy + 2., width, 17.),
            server.kind.label(),
            12.,
            ink.fade(0.72),
            false,
        );
    }
}

impl Phone {
    fn open_import(&mut self) {
        if self.busy || self.locked {
            return;
        }
        if matches!(self.status, 1 | 2) {
            self.notice = tr(
                "Отключитесь, чтобы добавить подписку",
                "Disconnect to add a subscription",
            )
            .into();
        } else {
            self.notice.clear();
            self.action = Some(json!({"cmd":"import"}));
        }
    }

    pub(super) fn page_header(&mut self, ui: &mut Ui) {
        let bar = ui.allocate(vec2(ui.available_width(), 46.));
        let ink = ui.surface.text_color();
        let title = if self.tab == 0 {
            "Mecta"
        } else {
            tabs()[self.tab.min(2)]
        };
        let brand = ui.layout_text(title, &display_style(25.));
        let y = bar.center().y;
        ui.painter()
            .glass_text(vec2(bar.min.x + 3., y - brand.size.y * 0.5), &brand, ink);
        if self.tab == 0 {
            surprises::observe(
                ui,
                Spot::Brand,
                rect(bar.min.x, bar.min.y, brand.size.x + 8., bar.height()),
            );
        }
        if self.tab == 0 && !self.locked {
            self.profile_button(ui, rect(bar.max.x - 46., bar.min.y, 46., 46.));
        }
        if self.tab == 0 && self.data.current().is_some() {
            let status = match self.status {
                1 => tr("Подключение…", "Connecting…").to_owned(),
                2 if self.data.prefs.home.timer => {
                    let elapsed = (ui.ctx.time - *self.connected.get_or_insert(ui.ctx.time)) as u64;
                    ui.ctx
                        .request_repaint_after(std::time::Duration::from_secs(1));
                    format!(
                        "{:02}:{:02}:{:02}",
                        elapsed / 3600,
                        elapsed / 60 % 60,
                        elapsed % 60
                    )
                }
                2 => tr("Подключено", "Connected").to_owned(),
                3 => tr("Ошибка", "Error").to_owned(),
                _ => tr("Отключено", "Disconnected").to_owned(),
            };
            let text = fit_text(
                ui,
                &status,
                &TextStyle::new(13.).weight(Weight::Semibold),
                bar.width() - brand.size.x - 80.,
            );
            let x = bar.max.x - text.size.x - 58.;
            let color = match self.status {
                2 => Color::hex(if ui.ctx.theme.dark {
                    0x69edc4
                } else {
                    0x00855b
                }),
                1 => Color::ORANGE,
                3 => Color::RED,
                _ => ink.fade(0.5),
            };
            let mut p = ui.painter();
            p.fill(rect(x - 15., y - 3.5, 7., 7.), Corner::Capsule, color);
            p.text(vec2(x, y - text.size.y * 0.5), &text, ink.fade(0.86));
        } else if self.tab == 1 && !self.locked && self.data.current().is_some() {
            let plus = rect(bar.max.x - 45., bar.min.y, 45., 45.);
            if ui
                .in_rect("add", plus, |ui| ui.icon_button(Icon::Plus))
                .clicked()
            {
                self.open_import();
            }
        }
    }

    pub(super) fn show_notice(&mut self, ui: &mut Ui) {
        let w = ui.available_width();
        let ink = ui.surface.text_color();
        let r = ui.allocate(vec2(w, 60.));
        let id = ui.make_id("notice");
        surface(ui, id, r, 18.);
        let end = rect(r.max.x - 44., r.center().y - 22., 44., 44.);
        let close = tap(ui, id, end, tr("Закрыть", "Close")).0;
        ui.painter().icon(end.center(), 18., Icon::Close, ink);
        ui.in_rect(
            "message",
            rect(r.min.x + 13., r.min.y + 6., w - 57., 48.),
            |ui| {
                ScrollArea::new().id("message").show(ui, |ui| {
                    ui.label(&self.notice);
                });
            },
        );
        if close {
            self.notice.clear();
        }
    }

    fn power(&self, ui: &mut Ui) -> bool {
        let home = &self.data.prefs.home;
        let size = home
            .power_size
            .min(ui.available_width() - 54.)
            .min((ui.ctx.screen.height() - 512.).max(104.));
        let on = self.status == 2;
        let busy = self.status == 1;
        let id = ui.make_id("power");
        let block = ui.allocate(vec2(ui.available_width(), size + 94.));
        let center = vec2(block.center().x, block.min.y + size / 2. + 26.);
        let label = match self.status {
            1 => tr("Отменить", "Cancel"),
            2 => tr("Отключить", "Disconnect"),
            _ => tr("Подключить", "Connect"),
        };
        let (clicked, press) = tap(
            ui,
            id,
            block.shrink2(vec2((block.width() - size - 42.).max(0.) / 2., 0.)),
            label,
        );
        let target = Rect::from_center_size(center, Vec2::splat(size));
        surprises::observe(ui, Spot::Dial, target);
        let t = ui
            .ctx
            .animate_bool(id.with("on"), on, Tuning::new(0.42, 0.83))
            .clamp(0., 1.);
        let d = size * (1. - press * 0.072);
        let bounds = Rect::from_center_size(center, Vec2::splat(d));
        let mut glass = Glass::new(
            bounds,
            Corner::Capsule,
            if home.clear_lens {
                ui.ctx.theme.clear
            } else {
                ui.ctx.theme.lens
            },
        );
        glass.material.depth *= 1.55;
        glass.material.magnify = 1.14 + 0.09 * press + 0.04 * t;
        glass.material.rim_width *= 1.55;
        glass.material.rim_base = 0.20;
        glass.light_bend = 0.65 * press + 0.48 * t;
        if let Some(pos) = ui.ctx.input.pointer {
            glass = glass.glow(pos, press * 0.68);
        }
        ui.ctx.prepare_glass(id, &mut glass, false);
        let ink = ui.surface.text_color();
        let active = Color::hex(if ui.ctx.theme.dark {
            0x77ffda
        } else {
            0x00715b
        });
        let light = ink.lerp(active, t);
        let spin = busy && !ui.ctx.theme.reduce_motion;
        if spin {
            ui.ctx.request_repaint();
        }
        let angle = if spin {
            ui.ctx.motion.time as f32 * 4.
        } else {
            -TAU * 0.25
        };
        let l = ui.layout_text(label, &display_style(20.));
        let mut p = ui.painter();
        if home.ring != 2 || busy {
            let r = d * 0.5 + 13.;
            for i in 0..60 {
                let a = TAU * i as f32 / 60.;
                let v = vec2(a.cos(), a.sin());
                let major = i % 5 == 0;
                let len = if major { 6. } else { 2.5 };
                p.line(
                    center + v * r,
                    center + v * (r + len),
                    if major { 1.6 } else { 1. },
                    light.fade(if major { 0.56 } else { 0.26 }),
                );
            }
            p.arc(
                center,
                r - 6.,
                1.4,
                angle,
                TAU,
                light.fade(0.12),
                light.fade(0.12),
            );
            if busy || home.ring == 1 || t > 0.001 {
                p.arc(
                    center,
                    r - 6.,
                    2.,
                    angle,
                    if busy {
                        1.8
                    } else if home.ring == 1 {
                        TAU
                    } else {
                        TAU * t
                    },
                    light.fade(if busy { 0.05 } else { 0.64 }),
                    light,
                );
            }
        }
        if let Some((id, ratio)) = self.photos[1] {
            p.image(
                bounds,
                Corner::Capsule,
                id,
                view::cover(ratio, bounds),
                Color::WHITE,
            );
        }
        p.glass(&glass);
        p.fill(bounds, Corner::Capsule, active.fade(t * 0.105));
        p.catchlight(bounds, light.fade(0.42), vec2(-0.3, -0.5 + 0.5 * t));
        let stroke = (d * 0.03).clamp(3.2, 5.);
        p.arc(
            center + vec2(0., d * 0.013),
            d * 0.151,
            stroke,
            -0.94,
            5.02,
            light,
            light,
        );
        p.line(
            center - vec2(0., d * 0.181),
            center - vec2(0., d * 0.016),
            stroke,
            light,
        );
        p.text_centered(
            rect(block.min.x, block.max.y - 37., block.width(), 32.),
            &l,
            ink,
            1. - 0.045 * press,
        );
        clicked
    }

    fn toggle(&mut self) {
        if matches!(self.status, 1 | 2) {
            self.action = Some(json!({"cmd":"stop"}));
        } else if !self.busy {
            self.notice.clear();
            match self.data.tunnel() {
                Ok(config) => {
                    self.status = 1;
                    let n = &self.data.connection;
                    self.action = Some(
                        json!({"cmd":"start","config":config,"tun":n.mode.uses_tun(),"dns":n.dns_server(),"split":n.split}),
                    );
                }
                Err(error) => self.notice = error,
            }
        }
    }

    fn ping(&mut self, ui: &mut Ui, area: Rect, index: usize) {
        let id = ui.make_id(("ping", index));
        let pending = self.probes.pending(index);
        let sample = self.probes.samples.get(&index);
        let title = tr("Пинг", "Ping");
        let (click, held) = tap(ui, id, area, title);
        let ink = ui.surface.text_color();
        let mark = if ui.ctx.theme.dark {
            Color::hex(0x8bf6d7)
        } else {
            Color::hex(0x006a53)
        };
        let (label, color) = match sample {
            _ if pending => (tr("Замер", "Testing").to_owned(), ink),
            None => (title.to_owned(), ink),
            Some(None) => (
                tr("Нет ответа", "No reply").to_owned(),
                if ui.ctx.theme.dark {
                    Color::hex(0xffc7b9)
                } else {
                    Color::hex(0xa12414)
                },
            ),
            Some(Some(ms)) => (format!("{ms} {}", tr("мс", "ms")), mark),
        };
        let wide = area.width() > 88.;
        let show_icon = sample.is_none() && !pending;
        let st = TextStyle::new(if wide { 14. } else { 12. }).weight(Weight::Semibold);
        let text = fit_text(
            ui,
            &label,
            &st,
            area.width() - if show_icon { 28. } else { 8. },
        );
        let bg = area.shrink2(vec2(1. + held * 2., if wide { 3. } else { 6. } + held));
        let spin = pending && !ui.ctx.theme.reduce_motion;
        if spin {
            ui.ctx.request_repaint();
        }
        let a = if spin {
            ui.ctx.motion.time as f32 * 5.
        } else {
            0.
        };
        let mut lens = Glass::new(bg, Corner::Capsule, ui.ctx.theme.clear);
        lens.material.depth = 9.;
        lens.material.refraction *= 0.56 + held * 0.28;
        lens.material.magnify = 1.04 + held * 0.12;
        lens.material.shadow *= 0.46;
        lens.brightness = held * 0.11;
        lens.light_bend = 0.52 * held;
        ui.ctx.prepare_glass(id, &mut lens, false);
        let mut p = ui.painter();
        p.glass(&lens);
        let mut r = bg;
        if show_icon {
            let start = bg.center().x - text.size.x * 0.5 - 9.;
            p.icon(vec2(start, bg.center().y), 16., Icon::Flash, color);
            r.min.x += 18.;
        } else if pending {
            p.arc(
                vec2(bg.min.x + 11., bg.center().y),
                5.,
                1.4,
                a,
                4.7,
                ink.fade(0.1),
                ink,
            );
            r.min.x += 14.;
        }
        p.text_centered(r, &text, color, 1.);
        if click && !pending {
            self.probes.one(index);
            ui.ctx.request_repaint();
        }
    }

    fn empty(&mut self, ui: &mut Ui) {
        ui.spacing = 10.;
        ui.space((ui.ctx.screen.height() * 0.16 - 20.).clamp(0., 132.));
        if self.data.prefs.effects.launch_style != 0 {
            self.intro(ui);
        }
        ui.space(12.);
        let ink = ui.surface.text_color();
        centered(ui, tr("Первое подключение", "First connection"), 22., ink);
        centered(
            ui,
            tr(
                "Нужна подписка или ссылка сервера",
                "Use a subscription or a server link",
            ),
            14.,
            ink.fade(0.75),
        );
        ui.space(18.);
        let w = ui.available_width().min(300.);
        if ui
            .horizontal_centered(|ui| {
                ui.add(
                    Button::new(tr("Добавить подписку", "Add subscription"))
                        .icon(Icon::Plus)
                        .width(w)
                        .large()
                        .clear(),
                )
            })
            .clicked()
        {
            self.open_import();
        }
    }

    pub(super) fn main_page(&mut self, ui: &mut Ui) {
        if self.data.current().is_none() {
            self.empty(ui);
            return;
        }
        let w = ui.available_width();
        let ink = ui.surface.text_color();
        let room = (ui.ctx.screen.height() - 670.).clamp(0., 230.);
        ui.spacing = 0.;
        ui.space(4. + room * 0.17);
        if self.power(ui) {
            self.toggle();
        }
        ui.space(18. + room * 0.12);
        let row = ui.allocate(vec2(w, 84.));
        let id = ui.make_id("current-server");
        let ping_width = if w < 292. { 78. } else { 98. };
        let ping = rect(
            row.max.x - ping_width - 12.,
            row.center().y - 24.,
            ping_width,
            48.,
        );
        let mut main = row;
        main.max.x = ping.min.x - 3.;
        let (clicked, held) = tap(ui, id, main, tr("Выбрать сервер", "Select server"));
        if clicked {
            self.tab = 1;
        }
        surface(ui, id, row, 26.);
        if held > 0.001 {
            ui.painter().fill(row, 26., ink.fade(0.06 * held));
        }
        let home = self.data.prefs.home;
        let server = self.data.current().unwrap();
        let mut text = main.shrink2(vec2(if w < 280. { 10. } else { 17. }, 0.));
        text.max.x -= 9.;
        server_text(ui, server, text, home.flags, home.protocol, 16.);
        ui.painter().icon(
            vec2(main.max.x - 14., main.center().y),
            16.,
            Icon::ChevronRight,
            ink.fade(0.63),
        );
        self.ping(ui, ping, self.data.profiles[self.data.active].selected);

        ui.space(18. + room * 0.09);
        let bar = ui.allocate(vec2(w, 46.));
        let compact = w < 280.;
        let add = rect(
            bar.max.x - if compact { 45. } else { 120. },
            bar.min.y,
            if compact { 45. } else { 120. },
            45.,
        );
        line(
            ui,
            rect(bar.min.x + 4., bar.min.y, add.min.x - bar.min.x - 6., 46.),
            tr("Подписки", "Subscriptions"),
            19.,
            ink,
            true,
        );
        if ui
            .in_rect("add", add, |ui| {
                ui.add(if compact {
                    Button::icon_only(Icon::Plus)
                } else {
                    Button::new(tr("Добавить", "Add"))
                        .icon(Icon::Plus)
                        .width(add.width())
                })
            })
            .clicked()
        {
            self.open_import();
        }
        ui.space(6.);
        let mut select = None;
        for (i, p) in self.data.profiles.iter().enumerate() {
            let row = ui.allocate(vec2(w, 68.));
            if !row.intersects(&ui.clip) {
                continue;
            }
            let id = ui.make_id(("profile", i));
            let (click, held) = tap(ui, id, row, &p.name);
            if click {
                select = Some(i);
            }
            let active = i == self.data.active;
            let icon = rect(row.min.x + 4., row.center().y - 19., 38., 38.);
            let mut paint = ui.painter();
            if i > 0 {
                paint.line(
                    row.min + vec2(54., 0.),
                    row.min + vec2(w - 6., 0.),
                    0.7,
                    ink.fade(0.17),
                );
            }
            if held > 0.001 {
                paint.fill(row, 16., ink.fade(held * 0.1));
            }
            paint.fill(icon, 13., ink.fade(0.11));
            paint.icon(icon.center(), 21., Icon::Layers, ink.fade(0.86));
            paint.icon(
                vec2(row.max.x - 13., row.center().y),
                16.,
                Icon::ChevronRight,
                ink.fade(0.64),
            );
            let title = rect(row.min.x + 54., row.min.y + 12., w - 86., 23.);
            line(ui, title, &p.name, 16., ink, true);
            let mut detail = count(p.servers.len());
            if active {
                detail.push_str(tr("  ·  Выбрано", "  ·  Selected"));
            }
            line(
                ui,
                title.translate(vec2(0., 21.)),
                &detail,
                13.,
                ink.fade(0.75),
                false,
            );
        }
        if let Some(i) = select {
            if i == self.data.active {
                self.tab = 1;
            } else if matches!(self.status, 1 | 2) || self.busy {
                self.notice = tr(
                    "Отключитесь перед сменой подписки",
                    "Disconnect before switching subscriptions",
                )
                .into();
            } else {
                self.cancel_probes();
                self.probes.reset();
                self.data.active = i;
                self.ordering = None;
                self.tab = 1;
                self.save();
            }
        }
    }

    fn cancel_probes(&mut self) {
        if self.probes.remaining() > 0 {
            self.probes.cancel();
            self.action = Some(json!({"cmd":"cancelPing"}));
        }
    }

    fn profile_controls(&mut self, ui: &mut Ui) {
        let index = self.data.active;
        let profile = &self.data.profiles[index];
        let w = ui.available_width();
        let ink = ui.surface.text_color();
        let r = ui.allocate(vec2(w, 54.));
        let menu = rect(r.max.x - 45., r.center().y - 22.5, 45., 45.);
        let title = rect(r.min.x + 3., r.min.y + 3., r.width() - 55., 25.);
        line(ui, title, &profile.name, 18., ink, true);
        line(
            ui,
            title.translate(vec2(0., 22.)),
            &count(profile.servers.len()),
            13.,
            ink.fade(0.74),
            false,
        );
        if ui
            .in_rect("menu", menu, |ui| {
                ui.add(Button::icon_only(if self.profile_menu {
                    Icon::Close
                } else {
                    Icon::Ellipsis
                }))
            })
            .clicked()
        {
            self.profile_menu = !self.profile_menu;
        }
        let active = matches!(self.status, 1 | 2);
        if self.profile_menu {
            ui.add_enabled(!active&&!self.busy,|ui|{
                if ui.add(Button::new(tr("Переименовать","Rename")).width(w).icon(Icon::Pencil)).clicked(){
                    self.action=Some(json!({"cmd":"edit","code":17,"title":tr("Подписка","Subscription"),"value":profile.name}));
                    self.profile_menu=false;
                }
                if ui.add(Button::new(tr("Удалить подписку","Delete subscription")).icon(Icon::Trash).width(w)).clicked(){
                    self.profile_menu=false;
                    self.action=Some(json!({"cmd":"delete","index":index}));
                }
            });
        }
        let remaining = self.probes.remaining();
        let label = if remaining > 0 {
            format!("{} · {remaining}", tr("Стоп", "Stop"))
        } else {
            tr("Пинг всех", "Ping all").to_owned()
        };
        let refresh = !profile.url.is_empty();
        let half = if refresh { (w - 8.) * 0.5 } else { w };
        let mut check = false;
        ui.horizontal(|ui| {
            ui.spacing = 8.;
            if refresh
                && ui
                    .add_enabled(!self.busy && !active, |ui| {
                        ui.add(Button::new(tr("Обновить", "Refresh")).width(half))
                    })
                    .clicked()
            {
                self.busy = true;
                self.action = Some(
                    json!({"cmd":"refresh","url":profile.url,"name":profile.name,"replace":index}),
                );
            }
            let btn = Button::new(&label).width(half);
            check = ui
                .add(if half >= 142. {
                    btn.icon(if remaining > 0 {
                        Icon::Close
                    } else {
                        Icon::Flash
                    })
                } else {
                    btn
                })
                .clicked();
        });
        if check {
            if remaining > 0 {
                self.cancel_probes();
            } else {
                self.probes.all(profile.servers.len());
            }
        }
        if active {
            ui.caption(tr(
                "Отключитесь для смены сервера",
                "Disconnect to change servers",
            ));
        }
    }

    pub(super) fn servers(&mut self, ui: &mut Ui) {
        if self.data.current().is_none() {
            ScrollArea::new().id("empty").show(ui, |ui| self.empty(ui));
            return;
        }
        let w = ui.available_width();
        let index = self.data.active;
        let home = self.data.prefs.home;
        let sort = self.data.prefs.effects.server_order.min(1);
        let profile = &self.data.profiles[index];
        let n = profile.servers.len();
        let key = (index, n, sort, home.favorites_first);
        if self.ordering != Some(key) {
            let mut order: Vec<usize> = (0..n).collect();
            if sort == 1 {
                order.sort_by_cached_key(|&i| profile.servers[i].name.to_lowercase());
            }
            if home.favorites_first {
                order.sort_by_key(|i| !profile.favorites.contains(i));
            }
            self.order = order;
            self.ordering = Some(key);
        }
        ui.spacing = 9.;
        self.profile_controls(ui);
        let height = home.row_height.max(if home.protocol { 56. } else { 48. });
        let mut select = None;
        let mut star = None;
        ui.spacing = 4.;
        ui.space(6.);
        let h = (ui.available_height() - 5.).max(60.);
        ScrollArea::new()
            .height(h)
            .id("servers")
            .fade(6., 12.)
            .show_rows(ui, height, n, |ui, range| {
                for pos in range {
                    let i = self.order[pos];
                    let p = &self.data.profiles[index];
                    let server = &p.servers[i];
                    let selected = p.selected == i;
                    let id = ui.make_id(("server", index, i));
                    let row = ui.allocate(vec2(w, height));
                    let fav = rect(row.max.x - 44., row.min.y, 44., height);
                    let ping = rect(fav.min.x - 80., row.center().y - 23., 80., 46.);
                    let mut main = row;
                    main.max.x = ping.min.x;
                    let (click, press) = tap(ui, id, main, &server.name);
                    if click {
                        select = Some(i);
                    }
                    if tap(ui, id.with("star"), fav, tr("Избранное", "Favorite")).0 {
                        star = Some(i);
                    }
                    let ink = ui.surface.text_color();
                    let t = ui
                        .ctx
                        .animate_bool(id.with("selection"), selected, Tuning::SNAP)
                        .clamp(0., 1.);
                    let accent = ui.ctx.theme.accent;
                    if t + press > 0.001 {
                        let mut g =
                            Glass::new(row, 17., ui.ctx.theme.regular).presence(t.max(press));
                        g.light_bend = press * 0.6;
                        ui.ctx.prepare_glass(id, &mut g, false);
                        let mut paint = ui.painter();
                        paint.glass(&g);
                        paint.fill(row, 17., accent.fade(t * 0.10 + 0.08 * press));
                        paint.fill(
                            rect(row.min.x + 3., row.center().y - 8., 3., 16.),
                            2.,
                            ink.fade(t * 0.87),
                        );
                    }
                    ui.painter().icon(
                        fav.center(),
                        20.,
                        Icon::Star,
                        if p.favorites.contains(&i) {
                            Color::hex(0xffbf32)
                        } else {
                            ink.fade(0.42)
                        },
                    );
                    server_text(
                        ui,
                        server,
                        main.shrink2(vec2(11., 0.)),
                        home.flags,
                        home.protocol,
                        self.data.prefs.effects.text_size.clamp(13., 17.),
                    );
                    self.ping(ui, ping, i);
                }
            });
        if let Some(i) = star {
            let fav = &mut self.data.profiles[index].favorites;
            if !fav.remove(&i) {
                fav.insert(i);
            }
            self.ordering = None;
            self.save();
        }
        if let Some(i) = select {
            let p = &mut self.data.profiles[index];
            if i == p.selected {
                self.tab = 0;
            } else if !matches!(self.status, 1 | 2) && !self.busy {
                p.selected = i;
                self.tab = 0;
                self.save();
            }
        }
    }
}
