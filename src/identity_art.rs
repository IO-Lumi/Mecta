const MARK: [&str; 8] = [
    "@@@       @@@  @@@@@@@@@@    @@@@@@@@  @@@@@@@@@@@      @@@@",
    "@@@@     @@@@  @@@@@@@@@@   @@@@@@@@@  @@@@@@@@@@@     @@@@@@",
    "#####   #####  ###         ###             ###        ###  ###",
    "### ## ## ###  ########    ###             ###       ###    ###",
    "%%%  %%%  %%%  %%%%%%%%    %%%             %%%       %%%%%%%%%%",
    "%%%   %   %%%  %%%         %%%             %%%      %%%%%%%%%%%%",
    "+++       +++  ++++++++++   +++++++++      +++      +++      +++",
    "===       ===  ==========    ========      ===     ===        ===",
];

const RAMP: &[u8] = b".:-=+*ox%#@";
const SCRAMBLE: &[u8] = b"01%#+*/.:-?";
const COLS: usize = 46;
const ROWS: usize = 24;
const CELLS: usize = COLS * ROWS;

/// Sweep a round tube along a trefoil, rotating in three dimensions. At
/// each text cell, keep the frontmost surface and light its normal. The
/// vertical pitch of a terminal cell is almost twice its horizontal pitch.
fn knot(time: f32) -> [u8; CELLS] {
    let mut cells = [0; CELLS];
    let mut depth = [f32::NEG_INFINITY; CELLS];
    let (sa, ca) = (time * 0.39 + 0.34).sin_cos();
    let (sb, cb) = (time * 0.72 + 0.16).sin_cos();
    let radius = 3.65_f32;
    for i in 0..196 {
        let t = i as f32 * TAU / 196.;
        let (s, c) = (2. * t - 1.57).sin_cos();
        let (v, u) = (3. * t).sin_cos();
        let x = (2.18 + u) * c;
        let y = (2.18 + u) * s;
        let z = 1.15 * v;
        let ax = ca * x + sa * z;
        let az = ca * z - sa * x;
        let px = (ax * cb - y * sb) * 5.85 + (COLS - 1) as f32 * 0.5;
        let py = (ax * sb + y * cb) * 3.0 + (ROWS - 1) as f32 * 0.5;
        for row in (py as usize).saturating_sub(2)..(py as usize + 3).min(ROWS) {
            for col in (px as usize).saturating_sub(4)..(px as usize + 5).min(COLS) {
                let nx = (col as f32 - px) / radius;
                let ny = (row as f32 - py) * 1.95 / radius;
                let nz2 = 1.0 - nx * nx - ny * ny;
                if nz2 < 0.0 {
                    continue;
                }
                let nz = nz2.sqrt();
                let d = az + nz * radius / 5.85;
                let index = row * COLS + col;
                if d <= depth[index] {
                    continue;
                }
                depth[index] = d;
                let diffuse = (0.72 * nz - 0.43 * nx - 0.53 * ny).max(0.0);
                let rim = (1. - nz).powi(3);
                let light = (0.045 + 0.86 * diffuse + 0.21 * rim + 0.115 * d).clamp(0.0, 1.0);
                cells[index] = 1 + (light * (RAMP.len() - 1) as f32).round() as u8;
            }
        }
    }
    cells
}

pub fn draw_knot(ui: &mut Ui, area: Rect, time: f32, ink: Color, wire: bool) {
    let cell = (area.width() / COLS as f32).min(area.height() / (ROWS as f32 * 1.95));
    let pitch = vec2(cell, cell * 1.95);
    let origin =
        area.center() - vec2(pitch.x * (COLS - 1) as f32, pitch.y * (ROWS - 1) as f32) * 0.5;
    let style = TextStyle::new(cell * 1.79).mono().weight(Weight::Semibold);
    let glyphs: Vec<_> = RAMP
        .iter()
        .map(|b| ui.layout_text(&char::from(*b).to_string(), &style))
        .collect();
    let mut p = ui.painter();
    p.shadow(
        area.shrink2(area.size() * 0.22),
        Corner::Capsule,
        cell * 10.,
        ink.alpha(0.095),
    );
    for (i, code) in knot(time).into_iter().enumerate().filter(|(_, c)| *c > 0) {
        if wire && ((i / COLS + i % COLS) % 2 == 0 || code < 3) {
            continue;
        }
        let xy = origin + vec2((i % COLS) as f32 * pitch.x, (i / COLS) as f32 * pitch.y);
        let shade = code as f32 / RAMP.len() as f32;
        let color = ink
            .lerp(Color::WHITE, shade.powi(4) * 0.8)
            .alpha(0.28 + 0.72 * shade);
        p.text_centered(
            Rect::from_center_size(xy, pitch),
            &glyphs[code as usize - 1],
            color,
            1.,
        );
    }
}

pub fn wordmark(ui: &mut Ui, area: Rect, ink: Color, progress: f32) {
    let width = MARK.iter().map(|s| s.len()).max().unwrap() as f32;
    let cell = (area.width() / width).min(area.height() / (MARK.len() as f32 * 1.64));
    let size = vec2(cell, cell * 1.64);
    let style = TextStyle::new(cell * 1.72).mono().weight(Weight::Bold);
    let base = vec2(
        area.min.x + size.x * 0.5,
        area.center().y - size.y * (MARK.len() - 1) as f32 * 0.5,
    );
    // Keep layouts bounded. Only individual ASCII characters enter the font cache.
    let glyphs: Vec<_> = b"@#%+=01*/.:-?"
        .iter()
        .map(|c| (*c, ui.layout_text(&char::from(*c).to_string(), &style)))
        .collect();
    let mut p = ui.painter();
    for (y, row) in MARK.iter().enumerate() {
        let color = ink.lerp(Color::WHITE, 0.68 * (1.0 - y as f32 / 7.).powi(2));
        for (x, c) in row.bytes().enumerate().filter(|(_, b)| *b != b' ') {
            let hash = (x * 37 + y * 491 + y * x * 23) % 79;
            let sweep = progress * 1.45 - x as f32 / width - hash as f32 * 0.002;
            let glyph = if sweep < 0.24 {
                SCRAMBLE[(hash + (progress * 28.) as usize) % SCRAMBLE.len()]
            } else {
                c
            };
            let (_, layout) = glyphs.iter().find(|(b, _)| *b == glyph).unwrap();
            let pos = base + vec2(x as f32 * size.x, y as f32 * size.y);
            let tint = if sweep < 0. {
                ink.alpha(0.10)
            } else if sweep < 0.24 {
                Color::WHITE.alpha(0.38 + sweep * 2.4)
            } else {
                color
            };
            p.text_centered(Rect::from_center_size(pos, size), layout, tint, 1.);
        }
    }
}
