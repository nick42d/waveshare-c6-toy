use crate::config_consts::{
    BACKGROUND_COLOUR, BATTERY_BOLT_COLOUR, BATTERY_LOW_COLOUR, BATTERY_OK_COLOUR,
    BUBBLE_CORE_COLOUR, BUBBLE_FILL_COLOUR, BUBBLE_HIGHLIGHT_COLOUR, BUBBLE_POPPED_FILL_COLOUR,
    BUBBLE_POPPED_RIM_COLOUR, BUBBLE_POPPING_FLASH_COLOUR, BUBBLE_POPPING_RING_COLOUR,
    BUBBLE_POPPING_SPARK_COLOUR, BUBBLE_RIM_COLOUR, BUBBLE_SHADOW_COLOUR, CELEBRATION_TEXT_COLOUR,
    DISPLAY_H, DISPLAY_W, GRID_COLS, GRID_ROWS, HEADER_ACCENT_COLOUR, HEADER_BG_COLOUR, HEADER_H,
    HEADER_TEXT_COLOUR, SHEET_BG_COLOUR, SHEET_BORDER_COLOUR, SHEET_PADDING, SPEAKER_OFF_COLOUR,
    SPEAKER_ON_COLOUR, TOTAL_BUBBLES, V2_BUBBLE_DIAMETER, V2_CELL_SIZE,
};
use crate::hardware_controllers::BatteryInfo;
use core::fmt::Write;
use embedded_graphics::{
    mono_font::{MonoTextStyle, ascii::FONT_10X20},
    pixelcolor::Rgb565,
    prelude::*,
    primitives::{
        Arc, Circle, Line, PrimitiveStyle, PrimitiveStyleBuilder, Rectangle, RoundedRectangle,
        Triangle,
    },
    text::{Alignment, Text},
};

#[derive(Copy, Clone, PartialEq, Eq, Debug, defmt::Format)]
pub enum BubbleVisual {
    Unpopped,
    Popping(u8),
    Popped,
}

#[derive(Copy, Clone, PartialEq, Eq, Debug, defmt::Format)]
pub struct SheetOrigin {
    pub x: i32,
    pub y: i32,
}

impl SheetOrigin {
    pub const fn to_point(self) -> Point {
        Point::new(self.x, self.y)
    }
}

#[derive(Clone, PartialEq, Eq, defmt::Format)]
pub enum DisplayState {
    Playing {
        bubbles: [BubbleVisual; TOTAL_BUBBLES],
        popped_count: u8,
        sheets_popped: u32,
        sound_enabled: bool,
        battery: Option<BatteryInfo>,
        tilt_x: i8,
        tilt_y: i8,
        sheet_origin: SheetOrigin,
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

pub const fn sheet_rect(origin: SheetOrigin) -> Rectangle {
    let width = (GRID_COLS as i32 * V2_CELL_SIZE + V2_CELL_SIZE / 2 + SHEET_PADDING * 2) as u32;
    let height = (GRID_ROWS as i32 * V2_CELL_SIZE + SHEET_PADDING * 2) as u32;
    Rectangle::new(
        Point::new(origin.x - SHEET_PADDING, origin.y - SHEET_PADDING),
        Size::new(width, height),
    )
}

pub const fn bubble_cell_rect(origin: SheetOrigin, index: usize) -> Rectangle {
    let col = (index % GRID_COLS) as i32;
    let row = (index / GRID_COLS) as i32;
    let stagger_x = if row % 2 == 1 { V2_CELL_SIZE / 2 } else { 0 };
    Rectangle::new(
        Point::new(
            origin.x + col * V2_CELL_SIZE + stagger_x,
            origin.y + row * V2_CELL_SIZE,
        ),
        Size::new(V2_CELL_SIZE as u32, V2_CELL_SIZE as u32),
    )
}

pub fn hit_test_bubble(origin: SheetOrigin, x: u16, y: u16) -> Option<usize> {
    let x = x as i32;
    let y = y as i32;
    if y < origin.y {
        return None;
    }
    let row = (y - origin.y) / V2_CELL_SIZE;
    if row < 0 || row >= GRID_ROWS as i32 {
        return None;
    }
    let stagger_x = if row % 2 == 1 { V2_CELL_SIZE / 2 } else { 0 };
    let row_origin_x = origin.x + stagger_x;
    if x < row_origin_x {
        return None;
    }
    let col = (x - row_origin_x) / V2_CELL_SIZE;
    if col < 0 || col >= GRID_COLS as i32 {
        return None;
    }
    let index = (row as usize) * GRID_COLS + (col as usize);
    if index >= TOTAL_BUBBLES {
        return None;
    }
    let cx = row_origin_x + col * V2_CELL_SIZE + V2_CELL_SIZE / 2;
    let cy = origin.y + row * V2_CELL_SIZE + V2_CELL_SIZE / 2;
    let dx = x - cx;
    let dy = y - cy;
    let hit_radius = (V2_BUBBLE_DIAMETER as i32 / 2) + 5;
    if dx * dx + dy * dy <= hit_radius * hit_radius {
        Some(index)
    } else {
        None
    }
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
            sheets_popped,
            sound_enabled,
            battery,
            tilt_x,
            tilt_y,
            sheet_origin,
        } => {
            clip.into_styled(PrimitiveStyle::with_fill(BACKGROUND_COLOUR))
                .draw(display)
                .unwrap();
            if rects_overlap(header_rect(), clip) {
                draw_header(
                    *popped_count,
                    *sheets_popped,
                    *sound_enabled,
                    *battery,
                    display,
                );
            }
            if rects_overlap(sheet_rect(*sheet_origin), clip) {
                draw_sheet_background(*sheet_origin, display);
            }
            for (i, visual) in bubbles.iter().enumerate() {
                if rects_overlap(bubble_cell_rect(*sheet_origin, i), clip) {
                    draw_bubble(*sheet_origin, i, *visual, *tilt_x, *tilt_y, display);
                }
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
    core::write!(&mut count_str, "Popped: {}/{}", popped_count, TOTAL_BUBBLES).unwrap();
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

fn draw_sheet_background<D>(origin: SheetOrigin, display: &mut D)
where
    D: DrawTarget<Color = Rgb565>,
    D::Error: core::fmt::Debug,
{
    let style = PrimitiveStyleBuilder::new()
        .fill_color(SHEET_BG_COLOUR)
        .stroke_color(SHEET_BORDER_COLOUR)
        .stroke_width(2)
        .build();
    RoundedRectangle::with_equal_corners(sheet_rect(origin), Size::new(18, 18))
        .into_styled(style)
        .draw(display)
        .unwrap();
}

pub fn draw_playfield<D>(
    origin: SheetOrigin,
    bubbles: &[BubbleVisual; TOTAL_BUBBLES],
    tilt_x: i8,
    tilt_y: i8,
    clip: Rectangle,
    display: &mut D,
) where
    D: DrawTarget<Color = Rgb565>,
    D::Error: core::fmt::Debug,
{
    clip.into_styled(PrimitiveStyle::with_fill(BACKGROUND_COLOUR))
        .draw(display)
        .unwrap();
    if rects_overlap(sheet_rect(origin), clip) {
        draw_sheet_background(origin, display);
    }
    for (i, visual) in bubbles.iter().enumerate() {
        if rects_overlap(bubble_cell_rect(origin, i), clip) {
            draw_bubble(origin, i, *visual, tilt_x, tilt_y, display);
        }
    }
}

pub fn draw_bubble<D>(
    origin: SheetOrigin,
    index: usize,
    visual: BubbleVisual,
    tilt_x: i8,
    tilt_y: i8,
    display: &mut D,
) where
    D: DrawTarget<Color = Rgb565>,
    D::Error: core::fmt::Debug,
{
    let cell = bubble_cell_rect(origin, index);
    cell.into_styled(PrimitiveStyle::with_fill(SHEET_BG_COLOUR))
        .draw(display)
        .unwrap();

    let center = Point::new(
        cell.top_left.x + V2_CELL_SIZE / 2,
        cell.top_left.y + V2_CELL_SIZE / 2,
    );

    match visual {
        BubbleVisual::Unpopped => draw_bubble_unpopped(center, tilt_x, tilt_y, display),
        BubbleVisual::Popping(step) => draw_bubble_popping(center, step, display),
        BubbleVisual::Popped => draw_bubble_popped(center, display),
    }
}

fn draw_bubble_unpopped<D>(center: Point, tilt_x: i8, tilt_y: i8, display: &mut D)
where
    D: DrawTarget<Color = Rgb565>,
    D::Error: core::fmt::Debug,
{
    let tx = tilt_x as i32;
    let ty = tilt_y as i32;
    // Soft bottom-right drop shadow shifts opposite the light source
    Circle::with_center(center + Point::new(2 - tx, 3 - ty), V2_BUBBLE_DIAMETER)
        .into_styled(PrimitiveStyle::with_fill(BUBBLE_SHADOW_COLOUR))
        .draw(display)
        .unwrap();
    // Translucent outer rim + dome fill
    let dome_style = PrimitiveStyleBuilder::new()
        .fill_color(BUBBLE_FILL_COLOUR)
        .stroke_color(BUBBLE_RIM_COLOUR)
        .stroke_width(2)
        .build();
    Circle::with_center(center, V2_BUBBLE_DIAMETER)
        .into_styled(dome_style)
        .draw(display)
        .unwrap();
    // Inner air pocket glow shifts with tilt
    Circle::with_center(
        center + Point::new(-2 + tx, -2 + ty),
        V2_BUBBLE_DIAMETER - 14,
    )
    .into_styled(PrimitiveStyle::with_fill(BUBBLE_CORE_COLOUR))
    .draw(display)
    .unwrap();
    // Specular sunlight highlight (fast integer Circle)
    let spec_center = center + Point::new(-5 + tx * 3, -5 + ty * 3);
    Circle::with_center(spec_center, 11)
        .into_styled(PrimitiveStyle::with_fill(BUBBLE_HIGHLIGHT_COLOUR))
        .draw(display)
        .unwrap();
    // Secondary reflection glint on opposite side
    Circle::with_center(center + Point::new(10 - tx * 2, 10 - ty * 2), 5)
        .into_styled(PrimitiveStyle::with_fill(BUBBLE_HIGHLIGHT_COLOUR))
        .draw(display)
        .unwrap();
}

fn draw_bubble_popping<D>(center: Point, step: u8, display: &mut D)
where
    D: DrawTarget<Color = Rgb565>,
    D::Error: core::fmt::Debug,
{
    match step {
        0 => {
            // Rupture flash: swollen bubble + bright core flash
            let style = PrimitiveStyleBuilder::new()
                .fill_color(BUBBLE_POPPING_FLASH_COLOUR)
                .stroke_color(BUBBLE_HIGHLIGHT_COLOUR)
                .stroke_width(3)
                .build();
            Circle::with_center(center, V2_BUBBLE_DIAMETER + 6)
                .into_styled(style)
                .draw(display)
                .unwrap();
        }
        1 => {
            // Burst: bold shockwave ring + 8 long radiating lines
            Circle::with_center(center, (V2_CELL_SIZE - 4) as u32)
                .into_styled(PrimitiveStyle::with_stroke(BUBBLE_POPPING_RING_COLOUR, 3))
                .draw(display)
                .unwrap();
            draw_pop_sparks(center, 10, 26, display);
        }
        2 => {
            // Scatter: wider fading ring + outer spark dots + inner flash
            Circle::with_center(center, (V2_CELL_SIZE - 2) as u32)
                .into_styled(PrimitiveStyle::with_stroke(BUBBLE_POPPING_RING_COLOUR, 2))
                .draw(display)
                .unwrap();
            Circle::with_center(center, 16)
                .into_styled(PrimitiveStyle::with_fill(BUBBLE_POPPING_FLASH_COLOUR))
                .draw(display)
                .unwrap();
            draw_pop_spark_dots(center, 25, display);
        }
        3 => {
            // Recoil: deflated rim snapping inward
            Circle::with_center(center, V2_BUBBLE_DIAMETER - 2)
                .into_styled(PrimitiveStyle::with_stroke(BUBBLE_RIM_COLOUR, 2))
                .draw(display)
                .unwrap();
            draw_bubble_popped(center, display);
        }
        _ => {
            // Settle: final crinkle with subtle outer ripple
            draw_bubble_popped(center, display);
            Circle::with_center(center, V2_BUBBLE_DIAMETER - 4)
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

fn draw_bubble_popped<D>(center: Point, display: &mut D)
where
    D: DrawTarget<Color = Rgb565>,
    D::Error: core::fmt::Debug,
{
    let flat_d = V2_BUBBLE_DIAMETER - 8;
    let flat_style = PrimitiveStyleBuilder::new()
        .fill_color(BUBBLE_POPPED_FILL_COLOUR)
        .stroke_color(BUBBLE_POPPED_RIM_COLOUR)
        .stroke_width(1)
        .build();
    Circle::with_center(center, flat_d)
        .into_styled(flat_style)
        .draw(display)
        .unwrap();
    let crease_style = PrimitiveStyle::with_stroke(BUBBLE_POPPED_RIM_COLOUR, 1);
    Line::new(center + Point::new(-11, -5), center + Point::new(10, 4))
        .into_styled(crease_style)
        .draw(display)
        .unwrap();
    Line::new(center + Point::new(-6, 9), center + Point::new(8, -9))
        .into_styled(crease_style)
        .draw(display)
        .unwrap();
    Line::new(center + Point::new(-12, 3), center + Point::new(2, -11))
        .into_styled(crease_style)
        .draw(display)
        .unwrap();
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

    let cx = DISPLAY_W as i32 / 2;
    let cy = DISPLAY_H as i32 / 2;

    Circle::with_center(Point::new(cx, cy - 10), 320)
        .into_styled(PrimitiveStyle::with_stroke(BUBBLE_RIM_COLOUR, 3))
        .draw(display)
        .unwrap();

    draw_centered_line(
        "ALL POPPED!",
        Point::new(cx, cy - 76),
        CELEBRATION_TEXT_COLOUR,
        display,
    );

    let mut line_buf = heapless::String::<28>::new();
    if let Some(ms) = last_clear_ms {
        let secs = ms / 1000;
        let hundredths = (ms % 1000) / 10;
        core::write!(&mut line_buf, "Time: {}.{:02}s", secs, hundredths).unwrap();
        draw_centered_line(&line_buf, Point::new(cx, cy - 38), HEADER_TEXT_COLOUR, display);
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
        draw_centered_line(&line_buf, Point::new(cx, cy - 10), best_colour, display);
    }

    if is_new_best {
        draw_centered_line(
            "NEW BEST!",
            Point::new(cx, cy + 16),
            CELEBRATION_TEXT_COLOUR,
            display,
        );
    }

    line_buf.clear();
    core::write!(&mut line_buf, "Sheets: {}  Pops: {}", sheets_popped, total_popped).unwrap();
    draw_centered_line(&line_buf, Point::new(cx, cy + 52), HEADER_TEXT_COLOUR, display);

    draw_centered_line(
        "Shake to reset",
        Point::new(cx, cy + 92),
        HEADER_ACCENT_COLOUR,
        display,
    );
}
