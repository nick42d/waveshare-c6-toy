use crate::config_consts::{DISPLAY_W, HEADER_H, MAX_BUBBLES, SHEET_BG_COLOUR};
use crate::grid::{
    BubbleVariation, BubbleVisual, CropOffset, bubble_bounds_rect, bubble_center, playfield_rect,
};
use crate::hardware_controllers::{BatteryInfo, VolumeLevel};
use embedded_graphics::{
    pixelcolor::Rgb565,
    prelude::*,
    primitives::{PrimitiveStyle, Rectangle},
};

pub mod bubble;
pub mod celebration;
pub mod header;

pub use celebration::draw_all_popped_screen;
pub use header::HeaderBar;

#[derive(Clone, PartialEq, Eq, defmt::Format)]
pub enum DisplayState {
    Playing {
        bubbles: [BubbleVisual; MAX_BUBBLES],
        popped_count: u8,
        playable_count: u8,
        sheets_popped: u32,
        sound_enabled: bool,
        volume: VolumeLevel,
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
            volume,
            battery,
            tilt_x,
            tilt_y,
            crop,
            sheet_gen,
        } => {
            // Draw playfield before header so top-row bubbles are cropped cleanly
            // beneath the header bar on boot and full-screen redraws.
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
            if rects_overlap(header_rect(), clip) {
                HeaderBar {
                    popped_count: *popped_count,
                    playable_count: *playable_count,
                    sheets_popped: *sheets_popped,
                    sound_enabled: *sound_enabled,
                    volume: *volume,
                    battery: *battery,
                }
                .draw(display);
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
        if rects_overlap(bubble_bounds_rect(crop, i), pf_clip) {
            bubble::draw_bubble_at(
                bubble_center(crop, i),
                BubbleVariation::for_bubble(sheet_gen, i),
                *visual,
                tilt_x,
                tilt_y,
                display,
            );
        }
    }
}
