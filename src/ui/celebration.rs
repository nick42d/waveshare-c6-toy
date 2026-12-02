use crate::config_consts::{
    BACKGROUND_COLOUR, BUBBLE_RIM_COLOUR, CELEBRATION_TEXT_COLOUR, CONFETTI_COLOURS, DISPLAY_W,
    HEADER_ACCENT_COLOUR, HEADER_BG_COLOUR, HEADER_TEXT_COLOUR,
};
use core::fmt::Write;
use embedded_graphics::{
    mono_font::{MonoTextStyle, ascii::FONT_10X20},
    pixelcolor::Rgb565,
    prelude::*,
    primitives::{Circle, PrimitiveStyle, PrimitiveStyleBuilder, Rectangle, RoundedRectangle},
    text::{Alignment, Text},
};

const CARD_X: i32 = 50;
const CARD_Y: i32 = 96;
const CARD_W: u32 = 380;
const CARD_H: u32 = 288;
const CARD_INSET: i32 = 6;
const CARD_OUTER_RADIUS: u32 = 18;
const CARD_INNER_RADIUS: u32 = 14;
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
    let outer = Rectangle::new(Point::new(CARD_X, CARD_Y), Size::new(CARD_W, CARD_H));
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
        Point::new(CARD_X + CARD_INSET, CARD_Y + CARD_INSET),
        Size::new(
            CARD_W - (CARD_INSET as u32) * 2,
            CARD_H - (CARD_INSET as u32) * 2,
        ),
    );
    RoundedRectangle::with_equal_corners(inner, Size::new(CARD_INNER_RADIUS, CARD_INNER_RADIUS))
        .into_styled(PrimitiveStyle::with_stroke(HEADER_ACCENT_COLOUR, 1))
        .draw(display)
        .unwrap();
}

impl CelebrationScreen {
    pub fn draw<D>(&self, display: &mut D)
    where
        D: DrawTarget<Color = Rgb565>,
        D::Error: core::fmt::Debug,
    {
        display.clear(BACKGROUND_COLOUR).unwrap();
        draw_confetti(display);
        draw_all_popped_card(display);

        let cx = DISPLAY_W as i32 / 2;

        draw_centered_line(
            "ALL POPPED!",
            Point::new(cx, TITLE_Y),
            CELEBRATION_TEXT_COLOUR,
            display,
        );

        let mut line_buf = heapless::String::<28>::new();
        if let Some(ms) = self.last_clear_ms {
            format_duration_line(&mut line_buf, "Time", ms);
            draw_centered_line(
                &line_buf,
                Point::new(cx, LAST_TIME_Y),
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
            draw_centered_line(&line_buf, Point::new(cx, BEST_TIME_Y), best_colour, display);
        }

        if self.is_new_best {
            draw_centered_line(
                "NEW BEST!",
                Point::new(cx, NEW_BEST_Y),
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
        draw_centered_line(&line_buf, Point::new(cx, TOTALS_Y), HEADER_TEXT_COLOUR, display);

        draw_centered_line(
            "Shake to reset",
            Point::new(cx, PROMPT_Y),
            HEADER_ACCENT_COLOUR,
            display,
        );
    }
}
