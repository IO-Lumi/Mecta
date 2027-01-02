//! Optional interaction layer. The only persisted data is a pair of discovery
//! bitsets and an opt-in switch. This module has no access to the controller,
//! user profiles, text fields, URLs or the clipboard.

use crate::i18n::tr;
use rust_glass::{input::Key, prelude::*};
use serde::{Deserialize, Serialize};
use std::time::Duration;
#[path = "surprises/games.rs"]
mod games;
#[path = "surprises/gestures.rs"]
mod gestures;
#[path = "surprises/painting.rs"]
mod painting;
#[path = "surprises/puzzles.rs"]
mod puzzles;
#[path = "surprises/sound.rs"]
mod sound;
#[path = "surprises/studio.rs"]
mod studio;
#[path = "surprises/theatre.rs"]
mod theatre;
use gestures::Action;
use theatre::Scene;

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Progress {
    discovered: u64,
    completed: u64,
    sound: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Spot {
    Logo,
    Mark,
    Knot,
    Version,
    Heart,
    Star,
    Soon,
    Brand,
    Dial,
    Sample,
    Masthead,
    Counter,
    Controls,
    Caption,
    Wordmark,
    Dedication,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Rarity {
    Spark,
    Rare,
    Epic,
    Infinity,
}

macro_rules! collection {
    ($($name:ident, $tier:ident, $ru:literal, $en:literal;)*) => {
        // Array positions are the permanent bit numbers in the save file.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        #[repr(u8)]
        enum Egg { $($name,)* }
        const ALL: &[Egg] = &[$(Egg::$name,)*];
        impl Egg {
            fn name(self) -> &'static str { match self { $(Self::$name => tr($ru, $en),)* } }
            fn rarity(self) -> Rarity { match self { $(Self::$name => Rarity::$tier,)* } }
        }
    };
}

collection! {
    Orbit, Spark, "Орбита любви", "Orbit of hearts";
    Etching, Spark, "Тонкая нить", "Filament";
    Peek, Spark, "Кто здесь?", "Who's there?";
    Compass, Rare, "Свой север", "True north";
    Bloom, Spark, "Первые листья", "First leaves";
    Comet, Spark, "Загадай желание", "Make a wish";
    Plane, Spark, "Первый рейс", "Paper flight";
    Atlas, Spark, "Смена эпох", "Changing tides";
    Thread, Spark, "Сатурн", "Saturn";
    Rain, Spark, "Ливень", "Downpour";
    Iris, Rare, "Диафрагма", "Iris";
    Aurora, Rare, "Мост", "Sky bridge";
    Eclipse, Rare, "Полное затмение", "Total eclipse";
    Catch, Rare, "Звездолов", "Star catcher";
    Vine, Rare, "Сад Люми", "Lumi's garden";
    Mirror, Rare, "Калейдоскоп", "Kaleidoscope";
    Ascii, Rare, "Печатный цех", "Type foundry";
    Bounce, Rare, "Малая гравитация", "Microgravity";
    Maze, Rare, "Контур", "Circuit";
    Lanterns, Rare, "Девять окон", "Nine windows";
    Stamps, Rare, "Наборщик", "Typesetter";
    Memory, Rare, "Дежавю", "Déjà vu";
    Box, Rare, "Стеклодув", "Glassworks";
    Beam, Epic, "Путь света", "Light path";
    Spring, Rare, "Резонанс", "Resonance";
    Rings, Epic, "Сейф", "The vault";
    Sand, Rare, "Песочные часы", "Hourglass";
    Glider, Epic, "Ночной полёт", "Night flight";
    History, Rare, "Капсула времени", "Time capsule";
    Fish, Rare, "Глубина", "The deep";
    Peaks, Rare, "За горизонтом", "Beyond the ridge";
    Lens, Epic, "Второе солнце", "Binary star";
    Tide, Epic, "Отлив", "Low tide";
    Cube, Epic, "Лишняя ось", "Fourth axis";
    Gate, Epic, "Петля времени", "Time loop";
    Infinity, Infinity, "Бесконечность", "Infinity";
    Prism, Rare, "Белый свет", "White light";
    Parade, Spark, "На цыпочках", "On tiptoe";
    Chimes, Spark, "Камертон", "Tuning fork";
    Skiff, Rare, "Бумажный порт", "Paper harbour";
    Ligature, Epic, "Живой шрифт", "Living type";
    Firefly, Spark, "Ночная почта", "Night mail";
}

pub const COUNT: usize = ALL.len();
const _: () = assert!(COUNT < u64::BITS as usize);
pub fn label(index: usize) -> &'static str {
    ALL.get(index).map_or("", |id| id.name())
}

impl Egg {
    fn bit(self) -> u64 {
        1 << (self as u8)
    }
    fn inline(self) -> bool {
        (self as u8) < Self::Eclipse as u8
            || matches!(
                self,
                Self::Prism
                    | Self::Parade
                    | Self::Chimes
                    | Self::Skiff
                    | Self::Ligature
                    | Self::Firefly
            )
    }
}

impl Progress {
    fn has(self, egg: Egg) -> bool {
        self.discovered & egg.bit() != 0
    }
    fn solved(self, egg: Egg) -> bool {
        self.completed & egg.bit() != 0
    }
    fn count(self) -> u32 {
        (self.discovered & ((1u64 << COUNT) - 1)).count_ones()
    }
    fn discover(&mut self, egg: Egg) -> bool {
        let new = !self.has(egg);
        self.discovered |= egg.bit();
        new
    }
    fn solve(&mut self, egg: Egg) {
        self.completed |= egg.bit();
    }
}

#[derive(Clone, Copy, Default)]
struct Streak {
    last: f64,
    count: u8,
}

pub fn sequence(ctx: &mut Context, id: Id, target: u8) -> bool {
    let mut taps: Streak = ctx.get(id);
    if ctx.time - taps.last > 0.68 {
        taps.count = 0;
    }
    taps.last = ctx.time;
    taps.count += 1;
    let hit = taps.count >= target;
    if hit {
        taps.count = 0;
        ctx.set(
            Id::new("thread-switch"),
            (
                ctx.frame,
                if target == 7 {
                    Egg::Orbit
                } else {
                    Egg::Etching
                },
            ),
        );
    }
    ctx.set(id, taps);
    hit
}

#[derive(Default)]
pub struct EasterEggEngine {
    scene: Option<Scene>,
    gestures: gestures::Gestures,
    flourish: Option<(Egg, Rect, f64, usize, usize)>,
    album: bool,
}

pub fn observe(ui: &mut Ui, spot: Spot, area: Rect) {
    if !ui.enabled || ui.ctx.is_hidden() || !area.intersects(&ui.clip) {
        return;
    }
    #[cfg(test)]
    if ui.clip.contains(area.center()) {
        ui.ctx
            .set(Id::new(("art-test", spot as u8)), (ui.ctx.frame, area));
    }
    if ui
        .ctx
        .input
        .pointer
        .is_some_and(|p| area.contains(p) && ui.clip.contains(p))
    {
        ui.ctx
            .set(Id::new("thread-spot"), (ui.ctx.frame, spot, area));
    }
}

impl EasterEggEngine {
    pub fn preview(&mut self, ctx: &mut Context, index: usize) {
        if let Some(&egg) = ALL.get(index) {
            self.scene = Some(Scene::new(egg, true));
            self.album = false;
            self.flourish = None;
            ctx.request_relayout();
        }
    }

    pub fn is_open(&self) -> bool {
        self.album || self.scene.is_some()
    }

    pub fn show(&mut self, ctx: &mut Context, progress: &mut Progress) -> bool {
        let before = *progress;
        let close = ctx.input.take_key(Key::Escape);
        let mut back = false;
        if !close {
            if let Some(scene) = self.scene.as_mut() {
                match scene.show(ctx, progress) {
                    theatre::Route::Close => back = true,
                    theatre::Route::Album => {
                        self.album = true;
                        self.scene = None;
                        ctx.request_relayout();
                    }
                    theatre::Route::Stay => {}
                }
            } else if self.album {
                match theatre::album(ctx, progress) {
                    Some(Action::Open(egg)) => {
                        self.open(ctx, progress, egg);
                    }
                    Some(Action::Album) => back = true,
                    None => {}
                }
            }
        }
        if close || back {
            self.album = false;
            self.scene = None;
            self.gestures = Default::default();
            ctx.request_relayout();
        }
        before != *progress
    }

    fn open(&mut self, ctx: &mut Context, progress: &mut Progress, egg: Egg) {
        progress.discover(egg);
        self.scene = Some(Scene::new(egg, false));
        self.flourish = None;
        self.album = false;
        ctx.request_relayout();
    }

    pub fn finish(
        &mut self,
        ctx: &mut Context,
        progress: &mut Progress,
        tab: usize,
        section: usize,
        modal: bool,
    ) -> bool {
        if modal || self.is_open() || !ctx.visible {
            self.flourish = None;
            self.gestures = Default::default();
            return false;
        }
        let spot = ctx
            .try_get::<(u64, Spot, Rect)>(Id::new("thread-spot"))
            .filter(|e| e.0 == ctx.frame);
        let nav = self.gestures.navigation(ctx, tab, section);
        let gesture = spot.and_then(|(_, spot, area)| self.gestures.sample(ctx, spot, area));
        let local = ctx
            .try_get::<(u64, Egg)>(Id::new("thread-switch"))
            .filter(|e| e.0 == ctx.frame)
            .map(|(_, egg)| Action::Open(egg));
        let before = *progress;
        match local.or(gesture).or(nav) {
            Some(Action::Album) => {
                self.flourish = None;
                self.album = true;
                ctx.request_relayout();
            }
            Some(Action::Open(egg)) => {
                if progress.sound {
                    sound::play(sound::Sound::Drop);
                }
                if egg.inline() {
                    progress.discover(egg);
                    let anchor = spot.map(|e| e.2).unwrap_or_else(|| {
                        Rect::from_center_size(ctx.screen.center(), vec2(180., 128.))
                    });
                    self.flourish = Some((egg, anchor, ctx.motion.time, tab, section));
                } else {
                    self.open(ctx, progress, egg);
                }
            }
            None => {}
        }
        if let Some((egg, area, start, page, part)) = self.flourish {
            let time = (ctx.motion.time - start) as f32;
            let still = ctx.theme.reduce_motion;
            if page != tab || part != section || time >= 2.6 || ctx.input.take_key(Key::Escape) {
                self.flourish = None;
            } else {
                let layer = ctx.layer(Id::new("threads"), Order::Tooltip);
                let mut ui = Ui::new(ctx, layer, Id::new("threads"), ctx.screen);
                if still {
                    ui.ctx
                        .request_repaint_after(Duration::from_secs_f32((2.61 - time).max(0.)));
                } else if ui.ctx.motion.rate() > 0. {
                    ui.opacity = (time * 6.).min(1.) * ((2.6 - time) * 2.5).min(1.);
                    ui.ctx.request_repaint();
                }
                painting::flourish(&mut ui, egg, area, if still { 0.6 } else { time }, false);
            }
        }
        before != *progress
    }
}

#[derive(Clone, Copy)]
struct Input {
    pointer: Vec2,
    t: f32,
    dt: f32,
    click: bool,
    held: bool,
    still: bool,
}
