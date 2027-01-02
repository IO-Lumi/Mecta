//! Layout comes from the Android IME host in physical pixels. No field text
//! is sent through this channel. The actual lenses sample the app's framebuffer.
use rust_glass::prelude::*;

#[derive(Default)]
pub struct Sheet {
    parts: Vec<[f32; 6]>,
    opened: Option<f64>,
}

impl Sheet {
    pub fn layout(&mut self, data: &str) {
        self.parts = serde_json::from_str(data).unwrap_or_default();
        if self.parts.is_empty() {
            self.opened = None;
        }
    }

    pub fn visible(&self) -> bool {
        !self.parts.is_empty()
    }

    pub fn paint(&mut self, ctx: &mut Context) {
        let Some(&[x, y, w, h, _, _]) = self.parts.first() else {
            return;
        };
        let scale = ctx.pixels_per_point;
        let area = rect(x / scale, y / scale, w / scale, h / scale);
        let id = Id::new("ime-glass");
        let layer = ctx.layer(id, Order::Modal);
        let elapsed = ctx.motion.time - *self.opened.get_or_insert(ctx.motion.time);
        let mut arrival = Spring::new(0.);
        let t = if ctx.theme.reduce_motion {
            1.
        } else {
            if arrival.step(1., Tuning::new(0.36, 0.82), elapsed as f32) {
                ctx.request_repaint();
            }
            arrival.value.clamp(0., 1.)
        };
        let dark = ctx.theme.dark;
        let tone = if dark {
            Color::hex(0x080d1e)
        } else {
            Color::WHITE
        };
        let screen = ctx.screen;
        // The large surface diffuses the controls behind the sheet, while
        // narrow lenses above it keep the fine details of the reflected edges.
        let mut m = ctx.theme.thick;
        m.blur *= 1.35;
        m.dark_range = (0.07, 0.68);
        m.saturation = 1.48;
        m.rim_width = 1.2;
        m.magnify = 1. + 0.035 * t;
        m.rim *= 1.26;
        m.inner_glow *= 1.8;
        let mut panel = Glass::new(area, 30., m).presence(0.72 + 0.28 * t);
        panel.light_bend = (1. - t) * 0.82;
        ctx.prepare_glass(id, &mut panel, false);
        let mut p = ctx.painter(layer, screen);
        p.fill(screen, 0., tone.fade(0.27 * t));
        p.glass(&panel);
        let clip = screen.intersect(area.shrink(2.));
        for (i, &[x, y, w, h, kind, pressed]) in self.parts.iter().enumerate().skip(1) {
            let r = rect(x / scale, y / scale, w / scale, h / scale);
            if !r.intersects(&clip) {
                continue;
            }
            let key = id.with(i);
            let held = ctx.animate(key, pressed, Tuning::PRESS).clamp(0., 1.);
            let r = r.shrink2(vec2(3. * held, 1.8 * held));
            let mut lens = ctx.theme.lens;
            lens.depth = 8. + 2. * held;
            lens.refraction *= 0.68 + held * 0.42;
            lens.rim_width = 1.1;
            lens.rim_base = 0.25;
            lens.magnify = 1.06 + held * 0.06;
            lens.shadow *= 0.55;
            let mut g = Glass::new(r, Corner::Capsule, lens);
            g.light_bend = (1. - t) * 0.65 + held * 0.6;
            g.brightness = held * 0.09;
            ctx.prepare_glass(key, &mut g, false);
            let accent = if kind == 3. {
                Color::hex(0xec4552)
            } else {
                ctx.theme.accent
            };
            let mut p = ctx.painter(layer, clip);
            p.glass(&g);
            if kind >= 2. {
                p.gradient(
                    r,
                    Corner::Capsule,
                    accent.fade(0.42),
                    accent.fade(0.24),
                    vec2(0.2, 1.),
                );
            }
        }
    }
}
