use crate::config_consts::{
    BUBBLE_CORE_COLOUR, BUBBLE_FILL_COLOUR, BUBBLE_HIGHLIGHT_COLOUR, BUBBLE_POPPED_FILL_COLOUR,
    BUBBLE_POPPED_RIM_COLOUR, BUBBLE_POPPING_FLASH_COLOUR, BUBBLE_POPPING_RING_COLOUR,
    BUBBLE_POPPING_SPARK_COLOUR, BUBBLE_RIM_COLOUR, BUBBLE_SHADOW_COLOUR, FULL_BUBBLE_DIAMETER,
    FULL_CELL_SIZE,
};
use crate::grid::{Bubble, BubbleVisual, PoppedCrease, UnpoppedCrease};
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
    bubble: Bubble,
    tilt_x: i8,
    tilt_y: i8,
    display: &mut D,
) where
    D: DrawTarget<Color = Rgb565>,
    D::Error: core::fmt::Debug,
{
    match bubble.visual {
        BubbleVisual::Unpopped => {
            draw_bubble_unpopped(center, bubble.style, tilt_x, tilt_y, display)
        }
        BubbleVisual::Popping(step) => draw_bubble_popping(center, bubble.style, step, display),
        BubbleVisual::Popped => draw_bubble_popped(center, bubble.style, display),
        BubbleVisual::Inflating(step) => {
            draw_bubble_inflating(center + bubble.style.jitter(), step, tilt_x, tilt_y, display)
        }
    }
}

fn draw_bubble_inflating<D>(
    center: Point,
    step: u8,
    tilt_x: i8,
    tilt_y: i8,
    display: &mut D,
) where
    D: DrawTarget<Color = Rgb565>,
    D::Error: core::fmt::Debug,
{
    let tx = tilt_x as i32;
    let ty = tilt_y as i32;
    match step {
        0 => {
            let style = PrimitiveStyleBuilder::new()
                .fill_color(BUBBLE_FILL_COLOUR)
                .stroke_color(BUBBLE_RIM_COLOUR)
                .stroke_width(1)
                .build();
            Circle::with_center(center, 26)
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
            Circle::with_center(center, 48)
                .into_styled(style)
                .draw(display)
                .unwrap();
            let inner_r = 48 / 2 - 3;
            let core_offset =
                clamp_offset_to_ellipse(Point::new(-2 + tx, -2 + ty), inner_r - 16, inner_r - 16);
            Circle::with_center(center + core_offset, 32)
                .into_styled(PrimitiveStyle::with_fill(BUBBLE_CORE_COLOUR))
                .draw(display)
                .unwrap();
        }
        _ => {
            let outer_diameter = FULL_BUBBLE_DIAMETER + 4;
            let style = PrimitiveStyleBuilder::new()
                .fill_color(BUBBLE_CORE_COLOUR)
                .stroke_color(BUBBLE_HIGHLIGHT_COLOUR)
                .stroke_width(2)
                .build();
            Circle::with_center(center, outer_diameter)
                .into_styled(style)
                .draw(display)
                .unwrap();
            let inner_r = outer_diameter as i32 / 2 - 3;
            let spec_offset = clamp_offset_to_ellipse(
                Point::new(-3 + tx * 2, -3 + ty * 2),
                inner_r - 7,
                inner_r - 7,
            );
            Circle::with_center(center + spec_offset, 13)
                .into_styled(PrimitiveStyle::with_fill(BUBBLE_HIGHLIGHT_COLOUR))
                .draw(display)
                .unwrap();
        }
    }
}

fn clamp_offset_to_ellipse(offset: Point, max_rx: i32, max_ry: i32) -> Point {
    if max_rx <= 0 || max_ry <= 0 {
        return Point::zero();
    }
    let rx = max_rx as i64;
    let ry = max_ry as i64;
    let lhs = (offset.x as i64 * ry).pow(2) + (offset.y as i64 * rx).pow(2);
    let limit = rx * ry;
    if lhs <= limit * limit {
        return offset;
    }
    let norm = ((lhs as u64).isqrt() + 1) as i64;
    Point::new(
        ((offset.x as i64 * limit) / norm) as i32,
        ((offset.y as i64 * limit) / norm) as i32,
    )
}

fn draw_bubble_unpopped<D>(
    center: Point,
    style: crate::grid::BubbleStyle,
    tilt_x: i8,
    tilt_y: i8,
    display: &mut D,
) where
    D: DrawTarget<Color = Rgb565>,
    D::Error: core::fmt::Debug,
{
    let tx = tilt_x as i32;
    let ty = tilt_y as i32;
    let c = center + style.jitter();
    let dome_size = style.dome_size(FULL_BUBBLE_DIAMETER);
    let inner_rx = dome_size.width as i32 / 2 - 3;
    let inner_ry = dome_size.height as i32 / 2 - 3;

    Ellipse::with_center(c + Point::new(2 - tx, 3 - ty), dome_size)
        .into_styled(PrimitiveStyle::with_fill(BUBBLE_SHADOW_COLOUR))
        .draw(display)
        .unwrap();

    let dome_style = PrimitiveStyleBuilder::new()
        .fill_color(style.tint.colour())
        .stroke_color(BUBBLE_RIM_COLOUR)
        .stroke_width(2)
        .build();
    Ellipse::with_center(c, dome_size)
        .into_styled(dome_style)
        .draw(display)
        .unwrap();

    let core_diameter = FULL_BUBBLE_DIAMETER - 20;
    let core_radius = core_diameter as i32 / 2;
    let core_offset = clamp_offset_to_ellipse(
        Point::new(-2 + tx, -2 + ty),
        inner_rx - core_radius,
        inner_ry - core_radius,
    );
    Circle::with_center(c + core_offset, core_diameter)
        .into_styled(PrimitiveStyle::with_fill(BUBBLE_CORE_COLOUR))
        .draw(display)
        .unwrap();

    draw_unpopped_creases(c, style.unpopped_crease, display);

    let spec_offset = clamp_offset_to_ellipse(
        Point::new(-3 + tx * 2, -3 + ty * 2),
        inner_rx - 7,
        inner_ry - 7,
    );
    Circle::with_center(c + spec_offset, 13)
        .into_styled(PrimitiveStyle::with_fill(BUBBLE_HIGHLIGHT_COLOUR))
        .draw(display)
        .unwrap();

    let bounce_offset = clamp_offset_to_ellipse(
        Point::new(6 - tx * 2, 6 - ty * 2),
        inner_rx - 3,
        inner_ry - 3,
    );
    Circle::with_center(c + bounce_offset, 6)
        .into_styled(PrimitiveStyle::with_fill(BUBBLE_HIGHLIGHT_COLOUR))
        .draw(display)
        .unwrap();
}

fn draw_unpopped_creases<D>(center: Point, variant: UnpoppedCrease, display: &mut D)
where
    D: DrawTarget<Color = Rgb565>,
    D::Error: core::fmt::Debug,
{
    let hi_style = PrimitiveStyle::with_stroke(BUBBLE_POPPING_FLASH_COLOUR, 1);
    let sh_style = PrimitiveStyle::with_stroke(BUBBLE_SHADOW_COLOUR, 1);
    let creases: &[(Point, Point)] = match variant {
        UnpoppedCrease::DiagonalPair => &[
            (Point::new(-16, 4), Point::new(-5, 16)),
            (Point::new(5, -17), Point::new(17, -6)),
        ],
        UnpoppedCrease::TopArcBottom => &[
            (Point::new(-14, -12), Point::new(-2, -18)),
            (Point::new(3, 15), Point::new(16, 6)),
            (Point::new(-16, 8), Point::new(-9, 14)),
        ],
        UnpoppedCrease::LeftSweep => &[
            (Point::new(-17, -4), Point::new(-6, 13)),
            (Point::new(8, -14), Point::new(16, 2)),
        ],
        UnpoppedCrease::ThreeCorner => &[
            (Point::new(-11, -15), Point::new(4, -17)),
            (Point::new(-15, 7), Point::new(-3, 16)),
            (Point::new(9, 10), Point::new(17, -2)),
        ],
        UnpoppedCrease::CrossSweep => &[
            (Point::new(-17, 2), Point::new(-8, -13)),
            (Point::new(2, 16), Point::new(16, 8)),
        ],
        UnpoppedCrease::BottomArcTop => &[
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

fn draw_bubble_popping<D>(center: Point, style: crate::grid::BubbleStyle, step: u8, display: &mut D)
where
    D: DrawTarget<Color = Rgb565>,
    D::Error: core::fmt::Debug,
{
    let c = center + style.jitter();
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
            draw_pop_sparks(c, 13, 33, display);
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
            draw_pop_spark_dots(c, 31, display);
        }
        3 => {
            Circle::with_center(c, FULL_BUBBLE_DIAMETER - 2)
                .into_styled(PrimitiveStyle::with_stroke(BUBBLE_RIM_COLOUR, 2))
                .draw(display)
                .unwrap();
            draw_bubble_popped(center, style, display);
        }
        _ => {
            draw_bubble_popped(center, style, display);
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

fn draw_bubble_popped<D>(center: Point, style: crate::grid::BubbleStyle, display: &mut D)
where
    D: DrawTarget<Color = Rgb565>,
    D::Error: core::fmt::Debug,
{
    let c = center + style.jitter();
    let flat_style = PrimitiveStyleBuilder::new()
        .fill_color(BUBBLE_POPPED_FILL_COLOUR)
        .stroke_color(BUBBLE_POPPED_RIM_COLOUR)
        .stroke_width(1)
        .build();
    Ellipse::with_center(c, style.dome_size(FULL_BUBBLE_DIAMETER - 2))
        .into_styled(flat_style)
        .draw(display)
        .unwrap();
    let crease_style = PrimitiveStyle::with_stroke(BUBBLE_POPPED_RIM_COLOUR, 1);
    let creases: [(Point, Point); 3] = match style.popped_crease {
        PoppedCrease::CrossSlash => [
            (Point::new(-16, -7), Point::new(15, 7)),
            (Point::new(-10, 14), Point::new(12, -14)),
            (Point::new(-17, 4), Point::new(3, -16)),
        ],
        PoppedCrease::WideX => [
            (Point::new(-14, -14), Point::new(16, 11)),
            (Point::new(-17, 5), Point::new(14, -4)),
            (Point::new(-4, 17), Point::new(8, -16)),
        ],
        PoppedCrease::VerticalSplit => [
            (Point::new(-7, -17), Point::new(8, 16)),
            (Point::new(-17, -3), Point::new(16, 4)),
            (Point::new(-12, 12), Point::new(15, -11)),
        ],
        PoppedCrease::SkewedStar => [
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
