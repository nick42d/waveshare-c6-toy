use crate::config_consts::{DISPLAY_W, HEADER_H, MAX_BUBBLES, SHEET_BG_COLOUR};
use crate::grid::{Bubble, CropOffset, bubble_bounds_rect, bubble_center, playfield_rect};
use embedded_graphics::{
    pixelcolor::Rgb565,
    prelude::*,
    primitives::{PrimitiveStyle, Rectangle},
};

pub mod bubble;
pub mod celebration;
pub mod header;

pub use celebration::CelebrationScreen;
pub use header::{HeaderBar, HeaderState};

#[derive(Clone, PartialEq, Eq, defmt::Format)]
pub enum DisplayState {
    Playing {
        bubbles: alloc::boxed::Box<[Bubble; MAX_BUBBLES]>,
        header: HeaderState,
        tilt_x: i8,
        tilt_y: i8,
        crop: CropOffset,
        sheet_gen: u32,
    },
    AllPopped(CelebrationScreen),
}

pub const fn header_rect() -> Rectangle {
    Rectangle::new(Point::zero(), Size::new(DISPLAY_W as u32, HEADER_H))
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
            header,
            tilt_x,
            tilt_y,
            crop,
            sheet_gen: _,
        } => {
            // Draw playfield before header so top-row bubbles are cropped cleanly
            // beneath the header bar on boot and full-screen redraws.
            let pf_clip = clip.intersection(&playfield_rect());
            if pf_clip.size.width > 0 && pf_clip.size.height > 0 {
                draw_playfield(*crop, bubbles, *tilt_x, *tilt_y, pf_clip, display);
            }
            if rects_overlap(header_rect(), clip) {
                HeaderBar(*header).draw(display);
            }
        }
        DisplayState::AllPopped(celebration) => {
            celebration.draw(display);
        }
    }
}

pub fn draw_playfield<D>(
    crop: CropOffset,
    bubbles: &[Bubble; MAX_BUBBLES],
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
    for (i, bubble) in bubbles.iter().enumerate() {
        if rects_overlap(bubble_bounds_rect(crop, i), pf_clip) {
            bubble::draw_bubble_at(
                bubble_center(crop, i),
                *bubble,
                tilt_x,
                tilt_y,
                display,
            );
        }
    }
}
