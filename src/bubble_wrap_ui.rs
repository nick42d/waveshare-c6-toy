use crate::config_consts::{
    BACKGROUND_COLOUR, BATTERY_BOLT_COLOUR, BATTERY_LOW_COLOUR, BATTERY_OK_COLOUR,
    BUBBLE_CORE_COLOUR, BUBBLE_FILL_COLOUR, BUBBLE_HIGHLIGHT_COLOUR, BUBBLE_POPPED_FILL_COLOUR,
    BUBBLE_POPPED_RIM_COLOUR, BUBBLE_POPPING_FLASH_COLOUR, BUBBLE_POPPING_RING_COLOUR,
    BUBBLE_POPPING_SPARK_COLOUR, BUBBLE_RIM_COLOUR, BUBBLE_SHADOW_COLOUR, CELEBRATION_TEXT_COLOUR,
    CONFETTI_COLOURS, DISPLAY_H, DISPLAY_W, FULL_BUBBLE_DIAMETER, FULL_CELL_SIZE, FULL_GRID_COLS,
    FULL_ROW_STEP, HEADER_ACCENT_COLOUR, HEADER_BG_COLOUR, HEADER_H, HEADER_TEXT_COLOUR,
    MAX_BUBBLES, SHEET_BG_COLOUR, SPEAKER_OFF_COLOUR, SPEAKER_ON_COLOUR,
};
use crate::hardware_controllers::BatteryInfo;
use core::fmt::Write;
use embedded_graphics::{
    mono_font::{MonoTextStyle, ascii::FONT_10X20},
    pixelcolor::Rgb565,
    prelude::*,
    primitives::{
        Arc, Circle, Ellipse, Line, PrimitiveStyle, PrimitiveStyleBuilder, Rectangle,
        RoundedRectangle, Triangle,
    },
    text::{Alignment, Text},
};

#[derive(Copy, Clone, PartialEq, Eq, Debug, defmt::Format)]
pub enum BubbleVisual {
    Unpopped,
    Popping(u8),
    Popped,
    Inflating(u8),
}

#[derive(Copy, Clone, PartialEq, Eq, Debug, defmt::Format)]
pub struct CropOffset {
    pub x: i32,
    pub y: i32,
}

#[derive(Clone, PartialEq, Eq, defmt::Format)]
pub enum DisplayState {
    Playing {
        bubbles: [BubbleVisual; MAX_BUBBLES],
        popped_count: u8,
        playable_count: u8,
        sheets_popped: u32,
        sound_enabled: bool,
        battery: Option<BatteryInfo>,
        tilt_x: i8,
        tilt_y: i8,
        crop: CropOffset,
        sheet_gen: u32,
    },
    AllPopped {
        sheets_popped: u32,
        total_popped: u32,
        last_clear_ms: Option<u32>,
        best_clear_ms: Option<u32>,
        is_new_best: bool,
    },
}

pub const fn header_rect() -> Rectangle {
    Rectangle::new(Point::zero(), Size::new(DISPLAY_W as u32, HEADER_H))
}

pub const fn playfield_rect() -> Rectangle {
    Rectangle::new(
        Point::new(0, HEADER_H as i32),
        Size::new(DISPLAY_W as u32, DISPLAY_H as u32 - HEADER_H),
    )
}

pub const fn bubble_center(crop: CropOffset, index: usize) -> Point {
    let row = (index / FULL_GRID_COLS) as i32;
    let col = (index % FULL_GRID_COLS) as i32;
    let stagger_x = if row % 2 == 1 { FULL_CELL_SIZE / 2 } else { 0 };
    let cx = crop.x - FULL_CELL_SIZE + col * FULL_CELL_SIZE + stagger_x + FULL_CELL_SIZE / 2;
    let cy = HEADER_H as i32 + crop.y - FULL_ROW_STEP + row * FULL_ROW_STEP + FULL_ROW_STEP / 2;
    Point::new(cx, cy)
}

pub const fn bubble_cell_rect(crop: CropOffset, index: usize) -> Rectangle {
    Rectangle::with_center(
        bubble_center(crop, index),
        Size::new(FULL_CELL_SIZE as u32, FULL_CELL_SIZE as u32),
    )
}

pub const fn is_bubble_playable(crop: CropOffset, index: usize) -> bool {
    let c = bubble_center(crop, index);
    c.x >= 4
        && c.x <= DISPLAY_W as i32 - 4
        && c.y >= HEADER_H as i32 + 4
        && c.y <= DISPLAY_H as i32 - 4
}

pub fn hit_test_bubble(crop: CropOffset, x: u16, y: u16) -> Option<usize> {
    let x = x as i32;
    let y = y as i32;
    if y < HEADER_H as i32 {
        return None;
    }
    let hit_radius = (FULL_BUBBLE_DIAMETER as i32 / 2) + 4;
    let max_dist_sq = hit_radius * hit_radius;
    let mut best: Option<(usize, i32)> = None;
    for i in 0..MAX_BUBBLES {
        if !is_bubble_playable(crop, i) {
            continue;
        }
        let c = bubble_center(crop, i);
        let dx = x - c.x;
        let dy = y - c.y;
        let dist_sq = dx * dx + dy * dy;
        if dist_sq <= max_dist_sq && best.is_none_or(|(_, best_d)| dist_sq < best_d) {
            best = Some((i, dist_sq));
        }
    }
    best.map(|(i, _)| i)
}

fn rects_overlap(a: Rectangle, b: Rectangle) -> bool {
    let clipped = a.intersection(&b);
    clipped.size.width > 0 && clipped.size.height > 0
}

pub fn draw<D>(state: &DisplayState, clip: Rectangle, display: &mut D)
where
    D: DrawTarget<Color = Rgb565>,
    D::Error: core::fmt::Debug,
{
    match state {
        DisplayState::Playing {
            bubbles,
            popped_count,
            playable_count,
            sheets_popped,
            sound_enabled,
            battery,
            tilt_x,
            tilt_y,
            crop,
            sheet_gen,
        } => {
            if rects_overlap(header_rect(), clip) {
                draw_header(
                    *popped_count,
                    *playable_count,
                    *sheets_popped,
                    *sound_enabled,
                    *battery,
                    display,
                );
            }
            let pf_clip = clip.intersection(&playfield_rect());
            if pf_clip.size.width > 0 && pf_clip.size.height > 0 {
                draw_playfield(
                    *crop,
                    bubbles,
                    *sheet_gen,
                    *tilt_x,
                    *tilt_y,
                    pf_clip,
                    display,
                );
            }
        }
        DisplayState::AllPopped {
            sheets_popped,
            total_popped,
            last_clear_ms,
            best_clear_ms,
            is_new_best,
        } => {
            draw_all_popped_screen(
                *sheets_popped,
                *total_popped,
                *last_clear_ms,
                *best_clear_ms,
                *is_new_best,
                display,
            );
        }
    }
}

pub fn draw_header<D>(
    popped_count: u8,
    playable_count: u8,
    sheets_popped: u32,
    sound_enabled: bool,
    battery: Option<BatteryInfo>,
    display: &mut D,
) where
    D: DrawTarget<Color = Rgb565>,
    D::Error: core::fmt::Debug,
{
    header_rect()
        .into_styled(PrimitiveStyle::with_fill(HEADER_BG_COLOUR))
        .draw(display)
        .unwrap();

    let title_style = MonoTextStyle::new(&FONT_10X20, HEADER_TEXT_COLOUR);
    let sub_style = MonoTextStyle::new(&FONT_10X20, HEADER_ACCENT_COLOUR);

    let mut count_str = heapless::String::<20>::new();
    core::write!(&mut count_str, "Popped: {}/{}", popped_count, playable_count).unwrap();
    Text::new(&count_str, Point::new(28, 30), title_style)
        .draw(display)
        .unwrap();

    let mut sheets_str = heapless::String::<20>::new();
    core::write!(&mut sheets_str, "Sheets: {}", sheets_popped).unwrap();
    Text::new(&sheets_str, Point::new(28, 52), sub_style)
        .draw(display)
        .unwrap();
    draw_battery_icon(battery, display);
    draw_speaker_icon(sound_enabled, display);
}

fn draw_battery_icon<D>(battery: Option<BatteryInfo>, display: &mut D)
where
    D: DrawTarget<Color = Rgb565>,
    D::Error: core::fmt::Debug,
{
    let Some(info) = battery else {
        return;
    };

    let bx = 332;
    let by = 25;
    let bw = 36u32;
    let bh = 18u32;

    Rectangle::new(Point::new(bx, by), Size::new(bw, bh))
        .into_styled(PrimitiveStyle::with_stroke(HEADER_TEXT_COLOUR, 1))
        .draw(display)
        .unwrap();
    Rectangle::new(Point::new(bx + bw as i32, by + 5), Size::new(3, 8))
        .into_styled(PrimitiveStyle::with_fill(HEADER_TEXT_COLOUR))
        .draw(display)
        .unwrap();

    let mut label = heapless::String::<6>::new();
    let label_colour = if info.present {
        let fill_colour = if info.percent <= 20 {
            BATTERY_LOW_COLOUR
        } else {
            BATTERY_OK_COLOUR
        };
        let max_fill = bw - 4;
        let fill_w = (max_fill * info.percent as u32 / 100)
            .max(if info.percent > 0 { 2 } else { 0 });
        if fill_w > 0 {
            Rectangle::new(Point::new(bx + 2, by + 2), Size::new(fill_w, bh - 4))
                .into_styled(PrimitiveStyle::with_fill(fill_colour))
                .draw(display)
                .unwrap();
        }
        core::write!(&mut label, "{}%", info.percent).unwrap();
        HEADER_TEXT_COLOUR
    } else {
        label.push_str("USB").unwrap();
        HEADER_ACCENT_COLOUR
    };

    Text::with_alignment(
        &label,
        Point::new(bx - 8, by + 15),
        MonoTextStyle::new(&FONT_10X20, label_colour),
        Alignment::Right,
    )
    .draw(display)
    .unwrap();

    if info.charging {
        draw_charging_bolt(bx + bw as i32 + 7, by - 1, display);
    }
}

fn draw_charging_bolt<D>(lx: i32, ly: i32, display: &mut D)
where
    D: DrawTarget<Color = Rgb565>,
    D::Error: core::fmt::Debug,
{
    Triangle::new(
        Point::new(lx + 5, ly),
        Point::new(lx, ly + 10),
        Point::new(lx + 6, ly + 10),
    )
    .into_styled(PrimitiveStyle::with_fill(BATTERY_BOLT_COLOUR))
    .draw(display)
    .unwrap();
    Triangle::new(
        Point::new(lx + 4, ly + 8),
        Point::new(lx + 10, ly + 8),
        Point::new(lx + 4, ly + 19),
    )
    .into_styled(PrimitiveStyle::with_fill(BATTERY_BOLT_COLOUR))
    .draw(display)
    .unwrap();
}

fn draw_speaker_icon<D>(sound_enabled: bool, display: &mut D)
where
    D: DrawTarget<Color = Rgb565>,
    D::Error: core::fmt::Debug,
{
    let colour = if sound_enabled {
        SPEAKER_ON_COLOUR
    } else {
        SPEAKER_OFF_COLOUR
    };
    let x = 414;
    let y = 26;
    Rectangle::new(Point::new(x, y + 6), Size::new(7, 10))
        .into_styled(PrimitiveStyle::with_fill(colour))
        .draw(display)
        .unwrap();
    Triangle::new(
        Point::new(x + 7, y + 6),
        Point::new(x + 15, y),
        Point::new(x + 15, y + 22),
    )
    .into_styled(PrimitiveStyle::with_fill(colour))
    .draw(display)
    .unwrap();
    Triangle::new(
        Point::new(x + 7, y + 6),
        Point::new(x + 7, y + 16),
        Point::new(x + 15, y + 22),
    )
    .into_styled(PrimitiveStyle::with_fill(colour))
    .draw(display)
    .unwrap();

    draw_speaker_waves(x, y, sound_enabled, colour, display);
}

fn draw_speaker_waves<D>(x: i32, y: i32, sound_enabled: bool, colour: Rgb565, display: &mut D)
where
    D: DrawTarget<Color = Rgb565>,
    D::Error: core::fmt::Debug,
{
    let stroke = PrimitiveStyle::with_stroke(colour, 2);
    if sound_enabled {
        Arc::with_center(Point::new(x + 16, y + 11), 12, -55.0.deg(), 110.0.deg())
            .into_styled(stroke)
            .draw(display)
            .unwrap();
        Arc::with_center(Point::new(x + 16, y + 11), 20, -55.0.deg(), 110.0.deg())
            .into_styled(stroke)
            .draw(display)
            .unwrap();
    } else {
        Line::new(Point::new(x + 19, y + 5), Point::new(x + 29, y + 17))
            .into_styled(stroke)
            .draw(display)
            .unwrap();
        Line::new(Point::new(x + 29, y + 5), Point::new(x + 19, y + 17))
            .into_styled(stroke)
            .draw(display)
            .unwrap();
    }
}

pub fn draw_playfield<D>(
    crop: CropOffset,
    bubbles: &[BubbleVisual; MAX_BUBBLES],
    sheet_gen: u32,
    tilt_x: i8,
    tilt_y: i8,
    clip: Rectangle,
    display: &mut D,
) where
    D: DrawTarget<Color = Rgb565>,
    D::Error: core::fmt::Debug,
{
    let pf_clip = clip.intersection(&playfield_rect());
    if pf_clip.size.width == 0 || pf_clip.size.height == 0 {
        return;
    }
    pf_clip
        .into_styled(PrimitiveStyle::with_fill(SHEET_BG_COLOUR))
        .draw(display)
        .unwrap();
    for (i, visual) in bubbles.iter().enumerate() {
        if rects_overlap(bubble_cell_rect(crop, i), pf_clip) {
            draw_bubble_at(
                bubble_center(crop, i),
                crinkle_seed(sheet_gen, i),
                *visual,
                tilt_x,
                tilt_y,
                display,
            );
        }
    }
}

fn crinkle_seed(sheet_gen: u32, index: usize) -> u32 {
    let mut s = sheet_gen ^ (index as u32).wrapping_mul(0x9E37_79B9);
    s ^= s << 13;
    s ^= s >> 17;
    s ^ (s << 5)
}

fn draw_bubble_at<D>(
    center: Point,
    seed: u32,
    visual: BubbleVisual,
    tilt_x: i8,
    tilt_y: i8,
    display: &mut D,
) where
    D: DrawTarget<Color = Rgb565>,
    D::Error: core::fmt::Debug,
{
    match visual {
        BubbleVisual::Unpopped => draw_bubble_unpopped(center, seed, tilt_x, tilt_y, display),
        BubbleVisual::Popping(step) => draw_bubble_popping(center, seed, step, display),
        BubbleVisual::Popped => draw_bubble_popped(center, seed, display),
        BubbleVisual::Inflating(step) => draw_bubble_inflating(center, step, display),
    }
}

fn draw_bubble_inflating<D>(center: Point, step: u8, display: &mut D)
where
    D: DrawTarget<Color = Rgb565>,
    D::Error: core::fmt::Debug,
{
    match step {
        0 => {
            let style = PrimitiveStyleBuilder::new()
                .fill_color(BUBBLE_FILL_COLOUR)
                .stroke_color(BUBBLE_RIM_COLOUR)
                .stroke_width(1)
                .build();
            Circle::with_center(center, 22)
                .into_styled(style)
                .draw(display)
                .unwrap();
        }
        1 => {
            let style = PrimitiveStyleBuilder::new()
                .fill_color(BUBBLE_FILL_COLOUR)
                .stroke_color(BUBBLE_RIM_COLOUR)
                .stroke_width(2)
                .build();
            Circle::with_center(center, 42)
                .into_styled(style)
                .draw(display)
                .unwrap();
            Circle::with_center(center + Point::new(-2, -2), 26)
                .into_styled(PrimitiveStyle::with_fill(BUBBLE_CORE_COLOUR))
                .draw(display)
                .unwrap();
        }
        _ => {
            let style = PrimitiveStyleBuilder::new()
                .fill_color(BUBBLE_CORE_COLOUR)
                .stroke_color(BUBBLE_HIGHLIGHT_COLOUR)
                .stroke_width(2)
                .build();
            Circle::with_center(center, FULL_BUBBLE_DIAMETER + 4)
                .into_styled(style)
                .draw(display)
                .unwrap();
            Circle::with_center(center + Point::new(-5, -5), 11)
                .into_styled(PrimitiveStyle::with_fill(BUBBLE_HIGHLIGHT_COLOUR))
                .draw(display)
                .unwrap();
        }
    }
}

fn draw_bubble_unpopped<D>(
    center: Point,
    seed: u32,
    tilt_x: i8,
    tilt_y: i8,
    display: &mut D,
) where
    D: DrawTarget<Color = Rgb565>,
    D::Error: core::fmt::Debug,
{
    let tx = tilt_x as i32;
    let ty = tilt_y as i32;
    let dw = ((seed % 10) as i32) - 5; // -5..=4 px crinkle wobble
    let dh = (((seed >> 4) % 10) as i32) - 5;
    let jx = (((seed >> 12) % 5) as i32) - 2;
    let jy = (((seed >> 16) % 5) as i32) - 2;
    let c = center + Point::new(jx, jy);
    let dome_size = Size::new(
        (FULL_BUBBLE_DIAMETER as i32 + dw) as u32,
        (FULL_BUBBLE_DIAMETER as i32 + dh) as u32,
    );
    let fill_colour = match (seed >> 19) % 3 {
        0 => BUBBLE_FILL_COLOUR,
        1 => Rgb565::new(5, 24, 23),
        _ => Rgb565::new(7, 29, 26),
    };

    // Soft drop shadow shifts opposite the light source
    Ellipse::with_center(c + Point::new(2 - tx, 3 - ty), dome_size)
        .into_styled(PrimitiveStyle::with_fill(BUBBLE_SHADOW_COLOUR))
        .draw(display)
        .unwrap();
    // Translucent outer rim + crinkly dome fill
    let dome_style = PrimitiveStyleBuilder::new()
        .fill_color(fill_colour)
        .stroke_color(BUBBLE_RIM_COLOUR)
        .stroke_width(2)
        .build();
    Ellipse::with_center(c, dome_size)
        .into_styled(dome_style)
        .draw(display)
        .unwrap();
    // Inner air pocket glow shifts with tilt
    Circle::with_center(
        c + Point::new(-2 + tx, -2 + ty),
        FULL_BUBBLE_DIAMETER - 16,
    )
    .into_styled(PrimitiveStyle::with_fill(BUBBLE_CORE_COLOUR))
    .draw(display)
    .unwrap();
    // Crisp plastic fold creases across the dome interior
    draw_unpopped_creases(c, seed, display);
    // Specular sunlight highlight (fast integer Circle)
    let spec_center = c + Point::new(-4 + tx * 2, -4 + ty * 2);
    Circle::with_center(spec_center, 11)
        .into_styled(PrimitiveStyle::with_fill(BUBBLE_HIGHLIGHT_COLOUR))
        .draw(display)
        .unwrap();
    // Secondary reflection glint on opposite side
    Circle::with_center(c + Point::new(9 - tx * 2, 9 - ty * 2), 5)
        .into_styled(PrimitiveStyle::with_fill(BUBBLE_HIGHLIGHT_COLOUR))
        .draw(display)
        .unwrap();
}

fn draw_unpopped_creases<D>(center: Point, seed: u32, display: &mut D)
where
    D: DrawTarget<Color = Rgb565>,
    D::Error: core::fmt::Debug,
{
    let hi_style = PrimitiveStyle::with_stroke(BUBBLE_POPPING_FLASH_COLOUR, 1);
    let sh_style = PrimitiveStyle::with_stroke(BUBBLE_SHADOW_COLOUR, 1);
    let creases: &[(Point, Point)] = match (seed >> 8) % 6 {
        0 => &[
            (Point::new(-16, 4), Point::new(-5, 16)),
            (Point::new(5, -17), Point::new(17, -6)),
        ],
        1 => &[
            (Point::new(-14, -12), Point::new(-2, -18)),
            (Point::new(3, 15), Point::new(16, 6)),
            (Point::new(-16, 8), Point::new(-9, 14)),
        ],
        2 => &[
            (Point::new(-17, -4), Point::new(-6, 13)),
            (Point::new(8, -14), Point::new(16, 2)),
        ],
        3 => &[
            (Point::new(-11, -15), Point::new(4, -17)),
            (Point::new(-15, 7), Point::new(-3, 16)),
            (Point::new(9, 10), Point::new(17, -2)),
        ],
        4 => &[
            (Point::new(-17, 2), Point::new(-8, -13)),
            (Point::new(2, 16), Point::new(16, 8)),
        ],
        _ => &[
            (Point::new(-14, 11), Point::new(0, 17)),
            (Point::new(7, -15), Point::new(17, -3)),
            (Point::new(-16, -6), Point::new(-10, 3)),
        ],
    };
    let shadow_off = Point::new(1, 1);
    for &(p0, p1) in creases {
        Line::new(center + p0 + shadow_off, center + p1 + shadow_off)
            .into_styled(sh_style)
            .draw(display)
            .unwrap();
        Line::new(center + p0, center + p1)
            .into_styled(hi_style)
            .draw(display)
            .unwrap();
    }
}

fn draw_bubble_popping<D>(center: Point, seed: u32, step: u8, display: &mut D)
where
    D: DrawTarget<Color = Rgb565>,
    D::Error: core::fmt::Debug,
{
    let jx = (((seed >> 12) % 5) as i32) - 2;
    let jy = (((seed >> 16) % 5) as i32) - 2;
    let c = center + Point::new(jx, jy);
    match step {
        0 => {
            // Rupture flash: swollen bubble + bright core flash
            let style = PrimitiveStyleBuilder::new()
                .fill_color(BUBBLE_POPPING_FLASH_COLOUR)
                .stroke_color(BUBBLE_HIGHLIGHT_COLOUR)
                .stroke_width(3)
                .build();
            Circle::with_center(c, FULL_BUBBLE_DIAMETER + 4)
                .into_styled(style)
                .draw(display)
                .unwrap();
        }
        1 => {
            // Burst: bold shockwave ring + 8 long radiating lines
            Circle::with_center(c, (FULL_CELL_SIZE - 4) as u32)
                .into_styled(PrimitiveStyle::with_stroke(BUBBLE_POPPING_RING_COLOUR, 3))
                .draw(display)
                .unwrap();
            draw_pop_sparks(c, 11, 28, display);
        }
        2 => {
            // Scatter: wider fading ring + outer spark dots + inner flash
            Circle::with_center(c, (FULL_CELL_SIZE - 2) as u32)
                .into_styled(PrimitiveStyle::with_stroke(BUBBLE_POPPING_RING_COLOUR, 2))
                .draw(display)
                .unwrap();
            Circle::with_center(c, 16)
                .into_styled(PrimitiveStyle::with_fill(BUBBLE_POPPING_FLASH_COLOUR))
                .draw(display)
                .unwrap();
            draw_pop_spark_dots(c, 26, display);
        }
        3 => {
            // Recoil: deflated rim snapping inward
            Circle::with_center(c, FULL_BUBBLE_DIAMETER - 2)
                .into_styled(PrimitiveStyle::with_stroke(BUBBLE_RIM_COLOUR, 2))
                .draw(display)
                .unwrap();
            draw_bubble_popped(center, seed, display);
        }
        _ => {
            // Settle: final crinkle with subtle outer ripple
            draw_bubble_popped(center, seed, display);
            Circle::with_center(c, FULL_BUBBLE_DIAMETER - 2)
                .into_styled(PrimitiveStyle::with_stroke(BUBBLE_POPPED_RIM_COLOUR, 1))
                .draw(display)
                .unwrap();
        }
    }
}

fn draw_pop_sparks<D>(center: Point, inner: i32, outer: i32, display: &mut D)
where
    D: DrawTarget<Color = Rgb565>,
    D::Error: core::fmt::Debug,
{
    let spark_style = PrimitiveStyle::with_stroke(BUBBLE_POPPING_SPARK_COLOUR, 2);
    for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (-1, -1), (1, -1), (-1, 1)] {
        let p0 = center + Point::new(dx * inner * 2 / 3, dy * inner * 2 / 3);
        let p1 = center + Point::new(dx * outer * 2 / 3, dy * outer * 2 / 3);
        Line::new(p0, p1)
            .into_styled(spark_style)
            .draw(display)
            .unwrap();
    }
}

fn draw_pop_spark_dots<D>(center: Point, dist: i32, display: &mut D)
where
    D: DrawTarget<Color = Rgb565>,
    D::Error: core::fmt::Debug,
{
    let dot_style = PrimitiveStyle::with_fill(BUBBLE_POPPING_SPARK_COLOUR);
    for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (-1, -1), (1, -1), (-1, 1)] {
        let pos = center + Point::new(dx * dist * 2 / 3, dy * dist * 2 / 3);
        Circle::with_center(pos, 5)
            .into_styled(dot_style)
            .draw(display)
            .unwrap();
    }
}

fn draw_bubble_popped<D>(center: Point, seed: u32, display: &mut D)
where
    D: DrawTarget<Color = Rgb565>,
    D::Error: core::fmt::Debug,
{
    let flat_d = FULL_BUBBLE_DIAMETER - 2;
    let dw = ((seed % 10) as i32) - 5;
    let dh = (((seed >> 4) % 10) as i32) - 5;
    let jx = (((seed >> 12) % 5) as i32) - 2;
    let jy = (((seed >> 16) % 5) as i32) - 2;
    let c = center + Point::new(jx, jy);
    let flat_style = PrimitiveStyleBuilder::new()
        .fill_color(BUBBLE_POPPED_FILL_COLOUR)
        .stroke_color(BUBBLE_POPPED_RIM_COLOUR)
        .stroke_width(1)
        .build();
    Ellipse::with_center(
        c,
        Size::new((flat_d as i32 + dw) as u32, (flat_d as i32 + dh) as u32),
    )
    .into_styled(flat_style)
    .draw(display)
    .unwrap();
    let crease_style = PrimitiveStyle::with_stroke(BUBBLE_POPPED_RIM_COLOUR, 1);
    let creases: [(Point, Point); 3] = match (seed >> 10) & 3 {
        0 => [
            (Point::new(-16, -7), Point::new(15, 7)),
            (Point::new(-10, 14), Point::new(12, -14)),
            (Point::new(-17, 4), Point::new(3, -16)),
        ],
        1 => [
            (Point::new(-14, -14), Point::new(16, 11)),
            (Point::new(-17, 5), Point::new(14, -4)),
            (Point::new(-4, 17), Point::new(8, -16)),
        ],
        2 => [
            (Point::new(-7, -17), Point::new(8, 16)),
            (Point::new(-17, -3), Point::new(16, 4)),
            (Point::new(-12, 12), Point::new(15, -11)),
        ],
        _ => [
            (Point::new(-15, 10), Point::new(16, -8)),
            (Point::new(-14, -11), Point::new(11, 15)),
            (Point::new(0, -17), Point::new(-5, 16)),
        ],
    };
    for (p0, p1) in creases {
        Line::new(c + p0, c + p1)
            .into_styled(crease_style)
            .draw(display)
            .unwrap();
    }
}

fn draw_centered_line<D>(text: &str, pos: Point, colour: Rgb565, display: &mut D)
where
    D: DrawTarget<Color = Rgb565>,
    D::Error: core::fmt::Debug,
{
    let style = MonoTextStyle::new(&FONT_10X20, colour);
    Text::with_alignment(text, pos, style, Alignment::Center)
        .draw(display)
        .unwrap();
}

fn draw_confetti<D>(display: &mut D)
where
    D: DrawTarget<Color = Rgb565>,
    D::Error: core::fmt::Debug,
{
    const SPOTS: [(i32, i32, u32); 16] = [
        (36, 38, 8),
        (96, 52, 6),
        (164, 34, 9),
        (242, 46, 7),
        (318, 36, 8),
        (392, 50, 7),
        (444, 42, 9),
        (26, 150, 7),
        (454, 168, 8),
        (28, 286, 8),
        (452, 294, 7),
        (44, 424, 9),
        (124, 438, 7),
        (238, 430, 8),
        (348, 440, 7),
        (430, 422, 9),
    ];
    for (idx, &(x, y, size)) in SPOTS.iter().enumerate() {
        let colour = CONFETTI_COLOURS[idx % CONFETTI_COLOURS.len()];
        if idx % 2 == 0 {
            Circle::with_center(Point::new(x, y), size)
                .into_styled(PrimitiveStyle::with_fill(colour))
                .draw(display)
                .unwrap();
        } else {
            Rectangle::with_center(Point::new(x, y), Size::new(size + 3, size))
                .into_styled(PrimitiveStyle::with_fill(colour))
                .draw(display)
                .unwrap();
        }
    }
}

fn draw_all_popped_card<D>(display: &mut D)
where
    D: DrawTarget<Color = Rgb565>,
    D::Error: core::fmt::Debug,
{
    let outer = Rectangle::new(Point::new(50, 96), Size::new(380, 288));
    let outer_style = PrimitiveStyleBuilder::new()
        .fill_color(HEADER_BG_COLOUR)
        .stroke_color(BUBBLE_RIM_COLOUR)
        .stroke_width(3)
        .build();
    RoundedRectangle::with_equal_corners(outer, Size::new(18, 18))
        .into_styled(outer_style)
        .draw(display)
        .unwrap();

    let inner = Rectangle::new(Point::new(56, 102), Size::new(368, 276));
    RoundedRectangle::with_equal_corners(inner, Size::new(14, 14))
        .into_styled(PrimitiveStyle::with_stroke(HEADER_ACCENT_COLOUR, 1))
        .draw(display)
        .unwrap();
}

pub fn draw_all_popped_screen<D>(
    sheets_popped: u32,
    total_popped: u32,
    last_clear_ms: Option<u32>,
    best_clear_ms: Option<u32>,
    is_new_best: bool,
    display: &mut D,
) where
    D: DrawTarget<Color = Rgb565>,
    D::Error: core::fmt::Debug,
{
    display.clear(BACKGROUND_COLOUR).unwrap();
    draw_confetti(display);
    draw_all_popped_card(display);

    let cx = DISPLAY_W as i32 / 2;

    draw_centered_line(
        "ALL POPPED!",
        Point::new(cx, 140),
        CELEBRATION_TEXT_COLOUR,
        display,
    );

    let mut line_buf = heapless::String::<28>::new();
    if let Some(ms) = last_clear_ms {
        let secs = ms / 1000;
        let hundredths = (ms % 1000) / 10;
        core::write!(&mut line_buf, "Time: {}.{:02}s", secs, hundredths).unwrap();
        draw_centered_line(&line_buf, Point::new(cx, 182), HEADER_TEXT_COLOUR, display);
    }

    if let Some(best_ms) = best_clear_ms {
        line_buf.clear();
        let secs = best_ms / 1000;
        let hundredths = (best_ms % 1000) / 10;
        core::write!(&mut line_buf, "Best: {}.{:02}s", secs, hundredths).unwrap();
        let best_colour = if is_new_best {
            CELEBRATION_TEXT_COLOUR
        } else {
            HEADER_ACCENT_COLOUR
        };
        draw_centered_line(&line_buf, Point::new(cx, 212), best_colour, display);
    }

    if is_new_best {
        draw_centered_line(
            "NEW BEST!",
            Point::new(cx, 242),
            CELEBRATION_TEXT_COLOUR,
            display,
        );
    }

    line_buf.clear();
    core::write!(&mut line_buf, "Sheets: {}  Pops: {}", sheets_popped, total_popped).unwrap();
    draw_centered_line(&line_buf, Point::new(cx, 286), HEADER_TEXT_COLOUR, display);

    draw_centered_line(
        "Shake to reset",
        Point::new(cx, 338),
        HEADER_ACCENT_COLOUR,
        display,
    );
}
