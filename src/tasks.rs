use crate::bubble_wrap_ui::{
    DisplayState, bubble_cell_rect, draw, draw_bubble, draw_header, header_rect,
};
use crate::config_consts::TOUCH_POLL_INTERVAL;
use crate::hardware_controllers::{
    Co5300DisplayController, Cst9220TouchController, SharedI2cBus, StripFramebuffer,
};
use crate::state::effect::{Event, TouchEvent};
use crate::{DISPLAY_SIGNAL, MESSAGE_CHANNEL_SIZE};
use defmt::{info, warn};
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::channel::Sender;
use embassy_time::Timer;
use esp_hal::gpio::{Input, Output};
use esp_hal::spi::master::Spi;

#[embassy_executor::task]
pub async fn display_manager(
    spi: Spi<'static, esp_hal::Blocking>,
    fb: &'static mut StripFramebuffer,
) {
    let mut display = Co5300DisplayController::new(spi, fb);
    display.init().await;
    info!("AMOLED initialized");

    let mut last_drawn: Option<DisplayState> = None;

    loop {
        let next_frame = DISPLAY_SIGNAL.wait().await;

        match (&last_drawn, &next_frame) {
            (
                Some(DisplayState::Playing {
                    bubbles: prev_bubbles,
                    popped_count: prev_popped,
                    sheets_popped: prev_sheets,
                    sound_enabled: prev_sound,
                }),
                DisplayState::Playing {
                    bubbles,
                    popped_count,
                    sheets_popped,
                    sound_enabled,
                },
            ) => {
                if prev_popped != popped_count
                    || prev_sheets != sheets_popped
                    || prev_sound != sound_enabled
                {
                    display.draw_region(header_rect(), |target| {
                        draw_header(*popped_count, *sheets_popped, target);
                    });
                }
                for (i, (prev, curr)) in prev_bubbles.iter().zip(bubbles.iter()).enumerate() {
                    if prev != curr {
                        display.draw_region(bubble_cell_rect(i), |target| {
                            draw_bubble(i, *curr, target);
                        });
                    }
                }
            }
            _ => {
                display.draw_full_screen(|target| draw(&next_frame, target));
            }
        }

        last_drawn = Some(next_frame);
    }
}

#[allow(
    clippy::large_stack_frames,
    reason = "embassy task future lives in static arena"
)]
#[embassy_executor::task]
pub async fn touch_manager(
    i2c_bus: &'static SharedI2cBus,
    rst_pin: Output<'static>,
    mut int_pin: Input<'static>,
    tx: Sender<'static, CriticalSectionRawMutex, Event, MESSAGE_CHANNEL_SIZE>,
) {
    let mut touch = Cst9220TouchController::new(rst_pin);
    touch.reset().await;
    info!("CST9220 touch initialized");

    loop {
        int_pin.wait_for_falling_edge().await;
        let mut was_touching = false;

        loop {
            let res = {
                let mut i2c = i2c_bus.lock().await;
                touch.read_touches(&mut i2c).await
            };
            match res {
                Ok(points) if !points.is_empty() => {
                    was_touching = true;
                    for pt in points {
                        tx.send(Event::Touch(TouchEvent::Point { x: pt.x, y: pt.y }))
                            .await;
                    }
                }
                Ok(_) => {
                    if was_touching {
                        tx.send(Event::Touch(TouchEvent::Released)).await;
                    }
                    break;
                }
                Err(e) => {
                    warn!("CST9220 I2C read error: {}", e);
                    if was_touching {
                        tx.send(Event::Touch(TouchEvent::Released)).await;
                    }
                    break;
                }
            }
            Timer::after(TOUCH_POLL_INTERVAL).await;
        }
    }
}
