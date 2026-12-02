use crate::config_consts::{
    BUBBLE_CORE_COLOUR, BUBBLE_HIGHLIGHT_COLOUR, BUBBLE_POPPED_FILL_COLOUR,
    BUBBLE_POPPED_RIM_COLOUR, BUBBLE_POPPING_FLASH_COLOUR, BUBBLE_POPPING_RING_COLOUR,
    BUBBLE_POPPING_SPARK_COLOUR, BUBBLE_RIM_COLOUR, BUBBLE_SHADOW_COLOUR, FULL_BUBBLE_DIAMETER,
    FULL_CELL_SIZE, INFLATE_SCALES_PCT,
};
use crate::grid::{Bubble, BubbleVisual, PoppedCrease, UnpoppedCrease};
use embedded_graphics::{
    pixelcolor::Rgb565,
    prelude::*,
    primitives::{Circle, Ellipse, Line, PrimitiveStyle, PrimitiveStyleBuilder},
};

const RIM_INSET_PX: i32 = 3;
const UNPOPPED_CORE_INSET: u32 = 20;
const SPEC_DIAMETER: u32 = 13;
const SPEC_MIN_DIAMETER: u32 = 5;
const BOUNCE_DIAMETER: u32 = 6;
const SHADOW_BASE_OFFSET: Point = Point::new(2, 3);
const CORE_BASE_OFFSET: Point = Point::new(-2, -2);
const SPEC_BASE_OFFSET: Point = Point::new(-3, -3);
const BOUNCE_BASE_OFFSET: Point = Point::new(6, 6);
const POP_FLASH_EXTRA: u32 = 4;
const POP_SPARK_INNER: i32 = 13;
const POP_SPARK_OUTER: i32 = 33;
const POP_SPARK_DOT_DIST: i32 = 31;
const INFLATE_MIN_DIAMETER: u32 = 20;
const INFLATE_SHADOW_STEP: u8 = 1;
const INFLATE_CORE_STEP: u8 = 1;
const INFLATE_SPEC_STEP: u8 = 2;
const INFLATE_BOUNCE_STEP: u8 = 5;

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
            draw_bubble_inflating(center, bubble.style, step, tilt_x, tilt_y, display)
        }
    }
}

struct DomeLayers {
    rim_width: u32,
    shadow: bool,
    core_diameter: Option<u32>,
    spec_diameter: Option<u32>,
    bounce: bool,
    creases: bool,
}

fn inflate_layers(step: u8, scale: u32, diameter: u32) -> DomeLayers {
    DomeLayers {
        rim_width: if step == 0 { 1 } else { 2 },
        shadow: step >= INFLATE_SHADOW_STEP,
        core_diameter: (step >= INFLATE_CORE_STEP).then_some(diameter * 2 / 3),
        spec_diameter: (step >= INFLATE_SPEC_STEP)
            .then_some((SPEC_DIAMETER * scale / 100).clamp(SPEC_MIN_DIAMETER, SPEC_DIAMETER)),
        bounce: step >= INFLATE_BOUNCE_STEP,
        creases: false,
    }
}

fn draw_bubble_inflating<D>(
    center: Point,
    style: crate::grid::BubbleStyle,
    step: u8,
    tilt_x: i8,
    tilt_y: i8,
    display: &mut D,
) where
    D: DrawTarget<Color = Rgb565>,
    D::Error: core::fmt::Debug,
{
    let scale = INFLATE_SCALES_PCT
        .get(step as usize)
        .copied()
        .unwrap_or(100);
    let diameter = (FULL_BUBBLE_DIAMETER * scale / 100).max(INFLATE_MIN_DIAMETER);
    let layers = inflate_layers(step, scale, diameter);
    draw_dome_layers(center, style, diameter, tilt_x, tilt_y, layers, display);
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
    let layers = DomeLayers {
        rim_width: 2,
        shadow: true,
        core_diameter: Some(FULL_BUBBLE_DIAMETER - UNPOPPED_CORE_INSET),
        spec_diameter: Some(SPEC_DIAMETER),
        bounce: true,
        creases: true,
    };
    draw_dome_layers(
        center,
        style,
        FULL_BUBBLE_DIAMETER,
        tilt_x,
        tilt_y,
        layers,
        display,
    );
}

fn draw_dome_layers<D>(
    center: Point,
    style: crate::grid::BubbleStyle,
    diameter: u32,
    tilt_x: i8,
    tilt_y: i8,
    layers: DomeLayers,
    display: &mut D,
) where
    D: DrawTarget<Color = Rgb565>,
    D::Error: core::fmt::Debug,
{
    let tx = tilt_x as i32;
    let ty = tilt_y as i32;
    let c = center + style.jitter();
    let dome_size = style.dome_size(diameter);
    let inner_rx = dome_size.width as i32 / 2 - RIM_INSET_PX;
    let inner_ry = dome_size.height as i32 / 2 - RIM_INSET_PX;

    if layers.shadow {
        Ellipse::with_center(c + SHADOW_BASE_OFFSET - Point::new(tx, ty), dome_size)
            .into_styled(PrimitiveStyle::with_fill(BUBBLE_SHADOW_COLOUR))
            .draw(display)
            .unwrap();
    }

    let dome_style = PrimitiveStyleBuilder::new()
        .fill_color(style.tint.colour())
        .stroke_color(BUBBLE_RIM_COLOUR)
        .stroke_width(layers.rim_width)
        .build();
    Ellipse::with_center(c, dome_size)
        .into_styled(dome_style)
        .draw(display)
        .unwrap();

    if let Some(core_diameter) = layers.core_diameter {
        let core_radius = core_diameter as i32 / 2;
        let core_offset = clamp_offset_to_ellipse(
            CORE_BASE_OFFSET + Point::new(tx, ty),
            inner_rx - core_radius,
            inner_ry - core_radius,
        );
        Circle::with_center(c + core_offset, core_diameter)
            .into_styled(PrimitiveStyle::with_fill(BUBBLE_CORE_COLOUR))
            .draw(display)
            .unwrap();
    }

    if layers.creases {
        draw_unpopped_creases(c, style.unpopped_crease, display);
    }

    if let Some(spec_diameter) = layers.spec_diameter {
        let spec_radius = spec_diameter as i32 / 2 + 1;
        let spec_offset = clamp_offset_to_ellipse(
            SPEC_BASE_OFFSET + Point::new(tx * 2, ty * 2),
            inner_rx - spec_radius,
            inner_ry - spec_radius,
        );
        Circle::with_center(c + spec_offset, spec_diameter)
            .into_styled(PrimitiveStyle::with_fill(BUBBLE_HIGHLIGHT_COLOUR))
            .draw(display)
            .unwrap();
    }

    if layers.bounce {
        let bounce_radius = BOUNCE_DIAMETER as i32 / 2;
        let bounce_offset = clamp_offset_to_ellipse(
            BOUNCE_BASE_OFFSET - Point::new(tx * 2, ty * 2),
            inner_rx - bounce_radius,
            inner_ry - bounce_radius,
        );
        Circle::with_center(c + bounce_offset, BOUNCE_DIAMETER)
            .into_styled(PrimitiveStyle::with_fill(BUBBLE_HIGHLIGHT_COLOUR))
            .draw(display)
            .unwrap();
    }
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
            Circle::with_center(c, FULL_BUBBLE_DIAMETER + POP_FLASH_EXTRA)
                .into_styled(style)
                .draw(display)
                .unwrap();
        }
        1 => {
            Circle::with_center(c, (FULL_CELL_SIZE - 4) as u32)
                .into_styled(PrimitiveStyle::with_stroke(BUBBLE_POPPING_RING_COLOUR, 3))
                .draw(display)
                .unwrap();
            draw_pop_sparks(c, POP_SPARK_INNER, POP_SPARK_OUTER, display);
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
            draw_pop_spark_dots(c, POP_SPARK_DOT_DIST, display);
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
