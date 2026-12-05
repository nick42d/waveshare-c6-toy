#![no_std]
#![no_main]
#![deny(
    clippy::mem_forget,
    reason = "mem::forget is generally not safe to do with esp_hal types, especially those \
    holding buffers for the duration of a data transfer."
)]
#![deny(clippy::large_stack_frames)]

use crate::board_peripherals::assign_peripherals;
use crate::config_consts::I2C_FREQ_KHZ;
use crate::ui::DisplayState;
use crate::grid::{BubbleStyle, CropOffset};
use crate::hardware_controllers::{
    AUDIO_BUF_BYTES, AudioController, AudioRequest, AudioSettingsStore, Axp2101Controller,
    SPI_DMA_TX_BYTES, SharedI2cBus, StripFramebuffer, init_board_buses,
};
use crate::round_robin_select::{PollFirst2, unbiased_select_slice};
use crate::state::State;
use crate::state::effect::{ButtonEvent, Event};
use crate::tasks::{
    audio_manager, battery_monitor, button_manager, display_manager, imu_manager, touch_manager,
};
use crate::utils::TimerFuture;
use defmt::{debug, error, info};
use effect_lite::Effect;
use embassy_executor::Spawner;
use embassy_futures::select::Either;
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::channel::Channel;
use embassy_sync::mutex::Mutex;
use embassy_sync::signal::Signal;
use esp_hal::clock::CpuClock;
use esp_hal::{dma_rx_buffer, dma_tx_buffer};
use esp_hal::i2c::master::{Config as I2cConfig, I2c};
use esp_hal::rng::Rng;
use esp_hal::time::Rate;
use esp_hal::timer::timg::TimerGroup;
use esp_println as _;
use static_cell::StaticCell;

mod audio_synth;
mod board_peripherals;
mod config_consts;
mod grid;
mod hardware_controllers;
mod round_robin_select;
mod state;
mod tasks;
mod ui;
mod utils;

const MESSAGE_CHANNEL_SIZE: usize = 32;
const MAX_EFFECTS: usize = 32;

static STRIP_FB: StaticCell<StripFramebuffer> = StaticCell::new();
static I2C_BUS: StaticCell<SharedI2cBus> = StaticCell::new();
static MESSAGE_CHANNEL: Channel<CriticalSectionRawMutex, Event, MESSAGE_CHANNEL_SIZE> =
    Channel::new();
static DISPLAY_SIGNAL: Signal<CriticalSectionRawMutex, alloc::boxed::Box<DisplayState>> =
    Signal::new();
static AUDIO_SIGNAL: Signal<CriticalSectionRawMutex, AudioRequest> = Signal::new();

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
    let (sys, bus_periph) = assign_peripherals(esp_hal::init(config)).into_parts();

    esp_alloc::heap_allocator!(#[esp_hal::ram(reclaimed)] size: 65536);

    let timg0 = TimerGroup::new(sys.timg0);
    esp_rtos::start(timg0.timer0, sys.from_cpu_intr0);
    info!("Embassy initialized");

    let mut i2c = I2c::new(
        sys.i2c0,
        I2cConfig::default().with_frequency(Rate::from_khz(I2C_FREQ_KHZ)),
    )
    .unwrap()
    .with_sda(sys.i2c_sda_pin)
    .with_scl(sys.i2c_scl_pin);

    let mut settings_store = AudioSettingsStore::init(sys.flash);
    let initial_audio = settings_store.current();

    Axp2101Controller::reset_display_power(&mut i2c).await;
    let i2c_bus = I2C_BUS.init(Mutex::new(i2c.into_async()));

    let spi_rx_buf = dma_rx_buffer!(64).unwrap();
    let spi_tx_buf = dma_tx_buffer!(SPI_DMA_TX_BYTES).unwrap();
    let audio_tx_buf = dma_tx_buffer!(AUDIO_BUF_BYTES).unwrap();
    let buses = init_board_buses(bus_periph, spi_rx_buf, spi_tx_buf);

    let audio_controller = AudioController(&AUDIO_SIGNAL);
    let fb = STRIP_FB.init(StripFramebuffer::new());
    spawner.spawn(display_manager(buses.spi, fb, &DISPLAY_SIGNAL).unwrap());
    spawner.spawn(
        touch_manager(i2c_bus, buses.tp_rst, buses.tp_int, MESSAGE_CHANNEL.sender()).unwrap(),
    );
    spawner.spawn(
        audio_manager(
            buses.i2s_tx,
            audio_tx_buf,
            i2c_bus,
            initial_audio.volume,
            &AUDIO_SIGNAL,
        )
        .unwrap(),
    );
    spawner.spawn(
        button_manager(
            buses.key_btn,
            ButtonEvent::SoundToggle,
            MESSAGE_CHANNEL.sender(),
        )
        .unwrap(),
    );
    spawner.spawn(
        button_manager(
            buses.boot_btn,
            ButtonEvent::VolumeCycle,
            MESSAGE_CHANNEL.sender(),
        )
        .unwrap(),
    );
    spawner.spawn(imu_manager(i2c_bus, MESSAGE_CHANNEL.sender()).unwrap());
    spawner.spawn(battery_monitor(i2c_bus, MESSAGE_CHANNEL.sender()).unwrap());
    info!("Tasks spawned");

    let hw_rng = Rng::new();
    let mut app_rng =
        fastrand::Rng::with_seed((u64::from(hw_rng.random()) << 32) | u64::from(hw_rng.random()));

    let mut state = State::new(
        initial_audio,
        CropOffset::random(&mut app_rng),
        || BubbleStyle::random(&mut app_rng),
    );
    if let Some(frame) = state.take_changed_display_state() {
        DISPLAY_SIGNAL.signal(frame);
    }

    let rx = MESSAGE_CHANNEL.receiver();
    let mut poll_first = PollFirst2::A;
    let mut futures_executor = heapless::Vec::<TimerFuture<Event>, MAX_EFFECTS>::new();

    info!("Initial UI drawn, entering event loop");

    loop {
        let result = round_robin_select::round_robin_select(
            &mut poll_first,
            rx.receive(),
            unbiased_select_slice(
                hw_rng.random() as usize,
                core::pin::Pin::new(futures_executor.as_mut_slice()),
            ),
        )
        .await;

        let event = match result {
            Either::First(event_from_hardware) => {
                debug!("received event from hardware {:?}", event_from_hardware);
                event_from_hardware
            }
            Either::Second((event_from_executor, idx)) => {
                debug!("received event from executor {:?}", event_from_executor);
                futures_executor.remove(idx);
                event_from_executor
            }
        };

        let effects = event.resolve(&mut state);
        if effects.regenerate_sheet {
            state.set_sheet_layout(CropOffset::random(&mut app_rng), || {
                BubbleStyle::random(&mut app_rng)
            });
        }
        settings_store.save(state.audio_settings());

        if let Some(effect) = effects.timer {
            let Ok(()) = futures_executor.push(effect.resolve(())) else {
                panic!("Ran out of space in futures executor");
            };
        }

        if let Some(effect) = effects.sound {
            effect.resolve(&audio_controller);
        }

        if let Some(frame) = state.take_changed_display_state() {
            DISPLAY_SIGNAL.signal(frame);
        }
    }
}
