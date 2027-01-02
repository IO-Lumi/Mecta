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
