/// Display cut of the interface face. Keep smaller text at its native spacing.
pub fn display_style(size: f32) -> TextStyle {
    TextStyle::new(size)
        .weight(Weight::Bold)
        .tracking(if size >= 26. { -0.035 } else { -0.022 })
}

/// Lays out `text` in `style`, shortening it with an ellipsis when it is
/// wider than `max_width`.
pub fn fit_text(ui: &mut Ui, text: &str, style: &TextStyle, max_width: f32) -> Rc<TextLayout> {
    let full = ui.layout_text(text, style);
    if full.size.x <= max_width || text.is_empty() {
        return full;
    }
    let ellipsis = ui.layout_text("…", style);
    let room = max_width - ellipsis.size.x;
    if room <= 0. {
        return ellipsis;
    }
    // Reuse the text shaper's caret stops. Usually this only needs one
    // extra layout, regardless of the length or UTF-8 width of the name.
    let mut end = full.hit(vec2(room, 0.)).min(text.len());
    let mut out = String::with_capacity(end + '…'.len_utf8());
    for _ in 0..3 {
        if end == 0 || !text.is_char_boundary(end) {
            return ellipsis;
        }
        out.clear();
        out.push_str(text[..end].trim_end());
        out.push('…');
        let layout = ui.layout_text(&out, style);
        if layout.size.x <= max_width {
            return layout;
        }
        let x = full.caret(end).0;
        end = full.hit(vec2(
            (x - (layout.size.x - max_width).max(style.size * 0.55)).max(0.),
            0.,
        ));
    }
    ellipsis
}
