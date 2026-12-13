use std::collections::HashMap;

use cosmic_text::{
    Attrs, Buffer, Color as CtColor, Family, FontSystem, Metrics, Shaping, SwashCache, Weight, Wrap,
};
use fast_image_resize::{FilterType as FirFilterType, ResizeAlg};
use image::RgbaImage;
use tiny_skia::{
    Color, FillRule, GradientStop, LinearGradient, Mask, Paint, Path, PathBuilder, Pixmap,
    PixmapPaint, Point, Rect, SpreadMode, Stroke, Transform,
};

use crate::render::QuoteBubbleStyle;
use crate::render::cards::rounded_rect_path;
use crate::render::encode::{resize_rgba, straight_rgba_to_pixmap};

use super::Rgb;
use super::text::{draw_text_buffer, measure_buffer_width};

const AVATAR_GRADIENTS: [(Rgb, Rgb); 7] = [
    ((255, 132, 94), (212, 82, 70)),
    ((254, 187, 91), (246, 129, 54)),
    ((182, 148, 249), (108, 97, 223)),
    ((154, 209, 100), (70, 186, 67)),
    ((83, 237, 214), (40, 201, 183)),
    ((114, 213, 253), (42, 158, 241)),
    ((255, 138, 174), (214, 105, 237)),
];

/// Builds a Telegram / QuotLy message bubble contour with exact cubic corner arcs and an
/// optional smooth bottom-left speech tail (`tail_size > 0.0`).
#[allow(clippy::too_many_arguments)]
pub(super) fn telegram_bubble_path(
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    r_tl: f32,
    r_tr: f32,
    r_br: f32,
    r_bl: f32,
    tail_size: f32,
) -> Option<Path> {
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    const KAPPA: f32 = 0.552_284_8;
    let max_r = (w * 0.5).min(h * 0.5);
    let tl = r_tl.clamp(0.0, max_r);
    let tr = r_tr.clamp(0.0, max_r);
    let br = r_br.clamp(0.0, max_r);
    let bl = r_bl.clamp(0.0, max_r);
    let tail = tail_size.max(0.0);

    let mut pb = PathBuilder::new();
    pb.move_to(x + tl, y);

    // Top edge & top-right corner
    pb.line_to(x + w - tr, y);
    if tr > 0.0 {
        let c = tr * KAPPA;
        pb.cubic_to(x + w - tr + c, y, x + w, y + tr - c, x + w, y + tr);
    }

    // Right edge & bottom-right corner
    pb.line_to(x + w, y + h - br);
    if br > 0.0 {
        let c = br * KAPPA;
        pb.cubic_to(
            x + w,
            y + h - br + c,
            x + w - br + c,
            y + h,
            x + w - br,
            y + h,
        );
    }

    // Bottom edge & bottom-left corner (or authentic Telegram speech tail)
    if tail > 0.0 {
        pb.line_to(x - tail, y + h);
        pb.cubic_to(x - tail * 0.4, y + h, x, y + h - bl * 0.3, x, y + h - bl);
    } else {
        pb.line_to(x + bl, y + h);
        if bl > 0.0 {
            let c = bl * KAPPA;
            pb.cubic_to(x + bl - c, y + h, x, y + h - bl + c, x, y + h - bl);
        }
    }

    // Left edge & top-left corner
    pb.line_to(x, y + tl);
    if tl > 0.0 {
        let c = tl * KAPPA;
        pb.cubic_to(x, y + tl - c, x + tl - c, y, x + tl, y);
    }

    pb.close();
    pb.finish()
}

/// Draws a left accent bar clipped cleanly inside a rounded subcard so corners match exactly.
#[allow(clippy::too_many_arguments)]
pub(super) fn fill_clipped_accent_bar(
    pixmap: &mut Pixmap,
    x: f32,
    y: f32,
    box_w: f32,
    box_h: f32,
    box_rad: f32,
    bar_w: f32,
    color: (u8, u8, u8, u8),
) {
    let Some(box_path) = rounded_rect_path(x, y, box_w, box_h, box_rad, box_rad, box_rad, box_rad)
    else {
        return;
    };
    let Some(bar_rect) = Rect::from_xywh(x, y, bar_w, box_h) else {
        return;
    };
    let Some(mut mask) = Mask::new(pixmap.width(), pixmap.height()) else {
        return;
    };
    mask.fill_path(&box_path, FillRule::Winding, true, Transform::identity());
    let mut paint = Paint::default();
    paint.set_color_rgba8(color.0, color.1, color.2, color.3);
    paint.anti_alias = true;
    pixmap.fill_rect(bar_rect, &paint, Transform::identity(), Some(&mask));
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_bubble_chrome(
    pixmap: &mut Pixmap,
    bx: f32,
    by: f32,
    bw: f32,
    bh: f32,
    r_tl: f32,
    r_tr: f32,
    r_br: f32,
    r_bl: f32,
    tail_size: f32,
    s: f32,
    style: QuoteBubbleStyle,
) {
    match style {
        QuoteBubbleStyle::Glass => {
            // Subtle drop shadow sharing the exact bubble + tail silhouette (no corner mismatch).
            if let Some(shadow_path) =
                telegram_bubble_path(bx, by + 2.0 * s, bw, bh, r_tl, r_tr, r_br, r_bl, tail_size)
            {
                let mut sp = Paint::default();
                sp.set_color_rgba8(8, 8, 18, 30);
                sp.anti_alias = true;
                pixmap.fill_path(
                    &shadow_path,
                    &sp,
                    FillRule::Winding,
                    Transform::identity(),
                    None,
                );
            }

            if let Some(bubble_path) =
                telegram_bubble_path(bx, by, bw, bh, r_tl, r_tr, r_br, r_bl, tail_size)
            {
                // Soft matte midnight-glass gradient: high readability on both light & dark themes.
                if let Some(grad) = LinearGradient::new(
                    Point::from_xy(bx, by),
                    Point::from_xy(bx + bw * 0.65, by + bh),
                    vec![
                        GradientStop::new(0.0, Color::from_rgba8(44, 40, 68, 238)),
                        GradientStop::new(0.5, Color::from_rgba8(31, 29, 50, 243)),
                        GradientStop::new(1.0, Color::from_rgba8(23, 22, 38, 247)),
                    ],
                    SpreadMode::Pad,
                    Transform::identity(),
                ) {
                    let bp = Paint {
                        shader: grad,
                        anti_alias: true,
                        ..Paint::default()
                    };
                    pixmap.fill_path(
                        &bubble_path,
                        &bp,
                        FillRule::Winding,
                        Transform::identity(),
                        None,
                    );
                }

                // Clip inner glass rim strictly to the bubble contour (QuotLy paintGlass technique)
                // so zero white anti-aliased fringe bleeds outside onto light Telegram wallpapers.
                if let Some(mut mask) = Mask::new(pixmap.width(), pixmap.height()) {
                    mask.fill_path(&bubble_path, FillRule::Winding, true, Transform::identity());
                    let lw = (1.6 * s).max(1.5);

                    // 1. Faint uniform hairline for edge separation
                    let mut hairline = Paint::default();
                    hairline.set_color_rgba8(255, 255, 255, 16);
                    hairline.anti_alias = true;
                    pixmap.stroke_path(
                        &bubble_path,
                        &hairline,
                        &Stroke {
                            width: lw,
                            ..Stroke::default()
                        },
                        Transform::identity(),
                        Some(&mask),
                    );

                    // 2. Soft matte top-left rim accent decaying fast along the corner
                    let rr = r_tl.max(r_tr).max(r_br).max(r_bl);
                    let reach = (bh * 0.45).min(rr * 1.35).max(1.0);
                    let p = 1.0 / (3.0 * bw.max(1.0));
                    let q = 1.0 / reach;
                    let k = p * p + q * q;
                    if let Some(top_lip) = LinearGradient::new(
                        Point::from_xy(bx, by),
                        Point::from_xy(bx + p / k, by + q / k),
                        vec![
                            GradientStop::new(0.0, Color::from_rgba8(255, 255, 255, 38)),
                            GradientStop::new(1.0, Color::from_rgba8(255, 255, 255, 0)),
                        ],
                        SpreadMode::Pad,
                        Transform::identity(),
                    ) {
                        let lip_paint = Paint {
                            shader: top_lip,
                            anti_alias: true,
                            ..Paint::default()
                        };
                        pixmap.stroke_path(
                            &bubble_path,
                            &lip_paint,
                            &Stroke {
                                width: (lw * 1.25).max(1.5),
                                ..Stroke::default()
                            },
                            Transform::identity(),
                            Some(&mask),
                        );
                    }

                    // 3. Subtle bottom-right counter-light
                    if let Some(bot_lip) = LinearGradient::new(
                        Point::from_xy(bx + bw, by + bh),
                        Point::from_xy(bx + bw - p / k, by + bh - q / k),
                        vec![
                            GradientStop::new(0.0, Color::from_rgba8(255, 255, 255, 12)),
                            GradientStop::new(1.0, Color::from_rgba8(255, 255, 255, 0)),
                        ],
                        SpreadMode::Pad,
                        Transform::identity(),
                    ) {
                        let lip_paint = Paint {
                            shader: bot_lip,
                            anti_alias: true,
                            ..Paint::default()
                        };
                        pixmap.stroke_path(
                            &bubble_path,
                            &lip_paint,
                            &Stroke {
                                width: lw,
                                ..Stroke::default()
                            },
                            Transform::identity(),
                            Some(&mask),
                        );
                    }
                }
            }
        }
        QuoteBubbleStyle::Classic => {
            if let Some(shadow_path) =
                telegram_bubble_path(bx, by + 2.0 * s, bw, bh, r_tl, r_tr, r_br, r_bl, 0.0)
            {
                let mut sp = Paint::default();
                sp.set_color_rgba8(0, 0, 0, 36);
                sp.anti_alias = true;
                pixmap.fill_path(
                    &shadow_path,
                    &sp,
                    FillRule::Winding,
                    Transform::identity(),
                    None,
                );
            }
            if let Some(bubble_path) =
                telegram_bubble_path(bx, by, bw, bh, r_tl, r_tr, r_br, r_bl, 0.0)
            {
                let mut bp = Paint::default();
                bp.set_color_rgba8(31, 36, 51, 252);
                bp.anti_alias = true;
                pixmap.fill_path(
                    &bubble_path,
                    &bp,
                    FillRule::Winding,
                    Transform::identity(),
                    None,
                );
                if let Some(mut mask) = Mask::new(pixmap.width(), pixmap.height()) {
                    mask.fill_path(&bubble_path, FillRule::Winding, true, Transform::identity());
                    let mut border = Paint::default();
                    border.set_color_rgba8(255, 255, 255, 16);
                    border.anti_alias = true;
                    pixmap.stroke_path(
                        &bubble_path,
                        &border,
                        &Stroke {
                            width: (1.5 * s).max(1.5),
                            ..Stroke::default()
                        },
                        Transform::identity(),
                        Some(&mask),
                    );
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_avatar(
    pixmap: &mut Pixmap,
    font_system: &mut FontSystem,
    swash_cache: &mut SwashCache,
    emoji_pixmap_cache: &mut HashMap<(usize, u32), Option<Pixmap>>,
    x: f32,
    y: f32,
    size: f32,
    sender_id: i64,
    sender_name: &str,
    avatar_rgba: Option<&RgbaImage>,
) {
    let radius = size * 0.5;
    let cx = x + radius;
    let cy = y + radius;
    let Some(circle) = PathBuilder::from_circle(cx, cy, radius) else {
        return;
    };

    if let Some(img) = avatar_rgba {
        let min_side = img.width().min(img.height()).max(1);
        let ox = (img.width() - min_side) / 2;
        let oy = (img.height() - min_side) / 2;
        let sz = size.round().max(1.0) as u32;
        if let Ok(resized) = resize_rgba(
            img,
            Some((ox, oy, min_side, min_side)),
            sz,
            sz,
            ResizeAlg::Convolution(FirFilterType::CatmullRom),
        ) {
            let local_r = (sz as f32) * 0.5;
            if let Some(av_pm) = straight_rgba_to_pixmap(&resized)
                && let Some(local_circle) = PathBuilder::from_circle(local_r, local_r, local_r)
                && let Some(mut local_pm) = Pixmap::new(sz, sz)
                && let Some(mut mask) = Mask::new(sz, sz)
            {
                mask.fill_path(
                    &local_circle,
                    FillRule::Winding,
                    true,
                    Transform::identity(),
                );
                local_pm.draw_pixmap(
                    0,
                    0,
                    av_pm.as_ref(),
                    &PixmapPaint::default(),
                    Transform::identity(),
                    Some(&mask),
                );
                pixmap.draw_pixmap(
                    x.round() as i32,
                    y.round() as i32,
                    local_pm.as_ref(),
                    &PixmapPaint::default(),
                    Transform::identity(),
                    None,
                );
                return;
            }
        }
    }

    let mixed = (sender_id as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 56;
    let idx = (mixed as usize) % AVATAR_GRADIENTS.len();
    let (top, bot) = AVATAR_GRADIENTS[idx];
    if let Some(grad) = LinearGradient::new(
        Point::from_xy(x, y),
        Point::from_xy(x, y + size),
        vec![
            GradientStop::new(0.0, Color::from_rgba8(top.0, top.1, top.2, 255)),
            GradientStop::new(1.0, Color::from_rgba8(bot.0, bot.1, bot.2, 255)),
        ],
        SpreadMode::Pad,
        Transform::identity(),
    ) {
        let paint = Paint {
            shader: grad,
            anti_alias: true,
            ..Paint::default()
        };
        pixmap.fill_path(
            &circle,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }

    let initials = extract_initials(sender_name);
    let fs = size * 0.42;
    let lh = size * 0.56;
    let mut ib = Buffer::new(font_system, Metrics::new(fs, lh));
    ib.set_wrap(Wrap::None);
    ib.set_size(Some(size), Some(lh));
    let attrs = Attrs::new()
        .family(Family::Name("Noto Sans"))
        .weight(Weight::BOLD)
        .color(CtColor::rgba(255, 255, 255, 255));
    ib.set_text(&initials, &attrs, Shaping::Advanced, None);
    ib.shape_until_scroll(font_system, false);

    let iw = measure_buffer_width(&ib);
    let ix = x + (size - iw) * 0.5;
    let iy = y + (size - lh) * 0.5;
    draw_text_buffer(
        pixmap,
        font_system,
        swash_cache,
        &ib,
        ix,
        iy,
        1.0,
        &[],
        emoji_pixmap_cache,
    );
}

fn extract_initials(name: &str) -> String {
    let mut letters = Vec::new();
    for word in name.split_whitespace() {
        if let Some(ch) = word.chars().find(|c| c.is_alphanumeric()) {
            letters.push(ch.to_uppercase().to_string());
            if letters.len() == 2 {
                break;
            }
        }
    }
    if letters.is_empty() {
        "?".to_owned()
    } else {
        letters.join("")
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn fill_rect_rgba(
    pixmap: &mut Pixmap,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    r: u8,
    g: u8,
    b: u8,
    a: u8,
) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    if let Some(rect) = tiny_skia::Rect::from_xywh(x, y, w, h) {
        let mut paint = Paint::default();
        paint.set_color_rgba8(r, g, b, a);
        pixmap.fill_rect(rect, &paint, Transform::identity(), None);
    }
}
