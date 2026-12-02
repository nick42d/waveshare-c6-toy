use crate::bubble_wrap_ui::{
    BubbleVisual, DisplayState, bubble_bounds_rect, draw, draw_header, draw_playfield,
    header_rect, playfield_rect,
};
use crate::config_consts::{
    BATTERY_POLL_INTERVAL, BUTTON_DEBOUNCE_DUR, DISPLAY_MIN_FRAME_INTERVAL, DISPLAY_W,
    SHAKE_COOLDOWN_DUR, SHAKE_POLL_INTERVAL, TILT_HYSTERESIS_LSB, TILT_STEP_LSB,
    TILT_UPDATE_INTERVAL, TOUCH_POLL_INTERVAL,
};
use crate::hardware_controllers::{
    Axp2101Controller, BatteryInfo, Co5300DisplayController, Cst9220TouchController,
    Es8311AudioController, Qmi8658ImuController, STAGE_BUF_BYTES, SharedI2cBus, SoundEffect,
    StripFramebuffer,
};
use crate::state::effect::{ButtonEvent, Event, ImuEvent, TouchEvent};
use crate::{DISPLAY_SIGNAL, MESSAGE_CHANNEL_SIZE};
use defmt::{info, warn};
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::channel::Sender;
use embassy_sync::signal::Signal;
use embassy_time::Timer;
use esp_hal::dma::DmaTxBuf;
use esp_hal::gpio::{Input, Output};
use esp_hal::i2s::master::I2sTx;
use esp_hal::spi::master::SpiDma;

#[embassy_executor::task]
pub async fn display_manager(
    spi: SpiDma<'static, esp_hal::Async>,
    fb: &'static mut StripFramebuffer,
    stage_buf: &'static mut [u8; STAGE_BUF_BYTES],
) {
    let mut display = Co5300DisplayController::new(spi, fb, stage_buf);
    display.init().await;
    info!("AMOLED initialized");

    let mut last_drawn: Option<alloc::boxed::Box<DisplayState>> = None;
    let mut next_allowed = embassy_time::Instant::now();

    loop {
        let mut next_frame = DISPLAY_SIGNAL.wait().await;
        let now = embassy_time::Instant::now();
        if now < next_allowed {
            Timer::at(next_allowed).await;
            if let Some(newer) = DISPLAY_SIGNAL.try_take() {
                next_frame = newer;
            }
        }
        let frame_start = embassy_time::Instant::now();
        if let Some((rt_x, rt_y)) =
            render_frame(&mut display, last_drawn.as_deref(), &next_frame).await
            && let DisplayState::Playing { tilt_x, tilt_y, .. } = &mut *next_frame
        {
            *tilt_x = rt_x;
            *tilt_y = rt_y;
        }
        last_drawn = Some(next_frame);
        let finish = embassy_time::Instant::now();
        // MissedTickBehavior::Delay semantics: cap at 30 FPS normally, and if
        // rendering overran the 33 ms budget, delay the next frame relative to
        // finish instead of bursting back-to-back.
        let normal_next = frame_start + DISPLAY_MIN_FRAME_INTERVAL;
        next_allowed = if finish >= normal_next {
            finish + DISPLAY_MIN_FRAME_INTERVAL
        } else {
            normal_next
        };
    }
}

async fn render_frame(
    display: &mut Co5300DisplayController<'_>,
    last_drawn: Option<&DisplayState>,
    next_frame: &DisplayState,
) -> Option<(i8, i8)> {
    match (last_drawn, next_frame) {
        (
            Some(DisplayState::Playing {
                bubbles: prev_bubbles,
                popped_count: prev_popped,
                playable_count: prev_playable,
                sheets_popped: prev_sheets,
                sound_enabled: prev_sound,
                battery: prev_battery,
                tilt_x: prev_tilt_x,
                tilt_y: prev_tilt_y,
                crop: prev_crop,
                sheet_gen: prev_gen,
            }),
            DisplayState::Playing {
                bubbles,
                popped_count,
                playable_count,
                sheets_popped,
                sound_enabled,
                battery,
                tilt_x,
                tilt_y,
                crop,
                sheet_gen,
            },
        ) if prev_crop == crop && prev_gen == sheet_gen => {
            if prev_popped != popped_count
                || prev_playable != playable_count
                || prev_sheets != sheets_popped
                || prev_sound != sound_enabled
                || prev_battery != battery
            {
                display
                    .draw_region(header_rect(), |target| {
                        draw_header(
                            *popped_count,
                            *playable_count,
                            *sheets_popped,
                            *sound_enabled,
                            *battery,
                            target,
                        );
                    })
                    .await;
            }
            let tilt_changed = prev_tilt_x != tilt_x || prev_tilt_y != tilt_y;
            let any_popping = bubbles
                .iter()
                .any(|b| matches!(b, BubbleVisual::Popping(_)));
            if tilt_changed && !any_popping {
                display
                    .draw_region(playfield_rect(), |target| {
                        let clip = target.strip_rect();
                        draw_playfield(
                            *crop,
                            bubbles,
                            *sheet_gen,
                            *tilt_x,
                            *tilt_y,
                            clip,
                            target,
                        );
                    })
                    .await;
                None
            } else {
                let render_tx = if tilt_changed { *prev_tilt_x } else { *tilt_x };
                let render_ty = if tilt_changed { *prev_tilt_y } else { *tilt_y };
                render_changed_bubbles(
                    display,
                    *crop,
                    prev_bubbles,
                    bubbles,
                    *sheet_gen,
                    render_tx,
                    render_ty,
                )
                .await;
                if tilt_changed {
                    Some((*prev_tilt_x, *prev_tilt_y))
                } else {
                    None
                }
            }
        }
        _ => {
            display
                .draw_full_screen(|target| {
                    let clip = target.strip_rect();
                    draw(next_frame, clip, target);
                })
                .await;
            None
        }
    }
}

async fn render_changed_bubbles(
    display: &mut Co5300DisplayController<'_>,
    crop: crate::bubble_wrap_ui::CropOffset,
    prev_bubbles: &[BubbleVisual; crate::config_consts::MAX_BUBBLES],
    bubbles: &[BubbleVisual; crate::config_consts::MAX_BUBBLES],
    sheet_gen: u32,
    tilt_x: i8,
    tilt_y: i8,
) {
    let mut changed_count = 0usize;
    let mut min_y = i32::MAX;
    let mut max_y = i32::MIN;
    for (i, (prev, curr)) in prev_bubbles.iter().zip(bubbles.iter()).enumerate() {
        if prev != curr {
            changed_count += 1;
            let bounds = bubble_bounds_rect(crop, i);
            min_y = min_y.min(bounds.top_left.y);
            max_y = max_y.max(bounds.top_left.y + bounds.size.height as i32 - 1);
        }
    }
    if changed_count > 0 {
        let band = embedded_graphics::primitives::Rectangle::new(
            embedded_graphics::prelude::Point::new(0, min_y),
            embedded_graphics::prelude::Size::new(
                DISPLAY_W as u32,
                (max_y - min_y + 1).max(0) as u32,
            ),
        )
        .intersection(&playfield_rect());
        display
            .draw_region(band, |target| {
                let clip = target.strip_rect();
                draw_playfield(crop, bubbles, sheet_gen, tilt_x, tilt_y, clip, target);
            })
            .await;
    }
}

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

#[embassy_executor::task]
pub async fn audio_manager(
    i2s_tx: I2sTx<'static, esp_hal::Blocking>,
    tx_buf: DmaTxBuf,
    audio_signal: &'static Signal<CriticalSectionRawMutex, SoundEffect>,
) {
    let mut audio = Es8311AudioController::new(i2s_tx, tx_buf);
    info!("Audio manager started");
    loop {
        let effect = audio_signal.wait().await;
        audio.play(effect).await;
    }
}

#[embassy_executor::task]
pub async fn sound_button_manager(
    mut btn_pin: Input<'static>,
    tx: Sender<'static, CriticalSectionRawMutex, Event, MESSAGE_CHANNEL_SIZE>,
) {
    info!("Sound toggle button manager started");
    loop {
        btn_pin.wait_for_falling_edge().await;
        Timer::after(BUTTON_DEBOUNCE_DUR).await;
        if btn_pin.is_low() {
            tx.send(Event::Button(ButtonEvent::SoundToggle)).await;
            btn_pin.wait_for_rising_edge().await;
            Timer::after(BUTTON_DEBOUNCE_DUR).await;
        }
    }
}

#[embassy_executor::task]
pub async fn imu_manager(
    i2c_bus: &'static SharedI2cBus,
    tx: Sender<'static, CriticalSectionRawMutex, Event, MESSAGE_CHANNEL_SIZE>,
) {
    let init_res = {
        let mut i2c = i2c_bus.lock().await;
        Qmi8658ImuController::init(&mut i2c).await
    };
    match init_res {
        Ok(id) => info!("QMI8658 IMU initialized (WHO_AM_I = {:#04x})", id),
        Err(e) => {
            warn!("QMI8658 IMU init failed (shake disabled): {}", e);
            return;
        }
    }

    let mut ema_x: i32 = 0;
    let mut ema_y: i32 = 0;
    let mut last_dx: i8 = 0;
    let mut last_dy: i8 = 0;
    let mut last_tilt_sent = embassy_time::Instant::now();

    loop {
        Timer::after(SHAKE_POLL_INTERVAL).await;
        let sample = {
            let mut i2c = i2c_bus.lock().await;
            Qmi8658ImuController::read_accel(&mut i2c).await
        };
        match sample {
            Ok((ax, ay, az)) if Qmi8658ImuController::is_shake(ax, ay, az) => {
                info!("Shake detected! Resetting sheet");
                tx.send(Event::Imu(ImuEvent::Shaken)).await;
                Timer::after(SHAKE_COOLDOWN_DUR).await;
            }
            Ok((ax, ay, _az)) => {
                // QMI8658 is rotated 90 degrees relative to the display axes; map so
                // (sx, sy) points uphill (toward overhead light) in screen coordinates.
                let (sx, sy) = (-ay, ax);
                ema_x = (ema_x + sx as i32) / 2;
                ema_y = (ema_y + sy as i32) / 2;
                let now = embassy_time::Instant::now();
                if now.saturating_duration_since(last_tilt_sent) >= TILT_UPDATE_INTERVAL {
                    let next_dx = quantize_tilt(ema_x as i16, last_dx);
                    let next_dy = quantize_tilt(ema_y as i16, last_dy);
                    if next_dx != last_dx || next_dy != last_dy {
                        last_dx = next_dx;
                        last_dy = next_dy;
                        last_tilt_sent = now;
                        tx.send(Event::Imu(ImuEvent::TiltChanged {
                            dx: next_dx,
                            dy: next_dy,
                        }))
                        .await;
                    }
                }
            }
            Err(e) => {
                warn!("QMI8658 read error: {}", e);
            }
        }
    }
}

fn quantize_tilt(accel_lsb: i16, prev_step: i8) -> i8 {
    let raw_step = (accel_lsb / TILT_STEP_LSB).clamp(-6, 6) as i8;
    if raw_step == prev_step {
        return prev_step;
    }
    let prev_center = (prev_step as i16) * TILT_STEP_LSB;
    if (accel_lsb - prev_center).abs() >= TILT_STEP_LSB + TILT_HYSTERESIS_LSB {
        raw_step
    } else {
        prev_step
    }
}

#[embassy_executor::task]
pub async fn battery_monitor(
    i2c_bus: &'static SharedI2cBus,
    tx: Sender<'static, CriticalSectionRawMutex, Event, MESSAGE_CHANNEL_SIZE>,
) {
    let mut last_sent: Option<BatteryInfo> = None;
    loop {
        let reading = {
            let mut i2c = i2c_bus.lock().await;
            Axp2101Controller::read_battery(&mut i2c).await
        };
        match reading {
            Ok(info) => {
                if last_sent != Some(info) {
                    last_sent = Some(info);
                    tx.send(Event::BatteryMonitorUpdate(info)).await;
                }
            }
            Err(e) => {
                warn!("AXP2101 battery read error: {}", e);
            }
        }
        Timer::after(BATTERY_POLL_INTERVAL).await;
    }
}
