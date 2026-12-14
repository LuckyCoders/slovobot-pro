//! Compact dark-glass personal statistics PNG card for `/me` (`[🖼 Карточка]`).

use std::collections::HashMap;

use cosmic_text::{Color as CtColor, Weight};
use image::RgbaImage;
use tiny_skia::{Color, FillRule, Paint, Pixmap, Stroke, Transform};

use crate::error::{AppError, AppResult};
use crate::render::cards::{paint_backdrop, rounded_rect_path};
use crate::render::encode::pixmap_to_straight_rgba;
use crate::render::{QuoteBackdrop, StatCardInput};

use super::WorkerLease;
use super::chrome::draw_avatar;
use super::text::{
    draw_text_buffer, make_plain_buffer, measure_buffer_width, truncate_single_line,
};

const CARD_W: u32 = 900;
const CARD_H: u32 = 520;

pub fn paint_stat_card(input: &StatCardInput) -> AppResult<RgbaImage> {
    let mut pixmap = Pixmap::new(CARD_W, CARD_H)
        .ok_or_else(|| AppError::Render("failed to allocate stat card pixmap".to_owned()))?;

    paint_backdrop(&mut pixmap, QuoteBackdrop::Aurora);

    // Outer translucent glass panel
    let card_x = 34.0;
    let card_y = 32.0;
    let card_w = CARD_W as f32 - card_x * 2.0;
    let card_h = CARD_H as f32 - card_y * 2.0;
    draw_glass_box(&mut pixmap, card_x, card_y, card_w, card_h, 28.0, 215, 42);

    let mut lease = WorkerLease::acquire();
    let (font_system, swash_cache) = lease.parts_mut();
    let mut emoji_cache = HashMap::new();

    // Header: avatar + display name + scope subtitle
    let avatar_size = 76.0;
    let header_x = card_x + 30.0;
    let header_y = card_y + 28.0;
    draw_avatar(
        &mut pixmap,
        font_system,
        swash_cache,
        &mut emoji_cache,
        header_x,
        header_y,
        avatar_size,
        input.user_id,
        &input.display_name,
        input.avatar_rgba.as_deref(),
    );

    let text_x = header_x + avatar_size + 22.0;
    let text_max_w = card_x + card_w - 30.0 - text_x;
    let display_name = truncate_single_line(&input.display_name, 34);
    let name_buf = make_plain_buffer(
        font_system,
        &display_name,
        30.0,
        36.0,
        text_max_w,
        Weight::BOLD,
        CtColor::rgba(255, 255, 255, 255),
        false,
    );
    draw_text_buffer(
        &mut pixmap,
        font_system,
        swash_cache,
        &name_buf,
        text_x,
        header_y + 6.0,
        1.0,
        &[],
        &mut emoji_cache,
    );

    let subtitle = truncate_single_line(&input.subtitle, 54);
    let sub_buf = make_plain_buffer(
        font_system,
        &subtitle,
        17.0,
        22.0,
        text_max_w,
        Weight::NORMAL,
        CtColor::rgba(190, 206, 232, 230),
        false,
    );
    draw_text_buffer(
        &mut pixmap,
        font_system,
        swash_cache,
        &sub_buf,
        text_x,
        header_y + 46.0,
        1.0,
        &[],
        &mut emoji_cache,
    );

    // 4 KPI glass tiles in a 2x2 grid
    let grid_x = card_x + 30.0;
    let grid_y = header_y + avatar_size + 26.0;
    let gap = 16.0;
    let tile_w = (card_w - 60.0 - gap) * 0.5;
    let tile_h = 98.0;

    let tiles = [
        (
            &input.metric_1_label,
            &input.metric_1_value,
            (120, 200, 255),
        ),
        (
            &input.metric_2_label,
            &input.metric_2_value,
            (186, 152, 255),
        ),
        (
            &input.metric_3_label,
            &input.metric_3_value,
            (112, 232, 178),
        ),
        (
            &input.metric_4_label,
            &input.metric_4_value,
            (255, 198, 112),
        ),
    ];

    for (idx, (label, value, accent)) in tiles.iter().enumerate() {
        let col = (idx % 2) as f32;
        let row = (idx / 2) as f32;
        let tx = grid_x + col * (tile_w + gap);
        let ty = grid_y + row * (tile_h + gap);
        draw_glass_box(&mut pixmap, tx, ty, tile_w, tile_h, 18.0, 145, 28);

        let label_buf = make_plain_buffer(
            font_system,
            &truncate_single_line(label, 28),
            15.0,
            20.0,
            tile_w - 32.0,
            Weight::MEDIUM,
            CtColor::rgba(176, 194, 222, 230),
            false,
        );
        draw_text_buffer(
            &mut pixmap,
            font_system,
            swash_cache,
            &label_buf,
            tx + 18.0,
            ty + 16.0,
            1.0,
            &[],
            &mut emoji_cache,
        );

        let val_buf = make_plain_buffer(
            font_system,
            &truncate_single_line(value, 26),
            26.0,
            32.0,
            tile_w - 32.0,
            Weight::BOLD,
            CtColor::rgba(accent.0, accent.1, accent.2, 255),
            false,
        );
        draw_text_buffer(
            &mut pixmap,
            font_system,
            swash_cache,
            &val_buf,
            tx + 18.0,
            ty + 46.0,
            1.0,
            &[],
            &mut emoji_cache,
        );
    }

    // Bottom section: Top words pills + subtle footer brand
    let pills_y = grid_y + tile_h * 2.0 + gap + 22.0;
    let mut cursor_x = grid_x;
    let max_pills_x = card_x + card_w - 140.0;

    if !input.top_words.is_empty() {
        let cap_buf = make_plain_buffer(
            font_system,
            "Частые слова:",
            15.0,
            20.0,
            140.0,
            Weight::MEDIUM,
            CtColor::rgba(176, 194, 222, 220),
            false,
        );
        draw_text_buffer(
            &mut pixmap,
            font_system,
            swash_cache,
            &cap_buf,
            cursor_x,
            pills_y + 7.0,
            1.0,
            &[],
            &mut emoji_cache,
        );
        cursor_x += measure_buffer_width(&cap_buf) + 12.0;

        for word in input.top_words.iter().take(5) {
            let text = truncate_single_line(word, 18);
            let wbuf = make_plain_buffer(
                font_system,
                &text,
                15.0,
                20.0,
                220.0,
                Weight::MEDIUM,
                CtColor::rgba(238, 244, 255, 255),
                false,
            );
            let pill_w = measure_buffer_width(&wbuf) + 22.0;
            if cursor_x + pill_w > max_pills_x {
                break;
            }
            draw_glass_box(&mut pixmap, cursor_x, pills_y, pill_w, 32.0, 16.0, 120, 38);
            draw_text_buffer(
                &mut pixmap,
                font_system,
                swash_cache,
                &wbuf,
                cursor_x + 11.0,
                pills_y + 6.0,
                1.0,
                &[],
                &mut emoji_cache,
            );
            cursor_x += pill_w + 8.0;
        }
    }

    let brand_buf = make_plain_buffer(
        font_system,
        "СловоБот",
        16.0,
        20.0,
        120.0,
        Weight::BOLD,
        CtColor::rgba(205, 218, 240, 185),
        false,
    );
    let brand_w = measure_buffer_width(&brand_buf);
    draw_text_buffer(
        &mut pixmap,
        font_system,
        swash_cache,
        &brand_buf,
        card_x + card_w - 30.0 - brand_w,
        pills_y + 7.0,
        1.0,
        &[],
        &mut emoji_cache,
    );

    Ok(pixmap_to_straight_rgba(&pixmap))
}

#[allow(clippy::too_many_arguments)]
fn draw_glass_box(
    pixmap: &mut Pixmap,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radius: f32,
    fill_alpha: u8,
    stroke_alpha: u8,
) {
    let Some(path) = rounded_rect_path(x, y, w, h, radius, radius, radius, radius) else {
        return;
    };
    let mut fill = Paint {
        anti_alias: true,
        ..Paint::default()
    };
    fill.set_color(Color::from_rgba8(14, 20, 34, fill_alpha));
    pixmap.fill_path(&path, &fill, FillRule::Winding, Transform::identity(), None);

    let mut border = Paint {
        anti_alias: true,
        ..Paint::default()
    };
    border.set_color(Color::from_rgba8(255, 255, 255, stroke_alpha));
    let stroke = Stroke {
        width: 1.2,
        ..Stroke::default()
    };
    pixmap.stroke_path(&path, &border, &stroke, Transform::identity(), None);
}
