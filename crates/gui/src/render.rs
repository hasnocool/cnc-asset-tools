//! Framebuffer rendering: pixel blits (nearest, fit, checkerboard), text,
//! and the top status/list/preview layout.

use crate::content::{AssetKind, Content, ListEntry};
use cnc_imaging::font;

/// RGB u32 in softbuffer layout: 0x00RRGGBB.
pub const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    ((r as u32) << 16) | ((g as u32) << 8) | b as u32
}
/// Map text onto the printable-ASCII font: punctuation variants become
/// their ASCII equivalents, ellipsis becomes three dots, any other
/// non-ASCII or control character becomes a single `?`.
pub fn sanitize_for_font(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\u{2014}' | '\u{2013}' => out.push('-'),
            '\u{2026}' => out.push_str("..."),
            '\u{2018}' | '\u{2019}' | '\u{02BC}' => out.push('\''),
            '\u{201C}' | '\u{201D}' => out.push('"'),
            c if c.is_ascii() && !c.is_control() => out.push(c),
            _ => out.push('?'),
        }
    }
    out
}

/// Simple 2D pixel canvas over a `Vec<u32>`.
pub struct Canvas {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u32>,
    /// Integer glyph scale (1 = native 8x8, 2 = 16x16 blocks). Synced from
    /// `Layout::scale` by the draw functions.
    pub scale: u32,
}

impl Canvas {
    pub fn new(width: usize, height: usize) -> Canvas {
        Canvas {
            width: width.max(1),
            height: height.max(1),
            scale: 1,
            pixels: vec![0; width.max(1) * height.max(1)],
        }
    }

    pub fn clear(&mut self, color: u32) {
        self.pixels.fill(color);
    }

    pub fn px(&mut self, x: i64, y: i64, color: u32) {
        if x < 0 || y < 0 {
            return;
        }
        let (x, y) = (x as usize, y as usize);
        if x < self.width && y < self.height {
            let idx = y * self.width + x;
            self.pixels[idx] = color;
        }
    }

    pub fn hline(&mut self, x0: i64, x1: i64, y: i64, color: u32) {
        for x in x0.min(x1)..=x1.max(x0) {
            self.px(x, y, color);
        }
    }

    pub fn vline(&mut self, x: i64, y0: i64, y1: i64, color: u32) {
        for y in y0.min(y1)..=y1.max(y0) {
            self.px(x, y, color);
        }
    }

    pub fn rect_fill(&mut self, x0: i64, y0: i64, w: i64, h: i64, color: u32) {
        for y in y0..y0 + h {
            for x in x0..x0 + w {
                self.px(x, y, color);
            }
        }
    }

    pub fn text(&mut self, x: i64, y: i64, s: &str, color: u32) {
        let scale = self.scale.max(1) as i64;
        let mut cx = x;
        for ch in sanitize_for_font(s).chars() {
            let g = font::glyph(ch as u8);
            for (row, &bits) in g.iter().enumerate() {
                for bit in 0..8u8 {
                    if (bits >> bit) & 1 != 0 {
                        for dy in 0..scale {
                            for dx in 0..scale {
                                self.px(
                                    cx + bit as i64 * scale + dx,
                                    y + row as i64 * scale + dy,
                                    color,
                                );
                            }
                        }
                    }
                }
            }
            cx += font::GLYPH_W as i64 * scale;
        }
    }

    // Test-only measurement helpers: no production caller, but tests pin
    // font metrics through them.
    #[cfg(test)]
    pub fn text_size(s: &str) -> (i64, i64) {
        Self::text_size_scaled(s, 1)
    }

    #[cfg(test)]
    pub fn text_size_scaled(s: &str, scale: u32) -> (i64, i64) {
        let scale = normalize_font_scale(scale) as i64;
        (
            sanitize_for_font(s).chars().count() as i64 * font::GLYPH_W as i64 * scale,
            font::GLYPH_H as i64 * scale,
        )
    }

    /// Blit an RGBA image with nearest-neighbor scaling into
    /// `(dx,dy,dw,dh)`, over a checkerboard for alpha transparency.
    // Internal rendering helper: grouping the rect/coordinate args into a
    // struct would churn every call site for no behavior gain.
    #[allow(clippy::too_many_arguments)]
    pub fn blit_image(
        &mut self,
        rgba: &[u8],
        iw: u32,
        ih: u32,
        dx: i64,
        dy: i64,
        dw: i64,
        dh: i64,
    ) {
        if iw == 0 || ih == 0 || dw <= 0 || dh <= 0 {
            return;
        }
        // Checkerboard behind the whole destination rect.
        let sq = 8i64;
        for y in dy..dy + dh {
            for x in dx..dx + dw {
                let checker = ((x - dx) / sq + (y - dy) / sq) % 2 == 0;
                let c = if checker {
                    rgb(70, 70, 70)
                } else {
                    rgb(40, 40, 40)
                };
                self.px(x, y, c);
            }
        }
        let (iu, ihu) = (iw as i64, ih as i64);
        for y in 0..dh {
            let sy = (y * ihu / dh).min(ihu - 1);
            for x in 0..dw {
                let sx = (x * iu / dw).min(iu - 1);
                let o = ((sy * iu + sx) * 4) as usize;
                if o + 3 >= rgba.len() {
                    continue;
                }
                let a = rgba[o + 3];
                if a == 0 {
                    continue; // checkerboard shows through
                }
                let (r, g, b) = (rgba[o], rgba[o + 1], rgba[o + 2]);
                let c = if a == 255 {
                    rgb(r, g, b)
                } else {
                    // Blend over checkerboard approximation: treat bg as mid gray.
                    let bg = if (x / sq + y / sq) % 2 == 0 { 70 } else { 40 };
                    let blend =
                        |fg: u8| ((fg as u32 * a as u32 + bg * (255 - a as u32)) / 255) as u8;
                    rgb(blend(r), blend(g), blend(b))
                };
                self.px(dx + x, dy + y, c);
            }
        }
    }

    /// Draw a monophonic waveform from interleaved i16 samples into a rect.
    // Internal rendering helper: grouping the rect/coordinate args into a
    // struct would churn every call site for no behavior gain.
    #[allow(clippy::too_many_arguments)]
    pub fn waveform(
        &mut self,
        samples: &[i16],
        channels: u8,
        x0: i64,
        y0: i64,
        w: i64,
        h: i64,
        color: u32,
    ) {
        if w <= 2 || h <= 2 || samples.is_empty() {
            return;
        }
        // Peak per column.
        let n = samples.len();
        let mid = y0 + h / 2;
        for col in 0..w {
            let start = (col as usize * n / w as usize).min(n.saturating_sub(1));
            let end = (((col + 1) as usize * n / w as usize).max(start + 1)).min(n);
            let mut peak: i32 = 0;
            // Downsample across channels: use the max magnitude of any channel
            // in this span.
            for s in &samples[start..end] {
                let m = (*s as i32).abs();
                if m > peak {
                    peak = m;
                }
            }
            let amp = (peak as i64 * (h / 2) / 32768).max(1);
            self.vline(x0 + col, mid - amp, mid + amp, color);
        }
        self.hline(x0, x0 + w, mid, rgb(90, 90, 90));
        let _ = channels;
    }

    /// Draw a 16x16 grid of palette colors, cell size shrunk to fit
    /// (`max_w`/`max_h`) so the grid never crosses the preview border.
    pub fn palette_grid(&mut self, palette: &[u8; 768], x0: i64, y0: i64, max_w: i64, max_h: i64) {
        let cell = (max_w / 16).min(max_h / 16).max(1);
        for i in 0..256usize {
            let (cx, cy) = (i % 16, i / 16);
            let (r, g, b) = (palette[i * 3], palette[i * 3 + 1], palette[i * 3 + 2]);
            self.rect_fill(
                x0 + cx as i64 * cell,
                y0 + cy as i64 * cell,
                cell,
                cell,
                rgb(r, g, b),
            );
        }
    }
}

/// Normalize a requested font scale to the supported integer range 1..=2.
pub fn normalize_font_scale(scale: u32) -> u32 {
    if scale == 0 {
        1
    } else {
        scale.min(2)
    }
}

/// Scaled text metrics derived from the native glyph size:
/// `(glyph_w, glyph_h, row_h, top_h)` at the given integer scale.
/// Scale 1 is identical to the historical constants.
pub fn scaled_metrics(scale: u32) -> (i64, i64, i64, i64) {
    let s = normalize_font_scale(scale) as i64;
    let glyph_w = font::GLYPH_W as i64 * s;
    let glyph_h = font::GLYPH_H as i64 * s;
    let row_h = glyph_h + 2;
    let top_h = 2 * row_h + 2 * s;
    (glyph_w, glyph_h, row_h, top_h)
}

/// Below this window width the list shrinks toward `LIST_W_MIN_NARROW`
/// instead of the usual 160px floor, so the preview keeps the remainder
/// (GUI-06). At the 320px minimum width the list is 120px and the
/// preview gets 192px instead of ~152px.
const NARROW_WINDOW_W: i64 = 480;
const LIST_W_MIN_NARROW: i64 = 120;

/// Layout geometry.
pub struct Layout {
    pub width: i64,
    pub height: i64,
    pub top_h: i64,
    pub list_w: i64,
    pub list_x: i64,
    pub list_y: i64,
    pub list_w_rows: usize,
    pub list_h_rows: usize,
    pub prev_x: i64,
    pub prev_y: i64,
    pub prev_w: i64,
    pub prev_h: i64,
    /// Integer font scale (1 or 2); all text metrics derive from it.
    pub scale: u32,
    pub glyph_w: i64,
    pub glyph_h: i64,
    pub row_h: i64,
}

impl Layout {
    pub fn new(width: i64, height: i64) -> Layout {
        Self::new_with_scale(width, height, 1)
    }

    pub fn new_with_scale(width: i64, height: i64, scale: u32) -> Layout {
        let scale = normalize_font_scale(scale);
        let (glyph_w, glyph_h, row_h, top_h) = scaled_metrics(scale);
        let wide = width >= NARROW_WINDOW_W;
        let narrow_min = LIST_W_MIN_NARROW.max(9 * glyph_w + 8);
        let list_w = (width / 3)
            .clamp(
                if wide { 160 } else { narrow_min },
                if wide { 400 } else { 160.max(narrow_min) },
            )
            .min((width - 8).max(1));
        let list_x = 0;
        let list_y = top_h;
        let list_h = height - top_h;
        let rows_w = ((list_w - 12) / glyph_w).max(1) as usize;
        let rows_h = ((list_h - 4) / row_h).max(1) as usize;
        Layout {
            width,
            height,
            top_h,
            list_w,
            list_x,
            list_y,
            list_w_rows: rows_w,
            list_h_rows: rows_h,
            prev_x: list_w + 4,
            prev_y: top_h + 4,
            prev_w: (width - list_w - 8).max(1),
            prev_h: (height - top_h - 8).max(1),
            scale,
            glyph_w,
            glyph_h,
            row_h,
        }
    }
}

pub const COLOR_BG: u32 = rgb(22, 22, 27);
pub const COLOR_PANEL: u32 = rgb(30, 30, 38);
pub const COLOR_TOP: u32 = rgb(38, 38, 48);
pub const COLOR_TEXT: u32 = rgb(228, 228, 232);
pub const COLOR_DIM: u32 = rgb(150, 150, 162);
pub const COLOR_SEL: u32 = rgb(54, 94, 168);
pub const COLOR_WAVE: u32 = rgb(90, 220, 120);
pub const COLOR_BORDER: u32 = rgb(82, 82, 96);
pub const COLOR_PLAYHEAD: u32 = rgb(255, 224, 108);
pub const COLOR_MAP_TERRAIN: u32 = rgb(196, 116, 32);
pub const COLOR_MAP_OVERLAY: u32 = rgb(204, 64, 204);
pub const COLOR_MAP_SMUDGE: u32 = rgb(96, 96, 96);
pub const COLOR_MAP_UNITS: u32 = rgb(0, 216, 255);
pub const COLOR_MAP_STRUCTURES: u32 = rgb(255, 214, 0);
pub const COLOR_MAP_INFANTRY: u32 = rgb(255, 64, 64);

/// Paint-mode overlay drawn over a Shape preview: current palette
/// index and the paint cursor in source-pixel coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PaintOverlay {
    pub index: u8,
    pub cursor: (i64, i64),
}

/// Destination rect `(dx, dy, dw, dh)` of a Shape frame inside the
/// preview panel, mirroring the Shape branch of `draw_preview_paint`:
/// fit into the preview minus the frame strip, centered. This is the
/// single transform shared by drawing, paint-cursor rendering, and
/// screen-to-pixel mapping.
pub fn shape_preview_rect(
    layout: &Layout,
    iw: i64,
    ih: i64,
    frame_count: usize,
) -> (i64, i64, i64, i64) {
    let strip_h = frame_strip_h(layout, frame_count);
    let main_h = (layout.prev_h - strip_h).max(1);
    let (dw, dh) = fit_size(iw, ih, layout.prev_w, main_h);
    (
        layout.prev_x + (layout.prev_w - dw) / 2,
        layout.prev_y + (main_h - dh) / 2,
        dw,
        dh,
    )
}

/// Map a window point to a Shape source pixel via
/// [`shape_preview_rect`]. `None` outside the drawn image rect
/// (letterbox margins and the frame strip included).
pub fn screen_to_shape_pixel(
    layout: &Layout,
    iw: i64,
    ih: i64,
    frame_count: usize,
    x: f64,
    y: f64,
) -> Option<(i64, i64)> {
    if iw <= 0 || ih <= 0 {
        return None;
    }
    let (dx, dy, dw, dh) = shape_preview_rect(layout, iw, ih, frame_count);
    if dw <= 0 || dh <= 0 {
        return None;
    }
    let rel_x = x - dx as f64;
    let rel_y = y - dy as f64;
    if rel_x < 0.0 || rel_y < 0.0 || rel_x >= dw as f64 || rel_y >= dh as f64 {
        return None;
    }
    let px = (rel_x * iw as f64 / dw as f64) as i64;
    let py = (rel_y * ih as f64 / dh as f64) as i64;
    (px >= 0 && px < iw && py >= 0 && py < ih).then_some((px, py))
}

/// Draw the paint cursor cell, index label with color swatch, and a
/// mini 16x16 palette grid (current index outlined) over a Shape
/// preview. All elements stay inside the preview panel.
// Internal rendering helper: grouping the rect/coordinate args into a struct
// would churn every call site for no behavior gain.
#[allow(clippy::too_many_arguments)]
fn draw_paint_overlay(
    canvas: &mut Canvas,
    layout: &Layout,
    palette: &[u8; 768],
    paint: PaintOverlay,
    iw: i64,
    ih: i64,
    dx: i64,
    dy: i64,
    dw: i64,
    dh: i64,
) {
    let (cx, cy) = paint.cursor;
    if iw > 0 && ih > 0 && cx >= 0 && cx < iw && cy >= 0 && cy < ih {
        let x0 = (dx + cx * dw / iw).clamp(dx, dx + dw - 1);
        let x1 = (dx + (cx + 1) * dw / iw).clamp(x0 + 1, dx + dw);
        let y0 = (dy + cy * dh / ih).clamp(dy, dy + dh - 1);
        let y1 = (dy + (cy + 1) * dh / ih).clamp(y0 + 1, dy + dh);
        canvas.hline(x0, x1 - 1, y0, COLOR_PLAYHEAD);
        canvas.hline(x0, x1 - 1, y1 - 1, COLOR_PLAYHEAD);
        canvas.vline(x0, y0, y1 - 1, COLOR_PLAYHEAD);
        canvas.vline(x1 - 1, y0, y1 - 1, COLOR_PLAYHEAD);
    }
    let idx = paint.index as usize;
    let (r, g, b) = (palette[idx * 3], palette[idx * 3 + 1], palette[idx * 3 + 2]);
    let swatch = if paint.index == 0 {
        rgb(70, 70, 70)
    } else {
        rgb(r, g, b)
    };
    let label = format!("PAINT {}", paint.index);
    let label_w = label.len() as i64 * layout.glyph_w;
    let box_w = (label_w + 24).min((layout.prev_w - 8).max(1));
    let box_x = layout.prev_x + 4;
    let box_y = layout.prev_y + 4;
    let box_h = layout.glyph_h + 6;
    canvas.rect_fill(box_x, box_y, box_w, box_h, COLOR_PANEL);
    canvas.rect_fill(box_x + 4, box_y + 3, 10, layout.glyph_h, swatch);
    canvas.text(box_x + 18, box_y + 3, &label, COLOR_TEXT);
    let cell = (layout.prev_w / 48).clamp(2, 6);
    let grid_w = 16 * cell;
    let grid_h = 16 * cell;
    let gx = layout.prev_x + layout.prev_w - grid_w - 6;
    let gy = layout.prev_y + 6;
    if gx > box_x + box_w {
        canvas.rect_fill(gx - 2, gy - 2, grid_w + 4, grid_h + 4, COLOR_PANEL);
        for i in 0..256usize {
            let (gr, gg, gb) = (palette[i * 3], palette[i * 3 + 1], palette[i * 3 + 2]);
            let c = if i == 0 {
                rgb(70, 70, 70)
            } else {
                rgb(gr, gg, gb)
            };
            let px0 = gx + (i % 16) as i64 * cell;
            let py0 = gy + (i / 16) as i64 * cell;
            canvas.rect_fill(px0, py0, cell, cell, c);
            if i == idx {
                canvas.hline(px0, px0 + cell - 1, py0, COLOR_TEXT);
                canvas.hline(px0, px0 + cell - 1, py0 + cell - 1, COLOR_TEXT);
                canvas.vline(px0, py0, py0 + cell - 1, COLOR_TEXT);
                canvas.vline(px0 + cell - 1, py0, py0 + cell - 1, COLOR_TEXT);
            }
        }
    }
}

/// Draw top status lines.
pub fn draw_status(canvas: &mut Canvas, layout: &Layout, lines: [&str; 2]) {
    canvas.scale = layout.scale;
    canvas.rect_fill(0, 0, layout.width, layout.top_h, COLOR_TOP);
    canvas.hline(0, layout.width, layout.top_h, COLOR_BORDER);
    let avail = layout.width - 12;
    let line0 = truncate_to_pixel_width(lines[0], avail, layout.glyph_w);
    let line1 = truncate_to_pixel_width(lines[1], avail, layout.glyph_w);
    let y0 = 2 * layout.scale as i64;
    canvas.text(6, y0, &line0, COLOR_TEXT);
    canvas.text(6, y0 + layout.row_h, &line1, COLOR_DIM);
}

/// Draw the left list panel with the given scroll offset.
pub fn draw_list(
    canvas: &mut Canvas,
    layout: &Layout,
    entries: &[ListEntry],
    selected: usize,
    offset: usize,
) {
    canvas.scale = layout.scale;
    canvas.rect_fill(
        layout.list_x,
        layout.list_y,
        layout.list_w,
        layout.height - layout.list_y,
        COLOR_PANEL,
    );
    canvas.vline(layout.list_w, layout.list_y, layout.height, COLOR_BORDER);
    if entries.is_empty() {
        canvas.text(layout.list_x + 6, layout.list_y + 4, "(empty)", COLOR_DIM);
        return;
    }
    let max_rows = layout.list_h_rows;
    for (vi, idx, entry) in entries
        .iter()
        .enumerate()
        .skip(offset)
        .take(max_rows)
        .map(|(i, e)| (i - offset, i, e))
    {
        let y = layout.list_y + 2 + vi as i64 * layout.row_h;
        let sel = idx == selected;
        if sel {
            canvas.rect_fill(
                layout.list_x + 1,
                y - 1,
                layout.list_w - 2,
                layout.row_h,
                COLOR_SEL,
            );
        }
        let text = if layout.list_w_rows >= 20 {
            let kind_tag = if entry.mix_id.is_some() && entry.kind == AssetKind::Unknown {
                "?".to_string()
            } else {
                entry.kind.label().to_string()
            };
            format!("{:>3} {:5} {}", idx + 1, kind_tag, entry.label)
        } else {
            format!("{:>3} {}", idx + 1, entry.label)
        };
        let text = truncate_to_width(&text, layout.list_w_rows);
        canvas.text(
            layout.list_x + 6,
            y + 1,
            &text,
            if sel { COLOR_TEXT } else { COLOR_DIM },
        );
    }
}

/// Ellipsis-truncate sanitized `s` to `max_chars`. When the cut lands
/// mid-word, backtrack to the last space so the result never ends in a
/// partial word (e.g. `...usi...`); strings without a space in range
/// hard-cut. Prefix words before the cut (e.g. paint idx/rgb/frame/cur)
/// stay fully visible.
fn ellipsis_truncate(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        return s.to_string();
    }
    if max_chars == 0 {
        return String::new();
    }
    if max_chars < 4 {
        return ".".repeat(max_chars);
    }
    let budget = max_chars - 3;
    let mut cut: String = s.chars().take(budget).collect();
    let next_is_space = s.chars().nth(budget).is_some_and(|c| c == ' ');
    let ends_space = cut.ends_with(' ');
    if !next_is_space && !ends_space {
        if let Some(pos) = cut.rfind(' ') {
            if pos > 0 {
                cut.truncate(pos);
            }
        }
    }
    let cut = cut.trim_end();
    format!("{cut}...")
}

fn truncate_to_width(s: &str, max_chars: usize) -> String {
    ellipsis_truncate(&sanitize_for_font(s), max_chars)
}

/// Ellipsis-truncate `s` to fit `max_px` pixels at `glyph_w` pixels per
/// character (GUI-06). Strings that fit are returned unchanged; longer
/// strings end in `...` at a word boundary when possible and never
/// exceed `max_px` (when `max_px` holds at least one glyph). Widths
/// holding under four glyphs degrade to that many dots.
fn truncate_to_pixel_width(s: &str, max_px: i64, glyph_w: i64) -> String {
    let max_chars = (max_px / glyph_w.max(1)).max(0) as usize;
    ellipsis_truncate(&sanitize_for_font(s), max_chars)
}
/// Flat base tint per theater (case-insensitive). Unknown theaters get
/// a deterministic muted color from an FNV-1a hash of the name.
pub fn theater_base_color(theater: &str) -> u32 {
    match theater.trim().to_ascii_lowercase().as_str() {
        "desert" => rgb(196, 178, 128),
        "temperate" => rgb(74, 124, 52),
        "snow" => rgb(232, 238, 242),
        "jungle" => rgb(28, 74, 36),
        other => {
            let mut h: u32 = 0x811c9dc5;
            for b in other.bytes() {
                h ^= b as u32;
                h = h.wrapping_mul(0x01000193);
            }
            rgb(
                70 + (h % 101) as u8,
                70 + ((h >> 8) % 101) as u8,
                70 + ((h >> 16) % 101) as u8,
            )
        }
    }
}

fn shade_color(c: u32, factor: f64) -> u32 {
    let r = (((c >> 16) & 0xFF) as f64 * factor) as u8;
    let g = (((c >> 8) & 0xFF) as f64 * factor) as u8;
    let b = ((c & 0xFF) as f64 * factor) as u8;
    rgb(r, g, b)
}

/// Deterministic muted color for one MapPack tile id. `0xFFFF` is the
/// theater base tint (empty/base cell); every other id hashes to a
/// muted RGB so distinct ids stay distinguishable in the preview.
/// Visualization aid only: no claim about real tileset rendering.
pub fn tile_id_color(id: u16, base: u32) -> u32 {
    if id == 0xFFFF {
        return base;
    }
    let mut h = (id as u32).wrapping_mul(0x9E37_79B1);
    h ^= h >> 16;
    h = h.wrapping_mul(0x85EB_CA6B);
    h ^= h >> 13;
    rgb(
        70 + (h % 101) as u8,
        70 + ((h >> 8) % 101) as u8,
        70 + ((h >> 16) % 101) as u8,
    )
}

/// Brightness factors for extra-plane values bucketed to 0..=4
/// (values above 4 clamp to the brightest bucket). Visualization aid
/// only: brightness buckets visualize sub-cell index within tile
/// footprint, not semantics beyond that.
const EXTRA_FACTORS: [f64; 5] = [0.82, 0.91, 1.0, 1.09, 1.18];

fn extra_bucket(value: u8) -> usize {
    (value as usize).min(4)
}

/// Map preview: Width x Height cell grid fitted into the preview rect.
/// With a MapPack, cells are colored by cropped tile id (extra plane
/// shades brightness by bucket); without one, the theater base tint
/// alternates per cell so the grid stays visible at tiny sizes.
/// Placement markers per section drawn in legend order on top.
fn draw_map_preview(
    canvas: &mut Canvas,
    layout: &Layout,
    map: &cnc_map::Map,
    map_pack: Option<&cnc_map::MapPackData>,
) {
    let w = map.info.width as i64;
    let h = map.info.height as i64;
    if w <= 0 || h <= 0 {
        return;
    }
    let max_w = (layout.prev_w - 16).max(1);
    let max_h = (layout.prev_h - 16).max(1);
    let (dw, dh) = fit_size(w, h, max_w, max_h);
    let dx = layout.prev_x + (layout.prev_w - dw) / 2;
    let dy = layout.prev_y + (layout.prev_h - dh) / 2;
    let base = theater_base_color(&map.info.theater);
    let alt = shade_color(base, 0.82);
    let tiles = map_pack.and_then(|pack| cnc_map::crop_tiles(pack, &map.info).ok());
    let extra = map_pack.and_then(|pack| cnc_map::crop_extra(pack, &map.info).ok());
    let cell_rect = |cx: i64, cy: i64| {
        let x0 = dx + cx * dw / w;
        let x1 = dx + (cx + 1) * dw / w;
        let y0 = dy + cy * dh / h;
        let y1 = dy + (cy + 1) * dh / h;
        (x0, y0, x1.max(x0 + 1), y1.max(y0 + 1))
    };
    match w.checked_mul(h) {
        Some(total) if total <= 1_000_000 => {
            for row in 0..h {
                for col in 0..w {
                    let (x0, y0, x1, y1) = cell_rect(col, row);
                    let color = match &tiles {
                        Some(cells) if cells.len() as i64 == w * h => {
                            let idx = (row * w + col) as usize;
                            let c = tile_id_color(cells[idx], base);
                            match &extra {
                                Some(ex) if ex.len() == cells.len() => {
                                    shade_color(c, EXTRA_FACTORS[extra_bucket(ex[idx])])
                                }
                                _ => c,
                            }
                        }
                        _ => {
                            if (col + row) % 2 == 0 {
                                base
                            } else {
                                alt
                            }
                        }
                    };
                    canvas.rect_fill(x0, y0, x1 - x0, y1 - y0, color);
                }
            }
        }
        _ => canvas.rect_fill(dx, dy, dw, dh, base),
    }
    let markers = [
        ("Terrain", COLOR_MAP_TERRAIN),
        ("Overlay", COLOR_MAP_OVERLAY),
        ("Smudge", COLOR_MAP_SMUDGE),
        ("Units", COLOR_MAP_UNITS),
        ("Structures", COLOR_MAP_STRUCTURES),
        ("Infantry", COLOR_MAP_INFANTRY),
    ];
    for (section, color) in markers {
        for p in map.cell_placements(section) {
            let Some(cell) = crate::content::map_placement_cell(section, &p) else {
                continue;
            };
            let Some((cx, cy)) = crate::content::map_cell_xy(cell, map.info.width, map.info.height)
            else {
                continue;
            };
            let (x0, y0, x1, y1) = cell_rect(cx as i64, cy as i64);
            let inset = if x1 - x0 >= 4 && y1 - y0 >= 4 { 1 } else { 0 };
            canvas.rect_fill(
                x0 + inset,
                y0 + inset,
                (x1 - x0) - 2 * inset,
                (y1 - y0) - 2 * inset,
                color,
            );
        }
    }
    canvas.rect_outline(dx, dy, dw, dh);
}

/// Test-only wrapper: production callers use [`draw_preview_paint`]
/// directly; tests pin the no-overlay path through this.
#[cfg(test)]
pub fn draw_preview(
    canvas: &mut Canvas,
    layout: &Layout,
    content: Option<&Content>,
    playhead: Option<f64>,
) {
    draw_preview_paint(canvas, layout, content, playhead, None);
}

/// Draw the preview panel border and the content, with an optional
/// paint-mode overlay over Shape content.
pub fn draw_preview_paint(
    canvas: &mut Canvas,
    layout: &Layout,
    content: Option<&Content>,
    playhead: Option<f64>,
    paint: Option<PaintOverlay>,
) {
    canvas.scale = layout.scale;
    canvas.rect_fill(
        layout.prev_x - 2,
        layout.prev_y - 2,
        layout.prev_w + 4,
        layout.prev_h + 4,
        COLOR_BG,
    );
    canvas.rect_outline(
        layout.prev_x - 2,
        layout.prev_y - 2,
        layout.prev_w + 4,
        layout.prev_h + 4,
    );
    let content = match content {
        Some(c) => c,
        None => {
            let msg = truncate_to_pixel_width(
                "no file loaded - drop a file on the window",
                layout.prev_w - 16,
                layout.glyph_w,
            );
            canvas.text(layout.prev_x + 8, layout.prev_y + 8, &msg, COLOR_DIM);
            return;
        }
    };
    match content {
        Content::Image { image, .. }
        | Content::Font { image, .. }
        | Content::Tileset { image, .. } => {
            let (dw, dh) = fit_size(
                image.width as i64,
                image.height as i64,
                layout.prev_w,
                layout.prev_h,
            );
            canvas.blit_image(
                &image.rgba,
                image.width,
                image.height,
                layout.prev_x + (layout.prev_w - dw) / 2,
                layout.prev_y + (layout.prev_h - dh) / 2,
                dw,
                dh,
            );
        }
        Content::Shape {
            shape,
            frame,
            palette,
            ..
        } => {
            let strip_h = frame_strip_h(layout, shape.frame_count());
            let img = shape.render(*frame, palette);
            let (dx, dy, dw, dh) = shape_preview_rect(
                layout,
                img.width as i64,
                img.height as i64,
                shape.frame_count(),
            );
            canvas.blit_image(&img.rgba, img.width, img.height, dx, dy, dw, dh);
            if let Some(p) = paint {
                draw_paint_overlay(
                    canvas,
                    layout,
                    palette,
                    p,
                    img.width as i64,
                    img.height as i64,
                    dx,
                    dy,
                    dw,
                    dh,
                );
            }
            if strip_h > 0 {
                let (start, shown, thumb_w) =
                    strip_window(shape.frame_count(), *frame, layout.prev_w - 16);
                let thumbs: Vec<cnc_imaging::Image> = (start..start + shown)
                    .map(|i| shape.render(i, palette))
                    .collect();
                draw_frame_strip(canvas, layout, &thumbs, start, *frame, strip_h, thumb_w);
            }
        }
        Content::Animation {
            anim,
            frame,
            palette,
            ..
        } => {
            let strip_h = frame_strip_h(layout, anim.frames.len());
            let main_h = (layout.prev_h - strip_h).max(1);
            if let Some(rgba) = anim_frame_rgba(anim, *frame, palette) {
                let (dw, dh) =
                    fit_size(anim.width as i64, anim.height as i64, layout.prev_w, main_h);
                canvas.blit_image(
                    &rgba,
                    anim.width,
                    anim.height,
                    layout.prev_x + (layout.prev_w - dw) / 2,
                    layout.prev_y + (main_h - dh) / 2,
                    dw,
                    dh,
                );
            }
            if strip_h > 0 {
                let (start, shown, thumb_w) =
                    strip_window(anim.frames.len(), *frame, layout.prev_w - 16);
                let thumbs: Vec<cnc_imaging::Image> = (start..start + shown)
                    .filter_map(|i| {
                        anim_frame_rgba(anim, i, palette).and_then(|rgba| {
                            cnc_imaging::Image::from_rgba(anim.width, anim.height, rgba).ok()
                        })
                    })
                    .collect();
                draw_frame_strip(canvas, layout, &thumbs, start, *frame, strip_h, thumb_w);
            }
        }
        Content::Audio { audio, .. } => {
            canvas.text(layout.prev_x + 8, layout.prev_y + 8, "waveform:", COLOR_DIM);
            let wave_x = layout.prev_x + 8;
            let wave_y = layout.prev_y + 24;
            let wave_w = layout.prev_w - 16;
            let wave_h = layout.prev_h - 32;
            canvas.waveform(
                &audio.samples,
                audio.channels,
                wave_x,
                wave_y,
                wave_w,
                wave_h,
                COLOR_WAVE,
            );
            if let Some(f) = playhead {
                if wave_w > 0 && wave_h > 0 {
                    let frac = f.clamp(0.0, 1.0);
                    let x = wave_x + (frac * wave_w as f64) as i64;
                    canvas.vline(x, wave_y, wave_y + wave_h, COLOR_PLAYHEAD);
                    canvas.vline(x + 1, wave_y, wave_y + wave_h, COLOR_PLAYHEAD);
                }
            }
        }
        Content::Palette { palette, .. } => {
            canvas.palette_grid(
                palette,
                layout.prev_x + 8,
                layout.prev_y + 8,
                layout.prev_w - 16,
                layout.prev_h - 16,
            );
        }
        Content::Map { map, map_pack, .. } => {
            draw_map_preview(canvas, layout, map, map_pack.as_ref());
        }
    }
}

/// RGBA for one animation frame (palette indices mapped through the
/// frame palette), or `None` when the frame index is out of range.
fn anim_frame_rgba(
    anim: &cnc_vqa::Animation,
    frame: usize,
    palette: &[u8; 768],
) -> Option<Vec<u8>> {
    let f = anim.frames.get(frame)?;
    let frame_pal = anim
        .frame_palette(frame, Some(*palette))
        .unwrap_or(*palette);
    let mut rgba = vec![0u8; (anim.width * anim.height * 4) as usize];
    for (i, &idx) in f.iter().enumerate().take(rgba.len() / 4) {
        let o = i * 4;
        rgba[o] = frame_pal[idx as usize * 3];
        rgba[o + 1] = frame_pal[idx as usize * 3 + 1];
        rgba[o + 2] = frame_pal[idx as usize * 3 + 2];
        rgba[o + 3] = 255;
    }
    Some(rgba)
}

/// Height reserved for the frame strip at the preview bottom, or 0 when
/// the preview is too short or there is at most one frame.
fn frame_strip_h(layout: &Layout, count: usize) -> i64 {
    if count > 1 && layout.prev_h > 90 {
        (layout.glyph_h * 5).max(28)
    } else {
        0
    }
}

/// `(start, shown, thumb_w)` for the strip window around `current`:
/// thumbs are 10..=40 px wide, at most 24 shown.
fn strip_window(count: usize, current: usize, avail_w: i64) -> (usize, usize, i64) {
    if count == 0 || avail_w <= 0 {
        return (0, 0, 0);
    }
    let thumb_w = (avail_w / count as i64).clamp(10, 64);
    let fit = (avail_w / thumb_w).max(1) as usize;
    let shown = count.min(fit).min(24);
    let start = current.saturating_sub(shown / 2).min(count - shown);
    (start, shown, thumb_w)
}

/// Draw thumbnails for frames `start..start+thumbs.len()` in the strip at
/// the preview bottom; the current frame gets a selection border.
fn draw_frame_strip(
    canvas: &mut Canvas,
    layout: &Layout,
    thumbs: &[cnc_imaging::Image],
    start: usize,
    current: usize,
    strip_h: i64,
    thumb_w: i64,
) {
    let y0 = layout.prev_y + layout.prev_h - strip_h;
    canvas.rect_fill(layout.prev_x, y0, layout.prev_w, strip_h, COLOR_PANEL);
    canvas.hline(
        layout.prev_x,
        layout.prev_x + layout.prev_w,
        y0,
        COLOR_BORDER,
    );
    let thumb_w = thumb_w.max(1);
    let thumb_h = (strip_h - 4).max(1);
    let row_w = thumb_w * thumbs.len() as i64;
    let x0 = layout.prev_x + ((layout.prev_w - row_w) / 2).max(8);
    for (i, img) in thumbs.iter().enumerate() {
        let idx = start + i;
        let x = x0 + i as i64 * thumb_w;
        let inner_w = (thumb_w - 4).max(1);
        let (dw, dh) = fit_size(img.width as i64, img.height as i64, inner_w, thumb_h);
        canvas.blit_image(
            &img.rgba,
            img.width,
            img.height,
            x + 2 + (inner_w - dw) / 2,
            y0 + 2 + (thumb_h - dh) / 2,
            dw,
            dh,
        );
        if idx == current {
            canvas.hline(x - 1, x + thumb_w, y0 + 1, COLOR_SEL);
            canvas.hline(x - 1, x + thumb_w, y0 + strip_h - 2, COLOR_SEL);
            canvas.vline(x - 1, y0 + 1, y0 + strip_h - 2, COLOR_SEL);
            canvas.vline(x + thumb_w, y0 + 1, y0 + strip_h - 2, COLOR_SEL);
        }
    }
}

trait RectOutline {
    fn rect_outline(&mut self, x0: i64, y0: i64, w: i64, h: i64);
}

impl RectOutline for Canvas {
    fn rect_outline(&mut self, x0: i64, y0: i64, w: i64, h: i64) {
        self.hline(x0, x0 + w, y0, COLOR_BORDER);
        self.hline(x0, x0 + w, y0 + h, COLOR_BORDER);
        self.vline(x0, y0, y0 + h, COLOR_BORDER);
        self.vline(x0 + w, y0, y0 + h, COLOR_BORDER);
    }
}

/// Largest (dw,dh) with the source aspect that fits in (max_w,max_h).
pub fn fit_size(iw: i64, ih: i64, max_w: i64, max_h: i64) -> (i64, i64) {
    if iw <= 0 || ih <= 0 {
        return (1, 1);
    }
    let scale = (max_w as f64 / iw as f64).min(max_h as f64 / ih as f64);
    let scale = if scale > 1.0 {
        scale.floor().max(1.0)
    } else {
        scale
    };
    let dw = ((iw as f64 * scale) as i64).clamp(1, max_w.max(1));
    let dh = ((ih as f64 * scale) as i64).clamp(1, max_h.max(1));
    (dw, dh)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit_size_preserves_aspect_and_fits() {
        assert_eq!(fit_size(100, 50, 200, 200), (200, 100));
        assert_eq!(fit_size(400, 200, 100, 100), (100, 50));
        assert_eq!(fit_size(50, 100, 300, 90), (45, 90));
        // Integer upscale for small sprites
        assert_eq!(fit_size(8, 8, 100, 100), (96, 96));
        assert_eq!(fit_size(0, 0, 100, 100), (1, 1));
    }

    #[test]
    fn canvas_px_clips() {
        let mut c = Canvas::new(4, 4);
        c.px(-1, 0, 1);
        c.px(0, -1, 1);
        c.px(4, 0, 1);
        c.px(0, 4, 1);
        c.px(2, 2, rgb(1, 2, 3));
        assert_eq!(c.pixels[2 * 4 + 2], rgb(1, 2, 3));
        assert_eq!(c.pixels.iter().filter(|&&p| p == 0).count(), 15);
    }

    #[test]
    fn text_draws_and_measures() {
        let mut c = Canvas::new(80, 20);
        c.text(0, 0, "Hi", COLOR_TEXT);
        let (w, h) = Canvas::text_size("Hi");
        assert_eq!((w, h), (16, 8));
        assert!(c.pixels.contains(&COLOR_TEXT));
    }

    #[test]
    fn blit_image_checkerboard_and_pixels() {
        let mut c = Canvas::new(20, 20);
        let mut rgba = vec![0u8; 2 * 2 * 4];
        rgba[0..4].copy_from_slice(&[255, 0, 0, 255]);
        c.blit_image(&rgba, 2, 2, 5, 5, 10, 10);
        assert_eq!(c.pixels[5 * 20 + 5], rgb(255, 0, 0));
        // Some checkerboard pixel present
        assert!(c.pixels.contains(&rgb(70, 70, 70)));
    }

    #[test]
    fn waveform_draws_something() {
        let mut c = Canvas::new(100, 60);
        let samples: Vec<i16> = (0..1000)
            .map(|i| (i as f32 * 0.1).sin() as i16 * 30000)
            .collect();
        c.waveform(&samples, 1, 5, 5, 90, 50, COLOR_WAVE);
        assert!(c.pixels.contains(&COLOR_WAVE));
    }

    #[test]
    fn layout_rows_are_sane() {
        let l = Layout::new(640, 480);
        assert!(l.list_h_rows >= 1);
        assert!(l.prev_w > 0 && l.prev_h > 0);
        assert!(l.list_w >= 160);
    }

    #[test]
    fn scaled_metrics_and_layout() {
        assert_eq!(scaled_metrics(1), (8, 8, 10, 22));
        assert_eq!(scaled_metrics(2), (16, 16, 18, 40));
        assert_eq!(normalize_font_scale(0), 1);
        assert_eq!(normalize_font_scale(9), 2);
        let l1 = Layout::new(1024, 640);
        let l2 = Layout::new_with_scale(1024, 640, 2);
        assert_eq!(l1.scale, 1);
        assert_eq!(l1.row_h, 10);
        assert_eq!(l1.top_h, 22);
        assert_eq!(l2.scale, 2);
        assert_eq!(l2.glyph_w, 16);
        assert_eq!(l2.row_h, 18);
        assert_eq!(l2.top_h, 40);
        assert!(l1.list_w_rows > l2.list_w_rows);
        assert!(l1.list_h_rows > l2.list_h_rows);
    }

    #[test]
    fn scaled_text_draws_four_times_pixels() {
        let mut c1 = Canvas::new(80, 40);
        c1.text(0, 0, "A", COLOR_TEXT);
        let n1 = c1.pixels.iter().filter(|&&p| p == COLOR_TEXT).count();
        let mut c2 = Canvas::new(80, 40);
        c2.scale = 2;
        c2.text(0, 0, "A", COLOR_TEXT);
        let n2 = c2.pixels.iter().filter(|&&p| p == COLOR_TEXT).count();
        assert!(n1 > 0);
        assert_eq!(n2, n1 * 4);
        assert_eq!(Canvas::text_size_scaled("Hi", 2), (32, 16));
        assert_eq!(Canvas::text_size("Hi"), (16, 8));
    }

    #[test]
    fn truncate_to_pixel_width_fits_and_ellipsizes() {
        assert_eq!(truncate_to_pixel_width("short", 80, 8), "short");
        assert_eq!(truncate_to_pixel_width("1234567890", 72, 8), "123456...");
        assert_eq!(truncate_to_pixel_width("1234567890", 80, 16), "12...");
        assert_eq!(truncate_to_pixel_width("1234567890", 24, 8), "...");
        assert_eq!(truncate_to_pixel_width("1234567890", 16, 8), "..");
        assert_eq!(truncate_to_pixel_width("1234567890", 0, 8), "");
        assert_eq!(truncate_to_pixel_width("", 0, 8), "");
    }

    #[test]
    fn narrow_layout_shrinks_list_and_grows_preview() {
        let min = Layout::new(320, 200);
        assert_eq!(min.list_w, 120);
        assert_eq!(min.prev_w, 192);
        let just_narrow = Layout::new(479, 200);
        assert_eq!(just_narrow.list_w, 159);
        let wide = Layout::new(480, 200);
        assert_eq!(wide.list_w, 160);
        let big = Layout::new(1024, 640);
        assert_eq!(big.list_w, 341);
    }
    #[test]
    fn sanitize_maps_unicode_punctuation_to_ascii() {
        assert_eq!(sanitize_for_font("a\u{2014}b\u{2026}c"), "a-b...c");
        assert_eq!(sanitize_for_font("plain ASCII 123"), "plain ASCII 123");
        assert_eq!(Canvas::text_size("a\u{2014}b"), (24, 8));
    }

    #[test]
    fn truncate_to_width_uses_ascii_ellipsis() {
        assert_eq!(truncate_to_width("1234567890", 6), "123...");
        assert_eq!(truncate_to_width("short", 10), "short");
        assert_eq!(truncate_to_width("1234567890", 3), "...");
    }

    #[test]
    fn paint_status_truncates_at_word_boundary() {
        // Paint prefix stays whole; warning ellipsizes at a word
        // boundary, never mid-word (`usi...`).
        let s = "PAINT idx 42 rgb(42,213,18) frame 3/8 cur(20,15) grayscale palette - [/] idx, click/drag/arrows paint, s save SHP, p off ! warning: no palette found; using grayscale ramp";
        let out = truncate_to_pixel_width(s, 1280 - 12, 8);
        assert!(
            out.starts_with("PAINT idx 42 rgb(42,213,18) frame 3/8 cur(20,15)"),
            "{out}"
        );
        assert!(out.ends_with("..."), "{out}");
        assert!(!out.ends_with("usi..."), "{out}");
        assert!(out.chars().count() <= (1280 - 12) / 8, "{out}");
        // Word-boundary: char before "..." is not a partial word tail
        // of "using" — the cut word must be dropped entirely.
        assert!(!out.contains("usi..."), "{out}");
        let narrow = truncate_to_pixel_width(s, 480 - 12, 8);
        assert!(
            narrow.starts_with("PAINT idx 42 rgb(42,213,18) frame 3/8 cur(20,15)"),
            "{narrow}"
        );
        assert!(narrow.ends_with("..."), "{narrow}");
    }

    #[test]
    fn text_uses_lsb_first_glyph_bits() {
        let mut c = Canvas::new(8, 8);
        c.text(0, 0, "b", COLOR_TEXT);
        for (row, &bits) in font::glyph(b'b').iter().enumerate() {
            for bit in 0..8usize {
                let expect = (bits >> bit) & 1 != 0;
                assert_eq!(
                    c.pixels[row * 8 + bit] == COLOR_TEXT,
                    expect,
                    "row {row} bit {bit}"
                );
            }
        }
    }

    #[test]
    fn narrow_scale2_layout_keeps_list_readable() {
        let l = Layout::new_with_scale(320, 240, 2);
        assert_eq!(l.list_w, 152);
        assert_eq!(l.prev_w, 160);
        assert_eq!(l.list_w_rows, 8);
    }

    #[test]
    fn audio_playhead_line_drawn() {
        let layout = Layout::new(640, 480);
        let content = Content::Audio {
            audio: cnc_aud::Audio {
                sample_rate: 22050,
                channels: 1,
                samples: (0..22050usize).map(|i| (i % 2000) as i16).collect(),
            },
            title: "t.aud".into(),
        };
        let mut c = Canvas::new(640, 480);
        draw_preview(&mut c, &layout, Some(&content), Some(0.5));
        let wave_x = layout.prev_x + 8;
        let wave_y = layout.prev_y + 24;
        let x = wave_x + ((layout.prev_w - 16) as f64 * 0.5) as i64;
        assert_eq!(
            c.pixels[(wave_y as usize) * 640 + x as usize],
            COLOR_PLAYHEAD
        );
        // No playhead: no playhead-colored pixel in the waveform row band.
        let mut c2 = Canvas::new(640, 480);
        draw_preview(&mut c2, &layout, Some(&content), None);
        assert!(!c2.pixels.contains(&COLOR_PLAYHEAD));
    }

    #[test]
    fn shape_frame_strip_drawn_with_current_border() {
        let layout = Layout::new(640, 480);
        let mut pal = [0u8; 768];
        for i in 0..256usize {
            pal[i * 3] = i as u8;
        }
        let frames: Vec<cnc_shp::ShapeFrame> = (0..8usize)
            .map(|f| cnc_shp::ShapeFrame {
                remap: None,
                indices: (0..48 * 32usize)
                    .map(|i| ((i + f * 13) % 256) as u8)
                    .collect(),
            })
            .collect();
        let content = Content::Shape {
            shape: cnc_shp::Shape {
                width: 48,
                height: 32,
                frames,
            },
            frame: 2,
            palette: pal,
            palette_warning: None,
        };
        let mut c = Canvas::new(640, 480);
        draw_preview(&mut c, &layout, Some(&content), None);
        let strip_h = frame_strip_h(&layout, 8);
        assert!(strip_h > 0);
        let y0 = layout.prev_y + layout.prev_h - strip_h;
        // Strip background left of the first thumb.
        assert_eq!(
            c.pixels[((y0 + 1) as usize) * 640 + (layout.prev_x + 1) as usize],
            COLOR_PANEL
        );
        // Selection border color present inside the strip band.
        let mut found_sel = false;
        for y in y0..layout.prev_y + layout.prev_h {
            for x in layout.prev_x..layout.prev_x + layout.prev_w {
                if c.pixels[(y as usize) * 640 + x as usize] == COLOR_SEL {
                    found_sel = true;
                }
            }
        }
        assert!(found_sel, "current-frame border missing from strip");
    }

    #[test]
    fn font_and_tileset_preview_draw_image() {
        let layout = Layout::new(640, 480);
        let mk_img = || {
            cnc_imaging::Image::from_rgba(4, 4, {
                let mut v = vec![0u8; 64];
                for i in 0..16 {
                    v[i * 4] = 255;
                    v[i * 4 + 3] = 255;
                }
                v
            })
            .unwrap()
        };
        let font = Content::Font {
            image: mk_img(),
            glyph_count: 2,
            title: "font.fnt".into(),
        };
        let mut c = Canvas::new(640, 480);
        draw_preview(&mut c, &layout, Some(&font), None);
        assert!(c.pixels.contains(&rgb(255, 0, 0)));
        let tile = Content::Tileset {
            image: mk_img(),
            title: "terrain.tem".into(),
            icon_count: 2,
            image_count: 2,
            red_alert: true,
        };
        let mut c2 = Canvas::new(640, 480);
        draw_preview(&mut c2, &layout, Some(&tile), None);
        assert!(c2.pixels.contains(&rgb(255, 0, 0)));
    }

    #[test]
    fn palette_grid_shrinks_to_fit_max_rect() {
        let mut c = Canvas::new(200, 200);
        c.palette_grid(&[200u8; 768], 0, 0, 176, 176);
        assert_eq!(c.pixels[175 * 200 + 175], rgb(200, 200, 200));
        assert_eq!(c.pixels[176 * 200 + 176], 0);
    }

    #[test]
    fn theater_base_color_known_and_hash_fallback() {
        assert_eq!(theater_base_color("desert"), rgb(196, 178, 128));
        assert_eq!(theater_base_color("DESERT"), rgb(196, 178, 128));
        assert_eq!(theater_base_color("Temperate"), rgb(74, 124, 52));
        assert_eq!(theater_base_color("snow"), rgb(232, 238, 242));
        assert_eq!(theater_base_color("jungle"), rgb(28, 74, 36));
        let a = theater_base_color("winter");
        assert_eq!(a, theater_base_color("winter"));
        assert_ne!(a, theater_base_color("desert"));
        assert_ne!(a, theater_base_color("temperate"));
        assert_ne!(a, theater_base_color("snow"));
        assert_ne!(a, theater_base_color("jungle"));
    }

    fn map_test_content() -> Content {
        let text = "[Map]\nX=0\nY=0\nWidth=8\nHeight=6\nTheater=temperate\n\n[Terrain]\n0=TC01\n47=TC03\n\n[Overlay]\n10=OV01\n\n[Smudge]\n20=SM01\n\n[Units]\n000=GoodGuy,MTNK,256,42,0,Guard,0,None\n\n[Structures]\n000=GoodGuy,FACT,256,13,0,Guard,0,None\n\n[Infantry]\n000=GoodGuy,E1,256,21,0,Guard,0,None\n";
        Content::Map {
            map: cnc_map::parse_ini(text).unwrap(),
            title: "sc.ini".into(),
            bin_unsupported: false,
            map_pack: None,
            map_warning: None,
        }
    }

    #[test]
    fn map_preview_draws_base_and_markers() {
        let layout = Layout::new(640, 480);
        let content = map_test_content();
        let mut c = Canvas::new(640, 480);
        draw_preview(&mut c, &layout, Some(&content), None);
        assert!(
            c.pixels.contains(&rgb(74, 124, 52)),
            "temperate base missing"
        );
        assert!(
            c.pixels.contains(&COLOR_MAP_TERRAIN),
            "terrain marker missing"
        );
        assert!(
            c.pixels.contains(&COLOR_MAP_OVERLAY),
            "overlay marker missing"
        );
        assert!(
            c.pixels.contains(&COLOR_MAP_SMUDGE),
            "smudge marker missing"
        );
        assert!(c.pixels.contains(&COLOR_MAP_UNITS), "units marker missing");
        assert!(
            c.pixels.contains(&COLOR_MAP_STRUCTURES),
            "structures marker missing"
        );
        assert!(
            c.pixels.contains(&COLOR_MAP_INFANTRY),
            "infantry marker missing"
        );
    }

    #[test]
    fn map_preview_small_fits_preview_rect() {
        let layout = Layout::new(320, 240);
        let content = map_test_content();
        let mut c = Canvas::new(320, 240);
        draw_preview(&mut c, &layout, Some(&content), None);
        let markers = [
            COLOR_MAP_TERRAIN,
            COLOR_MAP_OVERLAY,
            COLOR_MAP_SMUDGE,
            COLOR_MAP_UNITS,
            COLOR_MAP_STRUCTURES,
            COLOR_MAP_INFANTRY,
        ];
        let mut found = 0usize;
        for y in 0..240i64 {
            for x in 0..320i64 {
                let px = c.pixels[(y as usize) * 320 + x as usize];
                if markers.contains(&px) {
                    found += 1;
                    assert!(
                        x >= layout.prev_x && x < layout.prev_x + layout.prev_w,
                        "marker outside preview x at {x},{y}"
                    );
                    assert!(
                        y >= layout.prev_y && y < layout.prev_y + layout.prev_h,
                        "marker outside preview y at {x},{y}"
                    );
                }
            }
        }
        assert!(found > 0, "no markers drawn at small size");
    }

    fn map_pack_test_content() -> Content {
        let text = "[Map]\nX=0\nY=0\nWidth=8\nHeight=6\nTheater=temperate\n\n[Terrain]\n0=TC01\n47=TC03\n\n[Overlay]\n10=OV01\n\n[Smudge]\n20=SM01\n\n[Units]\n000=GoodGuy,MTNK,256,42,0,Guard,0,None\n\n[Structures]\n000=GoodGuy,FACT,256,13,0,Guard,0,None\n\n[Infantry]\n000=GoodGuy,E1,256,21,0,Guard,0,None\n";
        let mut tiles = vec![0xFFFFu16; 16384];
        tiles[1] = 1;
        tiles[2] = 2;
        tiles[3] = 3;
        let mut extra = vec![2u8; 16384];
        extra[1] = 4;
        extra[2] = 0;
        extra[3] = 2;
        Content::Map {
            map: cnc_map::parse_ini(text).unwrap(),
            title: "sc.ini".into(),
            bin_unsupported: false,
            map_pack: Some(cnc_map::MapPackData { tiles, extra }),
            map_warning: None,
        }
    }

    #[test]
    fn tile_id_color_deterministic_and_base() {
        let base = rgb(74, 124, 52);
        assert_eq!(tile_id_color(0xFFFF, base), base);
        assert_eq!(tile_id_color(1, base), tile_id_color(1, base));
        assert_ne!(tile_id_color(1, base), tile_id_color(2, base));
        assert_ne!(tile_id_color(1, base), base);
        assert_ne!(tile_id_color(2, base), base);
    }

    #[test]
    fn map_preview_pack_tiles_markers_on_top() {
        let layout = Layout::new(640, 480);
        let content = map_pack_test_content();
        assert!(
            content.summary().contains("tiles 48"),
            "summary: {}",
            content.summary()
        );
        let mut c = Canvas::new(640, 480);
        draw_preview(&mut c, &layout, Some(&content), None);
        let base = rgb(74, 124, 52);
        let (dw, dh) = fit_size(8, 6, layout.prev_w - 16, layout.prev_h - 16);
        let dx = layout.prev_x + (layout.prev_w - dw) / 2;
        let dy = layout.prev_y + (layout.prev_h - dh) / 2;
        let center = |cx: i64, cy: i64| {
            let x0 = dx + cx * dw / 8;
            let x1 = dx + (cx + 1) * dw / 8;
            let y0 = dy + cy * dh / 6;
            let y1 = dy + (cy + 1) * dh / 6;
            ((x0 + x1) / 2, (y0 + y1) / 2)
        };
        let px = |cx: i64, cy: i64| {
            let (x, y) = center(cx, cy);
            c.pixels[(y as usize) * 640 + x as usize]
        };
        assert_eq!(
            px(1, 0),
            shade_color(tile_id_color(1, base), EXTRA_FACTORS[4]),
            "cell 1 tile color with brightest extra bucket"
        );
        assert_eq!(
            px(2, 0),
            shade_color(tile_id_color(2, base), EXTRA_FACTORS[0]),
            "cell 2 tile color with darkest extra bucket"
        );
        assert_eq!(px(3, 0), tile_id_color(3, base), "cell 3 tile color");
        assert!(
            c.pixels.contains(&COLOR_MAP_TERRAIN),
            "terrain marker missing over tiles"
        );
        assert!(
            c.pixels.contains(&COLOR_MAP_UNITS),
            "units marker missing over tiles"
        );
        assert!(
            c.pixels.contains(&COLOR_MAP_INFANTRY),
            "infantry marker missing over tiles"
        );
    }

    #[test]
    fn map_preview_no_pack_fallback_unchanged() {
        let content = map_test_content();
        assert!(
            !content.summary().contains("tiles"),
            "summary: {}",
            content.summary()
        );
        let layout = Layout::new(640, 480);
        let mut c = Canvas::new(640, 480);
        draw_preview(&mut c, &layout, Some(&content), None);
        assert!(
            c.pixels.contains(&rgb(74, 124, 52)),
            "temperate base missing without pack"
        );
        assert!(
            c.pixels.contains(&shade_color(rgb(74, 124, 52), 0.82)),
            "alternating shade missing without pack"
        );
    }
}
