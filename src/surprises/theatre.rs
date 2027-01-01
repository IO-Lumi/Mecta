//! Shared aperture, controls, and collection. No application or network handle.
use super::{games::Game, painting::*, puzzles::Puzzle, studio::Studio, *};
use rust_glass::{accessibility::Role, context::Cursor};

pub(super) enum Route {
    Stay,
    Album,
    Close,
}
enum Activity {
    Game(Game),
    Puzzle(Puzzle),
    Print,
    Studio(Studio),
}

pub(super) struct Scene {
    id: Egg,
    preview: bool,
    solved: bool,
    t: f32,
    activity: Activity,
}

fn stage(ctx: &mut Context) -> (Ui<'_>, Rect) {
    let area = ctx.screen;
    let layer = ctx.layer(Id::new("observatory"), Order::Modal);
    let mut ui = Ui::new(ctx, layer, Id::new("stage"), area);
    let card = Rect::from_center_size(
        area.center(),
        vec2(
            (area.width() - 24.).min(590.),
            (area.height() - 24.).min(466.),
        ),
    );
    let mut p = ui.painter();
    p.fill(area, 0., Color::black(0.52));
    p.shadow(card.translate(vec2(0., 14.)), 32., 36., Color::black(0.42));
    p.gradient(card, 32., Color::hex(0x1d2b48), NIGHT, vec2(0.3, 1.));
    p.stroke(card, 32., 1., Color::white(0.24));
    (ui, card)
}

fn control(ui: &mut Ui, area: Rect, text: &str, icon: Option<Icon>) -> bool {
    let id = ui.make_id(text);
    let r = ui.interact(id, area, Sense::Click);
    ui.ctx.focusable(id);
    if let Some(n) = ui.access(id, Role::Button, area) {
        n.label(text);
    }
    if r.hovered {
        ui.ctx.cursor = Cursor::Pointer;
    }
    let v = ui.ctx.animate_bool(id.with(1), r.hovered, Tuning::SNAP);
    let press = ui.ctx.animate_bool(id.with(2), r.held, Tuning::PRESS);
    let rect = area.shrink(press * 1.6);
    ui.painter()
        .fill(rect, Corner::Capsule, Color::white(0.085 + v * 0.095));
    if let Some(icon) = icon {
        ui.painter().icon(rect.center(), 17., icon, Color::WHITE);
    } else {
        caption(ui, rect.center(), text, 13., Color::WHITE);
    }
    ui.focus_ring(id, area, Corner::Capsule);
    r.clicked()
}
fn close(ui: &mut Ui, card: Rect) -> bool {
    control(
        ui,
        Rect::from_center_size(vec2(card.max.x - 36., card.min.y + 36.), Vec2::splat(36.)),
        tr("Закрыть", "Close"),
        Some(Icon::Close),
    )
}

impl Egg {
    fn hint(self) -> &'static str {
        use Egg::*;
        match self {
            Eclipse => tr(
                "Совместите диски и нажмите трижды",
                "Align and click three eclipses",
            ),
            Catch => tr(
                "Нажмите и поймайте пять звёзд",
                "Click to start and catch five stars",
            ),
            Vine => tr("Посадите шесть цветов", "Plant six flowers"),
            Mirror => tr("Рисуйте с зажатой кнопкой мыши", "Drag to draw a rosette"),
            Ascii => tr("Отпечатайте пять букв", "Stamp all five letters"),
            Bounce => tr(
                "Направьте шар к четырём маякам",
                "Send the marble to all four beacons",
            ),
            Maze => tr(
                "Проложите путь стрелками или мышью",
                "Find the exit with arrow keys or clicks",
            ),
            Lanterns => tr("Погасите все окна", "Turn off every light"),
            Stamps => tr(
                "Меняйте буквы местами, чтобы собрать Mecta",
                "Swap two letters at a time to spell Mecta",
            ),
            Memory => tr("Найдите шесть пар", "Find six pairs"),
            Box => tr(
                "Подтолкните стекло к цели",
                "Push the glass onto its target",
            ),
            Beam => tr(
                "Поворачивайте зеркала, чтобы направить луч",
                "Turn mirrors to guide the beam",
            ),
            Spring => tr(
                "Нажимайте, когда шар внутри кольца",
                "Click when the ball is in the ring",
            ),
            Rings => tr(
                "Поверните все три метки вверх",
                "Turn all three marks to the top",
            ),
            Sand => tr("Дважды переверните часы", "Turn the hourglass twice"),
            Glider => tr(
                "Удерживайте для подъёма, пройдите ворота",
                "Hold to rise and pass all the gates",
            ),
            History => tr(
                "Откройте три точки на линии времени",
                "Open three moments in time",
            ),
            Fish => tr("Покормите рыбку три раза", "Feed the fish three times"),
            Peaks => tr(
                "Зажгите огни над тремя вершинами",
                "Light the three summits",
            ),
            Lens => tr("Найдите двойную звезду", "Find the binary star"),
            Tide => tr(
                "Перепрыгивайте через фишки, оставьте одну",
                "Jump over pieces until one remains",
            ),
            Cube => tr(
                "Вращайте мышью, нажимайте для смены оси",
                "Move to rotate and click to shift axes",
            ),
            Gate => tr(
                "Проведите по огням в нужном порядке",
                "Trace the lights in order",
            ),
            Infinity => tr(
                "Соберите свет всех пяти цветов",
                "Collect light in all five colors",
            ),
            _ => tr(
                "Перемещайте указатель по рисунку",
                "Move across the artwork",
            ),
        }
    }
}

impl Scene {
    pub fn new(id: Egg, preview: bool) -> Self {
        let activity = if id.inline() {
            Activity::Print
        } else if let Some(game) = Game::new(id) {
            Activity::Game(game)
        } else if let Some(puzzle) = Puzzle::new(id) {
            Activity::Puzzle(puzzle)
        } else {
            Activity::Studio(Studio::default())
        };
        Self {
            id,
            preview,
            solved: false,
            t: 0.,
            activity,
        }
    }
    pub fn show(&mut self, ctx: &mut Context, progress: &mut Progress) -> Route {
        let (mut ui, card) = stage(ctx);
        let x = card.center().x;
        let y = card.min.y;
        let id = self.id;
        let color = id.rarity().color();
        caption(&mut ui, vec2(x, y + 30.), id.name(), 20., Color::WHITE);
        caption(
            &mut ui,
            vec2(x, y + 54.),
            if self.preview {
                tr("Предпросмотр", "Preview")
            } else {
                id.rarity().name()
            },
            12.,
            color,
        );
        if close(&mut ui, card) {
            return Route::Close;
        }
        if !self.preview
            && control(
                &mut ui,
                Rect::from_center_size(vec2(card.min.x + 36., y + 36.), Vec2::splat(36.)),
                tr("Коллекция", "Collection"),
                Some(Icon::Grid),
            )
        {
            return Route::Album;
        }
        let lower = card.max.y;
        let scale = ((card.height() - 175.) / 264.)
            .min((card.width() - 42.) / 440.)
            .clamp(0.1, 1.06);
        let mid = vec2(x, card.center().y - 14.);
        let window = Rect::from_center_size(mid, vec2(440., 264.) * scale);
        let r = ui.interact(ui.make_id("instrument"), window, Sense::Drag);
        let still = ui.ctx.theme.reduce_motion;
        let dt = if still || !ui.ctx.visible || self.solved && id != Egg::Infinity {
            0.
        } else {
            ui.ctx.dt.min(0.075)
        };
        self.t += dt;
        let p = (ui.ctx.pointer_or(mid) - mid) / scale;
        let input = Input {
            pointer: p.min(vec2(219., 131.)).max(vec2(-219., -131.)),
            t: self.t,
            dt,
            click: ui.ctx.input.pressed && window.contains(ui.ctx.input.press_origin),
            held: r.held,
            still,
        };
        // One event per gesture, including a press and release in the same frame.
        let original = ui.clip;
        ui.clip = window;
        let mut b = Board {
            ui: &mut ui,
            mid,
            scale,
        };
        let (won, moving) = match &mut self.activity {
            Activity::Print => {
                let area = Rect::from_center_size(mid, vec2(220., 150.) * scale);
                flourish(b.ui, id, area, self.t, true);
                (false, true)
            }
            Activity::Game(game) => {
                let safe = Input {
                    click: input.click && !self.solved,
                    held: input.held && !self.solved,
                    ..input
                };
                (game.frame(&mut b, safe), game.moving() && !self.solved)
            }
            Activity::Puzzle(puzzle) => (
                puzzle.frame(&mut b, input.pointer, input.click, input.held, self.solved),
                false,
            ),
            Activity::Studio(art) => (art.frame(id, &mut b, input), art.moving(id)),
        };
        ui.clip = original;
        if moving && !still && ui.ctx.motion.rate() > 0. {
            ui.ctx.request_repaint();
        }
        let first = won && !self.solved;
        if first {
            self.solved = true;
            if !self.preview {
                progress.solve(id);
            }
            ui.ctx.request_repaint();
        }
        if progress.sound && (input.click || first) {
            sound::play(if first {
                sound::Sound::Shimmer
            } else if id == Egg::Sand {
                sound::Sound::Sand
            } else {
                sound::Sound::Tap
            });
        }
        let hint = if self.solved {
            tr("Готово", "Complete")
        } else if still && id == Egg::Glider {
            tr(
                "Нажимайте на уровне прохода",
                "Click at the height of each gate",
            )
        } else {
            id.hint()
        };
        caption(
            &mut ui,
            vec2(x, lower - 82.),
            hint,
            14.,
            if self.solved {
                MINT
            } else {
                Color::white(0.87)
            },
        );
        if control(
            &mut ui,
            Rect::from_center_size(vec2(x, lower - 38.), vec2(136., 36.)),
            tr("Сначала", "Restart"),
            None,
        ) {
            *self = Self::new(id, self.preview);
            ui.ctx.request_relayout();
        }
        Route::Stay
    }
}

pub(super) fn album(ctx: &mut Context, progress: &mut Progress) -> Option<Action> {
    let (mut ui, card) = stage(ctx);
    if close(&mut ui, card) {
        return Some(Action::Album);
    }
    let x = card.center().x;
    caption(
        &mut ui,
        vec2(x, card.min.y + 34.),
        &format!(
            "{}   {} / {}",
            tr("Коллекция", "Collection"),
            progress.count(),
            COUNT
        ),
        18.,
        Color::WHITE,
    );
    let columns = COUNT.div_ceil(6);
    let step = vec2(
        (card.width() - 56.) / columns as f32,
        (card.height() - 161.) / 6.,
    );
    let mut label = None;
    // Keep saved bit positions stable, but present the finale last.
    let entries = ALL
        .iter()
        .copied()
        .filter(|egg| *egg != Egg::Infinity)
        .chain([Egg::Infinity]);
    for (n, egg) in entries.enumerate() {
        let found = progress.has(egg);
        let ready = found
            || egg == Egg::Gate && progress.count() >= 12
            || egg == Egg::Infinity && progress.count() >= COUNT as u32 - 1;
        let at = vec2(
            x + ((n % columns) as f32 - (columns - 1) as f32 * 0.5) * step.x,
            card.min.y + 61. + ((n / columns) as f32 + 0.5) * step.y,
        );
        if !ready {
            disk(&mut ui.painter(), at, 3., Color::white(0.22));
            continue;
        }
        let rect = Rect::from_center_size(at, step - Vec2::splat(4.));
        let id = ui.make_id(n);
        let r = ui.interact(id, rect, Sense::Click);
        ui.ctx.focusable(id);
        if let Some(node) = ui.access(id, Role::Button, rect) {
            node.label(if found { egg.name() } else { "?" });
        }
        if r.hovered || r.focused {
            label = Some(if found { egg.name() } else { "?" });
        }
        if r.hovered {
            ui.ctx.cursor = Cursor::Pointer;
        }
        let k = ui
            .ctx
            .animate_bool(id.with("over"), r.hovered, Tuning::PRESS);
        let color = egg.rarity().color();
        let mut p = ui.painter();
        if progress.solved(egg) {
            halo(&mut p, at, 20., color.fade(0.55));
        }
        let size = 15. + k * 3.;
        let shape = Rect::from_center_size(at, Vec2::splat(size * 2.));
        p.gradient(
            shape,
            Corner::Capsule,
            color.fade(0.62),
            color.fade(0.11),
            vec2(0.4, 1.),
        );
        p.stroke(shape, Corner::Capsule, 1., color);
        let index = format!("{:02}", n + 1);
        caption(
            &mut ui,
            at,
            if found { &index } else { "?" },
            12.,
            Color::WHITE,
        );
        ui.focus_ring(id, rect, 16.);
        if r.clicked() {
            return Some(Action::Open(egg));
        }
    }
    if let Some(word) = label {
        caption(&mut ui, vec2(x, card.max.y - 79.), word, 14., ICE);
    }
    let sound = if sound::failed() && progress.sound {
        tr("Нет звука", "No audio")
    } else if progress.sound {
        tr("Звук включён", "Sound on")
    } else {
        tr("Звук выключен", "Sound off")
    };
    if control(
        &mut ui,
        Rect::from_center_size(vec2(x, card.max.y - 37.), vec2(165., 36.)),
        sound,
        None,
    ) {
        progress.sound = !progress.sound;
        if progress.sound {
            sound::play(sound::Sound::Drop);
        }
        ui.ctx.request_relayout();
    }
    None
}
