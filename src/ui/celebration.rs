use crate::config_consts::{
    BACKGROUND_COLOUR, BUBBLE_RIM_COLOUR, CELEBRATION_TEXT_COLOUR, CONFETTI_COLOURS, DISPLAY_H,
    DISPLAY_W, HEADER_ACCENT_COLOUR, HEADER_BG_COLOUR, HEADER_TEXT_COLOUR,
};
use core::fmt::Write;
use embedded_graphics::{
    mono_font::{MonoTextStyle, ascii::FONT_10X20},
    pixelcolor::Rgb565,
    prelude::*,
    primitives::{
        Circle, Line, PrimitiveStyle, PrimitiveStyleBuilder, Rectangle, RoundedRectangle,
    },
    text::{Alignment, Text},
};

const CARD_X: i32 = 50;
const CARD_Y: i32 = 96;
const CARD_W: u32 = 380;
const CARD_H: u32 = 288;
const CARD_INSET: i32 = 6;
const CARD_OUTER_RADIUS: u32 = 18;
const CARD_INNER_RADIUS: u32 = 14;
const CARD_SHADOW_COLOUR: Rgb565 = Rgb565::BLACK;
const CARD_SHADOW_BASE_Y: i32 = 4;
const CARD_SHADOW_PX_PER_STEP: i32 = 2;
const CARD_PARALLAX_PX_PER_STEP: i32 = 1;
const CONFETTI_DEPTH_LAYERS: i32 = 3;
const CONFETTI_TILT_PX_PER_STEP: i32 = 5;
const CONFETTI_FALL_PX_PER_TICK: i32 = 2;
const CONFETTI_SWAY_OFFSETS: [i32; 8] = [0, 4, 7, 4, 0, -4, -7, -4];
const CONFETTI_SWAY_TICK_DIV: usize = 2;
const CONFETTI_TUMBLE_TICK_DIV: usize = 3;
const SPARKLE_TICK_DIV: usize = 4;
const SPARKLE_ARM_PX: i32 = 5;
const TITLE_SPARKLE_OFFSET_X: i32 = 82;
const PROMPT_PULSE_TICK_DIV: usize = 10;
const BORDER_PULSE_TICK_DIV: usize = 8;
const TITLE_Y: i32 = 140;
const LAST_TIME_Y: i32 = 182;
const BEST_TIME_Y: i32 = 212;
const NEW_BEST_Y: i32 = 242;
const TOTALS_Y: i32 = 286;
const PROMPT_Y: i32 = 338;

#[derive(Copy, Clone, PartialEq, Eq, defmt::Format)]
pub struct CelebrationScreen {
    pub sheets_popped: u32,
    pub total_popped: u32,
    pub last_clear_ms: Option<u32>,
    pub best_clear_ms: Option<u32>,
    pub is_new_best: bool,
    pub tilt_x: i8,
    pub tilt_y: i8,
    pub anim_tick: u16,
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

fn format_duration_line(buf: &mut heapless::String<28>, label: &str, ms: u32) {
    buf.clear();
    let secs = ms / 1000;
    let hundredths = (ms % 1000) / 10;
    core::write!(buf, "{label}: {secs}.{hundredths:02}s").unwrap();
}

fn draw_confetti<D>(tilt_x: i8, tilt_y: i8, anim_tick: u16, display: &mut D)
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
    let sway_idx = usize::from(anim_tick) / CONFETTI_SWAY_TICK_DIV;
    let tumble_idx = usize::from(anim_tick) / CONFETTI_TUMBLE_TICK_DIV;
    for (idx, &(x, y, size)) in SPOTS.iter().enumerate() {
        let depth = (idx as i32 % CONFETTI_DEPTH_LAYERS) + 1;
        let sway = CONFETTI_SWAY_OFFSETS[(sway_idx + idx) % CONFETTI_SWAY_OFFSETS.len()];
        let fall = i32::from(anim_tick) * depth * CONFETTI_FALL_PX_PER_TICK;
        let px = (x + sway - i32::from(tilt_x) * depth * CONFETTI_TILT_PX_PER_STEP)
            .rem_euclid(i32::from(DISPLAY_W));
        let py = (y + fall - i32::from(tilt_y) * depth * CONFETTI_TILT_PX_PER_STEP)
            .rem_euclid(i32::from(DISPLAY_H));
        let colour = CONFETTI_COLOURS[idx % CONFETTI_COLOURS.len()];
        let phase = (tumble_idx + idx).is_multiple_of(2);
        if idx % 2 == 0 {
            let diameter = if phase { size } else { size + 2 };
            Circle::with_center(Point::new(px, py), diameter)
                .into_styled(PrimitiveStyle::with_fill(colour))
                .draw(display)
                .unwrap();
        } else {
            let rect_size = if phase {
                Size::new(size + 4, size)
            } else {
                Size::new(size, size + 4)
            };
            Rectangle::with_center(Point::new(px, py), rect_size)
                .into_styled(PrimitiveStyle::with_fill(colour))
                .draw(display)
                .unwrap();
        }
    }
}

fn draw_sparkle<D>(center: Point, diagonal: bool, colour: Rgb565, display: &mut D)
where
    D: DrawTarget<Color = Rgb565>,
    D::Error: core::fmt::Debug,
{
    let style = PrimitiveStyle::with_stroke(colour, 2);
    let (a, b) = if diagonal {
        let arm = SPARKLE_ARM_PX - 1;
        (Point::new(arm, arm), Point::new(arm, -arm))
    } else {
        (
            Point::new(SPARKLE_ARM_PX, 0),
            Point::new(0, SPARKLE_ARM_PX),
        )
    };
    Line::new(center - a, center + a)
        .into_styled(style)
        .draw(display)
        .unwrap();
    Line::new(center - b, center + b)
        .into_styled(style)
        .draw(display)
        .unwrap();
}

fn draw_all_popped_card<D>(
    card_offset: Point,
    shadow_offset: Point,
    inner_border_colour: Rgb565,
    display: &mut D,
) where
    D: DrawTarget<Color = Rgb565>,
    D::Error: core::fmt::Debug,
{
    let shadow = Rectangle::new(
        Point::new(CARD_X, CARD_Y) + shadow_offset,
        Size::new(CARD_W, CARD_H),
    );
    RoundedRectangle::with_equal_corners(shadow, Size::new(CARD_OUTER_RADIUS, CARD_OUTER_RADIUS))
        .into_styled(PrimitiveStyle::with_fill(CARD_SHADOW_COLOUR))
        .draw(display)
        .unwrap();

    let outer = Rectangle::new(
        Point::new(CARD_X, CARD_Y) + card_offset,
        Size::new(CARD_W, CARD_H),
    );
    let outer_style = PrimitiveStyleBuilder::new()
        .fill_color(HEADER_BG_COLOUR)
        .stroke_color(BUBBLE_RIM_COLOUR)
        .stroke_width(3)
        .build();
    RoundedRectangle::with_equal_corners(outer, Size::new(CARD_OUTER_RADIUS, CARD_OUTER_RADIUS))
        .into_styled(outer_style)
        .draw(display)
        .unwrap();

    let inner = Rectangle::new(
        Point::new(CARD_X + CARD_INSET, CARD_Y + CARD_INSET) + card_offset,
        Size::new(
            CARD_W - (CARD_INSET as u32) * 2,
            CARD_H - (CARD_INSET as u32) * 2,
        ),
    );
    RoundedRectangle::with_equal_corners(inner, Size::new(CARD_INNER_RADIUS, CARD_INNER_RADIUS))
        .into_styled(PrimitiveStyle::with_stroke(inner_border_colour, 1))
        .draw(display)
        .unwrap();
}

impl CelebrationScreen {
    pub fn draw<D>(&self, display: &mut D)
    where
        D: DrawTarget<Color = Rgb565>,
        D::Error: core::fmt::Debug,
    {
        let card_offset = Point::new(
            i32::from(self.tilt_x) * CARD_PARALLAX_PX_PER_STEP,
            i32::from(self.tilt_y) * CARD_PARALLAX_PX_PER_STEP,
        );
        let shadow_offset = Point::new(
            -i32::from(self.tilt_x) * CARD_SHADOW_PX_PER_STEP,
            -i32::from(self.tilt_y) * CARD_SHADOW_PX_PER_STEP + CARD_SHADOW_BASE_Y,
        );
        let inner_border_colour =
            if (usize::from(self.anim_tick) / BORDER_PULSE_TICK_DIV).is_multiple_of(2) {
                HEADER_ACCENT_COLOUR
            } else if self.is_new_best {
                CELEBRATION_TEXT_COLOUR
            } else {
                BUBBLE_RIM_COLOUR
            };

        display.clear(BACKGROUND_COLOUR).unwrap();
        draw_confetti(self.tilt_x, self.tilt_y, self.anim_tick, display);
        draw_all_popped_card(card_offset, shadow_offset, inner_border_colour, display);

        let cx = DISPLAY_W as i32 / 2;

        draw_centered_line(
            "ALL POPPED!",
            Point::new(cx, TITLE_Y) + card_offset,
            CELEBRATION_TEXT_COLOUR,
            display,
        );

        let sparkle_phase =
            (usize::from(self.anim_tick) / SPARKLE_TICK_DIV).is_multiple_of(2);
        draw_sparkle(
            Point::new(cx - TITLE_SPARKLE_OFFSET_X, TITLE_Y - 6) + card_offset,
            sparkle_phase,
            CELEBRATION_TEXT_COLOUR,
            display,
        );
        draw_sparkle(
            Point::new(cx + TITLE_SPARKLE_OFFSET_X, TITLE_Y - 6) + card_offset,
            !sparkle_phase,
            CELEBRATION_TEXT_COLOUR,
            display,
        );

        let mut line_buf = heapless::String::<28>::new();
        if let Some(ms) = self.last_clear_ms {
            format_duration_line(&mut line_buf, "Time", ms);
            draw_centered_line(
                &line_buf,
                Point::new(cx, LAST_TIME_Y) + card_offset,
                HEADER_TEXT_COLOUR,
                display,
            );
        }

        if let Some(best_ms) = self.best_clear_ms {
            format_duration_line(&mut line_buf, "Best", best_ms);
            let best_colour = if self.is_new_best {
                CELEBRATION_TEXT_COLOUR
            } else {
                HEADER_ACCENT_COLOUR
            };
            draw_centered_line(
                &line_buf,
                Point::new(cx, BEST_TIME_Y) + card_offset,
                best_colour,
                display,
            );
        }

        if self.is_new_best {
            draw_centered_line(
                "NEW BEST!",
                Point::new(cx, NEW_BEST_Y) + card_offset,
                CELEBRATION_TEXT_COLOUR,
                display,
            );
        }

        line_buf.clear();
        core::write!(
            &mut line_buf,
            "Sheets: {}  Pops: {}",
            self.sheets_popped,
            self.total_popped
        )
        .unwrap();
        draw_centered_line(
            &line_buf,
            Point::new(cx, TOTALS_Y) + card_offset,
            HEADER_TEXT_COLOUR,
            display,
        );

        let prompt_colour =
            if (usize::from(self.anim_tick) / PROMPT_PULSE_TICK_DIV).is_multiple_of(2) {
                HEADER_ACCENT_COLOUR
            } else {
                HEADER_TEXT_COLOUR
            };
        draw_centered_line(
            "Shake to reset",
            Point::new(cx, PROMPT_Y) + card_offset,
            prompt_colour,
            display,
        );
    }
}
