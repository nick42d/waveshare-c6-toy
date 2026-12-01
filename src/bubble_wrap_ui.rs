use crate::config_consts::{
    BACKGROUND_COLOUR, BUBBLE_DIAMETER, BUBBLE_FILL_COLOUR, BUBBLE_HIGHLIGHT_COLOUR,
    BUBBLE_POPPED_FILL_COLOUR, BUBBLE_POPPED_RIM_COLOUR, BUBBLE_POPPING_RING_COLOUR,
    BUBBLE_POPPING_SPARK_COLOUR, BUBBLE_RIM_COLOUR, BUBBLE_SHADOW_COLOUR, CELEBRATION_TEXT_COLOUR,
    CELL_SIZE, DISPLAY_H, DISPLAY_W, GRID_COLS, GRID_ORIGIN_X, GRID_ORIGIN_Y, HEADER_ACCENT_COLOUR,
    HEADER_BG_COLOUR, HEADER_H, HEADER_TEXT_COLOUR, TOTAL_BUBBLES,
};
use core::fmt::Write;
use embedded_graphics::{
    mono_font::{MonoTextStyle, ascii::FONT_10X20},
    pixelcolor::Rgb565,
    prelude::*,
    primitives::{Circle, Line, PrimitiveStyle, Rectangle},
    text::{Alignment, Text},
};

#[derive(Copy, Clone, PartialEq, Eq, Debug, defmt::Format)]
pub enum BubbleVisual {
    Unpopped,
    Popping(u8),
    Popped,
}

#[derive(Clone, PartialEq, Eq, defmt::Format)]
pub enum DisplayState {
    Playing {
        bubbles: [BubbleVisual; TOTAL_BUBBLES],
        popped_count: u8,
        sheets_popped: u32,
        sound_enabled: bool,
    },
    AllPopped {
        sheets_popped: u32,
        total_popped: u32,
    },
}

pub const fn header_rect() -> Rectangle {
    Rectangle::new(Point::zero(), Size::new(DISPLAY_W as u32, HEADER_H))
}

pub const fn bubble_cell_rect(index: usize) -> Rectangle {
    let col = (index % GRID_COLS) as i32;
    let row = (index / GRID_COLS) as i32;
    Rectangle::new(
        Point::new(
            GRID_ORIGIN_X + col * CELL_SIZE,
            GRID_ORIGIN_Y + row * CELL_SIZE,
        ),
        Size::new(CELL_SIZE as u32, CELL_SIZE as u32),
    )
}

pub fn hit_test_bubble(x: u16, y: u16) -> Option<usize> {
    let x = x as i32;
    let y = y as i32;
    if x < GRID_ORIGIN_X || y < GRID_ORIGIN_Y {
        return None;
    }
    let rel_x = x - GRID_ORIGIN_X;
    let rel_y = y - GRID_ORIGIN_Y;
    let col = rel_x / CELL_SIZE;
    let row = rel_y / CELL_SIZE;
    if col < 0 || col >= GRID_COLS as i32 || row < 0 || row >= GRID_COLS as i32 {
        return None;
    }
    let index = (row as usize) * GRID_COLS + (col as usize);
    if index >= TOTAL_BUBBLES {
        return None;
    }
    // Check circular distance from bubble center so corner misses feel natural.
    let cx = GRID_ORIGIN_X + col * CELL_SIZE + CELL_SIZE / 2;
    let cy = GRID_ORIGIN_Y + row * CELL_SIZE + CELL_SIZE / 2;
    let dx = x - cx;
    let dy = y - cy;
    let hit_radius = (BUBBLE_DIAMETER as i32 / 2) + 6;
    if dx * dx + dy * dy <= hit_radius * hit_radius {
        Some(index)
    } else {
        None
    }
}

pub fn draw<D>(state: &DisplayState, display: &mut D)
where
    D: DrawTarget<Color = Rgb565>,
    D::Error: core::fmt::Debug,
{
    match state {
        DisplayState::Playing {
            bubbles,
            popped_count,
            sheets_popped,
            sound_enabled: _,
        } => {
            display.clear(BACKGROUND_COLOUR).unwrap();
            draw_header(*popped_count, *sheets_popped, display);
            for (i, visual) in bubbles.iter().enumerate() {
                draw_bubble(i, *visual, display);
            }
        }
        DisplayState::AllPopped {
            sheets_popped,
            total_popped,
        } => {
            draw_all_popped_screen(*sheets_popped, *total_popped, display);
        }
    }
}

pub fn draw_header<D>(popped_count: u8, sheets_popped: u32, display: &mut D)
where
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
}

pub fn draw_bubble<D>(index: usize, visual: BubbleVisual, display: &mut D)
where
    D: DrawTarget<Color = Rgb565>,
    D::Error: core::fmt::Debug,
{
    let cell = bubble_cell_rect(index);
    cell.into_styled(PrimitiveStyle::with_fill(BACKGROUND_COLOUR))
        .draw(display)
        .unwrap();

    let center = Point::new(
        cell.top_left.x + CELL_SIZE / 2,
        cell.top_left.y + CELL_SIZE / 2,
    );

    match visual {
        BubbleVisual::Unpopped => draw_bubble_unpopped(center, display),
        BubbleVisual::Popping(step) => draw_bubble_popping(center, step, display),
        BubbleVisual::Popped => draw_bubble_popped(center, display),
    }
}

fn draw_bubble_unpopped<D>(center: Point, display: &mut D)
where
    D: DrawTarget<Color = Rgb565>,
    D::Error: core::fmt::Debug,
{
    Circle::with_center(center + Point::new(2, 3), BUBBLE_DIAMETER)
        .into_styled(PrimitiveStyle::with_fill(BUBBLE_SHADOW_COLOUR))
        .draw(display)
        .unwrap();
    let dome_style = embedded_graphics::primitives::PrimitiveStyleBuilder::new()
        .fill_color(BUBBLE_FILL_COLOUR)
        .stroke_color(BUBBLE_RIM_COLOUR)
        .stroke_width(2)
        .build();
    Circle::with_center(center, BUBBLE_DIAMETER)
        .into_styled(dome_style)
        .draw(display)
        .unwrap();
    // Specular highlight to give a glossy dome look
    Circle::with_center(center + Point::new(-11, -11), 12)
        .into_styled(PrimitiveStyle::with_fill(BUBBLE_HIGHLIGHT_COLOUR))
        .draw(display)
        .unwrap();
}

fn draw_bubble_popping<D>(center: Point, step: u8, display: &mut D)
where
    D: DrawTarget<Color = Rgb565>,
    D::Error: core::fmt::Debug,
{
    let ring_d = BUBBLE_DIAMETER + (step as u32 + 1) * 6;
    Circle::with_center(center, ring_d.min((CELL_SIZE - 2) as u32))
        .into_styled(PrimitiveStyle::with_stroke(BUBBLE_POPPING_RING_COLOUR, 3))
        .draw(display)
        .unwrap();
    let inner = 16 + (step as i32) * 5;
    let outer = 28 + (step as i32) * 6;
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

fn draw_bubble_popped<D>(center: Point, display: &mut D)
where
    D: DrawTarget<Color = Rgb565>,
    D::Error: core::fmt::Debug,
{
    let flat_d = BUBBLE_DIAMETER - 8;
    let flat_style = embedded_graphics::primitives::PrimitiveStyleBuilder::new()
        .fill_color(BUBBLE_POPPED_FILL_COLOUR)
        .stroke_color(BUBBLE_POPPED_RIM_COLOUR)
        .stroke_width(1)
        .build();
    Circle::with_center(center, flat_d)
        .into_styled(flat_style)
        .draw(display)
        .unwrap();
    let crease_style = PrimitiveStyle::with_stroke(BUBBLE_POPPED_RIM_COLOUR, 1);
    Line::new(center + Point::new(-10, -4), center + Point::new(10, 4))
        .into_styled(crease_style)
        .draw(display)
        .unwrap();
    Line::new(center + Point::new(-6, 8), center + Point::new(8, -8))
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

pub fn draw_all_popped_screen<D>(sheets_popped: u32, total_popped: u32, display: &mut D)
where
    D: DrawTarget<Color = Rgb565>,
    D::Error: core::fmt::Debug,
{
    display.clear(BACKGROUND_COLOUR).unwrap();

    let cx = DISPLAY_W as i32 / 2;
    let cy = DISPLAY_H as i32 / 2;

    Circle::with_center(Point::new(cx, cy - 10), 280)
        .into_styled(PrimitiveStyle::with_stroke(BUBBLE_RIM_COLOUR, 3))
        .draw(display)
        .unwrap();

    draw_centered_line(
        "ALL POPPED!",
        Point::new(cx, cy - 46),
        CELEBRATION_TEXT_COLOUR,
        display,
    );

    let mut line_buf = heapless::String::<24>::new();
    core::write!(&mut line_buf, "Sheets cleared: {}", sheets_popped).unwrap();
    draw_centered_line(&line_buf, Point::new(cx, cy - 6), HEADER_TEXT_COLOUR, display);

    line_buf.clear();
    core::write!(&mut line_buf, "Total pops: {}", total_popped).unwrap();
    draw_centered_line(&line_buf, Point::new(cx, cy + 24), HEADER_TEXT_COLOUR, display);

    draw_centered_line(
        "Shake to reset",
        Point::new(cx, cy + 72),
        HEADER_ACCENT_COLOUR,
        display,
    );
}
