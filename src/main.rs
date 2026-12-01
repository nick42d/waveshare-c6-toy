#![no_std]
#![no_main]
#![deny(
    clippy::mem_forget,
    reason = "mem::forget is generally not safe to do with esp_hal types, especially those \
    holding buffers for the duration of a data transfer."
)]
#![deny(clippy::large_stack_frames)]

use crate::bubble_wrap_ui::DisplayState;
use crate::config_consts::{
    DISPLAY_SPI_FREQ_MHZ, I2C_FREQ_KHZ, assign_peripherals,
};
use crate::hardware_controllers::{
    Axp2101Controller, Co5300DisplayController, StripFramebuffer,
};
use crate::state::effect::{Event, TimerEvent};
use crate::utils::{TimerFuture, timer_future_at};
use defmt::{error, info};
use effect_lite::Effect;
use embassy_executor::Spawner;
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::signal::Signal;
use embassy_time::{Duration, Instant, Timer};
use embedded_graphics::{pixelcolor::Rgb565, prelude::*};
use esp_hal::clock::CpuClock;
use esp_hal::i2c::master::{Config as I2cConfig, I2c};
use esp_hal::spi::Mode;
use esp_hal::spi::master::{Config as SpiConfig, Spi};
use esp_hal::time::Rate;
use esp_hal::timer::timg::TimerGroup;
use esp_println as _;
use static_cell::StaticCell;

#[allow(dead_code)]
mod bubble_wrap_ui;
#[allow(dead_code)]
mod config_consts;
#[allow(dead_code)]
mod hardware_controllers;
#[allow(dead_code)]
mod round_robin_select;
#[allow(dead_code)]
mod state;
#[allow(dead_code)]
mod utils;

static STRIP_FB: StaticCell<StripFramebuffer> = StaticCell::new();
static DISPLAY_SIGNAL: Signal<CriticalSectionRawMutex, DisplayState> = Signal::new();

#[must_use]
#[derive(Debug, defmt::Format)]
pub struct StartPopAnimTimer {
    index: usize,
    started_at: Instant,
    next_at: Instant,
}

impl Effect<()> for StartPopAnimTimer {
    type Output = TimerFuture<Event>;
    fn resolve(self, _: ()) -> Self::Output {
        let StartPopAnimTimer {
            index,
            started_at,
            next_at,
        } = self;
        timer_future_at(
            Event::Timer(TimerEvent::PopAnimStep { index, started_at }),
            next_at,
        )
    }
}

#[panic_handler]
fn panic(panic_info: &core::panic::PanicInfo) -> ! {
    error!("{}", panic_info);
    loop {}
}

extern crate alloc;

esp_bootloader_esp_idf::esp_app_desc!();

#[allow(
    clippy::large_stack_frames,
    reason = "it's not unusual to allocate larger buffers etc. in main"
)]
#[esp_rtos::main]
async fn main(spawner: Spawner) -> ! {
    let config = esp_hal::Config::default().with_cpu_clock(CpuClock::max());
    let peripherals = assign_peripherals(esp_hal::init(config));

    esp_alloc::heap_allocator!(#[esp_hal::ram(reclaimed)] size: 65536);

    let timg0 = TimerGroup::new(peripherals.timg0);
    esp_rtos::start(timg0.timer0, peripherals.from_cpu_intr0);

    info!("Embassy initialized!");

    // 1. Power-cycle / reset the display via AXP2101 ALDO3 (3.3V)
    let mut i2c = I2c::new(
        peripherals.i2c0,
        I2cConfig::default().with_frequency(Rate::from_khz(I2C_FREQ_KHZ)),
    )
    .unwrap()
    .with_sda(peripherals.i2c_sda_pin)
    .with_scl(peripherals.i2c_scl_pin);

    Axp2101Controller::reset_display_power(&mut i2c).await;

    // 2. Configure QSPI on SPI2 for the CO5300 AMOLED
    let spi = Spi::new(
        peripherals.spi2,
        SpiConfig::default()
            .with_frequency(Rate::from_mhz(DISPLAY_SPI_FREQ_MHZ))
            .with_mode(Mode::_0),
    )
    .unwrap()
    .with_sck(peripherals.lcd_sck_pin)
    .with_cs(peripherals.lcd_cs_pin)
    .with_sio0(peripherals.lcd_sio0_pin)
    .with_sio1(peripherals.lcd_sio1_pin)
    .with_sio2(peripherals.lcd_sio2_pin)
    .with_sio3(peripherals.lcd_sio3_pin);

    let fb = STRIP_FB.init(StripFramebuffer::new());
    let mut display = Co5300DisplayController::new(spi, fb);
    display.init().await;

    info!("AMOLED initialized!");

    let _ = spawner;

    // Cycle Red, Green, Blue, Black (RGB565)
    let colors: [(&str, Rgb565); 4] = [
        ("Red", Rgb565::RED),
        ("Green", Rgb565::GREEN),
        ("Blue", Rgb565::BLUE),
        ("Black", Rgb565::BLACK),
    ];

    loop {
        for (name, color) in colors {
            info!("Filling screen: {}", name);
            display.draw_full_screen(|target| {
                let _ = target.clear(color);
            });
            Timer::after(Duration::from_secs(1)).await;
        }
    }
}
