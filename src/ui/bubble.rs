use crate::config_consts::{
    BUBBLE_CORE_COLOUR, BUBBLE_FILL_COLOUR, BUBBLE_HIGHLIGHT_COLOUR, BUBBLE_POPPED_FILL_COLOUR,
    BUBBLE_POPPED_RIM_COLOUR, BUBBLE_POPPING_FLASH_COLOUR, BUBBLE_POPPING_RING_COLOUR,
    BUBBLE_POPPING_SPARK_COLOUR, BUBBLE_RIM_COLOUR, BUBBLE_SHADOW_COLOUR, FULL_BUBBLE_DIAMETER,
    FULL_CELL_SIZE,
};
use crate::grid::{BubbleVariation, BubbleVisual};
use embedded_graphics::{
    pixelcolor::Rgb565,
    prelude::*,
    primitives::{Circle, Ellipse, Line, PrimitiveStyle, PrimitiveStyleBuilder},
};

const RADIAL_DIRS: [(i32, i32); 8] = [
    (1, 0),
    (-1, 0),
    (0, 1),
    (0, -1),
    (1, 1),
    (-1, -1),
    (1, -1),
    (-1, 1),
];

fn radial_offset(dir: (i32, i32), radius: i32) -> Point {
    Point::new(dir.0 * radius * 2 / 3, dir.1 * radius * 2 / 3)
}

pub fn draw_bubble_at<D>(
    center: Point,
    var: BubbleVariation,
    visual: BubbleVisual,
    tilt_x: i8,
    tilt_y: i8,
    display: &mut D,
) where
    D: DrawTarget<Color = Rgb565>,
    D::Error: core::fmt::Debug,
{
    match visual {
        BubbleVisual::Unpopped => draw_bubble_unpopped(center, var, tilt_x, tilt_y, display),
        BubbleVisual::Popping(step) => draw_bubble_popping(center, var, step, display),
        BubbleVisual::Popped => draw_bubble_popped(center, var, display),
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
    var: BubbleVariation,
    tilt_x: i8,
    tilt_y: i8,
    display: &mut D,
) where
    D: DrawTarget<Color = Rgb565>,
    D::Error: core::fmt::Debug,
{
    let tx = tilt_x as i32;
    let ty = tilt_y as i32;
    let c = center + var.jitter;
    let dome_size = var.dome_size(FULL_BUBBLE_DIAMETER);

    Ellipse::with_center(c + Point::new(2 - tx, 3 - ty), dome_size)
        .into_styled(PrimitiveStyle::with_fill(BUBBLE_SHADOW_COLOUR))
        .draw(display)
        .unwrap();

    let dome_style = PrimitiveStyleBuilder::new()
        .fill_color(var.fill_colour)
        .stroke_color(BUBBLE_RIM_COLOUR)
        .stroke_width(2)
        .build();
    Ellipse::with_center(c, dome_size)
        .into_styled(dome_style)
        .draw(display)
        .unwrap();

    Circle::with_center(
        c + Point::new(-2 + tx, -2 + ty),
        FULL_BUBBLE_DIAMETER - 16,
    )
    .into_styled(PrimitiveStyle::with_fill(BUBBLE_CORE_COLOUR))
    .draw(display)
    .unwrap();

    draw_unpopped_creases(c, var.unpopped_crease, display);

    let spec_center = c + Point::new(-4 + tx * 2, -4 + ty * 2);
    Circle::with_center(spec_center, 11)
        .into_styled(PrimitiveStyle::with_fill(BUBBLE_HIGHLIGHT_COLOUR))
        .draw(display)
        .unwrap();
    Circle::with_center(c + Point::new(9 - tx * 2, 9 - ty * 2), 5)
        .into_styled(PrimitiveStyle::with_fill(BUBBLE_HIGHLIGHT_COLOUR))
        .draw(display)
        .unwrap();
}

fn draw_unpopped_creases<D>(center: Point, variant: usize, display: &mut D)
where
    D: DrawTarget<Color = Rgb565>,
    D::Error: core::fmt::Debug,
{
    let hi_style = PrimitiveStyle::with_stroke(BUBBLE_POPPING_FLASH_COLOUR, 1);
    let sh_style = PrimitiveStyle::with_stroke(BUBBLE_SHADOW_COLOUR, 1);
    let creases: &[(Point, Point)] = match variant % 6 {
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

fn draw_bubble_popping<D>(center: Point, var: BubbleVariation, step: u8, display: &mut D)
where
    D: DrawTarget<Color = Rgb565>,
    D::Error: core::fmt::Debug,
{
    let c = center + var.jitter;
    match step {
        0 => {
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
            Circle::with_center(c, (FULL_CELL_SIZE - 4) as u32)
                .into_styled(PrimitiveStyle::with_stroke(BUBBLE_POPPING_RING_COLOUR, 3))
                .draw(display)
                .unwrap();
            draw_pop_sparks(c, 11, 28, display);
        }
        2 => {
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
            Circle::with_center(c, FULL_BUBBLE_DIAMETER - 2)
                .into_styled(PrimitiveStyle::with_stroke(BUBBLE_RIM_COLOUR, 2))
                .draw(display)
                .unwrap();
            draw_bubble_popped(center, var, display);
        }
        _ => {
            draw_bubble_popped(center, var, display);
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
    for dir in RADIAL_DIRS {
        Line::new(
            center + radial_offset(dir, inner),
            center + radial_offset(dir, outer),
        )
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
    for dir in RADIAL_DIRS {
        Circle::with_center(center + radial_offset(dir, dist), 5)
            .into_styled(dot_style)
            .draw(display)
            .unwrap();
    }
}

fn draw_bubble_popped<D>(center: Point, var: BubbleVariation, display: &mut D)
where
    D: DrawTarget<Color = Rgb565>,
    D::Error: core::fmt::Debug,
{
    let c = center + var.jitter;
    let flat_style = PrimitiveStyleBuilder::new()
        .fill_color(BUBBLE_POPPED_FILL_COLOUR)
        .stroke_color(BUBBLE_POPPED_RIM_COLOUR)
        .stroke_width(1)
        .build();
    Ellipse::with_center(c, var.dome_size(FULL_BUBBLE_DIAMETER - 2))
        .into_styled(flat_style)
        .draw(display)
        .unwrap();
    let crease_style = PrimitiveStyle::with_stroke(BUBBLE_POPPED_RIM_COLOUR, 1);
    let creases: [(Point, Point); 3] = match var.popped_crease % 4 {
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
