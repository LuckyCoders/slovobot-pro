use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use cosmic_text::{
    Attrs, Buffer, Color as CtColor, Family, FontSystem, Metrics, Shaping, SwashCache, Weight, Wrap,
};
use image::RgbaImage;
use tiny_skia::{
    Color, FillRule, FilterQuality, Paint, Path, Pixmap, PixmapPaint, PremultipliedColorU8, Stroke,
    Transform,
};
use unicode_segmentation::UnicodeSegmentation;

use crate::error::{AppError, AppResult};
use crate::features::daily_games::DailyGameKind;
use crate::render::DailyBadgeInput;
use crate::render::cards::rounded_rect_path;
use crate::render::encode::pixmap_to_straight_rgba;

use super::WorkerLease;
use super::chrome::draw_avatar;
use super::text::{
    STYLE_BOLD, attrs_from_style, build_plain_emoji_spans, draw_text_buffer, measure_buffer_width,
};

const CANVAS_SIZE: u32 = 512;

const PIDOR_TEMPLATE_WEBP: &[u8] = include_bytes!("../../../assets/daily_badges/pidor.webp");
const HUMAN_TEMPLATE_WEBP: &[u8] = include_bytes!("../../../assets/daily_badges/human.webp");
const COMBO_TEMPLATE_WEBP: &[u8] = include_bytes!("../../../assets/daily_badges/combo.webp");

static PIDOR_TEMPLATE: OnceLock<Pixmap> = OnceLock::new();
static HUMAN_TEMPLATE: OnceLock<Pixmap> = OnceLock::new();
static COMBO_TEMPLATE: OnceLock<Pixmap> = OnceLock::new();

#[derive(Debug, Clone, Copy)]
struct TemplateSpec {
    avatar_cx: f32,
    avatar_cy: f32,
    avatar_size: f32,
    /// Optional giant meme title slapped across the top (`(text, top_y, font_size, tilt_deg)`).
    top_title: Option<(&'static str, f32, f32, f32)>,
    name_y: f32,
    name_size: f32,
    meta_y: f32,
    meta_color: CtColor,
    default_stamp: &'static str,
    stamp_bg: (u8, u8, u8),
    stamp_fg: CtColor,
}

const PIDOR_SPEC: TemplateSpec = TemplateSpec {
    avatar_cx: 256.0,
    avatar_cy: 257.0,
    avatar_size: 218.0,
    top_title: Some(("ПИДОР ДНЯ", 30.0, 62.0, -3.0)),
    name_y: 382.0,
    name_size: 54.0,
    meta_y: 454.0,
    meta_color: CtColor::rgb(255, 240, 64),
    default_stamp: "146% ФАКТ",
    stamp_bg: (239, 35, 60),
    stamp_fg: CtColor::rgb(255, 255, 255),
};

const HUMAN_SPEC: TemplateSpec = TemplateSpec {
    avatar_cx: 256.0,
    avatar_cy: 272.0,
    avatar_size: 206.0,
    top_title: None,
    name_y: 368.0,
    name_size: 52.0,
    meta_y: 440.0,
    meta_color: CtColor::rgb(255, 240, 80),
    default_stamp: "АДЕКВАТ",
    stamp_bg: (5, 150, 105),
    stamp_fg: CtColor::rgb(255, 255, 255),
};

const COMBO_SPEC: TemplateSpec = TemplateSpec {
    avatar_cx: 256.0,
    avatar_cy: 258.0,
    avatar_size: 238.0,
    top_title: None,
    name_y: 382.0,
    name_size: 54.0,
    meta_y: 454.0,
    meta_color: CtColor::rgb(255, 240, 64),
    default_stamp: "2 В 1 БИНГО",
    stamp_bg: (255, 0, 110),
    stamp_fg: CtColor::rgb(255, 255, 255),
};

fn decode_template_pixmap(bytes: &'static [u8], label: &str) -> AppResult<Pixmap> {
    let img = image::load_from_memory(bytes)
        .map_err(|e| AppError::Render(format!("failed to decode {label} badge template: {e}")))?
        .to_rgba8();
    let (w, h) = img.dimensions();
    let mut pm = Pixmap::new(w, h)
        .ok_or_else(|| AppError::Render(format!("failed to allocate {label} template pixmap")))?;
    let dst = pm.pixels_mut();
    for (dst_px, src_px) in dst.iter_mut().zip(img.pixels()) {
        let [r, g, b, a] = src_px.0;
        let af = a as u16;
        let pr = ((r as u16 * af + 127) / 255) as u8;
        let pg = ((g as u16 * af + 127) / 255) as u8;
        let pb = ((b as u16 * af + 127) / 255) as u8;
        *dst_px = PremultipliedColorU8::from_rgba(pr, pg, pb, a)
            .unwrap_or(PremultipliedColorU8::TRANSPARENT);
    }
    Ok(pm)
}

fn load_template(
    kind: DailyGameKind,
    is_combo: bool,
) -> AppResult<(&'static Pixmap, TemplateSpec)> {
    if is_combo {
        let pm = match COMBO_TEMPLATE.get() {
            Some(p) => p,
            None => {
                let decoded = decode_template_pixmap(COMBO_TEMPLATE_WEBP, "combo")?;
                let _ = COMBO_TEMPLATE.set(decoded);
                COMBO_TEMPLATE.get().ok_or_else(|| {
                    AppError::Render("combo template cache init failed".to_owned())
                })?
            }
        };
        return Ok((pm, COMBO_SPEC));
    }
    match kind {
        DailyGameKind::Pidor => {
            let pm = match PIDOR_TEMPLATE.get() {
                Some(p) => p,
                None => {
                    let decoded = decode_template_pixmap(PIDOR_TEMPLATE_WEBP, "pidor")?;
                    let _ = PIDOR_TEMPLATE.set(decoded);
                    PIDOR_TEMPLATE.get().ok_or_else(|| {
                        AppError::Render("pidor template cache init failed".to_owned())
                    })?
                }
            };
            Ok((pm, PIDOR_SPEC))
        }
        DailyGameKind::Human => {
            let pm = match HUMAN_TEMPLATE.get() {
                Some(p) => p,
                None => {
                    let decoded = decode_template_pixmap(HUMAN_TEMPLATE_WEBP, "human")?;
                    let _ = HUMAN_TEMPLATE.set(decoded);
                    HUMAN_TEMPLATE.get().ok_or_else(|| {
                        AppError::Render("human template cache init failed".to_owned())
                    })?
                }
            };
            Ok((pm, HUMAN_SPEC))
        }
    }
}

fn uniform_rounded_rect(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<Path> {
    rounded_rect_path(x, y, w, h, r, r, r, r)
}

pub fn paint_daily_badge(input: &DailyBadgeInput) -> AppResult<RgbaImage> {
    let mut pixmap = Pixmap::new(CANVAS_SIZE, CANVAS_SIZE)
        .ok_or_else(|| AppError::Render("failed to allocate 512x512 badge pixmap".to_owned()))?;

    let (template, spec) = load_template(input.game_kind, input.is_combo)?;

    let mut lease = WorkerLease::acquire();
    let (font_system, swash_cache) = lease.parts_mut();
    let mut emoji_pixmap_cache: HashMap<(usize, u32), Option<Pixmap>> = HashMap::new();

    // Layer 1: Paint the winner's real Telegram avatar (or colorful monogram) underneath the
    // template's cutout aperture so props overlap it naturally.
    draw_avatar(
        &mut pixmap,
        font_system,
        swash_cache,
        &mut emoji_pixmap_cache,
        spec.avatar_cx - spec.avatar_size * 0.5,
        spec.avatar_cy - spec.avatar_size * 0.5,
        spec.avatar_size,
        input.winner_user_id,
        &input.winner_name,
        input.avatar_rgba.as_deref(),
    );

    // Layer 2: Composite the illustrated die-cut sticker artwork with true alpha transparency.
    pixmap.draw_pixmap(
        0,
        0,
        template.as_ref(),
        &PixmapPaint {
            opacity: 1.0,
            blend_mode: tiny_skia::BlendMode::SourceOver,
            quality: FilterQuality::Bilinear,
        },
        Transform::identity(),
        None,
    );

    let cx = CANVAS_SIZE as f32 * 0.5;

    // Layer 3: GIANT tilted meme title slapped right across the top (for «ПИДОР ДНЯ»).
    if let Some((title_text, title_y, title_size, tilt_deg)) = spec.top_title {
        draw_giant_tilted_title(
            &mut pixmap,
            font_system,
            swash_cache,
            title_text,
            cx,
            title_y,
            title_size,
            tilt_deg,
        );
    }

    // Layer 4: Loud crooked meme stamp slapped shamelessly across the side of the avatar!
    let (stamp_text, stamp_bg, stamp_fg) = if input.streak_len >= 2 {
        let label = match input.streak_len {
            2 => "ДУБЛЬ x2!".to_owned(),
            3 => "ХЕТ-ТРИК x3!".to_owned(),
            n => format!("СЕРИЯ x{n}!"),
        };
        (
            label,
            Color::from_rgba8(239, 35, 60, 255),
            CtColor::rgb(255, 245, 80),
        )
    } else {
        let (r, g, b) = spec.stamp_bg;
        (
            spec.default_stamp.to_owned(),
            Color::from_rgba8(r, g, b, 255),
            spec.stamp_fg,
        )
    };
    draw_crooked_meme_stamp(
        &mut pixmap,
        font_system,
        swash_cache,
        &stamp_text,
        366.0,
        318.0,
        -12.0,
        stamp_bg,
        stamp_fg,
    );

    // Layer 5: MASSIVE full-width screaming meme winner name slapped right over the lower badge!
    let clean_name = input.winner_name.trim();
    let display_name = if clean_name.is_empty() {
        "УЧАСТНИК".to_owned()
    } else {
        clean_name.to_uppercase()
    };
    draw_giant_winner_name(
        &mut pixmap,
        font_system,
        swash_cache,
        &display_name,
        cx,
        spec.name_y,
        spec.name_size,
        476.0,
        &input.twemoji_map,
        &mut emoji_pixmap_cache,
    );

    // Layer 6: Huge high-contrast win counter + date along the very bottom!
    let meta = format!("ПОБЕДА #{} · {}", input.total_wins.max(1), input.date_label);
    draw_heavy_outlined_text(
        &mut pixmap,
        font_system,
        swash_cache,
        &meta,
        cx,
        spec.meta_y,
        26.0,
        472.0,
        spec.meta_color,
        CtColor::rgb(8, 4, 16),
        4.2,
    );

    Ok(pixmap_to_straight_rgba(&pixmap))
}

#[allow(clippy::too_many_arguments)]
fn draw_giant_tilted_title(
    pixmap: &mut Pixmap,
    font_system: &mut FontSystem,
    swash_cache: &mut SwashCache,
    text: &str,
    center_x: f32,
    top_y: f32,
    font_size: f32,
    angle_deg: f32,
) {
    let Some(mut layer) = Pixmap::new(CANVAS_SIZE, 140) else {
        return;
    };
    let mut size = font_size;
    let mut width = measure_plain_width(font_system, text, size);
    while width > 466.0 && size > 28.0 {
        size -= 2.0;
        width = measure_plain_width(font_system, text, size);
    }
    let x = center_x - width * 0.5;
    let y = 24.0f32;
    let empty_assets: [Arc<RgbaImage>; 0] = [];
    let mut empty_cache: HashMap<(usize, u32), Option<Pixmap>> = HashMap::new();

    // Thick white outer sticker halo so it screams on dark Telegram backgrounds too!
    let white_buf = build_plain_buffer(font_system, text, size, CtColor::rgb(255, 255, 255));
    for (dx, dy) in ring_offsets(8.5) {
        draw_text_buffer(
            &mut layer,
            font_system,
            swash_cache,
            &white_buf,
            x + dx,
            y + dy + 2.0,
            1.0,
            &empty_assets,
            &mut empty_cache,
        );
    }

    // Thick black comic ink outline + 3D drop extrusion
    let black_buf = build_plain_buffer(font_system, text, size, CtColor::rgb(12, 4, 22));
    for (dx, dy) in ring_offsets(5.2) {
        draw_text_buffer(
            &mut layer,
            font_system,
            swash_cache,
            &black_buf,
            x + dx,
            y + dy,
            1.0,
            &empty_assets,
            &mut empty_cache,
        );
    }
    for step in 1..=5 {
        let s = step as f32 * 1.4;
        draw_text_buffer(
            &mut layer,
            font_system,
            swash_cache,
            &black_buf,
            x + s * 0.5,
            y + s,
            1.0,
            &empty_assets,
            &mut empty_cache,
        );
    }

    // Acid-yellow screaming meme fill
    let fill_buf = build_plain_buffer(font_system, text, size, CtColor::rgb(255, 240, 48));
    draw_text_buffer(
        &mut layer,
        font_system,
        swash_cache,
        &fill_buf,
        x,
        y,
        1.0,
        &empty_assets,
        &mut empty_cache,
    );

    let transform = Transform::from_translate(0.0, top_y - 20.0).post_rotate_at(
        angle_deg,
        center_x,
        top_y + 34.0,
    );
    pixmap.draw_pixmap(
        0,
        0,
        layer.as_ref(),
        &PixmapPaint {
            opacity: 1.0,
            blend_mode: tiny_skia::BlendMode::SourceOver,
            quality: FilterQuality::Bilinear,
        },
        transform,
        None,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_crooked_meme_stamp(
    pixmap: &mut Pixmap,
    font_system: &mut FontSystem,
    swash_cache: &mut SwashCache,
    text: &str,
    center_x: f32,
    center_y: f32,
    angle_deg: f32,
    bg_color: Color,
    fg_color: CtColor,
) {
    let font_size = 24.0f32;
    let text_w = measure_plain_width(font_system, text, font_size);
    let pad_x = 18.0f32;
    let box_w = (text_w + pad_x * 2.0).min(240.0);
    let box_h = 40.0f32;

    let layer_w = (box_w + 24.0).ceil() as u32;
    let layer_h = (box_h + 24.0).ceil() as u32;
    let Some(mut layer) = Pixmap::new(layer_w, layer_h) else {
        return;
    };

    let bx = 12.0f32;
    let by = 12.0f32;

    // White sticker rim
    if let Some(outer) = uniform_rounded_rect(bx - 4.0, by - 4.0, box_w + 8.0, box_h + 8.0, 12.0) {
        let mut p = Paint {
            anti_alias: true,
            ..Paint::default()
        };
        p.set_color(Color::WHITE);
        layer.fill_path(&outer, &p, FillRule::Winding, Transform::identity(), None);
    }

    // Bold fill + chunky black comic border
    if let Some(rect) = uniform_rounded_rect(bx, by, box_w, box_h, 9.0) {
        let mut fill = Paint {
            anti_alias: true,
            ..Paint::default()
        };
        fill.set_color(bg_color);
        layer.fill_path(&rect, &fill, FillRule::Winding, Transform::identity(), None);

        let mut stroke_p = Paint {
            anti_alias: true,
            ..Paint::default()
        };
        stroke_p.set_color(Color::from_rgba8(14, 8, 22, 255));
        let stroke = Stroke {
            width: 3.8,
            ..Stroke::default()
        };
        layer.stroke_path(&rect, &stroke_p, &stroke, Transform::identity(), None);
    }

    let empty_assets: [Arc<RgbaImage>; 0] = [];
    let mut empty_cache: HashMap<(usize, u32), Option<Pixmap>> = HashMap::new();
    let tx = bx + (box_w - text_w) * 0.5;
    let ty = by + 6.0;
    let shadow_buf = build_plain_buffer(font_system, text, font_size, CtColor::rgb(14, 6, 20));
    for (dx, dy) in [(-1.8, 0.0), (1.8, 0.0), (0.0, -1.8), (0.0, 2.0)] {
        draw_text_buffer(
            &mut layer,
            font_system,
            swash_cache,
            &shadow_buf,
            tx + dx,
            ty + dy,
            1.0,
            &empty_assets,
            &mut empty_cache,
        );
    }
    let fg_buf = build_plain_buffer(font_system, text, font_size, fg_color);
    draw_text_buffer(
        &mut layer,
        font_system,
        swash_cache,
        &fg_buf,
        tx,
        ty,
        1.0,
        &empty_assets,
        &mut empty_cache,
    );

    let ox = center_x - layer_w as f32 * 0.5;
    let oy = center_y - layer_h as f32 * 0.5;
    let transform = Transform::from_translate(ox, oy).post_rotate_at(angle_deg, center_x, center_y);
    pixmap.draw_pixmap(
        0,
        0,
        layer.as_ref(),
        &PixmapPaint {
            opacity: 1.0,
            blend_mode: tiny_skia::BlendMode::SourceOver,
            quality: FilterQuality::Bilinear,
        },
        transform,
        None,
    );
}

fn ring_offsets(r: f32) -> [(f32, f32); 12] {
    let d = r * 0.866;
    let h = r * 0.5;
    [
        (r, 0.0),
        (-r, 0.0),
        (0.0, r),
        (0.0, -r),
        (d, h),
        (d, -h),
        (-d, h),
        (-d, -h),
        (h, d),
        (h, -d),
        (-h, d),
        (-h, -d),
    ]
}

#[allow(clippy::too_many_arguments)]
fn draw_heavy_outlined_text(
    pixmap: &mut Pixmap,
    font_system: &mut FontSystem,
    swash_cache: &mut SwashCache,
    text: &str,
    center_x: f32,
    top_y: f32,
    font_size: f32,
    max_width: f32,
    fill_color: CtColor,
    outline_color: CtColor,
    outline_px: f32,
) {
    let mut size = font_size;
    let mut width = measure_plain_width(font_system, text, size);
    while width > max_width && size > 18.0 {
        size -= 1.5;
        width = measure_plain_width(font_system, text, size);
    }
    let x = center_x - width * 0.5;
    let empty_assets: [Arc<RgbaImage>; 0] = [];
    let mut empty_cache: HashMap<(usize, u32), Option<Pixmap>> = HashMap::new();

    // Crisp white outer sticker rim so bottom text pops on dark Telegram themes too!
    let white_buf = build_plain_buffer(font_system, text, size, CtColor::rgb(255, 255, 255));
    for (dx, dy) in ring_offsets(outline_px + 2.4) {
        draw_text_buffer(
            pixmap,
            font_system,
            swash_cache,
            &white_buf,
            x + dx,
            top_y + dy,
            1.0,
            &empty_assets,
            &mut empty_cache,
        );
    }

    let outline_buf = build_plain_buffer(font_system, text, size, outline_color);
    for (dx, dy) in ring_offsets(outline_px) {
        draw_text_buffer(
            pixmap,
            font_system,
            swash_cache,
            &outline_buf,
            x + dx,
            top_y + dy,
            1.0,
            &empty_assets,
            &mut empty_cache,
        );
    }
    draw_text_buffer(
        pixmap,
        font_system,
        swash_cache,
        &outline_buf,
        x,
        top_y + outline_px * 1.4,
        1.0,
        &empty_assets,
        &mut empty_cache,
    );

    let fill_buf = build_plain_buffer(font_system, text, size, fill_color);
    draw_text_buffer(
        pixmap,
        font_system,
        swash_cache,
        &fill_buf,
        x,
        top_y,
        1.0,
        &empty_assets,
        &mut empty_cache,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_giant_winner_name(
    pixmap: &mut Pixmap,
    font_system: &mut FontSystem,
    swash_cache: &mut SwashCache,
    raw_name: &str,
    center_x: f32,
    top_y: f32,
    initial_size: f32,
    max_width: f32,
    twemoji_map: &HashMap<String, Arc<RgbaImage>>,
    emoji_pixmap_cache: &mut HashMap<(usize, u32), Option<Pixmap>>,
) {
    let mut size = initial_size;
    let mut truncated = truncate_graphemes(raw_name, 16);
    let mut width = measure_emoji_text_width(font_system, &truncated, size, twemoji_map);

    while width > max_width && size > 34.0 {
        size -= 2.0;
        width = measure_emoji_text_width(font_system, &truncated, size, twemoji_map);
    }
    let mut max_graphemes = truncated.graphemes(true).count();
    while width > max_width && max_graphemes > 6 {
        max_graphemes -= 1;
        truncated = truncate_graphemes(raw_name, max_graphemes);
        width = measure_emoji_text_width(font_system, &truncated, size, twemoji_map);
    }

    let y_adj = top_y + (initial_size - size) * 0.4;
    let x = center_x - width * 0.5;

    // Thick outer white sticker halo + chunky black comic outline = 100% classic meme legibility!
    let (white_buf, white_assets) = build_emoji_buffer(
        font_system,
        &truncated,
        size,
        CtColor::rgb(255, 255, 255),
        twemoji_map,
    );
    for (dx, dy) in ring_offsets(7.2) {
        draw_text_buffer(
            pixmap,
            font_system,
            swash_cache,
            &white_buf,
            x + dx,
            y_adj + dy,
            1.0,
            &white_assets,
            emoji_pixmap_cache,
        );
    }

    let (outline_buf, outline_assets) = build_emoji_buffer(
        font_system,
        &truncated,
        size,
        CtColor::rgb(10, 4, 20),
        twemoji_map,
    );
    for (dx, dy) in ring_offsets(4.8) {
        draw_text_buffer(
            pixmap,
            font_system,
            swash_cache,
            &outline_buf,
            x + dx,
            y_adj + dy,
            1.0,
            &outline_assets,
            emoji_pixmap_cache,
        );
    }
    draw_text_buffer(
        pixmap,
        font_system,
        swash_cache,
        &outline_buf,
        x + 2.0,
        y_adj + 6.5,
        1.0,
        &outline_assets,
        emoji_pixmap_cache,
    );

    let (fg_buf, fg_assets) = build_emoji_buffer(
        font_system,
        &truncated,
        size,
        CtColor::rgb(255, 255, 255),
        twemoji_map,
    );
    draw_text_buffer(
        pixmap,
        font_system,
        swash_cache,
        &fg_buf,
        x,
        y_adj,
        1.0,
        &fg_assets,
        emoji_pixmap_cache,
    );
}

fn build_plain_buffer(
    font_system: &mut FontSystem,
    text: &str,
    font_size: f32,
    color: CtColor,
) -> Buffer {
    let mut buffer = Buffer::new(font_system, Metrics::new(font_size, font_size * 1.15));
    buffer.set_wrap(Wrap::None);
    buffer.set_size(Some(500.0), Some(font_size * 1.5));
    let attrs = Attrs::new()
        .family(Family::SansSerif)
        .weight(Weight::BLACK)
        .color(color);
    buffer.set_text(text, &attrs, Shaping::Advanced, None);
    buffer.shape_until_scroll(font_system, false);
    buffer
}

fn measure_plain_width(font_system: &mut FontSystem, text: &str, font_size: f32) -> f32 {
    let buf = build_plain_buffer(font_system, text, font_size, CtColor::rgb(255, 255, 255));
    measure_buffer_width(&buf)
}

fn build_emoji_buffer(
    font_system: &mut FontSystem,
    text: &str,
    font_size: f32,
    color: CtColor,
    twemoji_map: &HashMap<String, Arc<RgbaImage>>,
) -> (Buffer, Vec<Arc<RgbaImage>>) {
    let mut buffer = Buffer::new(font_system, Metrics::new(font_size, font_size * 1.15));
    buffer.set_wrap(Wrap::None);
    buffer.set_size(Some(500.0), Some(font_size * 1.5));
    let mut inline_assets: Vec<Arc<RgbaImage>> = Vec::new();
    let spans = build_plain_emoji_spans(text, STYLE_BOLD, color, twemoji_map, &mut inline_assets);
    let owned: Vec<(String, Attrs<'static>)> = spans
        .into_iter()
        .map(|(txt, style, col, asset_idx)| {
            let attrs = attrs_from_style(style, col, asset_idx);
            (txt, attrs)
        })
        .collect();
    let rich: Vec<(&str, Attrs<'_>)> = owned.iter().map(|(t, a)| (t.as_str(), a.clone())).collect();
    let default_attrs = Attrs::new()
        .family(Family::SansSerif)
        .weight(Weight::BLACK)
        .color(color);
    buffer.set_rich_text(rich, &default_attrs, Shaping::Advanced, None);
    buffer.shape_until_scroll(font_system, false);
    (buffer, inline_assets)
}

fn measure_emoji_text_width(
    font_system: &mut FontSystem,
    text: &str,
    font_size: f32,
    twemoji_map: &HashMap<String, Arc<RgbaImage>>,
) -> f32 {
    let (buf, _) = build_emoji_buffer(
        font_system,
        text,
        font_size,
        CtColor::rgb(255, 255, 255),
        twemoji_map,
    );
    measure_buffer_width(&buf)
}

fn truncate_graphemes(text: &str, max_graphemes: usize) -> String {
    let count = text.graphemes(true).count();
    if count <= max_graphemes {
        return text.to_owned();
    }
    let take = max_graphemes.saturating_sub(1);
    let mut out: String = text.graphemes(true).take(take).collect();
    out.push('…');
    out
}
