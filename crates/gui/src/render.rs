//! Framebuffer rendering: pixel blits (nearest, fit, checkerboard), text,
//! and the top status/list/preview layout.

use crate::content::{AssetKind, Content, ListEntry};
use crate::font;

/// RGB u32 in softbuffer layout: 0x00RRGGBB.
pub const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    ((r as u32) << 16) | ((g as u32) << 8) | b as u32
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
        for ch in s.bytes() {
            let g = font::glyph(ch);
            for (row, &bits) in g.iter().enumerate() {
                for bit in 0..8 {
                    if bits & (0x80 >> bit) != 0 {
                        for dy in 0..scale {
                            for dx in 0..scale {
                                self.px(cx + bit as i64 * scale + dx, y + row as i64 * scale + dy, color);
                            }
                        }
                    }
                }
            }
            cx += font::GLYPH_W as i64 * scale;
        }
    }

    pub fn text_size(s: &str) -> (i64, i64) {
        Self::text_size_scaled(s, 1)
    }

    pub fn text_size_scaled(s: &str, scale: u32) -> (i64, i64) {
        let scale = normalize_font_scale(scale) as i64;
        (
            s.len() as i64 * font::GLYPH_W as i64 * scale,
            font::GLYPH_H as i64 * scale,
        )
    }

    /// Blit an RGBA image with nearest-neighbor scaling into
    /// `(dx,dy,dw,dh)`, over a checkerboard for alpha transparency.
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
                let checker =
                    ((x - dx) / sq + (y - dy) / sq) % 2 == 0;
                let c = if checker { rgb(70, 70, 70) } else { rgb(40, 40, 40) };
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
                    let bg = if ((x / sq + y / sq) % 2 == 0) { 70 } else { 40 };
                    let blend = |fg: u8| {
                        ((fg as u32 * a as u32 + bg * (255 - a as u32)) / 255) as u8
                    };
                    rgb(blend(r), blend(g), blend(b))
                };
                self.px(dx + x, dy + y, c);
            }
        }
    }

    /// Draw a monophonic waveform from interleaved i16 samples into a rect.
    pub fn waveform(&mut self, samples: &[i16], channels: u8, x0: i64, y0: i64, w: i64, h: i64, color: u32) {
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

    /// Draw a 16x16 grid of palette colors.
    pub fn palette_grid(&mut self, palette: &[u8; 768], x0: i64, y0: i64) {
        let cell = 12i64;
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
    if scale == 0 { 1 } else { scale.min(2) }
}

/// Scaled text metrics derived from the native glyph size:
/// `(glyph_w, glyph_h, row_h, top_h)` at the given integer scale.
/// Scale 1 is identical to the historical constants.
pub fn scaled_metrics(scale: u32) -> (i64, i64, i64, i64) {
    let s = normalize_font_scale(scale) as i64;
    let glyph_w = font::GLYPH_W as i64 * s;
    let glyph_h = font::GLYPH_H as i64 * s;
    let row_h = glyph_h + 2;
    let top_h = 2 * row_h;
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
        let list_w = (width / 3).clamp(if wide { 160 } else { LIST_W_MIN_NARROW }, if wide { 400 } else { 160 }).min((width - 8).max(1));
        let list_x = 0;
        let list_y = top_h;
        let list_h = height - top_h;
        let rows_w = ((list_w - 8) / glyph_w).max(8) as usize;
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
            prev_y: top_h as i64 + 4,
            prev_w: (width - list_w - 8).max(1),
            prev_h: (height - top_h - 8).max(1),
            scale,
            glyph_w,
            glyph_h,
            row_h,
        }
    }
}

pub const COLOR_BG: u32 = rgb(24, 24, 28);
pub const COLOR_TOP: u32 = rgb(36, 36, 44);
pub const COLOR_TEXT: u32 = rgb(220, 220, 220);
pub const COLOR_DIM: u32 = rgb(140, 140, 150);
pub const COLOR_SEL: u32 = rgb(60, 90, 160);
pub const COLOR_WAVE: u32 = rgb(90, 220, 120);
pub const COLOR_BORDER: u32 = rgb(70, 70, 80);

/// Draw top status lines.
pub fn draw_status(canvas: &mut Canvas, layout: &Layout, lines: [&str; 2]) {
    canvas.scale = layout.scale;
    canvas.rect_fill(0, 0, layout.width, layout.top_h, COLOR_TOP);
    canvas.hline(0, layout.width, layout.top_h, COLOR_BORDER);
    let line0 = truncate_to_pixel_width(lines[0], layout.width - 8, layout.glyph_w);
    canvas.text(4, 2, &line0, COLOR_TEXT);
    canvas.text(4, layout.glyph_h + 4, lines[1], COLOR_DIM);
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
    canvas.rect_fill(layout.list_x, layout.list_y, layout.list_w, layout.height - layout.list_y, COLOR_BG);
    canvas.vline(layout.list_w, layout.list_y, layout.height, COLOR_BORDER);
    if entries.is_empty() {
        canvas.text(layout.list_x + 4, layout.list_y + 4, "(empty)", COLOR_DIM);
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
            canvas.rect_fill(layout.list_x + 1, y - 1, layout.list_w - 2, layout.row_h, COLOR_SEL);
        }
        let kind_tag = if entry.mix_id.is_some() && entry.kind == AssetKind::Unknown {
            "?".to_string()
        } else {
            entry.kind.label().to_string()
        };
        let text = format!("{:>3} {:4} {}", idx + 1, kind_tag, entry.label);
        let text = truncate_to_width(&text, layout.list_w_rows);
        canvas.text(layout.list_x + 4, y + 1, &text, if sel { COLOR_TEXT } else { COLOR_DIM });
    }
}

fn truncate_to_width(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        let cut: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        format!("{cut}\u{2026}")
    }
}

/// Ellipsis-truncate `s` to fit `max_px` pixels at `glyph_w` pixels per
/// character (GUI-06). Strings that fit are returned unchanged; longer
/// strings end in `...` and never exceed `max_px` (when `max_px` holds
/// at least one glyph). Widths holding under four glyphs degrade to
/// that many dots.
fn truncate_to_pixel_width(s: &str, max_px: i64, glyph_w: i64) -> String {
    let max_chars = (max_px / glyph_w.max(1)).max(0) as usize;
    if max_chars >= s.chars().count() {
        return s.to_string();
    }
    if max_chars == 0 {
        return String::new();
    }
    if max_chars >= 4 {
        let cut: String = s.chars().take(max_chars - 3).collect();
        format!("{cut}...")
    } else {
        ".".repeat(max_chars)
    }
}

/// Draw the preview panel border and the content.
pub fn draw_preview(canvas: &mut Canvas, layout: &Layout, content: Option<&Content>) {
    canvas.scale = layout.scale;
    canvas.rect_fill(
        layout.prev_x - 2,
        layout.prev_y - 2,
        layout.prev_w + 4,
        layout.prev_h + 4,
        COLOR_BG,
    );
    canvas.rect_outline(layout.prev_x - 2, layout.prev_y - 2, layout.prev_w + 4, layout.prev_h + 4);
    let content = match content {
        Some(c) => c,
        None => {
            canvas.text(layout.prev_x + 8, layout.prev_y + 8, "no file loaded - drop a file on the window", COLOR_DIM);
            return;
        }
    };
    match content {
        Content::Image { image, .. } => {
            let (dw, dh) = fit_size(image.width as i64, image.height as i64, layout.prev_w, layout.prev_h);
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
        Content::Shape { shape, frame, palette, .. } => {
            let img = shape.render(*frame, palette);
            let (dw, dh) = fit_size(img.width as i64, img.height as i64, layout.prev_w, layout.prev_h);
            canvas.blit_image(
                &img.rgba,
                img.width,
                img.height,
                layout.prev_x + (layout.prev_w - dw) / 2,
                layout.prev_y + (layout.prev_h - dh) / 2,
                dw,
                dh,
            );
        }
        Content::Animation { anim, frame, palette, .. } => {
            if let Some(f) = anim.frames.get(*frame) {
                // Render just this frame: reuse render_rgba but only keep the
                // frame we need to avoid decoding all frames repeatedly.
                let frame_pal = anim
                    .frame_palette(*frame, Some(*palette))
                    .unwrap_or(*palette);
                let mut rgba = vec![0u8; (anim.width * anim.height * 4) as usize];
                for (i, &idx) in f.iter().enumerate().take(rgba.len() / 4) {
                    let o = i * 4;
                    rgba[o] = frame_pal[idx as usize * 3];
                    rgba[o + 1] = frame_pal[idx as usize * 3 + 1];
                    rgba[o + 2] = frame_pal[idx as usize * 3 + 2];
                    rgba[o + 3] = 255;
                }
                let (dw, dh) = fit_size(anim.width as i64, anim.height as i64, layout.prev_w, layout.prev_h);
                canvas.blit_image(
                    &rgba,
                    anim.width,
                    anim.height,
                    layout.prev_x + (layout.prev_w - dw) / 2,
                    layout.prev_y + (layout.prev_h - dh) / 2,
                    dw,
                    dh,
                );
            }
        }
        Content::Audio { audio, .. } => {
            canvas.text(layout.prev_x + 8, layout.prev_y + 8, "waveform:", COLOR_DIM);
            canvas.waveform(
                &audio.samples,
                audio.channels,
                layout.prev_x + 8,
                layout.prev_y + 24,
                layout.prev_w - 16,
                layout.prev_h - 32,
                COLOR_WAVE,
            );
        }
        Content::Palette { palette, .. } => {
            canvas.palette_grid(palette, layout.prev_x + 8, layout.prev_y + 8);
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
    let scale = if scale > 1.0 { scale.floor().max(1.0) } else { scale };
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
        assert!(c.pixels.iter().any(|&p| p == COLOR_TEXT));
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
        let samples: Vec<i16> = (0..1000).map(|i| (i as f32 * 0.1).sin() as i16 * 30000).collect();
        c.waveform(&samples, 1, 5, 5, 90, 50, COLOR_WAVE);
        assert!(c.pixels.iter().any(|&p| p == COLOR_WAVE));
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
        assert_eq!(scaled_metrics(1), (8, 8, 10, 20));
        assert_eq!(scaled_metrics(2), (16, 16, 18, 36));
        assert_eq!(normalize_font_scale(0), 1);
        assert_eq!(normalize_font_scale(9), 2);
        let l1 = Layout::new(1024, 640);
        let l2 = Layout::new_with_scale(1024, 640, 2);
        assert_eq!(l1.scale, 1);
        assert_eq!(l1.row_h, 10);
        assert_eq!(l1.top_h, 20);
        assert_eq!(l2.scale, 2);
        assert_eq!(l2.glyph_w, 16);
        assert_eq!(l2.row_h, 18);
        assert_eq!(l2.top_h, 36);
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
}
