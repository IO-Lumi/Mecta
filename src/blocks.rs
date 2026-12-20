//! Bento grids of liquid glass blocks shared by Home and Settings.

use std::hash::Hash;

use rust_glass::prelude::*;

use crate::state::TileSize;

/// Gap between blocks of a grid.
pub const GAP: f32 = 16.0;
/// Corner radius of a glass block.
pub const RADIUS: f32 = 26.0;
/// Inner padding of a glass block.
pub const PAD: Vec2 = vec2(20.0, 18.0);

/// Number of columns the page grid uses at `width` points: two when there is
/// room for a pair of comfortable blocks, one in a narrow window.
pub fn columns(width: f32) -> usize {
    if width >= 760.0 { 2 } else { 1 }
}

/// One block of a [`bento`] grid.
#[derive(Clone, Copy, Debug)]
pub struct Cell {
    /// How many columns the block spans, clamped to the grid.
    pub span: usize,
    /// Height of the block.
    pub height: f32,
}

impl Cell {
    /// Creates a cell spanning `span` columns with the given height.
    pub fn new(span: usize, height: f32) -> Self {
        Self { span, height }
    }
}

/// Lays `cells` out in rows and calls `f` with every block's index and
/// rectangle. A block that does not fit in the rest of a row starts the next
/// one, and blocks of a row share its tallest height.
pub fn bento(ui: &mut Ui, cells: &[Cell], mut f: impl FnMut(&mut Ui, usize, Rect)) {
    let old_spacing = ui.spacing;
    ui.spacing = GAP;
    let width = ui.available_width();
    let cols = columns(width);
    let col_w = ((width - GAP * (cols as f32 - 1.0)) / cols as f32).max(1.0);
    let mut i = 0;
    while i < cells.len() {
        let mut row: Vec<(usize, usize, usize, f32)> = Vec::new();
        let mut used = 0;
        while i < cells.len() {
            let span = cells[i].span.clamp(1, cols);
            if used + span > cols {
                break;
            }
            row.push((i, used, span, cells[i].height));
            used += span;
            i += 1;
            if used == cols {
                break;
            }
        }
        if row.is_empty() {
            row.push((i, 0, cols, cells[i].height));
            i += 1;
        }
        let height = row.iter().map(|r| r.3).fold(0.0, f32::max);
        let row_rect = ui.allocate(vec2(width, height));
        for (index, col, span, _) in row {
            let x = row_rect.min.x + col as f32 * (col_w + GAP);
            let w = col_w * span as f32 + GAP * (span as f32 - 1.0);
            let rect = Rect::from_min_size(vec2(x, row_rect.min.y), vec2(w, height));
            f(ui, index, rect);
        }
    }
    ui.spacing = old_spacing;
}

/// Paints prepared `glass` and returns the surface its content sits on.
pub fn paint_block(ui: &mut Ui, id: Id, glass: &mut Glass) -> Surface {
    let a = ui.ctx.prepare_glass(id, glass, false);
    ui.painter().glass(glass);
    a.surface()
}

/// Runs `f` inside the padded content area of a block at `rect`.
pub fn body<R>(
    ui: &mut Ui,
    key: impl Hash,
    rect: Rect,
    surface: Surface,
    f: impl FnOnce(&mut Ui) -> R,
) -> R {
    let inner = rect.shrink2(PAD);
    ui.in_rect(("block-body", key), inner, |ui| {
        ui.surface = surface;
        ui.spacing = 10.0;
        f(ui)
    })
}

/// Paints a glass block at `rect` and runs `f` inside its padding.
pub fn block<R>(
    ui: &mut Ui,
    key: impl Hash,
    rect: Rect,
    material: Material,
    f: impl FnOnce(&mut Ui) -> R,
) -> R {
    block_tweaked(ui, key, rect, material, |_| {}, f)
}

/// Like [`block`], with a chance to adjust the glass before it is painted.
pub fn block_tweaked<R>(
    ui: &mut Ui,
    key: impl Hash,
    rect: Rect,
    material: Material,
    tweak: impl FnOnce(&mut Glass),
    f: impl FnOnce(&mut Ui) -> R,
) -> R {
    let id = ui.make_id(("block", &key));
    let mut glass = Glass::new(rect, RADIUS, material);
    tweak(&mut glass);
    let surface = paint_block(ui, id, &mut glass);
    body(ui, key, rect, surface, f)
}

/// A small rounded square with a color gradient and a white icon, placed at
/// `center`.
pub fn icon_badge(ui: &mut Ui, center: Vec2, size: f32, icon: Icon, color: Color) {
    let b = Rect::from_center_size(center, Vec2::splat(size));
    let mut p = ui.painter();
    p.gradient(b, size * 0.28, color.lerp(Color::WHITE, 0.16), color, vec2(0.0, 1.0));
    p.icon(b.center(), size * 0.6, icon, Color::WHITE);
}

/// Draws a block header: a colored icon badge, a semibold title and an
/// optional quiet note at the right.
pub fn header(ui: &mut Ui, icon: Icon, color: Color, title: &str, note: &str) {
    let width = ui.available_width();
    let h = 30.0;
    let rect = ui.allocate(vec2(width, h));
    let text_color = ui.surface.text_color();
    let secondary = ui.surface.secondary_color();
    let title_l = ui.layout_text(title, &TextStyle::new(16.0).weight(Weight::Semibold));
    let note_l = ui.layout_text(note, &TextStyle::new(12.0));
    icon_badge(ui, vec2(rect.min.x + 15.0, rect.center().y), 30.0, icon, color);
    let tx = rect.min.x + 40.0;
    let mut p = ui.painter();
    p.text(vec2(tx, rect.center().y - title_l.size.y * 0.5), &title_l, text_color);
    if !note.is_empty() && rect.max.x - (tx + title_l.size.x + 14.0) > note_l.size.x {
        p.text(
            vec2(rect.max.x - note_l.size.x, rect.center().y - note_l.size.y * 0.5),
            &note_l,
            secondary.fade(0.82),
        );
    }
}

/// A row inside a block: a colored icon badge, a label and a switch at the
/// right. Returns `true` when the switch changed.
pub fn toggle_row(ui: &mut Ui, icon: Icon, color: Color, label: &str, value: &mut bool) -> bool {
    let width = ui.available_width();
    let r = ui.allocate(vec2(width, 36.0));
    icon_badge(ui, vec2(r.min.x + 14.0, r.center().y), 28.0, icon, color);
    let tr = Rect::from_min_size(
        vec2(r.min.x + 40.0, r.center().y - 17.0),
        vec2((r.width() - 40.0).max(40.0), 34.0),
    );
    let before = *value;
    let accent = ui.ctx.theme.accent;
    ui.in_rect(("toggle-row", label), tr, |ui| {
        ui.add(Toggle::new(value).label(label).tint(accent));
    });
    before != *value
}

/// Fill of a quiet inset well inside a block.
pub fn inset_fill(ui: &Ui) -> Color {
    if ui.surface.darkness() > 0.5 { Color::white(0.06) } else { Color::black(0.045) }
}

/// Outline of a quiet inset well inside a block.
pub fn inset_stroke(ui: &Ui) -> Color {
    if ui.surface.darkness() > 0.5 { Color::white(0.08) } else { Color::black(0.06) }
}

/// Error red that stays readable on a block in both appearances.
pub fn danger(dark: bool) -> Color {
    if dark { Color::hex(0xFF6B60) } else { Color::hex(0xD70015) }
}

/// Error red for the surface `ui` draws on.
pub fn danger_color(ui: &Ui) -> Color {
    danger(ui.surface.darkness() > 0.5)
}

/// A small grid diagram of a block size: faint cells show the full 2×2 grid,
/// solid cells show how much of it the block fills.
pub fn size_glyph(ui: &mut Ui, center: Vec2, size: TileSize, color: Color) {
    let cell = 5.4;
    let gap = 1.8;
    let total = cell * 2.0 + gap;
    let origin = vec2(center.x - total * 0.5, center.y - total * 0.5);
    let filled = match size {
        TileSize::Small => [true, false, false, false],
        TileSize::Wide => [true, true, false, false],
        TileSize::Large => [true; 4],
    };
    let mut p = ui.painter();
    for (i, on) in filled.into_iter().enumerate() {
        let col = (i % 2) as f32;
        let row = (i / 2) as f32;
        let r = Rect::from_min_size(
            vec2(origin.x + col * (cell + gap), origin.y + row * (cell + gap)),
            Vec2::splat(cell),
        );
        if on {
            p.fill(r, 1.7, color);
        } else {
            p.stroke(r, 1.7, 1.0, color.fade(0.38));
        }
    }
}
