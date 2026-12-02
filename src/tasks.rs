use crate::ui::{DisplayState, HeaderBar, draw, draw_playfield, header_rect};
use crate::grid::{Bubble, BubbleVisual, bubble_bounds_rect, playfield_rect};
use crate::config_consts::{
    BATTERY_POLL_INTERVAL, BUTTON_DEBOUNCE_DUR, DISPLAY_MIN_FRAME_INTERVAL, DISPLAY_W,
    SHAKE_COOLDOWN_DUR, SHAKE_POLL_INTERVAL, TILT_HYSTERESIS_LSB, TILT_MAX_STEPS, TILT_STEP_LSB,
    TILT_UPDATE_INTERVAL, TOUCH_RELEASE_TIMEOUT,
};
use crate::hardware_controllers::{
    AudioRequest, Axp2101Controller, BatteryInfo, Co5300DisplayController, Cst9220TouchController,
    Es8311AudioController, Qmi8658ImuController, SharedI2cBus, StripFramebuffer, VolumeLevel,
};
use crate::state::effect::{ButtonEvent, Event, ImuEvent, TouchEvent};
use crate::MESSAGE_CHANNEL_SIZE;
use cst92xx::registers::MAX_FINGER_NUM;
use defmt::{info, warn};
use embassy_embedded_hal::shared_bus::asynch::i2c::I2cDevice;
use embassy_futures::select::{Either, select};
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::channel::Sender;
use embassy_sync::signal::Signal;
use embassy_time::{Duration, Timer};
use esp_hal::dma::DmaTxBuf;
use esp_hal::gpio::{Input, Output};
use esp_hal::i2s::master::I2sTx;
use esp_hal::spi::master::SpiDma;

/// Paces display redraws to at most one frame per `DISPLAY_MIN_FRAME_INTERVAL`,
/// dropping intermediate frames when updates arrive faster than the frame budget.
struct FramePacer {
    next_allowed: embassy_time::Instant,
}

impl FramePacer {
    fn new() -> Self {
        Self {
            next_allowed: embassy_time::Instant::now(),
        }
    }

    async fn wait_and_take(
        &self,
        signal: &Signal<CriticalSectionRawMutex, alloc::boxed::Box<DisplayState>>,
    ) -> alloc::boxed::Box<DisplayState> {
        let mut next_frame = signal.wait().await;
        if embassy_time::Instant::now() < self.next_allowed {
            Timer::at(self.next_allowed).await;
            if let Some(newer) = signal.try_take() {
                next_frame = newer;
            }
        }
        next_frame
    }

    fn mark_finished(&mut self, frame_start: embassy_time::Instant) {
        let finish = embassy_time::Instant::now();
        // MissedTickBehavior::Delay semantics: cap at 30 FPS normally, and if
        // rendering overran the 33 ms budget, delay the next frame relative to
        // finish instead of bursting back-to-back.
        let normal_next = frame_start + DISPLAY_MIN_FRAME_INTERVAL;
        self.next_allowed = if finish >= normal_next {
            finish + DISPLAY_MIN_FRAME_INTERVAL
        } else {
            normal_next
        };
    }
}

#[embassy_executor::task]
pub async fn display_manager(
    spi: SpiDma<'static, esp_hal::Async>,
    fb: &'static mut StripFramebuffer,
    display_signal: &'static Signal<CriticalSectionRawMutex, alloc::boxed::Box<DisplayState>>,
) {
    let mut display = Co5300DisplayController::new(spi, fb);
    display.init().await;
    info!("AMOLED initialized");

    let mut last_drawn: Option<alloc::boxed::Box<DisplayState>> = None;
    let mut pacer = FramePacer::new();

    loop {
        let mut next_frame = pacer.wait_and_take(display_signal).await;
        let frame_start = embassy_time::Instant::now();
        if let Some((rt_x, rt_y)) =
            render_frame(&mut display, last_drawn.as_deref(), &next_frame).await
            && let DisplayState::Playing { tilt_x, tilt_y, .. } = &mut *next_frame
        {
            *tilt_x = rt_x;
            *tilt_y = rt_y;
        }
        last_drawn = Some(next_frame);
        pacer.mark_finished(frame_start);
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
                volume: prev_volume,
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
                volume,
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
                || prev_volume != volume
                || prev_battery != battery
            {
                display
                    .draw_region(header_rect(), |target| {
                        HeaderBar {
                            popped_count: *popped_count,
                            playable_count: *playable_count,
                            sheets_popped: *sheets_popped,
                            sound_enabled: *sound_enabled,
                            volume: *volume,
                            battery: *battery,
                        }
                        .draw(target);
                    })
                    .await;
            }
            let tilt_changed = prev_tilt_x != tilt_x || prev_tilt_y != tilt_y;
            let any_popping = bubbles
                .iter()
                .any(|b| matches!(b.visual, BubbleVisual::Popping(_)));
            if tilt_changed && !any_popping {
                display
                    .draw_region(playfield_rect(), |target| {
                        let clip = target.strip_rect();
                        draw_playfield(*crop, bubbles, *tilt_x, *tilt_y, clip, target);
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
    crop: crate::grid::CropOffset,
    prev_bubbles: &[Bubble; crate::config_consts::MAX_BUBBLES],
    bubbles: &[Bubble; crate::config_consts::MAX_BUBBLES],
    tilt_x: i8,
    tilt_y: i8,
) {
    let dirty_y: Option<(i32, i32)> = prev_bubbles
        .iter()
        .zip(bubbles.iter())
        .enumerate()
        .filter(|&(_, (prev, curr))| prev.visual != curr.visual)
        .map(|(i, _)| bubble_bounds_rect(crop, i))
        .fold(None, |acc, bounds| {
            let b_min = bounds.top_left.y;
            let b_max = bounds.top_left.y + bounds.size.height as i32 - 1;
            Some(match acc {
                Some((min_y, max_y)) => (min_y.min(b_min), max_y.max(b_max)),
                None => (b_min, b_max),
            })
        });
    let Some((min_y, max_y)) = dirty_y else {
        return;
    };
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
            draw_playfield(crop, bubbles, tilt_x, tilt_y, clip, target);
        })
        .await;
}

#[derive(Default)]
struct ActiveTouches([bool; MAX_FINGER_NUM]);

impl ActiveTouches {
    fn is_empty(&self) -> bool {
        !self.0.iter().any(|&down| down)
    }

    fn contains(&self, id: u8) -> bool {
        self.0.get(id as usize).copied().unwrap_or(false)
    }

    fn replace(&mut self, ids: impl IntoIterator<Item = u8>) {
        self.0.fill(false);
        for id in ids {
            if let Some(slot) = self.0.get_mut(id as usize) {
                *slot = true;
            }
        }
    }

    fn clear(&mut self) {
        self.0.fill(false);
    }
}

#[embassy_executor::task]
pub async fn touch_manager(
    i2c_bus: &'static SharedI2cBus,
    rst_pin: Output<'static>,
    mut int_pin: Input<'static>,
    tx: Sender<'static, CriticalSectionRawMutex, Event, MESSAGE_CHANNEL_SIZE>,
) {
    let mut touch = Cst9220TouchController::new(I2cDevice::new(i2c_bus), rst_pin);
    if let Err(e) = touch.init().await {
        warn!("CST9220 touch init error: {}", e);
    } else {
        info!("CST9220 touch initialized");
    }

    let mut active = ActiveTouches::default();

    loop {
        if active.is_empty() {
            int_pin.wait_for_falling_edge().await;
        } else if matches!(
            select(
                int_pin.wait_for_falling_edge(),
                Timer::after(TOUCH_RELEASE_TIMEOUT),
            )
            .await,
            Either::Second(())
        ) {
            active.clear();
            continue;
        }

        match touch.read_touches().await {
            Ok(points) if points.iter().any(Option::is_some) => {
                for pt in points.iter().flatten() {
                    if !active.contains(pt.track_id) {
                        tx.send(Event::Touch(TouchEvent::Point { x: pt.x, y: pt.y }))
                            .await;
                    }
                }
                active.replace(points.iter().flatten().map(|pt| pt.track_id));
            }
            Ok(_) => {
                active.clear();
            }
            Err(e) => {
                warn!("CST9220 I2C read error: {}", e);
                active.clear();
            }
        }
    }
}

#[embassy_executor::task]
pub async fn audio_manager(
    i2s_tx: I2sTx<'static, esp_hal::Blocking>,
    tx_buf: DmaTxBuf,
    i2c_bus: &'static SharedI2cBus,
    initial_volume: VolumeLevel,
    audio_signal: &'static Signal<CriticalSectionRawMutex, AudioRequest>,
) {
    let mut audio = Es8311AudioController::new(i2s_tx, tx_buf);
    let mut last_volume = initial_volume;
    let mut muted = true;
    info!("Audio manager started");
    loop {
        let req = audio_signal.wait().await;
        if req.volume != last_volume || muted {
            let mut i2c = i2c_bus.lock().await;
            if req.volume != last_volume {
                Es8311AudioController::set_volume(&mut i2c, req.volume).await;
                last_volume = req.volume;
            }
            if muted {
                Es8311AudioController::set_muted(&mut i2c, false).await;
                muted = false;
            }
        }
        audio.play(req.effect).await;
        if !audio_signal.signaled() {
            let mut i2c = i2c_bus.lock().await;
            Es8311AudioController::set_muted(&mut i2c, true).await;
            muted = true;
        }
    }
}

#[embassy_executor::task(pool_size = 2)]
pub async fn button_manager(
    mut btn_pin: Input<'static>,
    event: ButtonEvent,
    tx: Sender<'static, CriticalSectionRawMutex, Event, MESSAGE_CHANNEL_SIZE>,
) {
    info!("Button manager started ({:?})", event);
    loop {
        btn_pin.wait_for_falling_edge().await;
        Timer::after(BUTTON_DEBOUNCE_DUR).await;
        if btn_pin.is_low() {
            tx.send(Event::Button(event)).await;
            btn_pin.wait_for_rising_edge().await;
            Timer::after(BUTTON_DEBOUNCE_DUR).await;
        }
    }
}

/// Initialize the QMI8658 IMU, wait for its first settled accelerometer sample,
/// and return `(screen_accel, quantized_tilt)` if the IMU is present.
async fn init_imu(i2c_bus: &'static SharedI2cBus) -> Option<((i16, i16), (i8, i8))> {
    let init_res = {
        let mut i2c = i2c_bus.lock().await;
        Qmi8658ImuController::init(&mut i2c).await
    };
    let id = match init_res {
        Ok(id) => id,
        Err(e) => {
            warn!("QMI8658 IMU init failed (shake/tilt disabled): {}", e);
            return None;
        }
    };
    info!("QMI8658 IMU initialized (WHO_AM_I = {:#04x})", id);

    // Wait for wakeup + 3/ODR digital filter settling (~27 ms at 125 Hz)
    // and STATUS0 data-ready before taking the first sample.
    Timer::after(Duration::from_millis(35)).await;
    for _ in 0..10 {
        let ready = {
            let mut i2c = i2c_bus.lock().await;
            Qmi8658ImuController::is_accel_ready(&mut i2c).await
        };
        if matches!(ready, Ok(true) | Err(_)) {
            break;
        }
        Timer::after(Duration::from_millis(5)).await;
    }

    let sample = {
        let mut i2c = i2c_bus.lock().await;
        Qmi8658ImuController::read_accel(&mut i2c).await
    };
    let accel = match sample {
        Ok((ax, ay, _az)) => map_accel_to_screen(ax, ay),
        Err(e) => {
            warn!("QMI8658 initial read error: {}", e);
            (0, 0)
        }
    };
    let tilt = (quantize_tilt(accel.0, 0), quantize_tilt(accel.1, 0));
    Some((accel, tilt))
}

#[embassy_executor::task]
pub async fn imu_manager(
    i2c_bus: &'static SharedI2cBus,
    tx: Sender<'static, CriticalSectionRawMutex, Event, MESSAGE_CHANNEL_SIZE>,
) {
    let Some((initial_accel, (mut last_dx, mut last_dy))) = init_imu(i2c_bus).await else {
        return;
    };
    let (mut ema_x, mut ema_y) = (initial_accel.0 as i32, initial_accel.1 as i32);
    if last_dx != 0 || last_dy != 0 {
        tx.send(Event::Imu(ImuEvent::TiltChanged {
            dx: last_dx,
            dy: last_dy,
        }))
        .await;
    }
    let mut last_tilt_sent = embassy_time::Instant::now();
    let mut shake_cooldown_until = embassy_time::Instant::MIN;

    loop {
        Timer::after(SHAKE_POLL_INTERVAL).await;
        let sample = {
            let mut i2c = i2c_bus.lock().await;
            Qmi8658ImuController::read_accel(&mut i2c).await
        };
        match sample {
            Ok((ax, ay, az)) if Qmi8658ImuController::is_shake(ax, ay, az) => {
                let now = embassy_time::Instant::now();
                if now >= shake_cooldown_until {
                    info!("Shake detected! Resetting sheet");
                    tx.send(Event::Imu(ImuEvent::Shaken)).await;
                    shake_cooldown_until = now + SHAKE_COOLDOWN_DUR;
                }
            }
            Ok((ax, ay, _az)) => {
                let (sx, sy) = map_accel_to_screen(ax, ay);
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

/// Maps QMI8658 raw `(ax, ay)` (rotated 90° relative to display) so `(sx, sy)`
/// points uphill toward overhead light in screen coordinates.
const fn map_accel_to_screen(ax: i16, ay: i16) -> (i16, i16) {
    (-ay, ax)
}

fn quantize_tilt(accel_lsb: i16, prev_step: i8) -> i8 {
    let raw_step = (accel_lsb / TILT_STEP_LSB).clamp(-TILT_MAX_STEPS, TILT_MAX_STEPS) as i8;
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
        match Axp2101Controller::read_battery(I2cDevice::new(i2c_bus)).await {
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
