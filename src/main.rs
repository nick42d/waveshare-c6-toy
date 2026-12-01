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
    AUDIO_SAMPLE_RATE_HZ, DISPLAY_SPI_FREQ_MHZ, I2C_FREQ_KHZ, RESET_WAVE_STEP_DUR,
    assign_peripherals,
};
use crate::hardware_controllers::{
    AUDIO_BUF_BYTES, AudioController, Axp2101Controller, Es8311AudioController, SPI_DMA_TX_BYTES,
    STAGE_BUF_BYTES, SharedI2cBus, SoundEffect, StripFramebuffer,
};
use crate::round_robin_select::{PollFirst2, unbiased_select_slice};
use crate::state::effect::{Event, TimerEvent};
use crate::state::{State, output_state};
use crate::tasks::{
    audio_manager, battery_monitor, display_manager, imu_manager, sound_button_manager,
    touch_manager,
};
use crate::utils::{TimerFuture, timer_future_at, timer_future_in};
use defmt::{debug, error, info};
use effect_lite::Effect;
use embassy_executor::Spawner;
use embassy_futures::select::Either;
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::channel::Channel;
use embassy_sync::mutex::Mutex;
use embassy_sync::signal::Signal;
use embassy_time::Instant;
use esp_hal::clock::CpuClock;
use esp_hal::{dma_rx_buffer, dma_tx_buffer};
use esp_hal::gpio::{Input, InputConfig, Level, Output, OutputConfig, Pull};
use esp_hal::i2c::master::{Config as I2cConfig, I2c};
use esp_hal::i2s::master::{Channels, DataFormat, I2s, TdmConfig};
use esp_hal::rng::Rng;
use esp_hal::spi::Mode;
use esp_hal::spi::master::{Config as SpiConfig, Spi};
use esp_hal::time::Rate;
use esp_hal::timer::timg::TimerGroup;
use esp_println as _;
use static_cell::StaticCell;

mod bubble_wrap_ui;
mod config_consts;
mod hardware_controllers;
mod round_robin_select;
mod state;
mod tasks;
mod utils;

const MESSAGE_CHANNEL_SIZE: usize = 32;
const MAX_EFFECTS: usize = 32;

static STRIP_FB: StaticCell<StripFramebuffer> = StaticCell::new();
static STAGE_BUF: StaticCell<[u8; STAGE_BUF_BYTES]> = StaticCell::new();
static I2C_BUS: StaticCell<SharedI2cBus> = StaticCell::new();
static MESSAGE_CHANNEL: Channel<CriticalSectionRawMutex, Event, MESSAGE_CHANNEL_SIZE> =
    Channel::new();
static DISPLAY_SIGNAL: Signal<CriticalSectionRawMutex, alloc::boxed::Box<DisplayState>> =
    Signal::new();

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

    info!("Embassy initialized");

    // 1. Power-cycle / reset the display via AXP2101 ALDO3 (3.3V), then switch I2C to async for touch
    let mut i2c = I2c::new(
        peripherals.i2c0,
        I2cConfig::default().with_frequency(Rate::from_khz(I2C_FREQ_KHZ)),
    )
    .unwrap()
    .with_sda(peripherals.i2c_sda_pin)
    .with_scl(peripherals.i2c_scl_pin);

    Axp2101Controller::reset_display_power(&mut i2c).await;
    Es8311AudioController::init_codec(&mut i2c);
    let i2c_bus = I2C_BUS.init(Mutex::new(i2c.into_async()));

    // 2. Configure QSPI on SPI2 with DMA for the CO5300 AMOLED
    let spi_rx_buf = dma_rx_buffer!(64).unwrap();
    let spi_tx_buf = dma_tx_buffer!(SPI_DMA_TX_BYTES).unwrap();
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
    .with_sio3(peripherals.lcd_sio3_pin)
    .with_dma(peripherals.dma_ch1)
    .with_buffers(spi_rx_buf, spi_tx_buf)
    .into_async();

    // 3. Configure I2S0 TX for the ES8311 audio codec
    let i2s = I2s::new(
        peripherals.i2s0,
        peripherals.dma_ch0,
        TdmConfig::new_tdm_philips()
            .with_sample_rate(Rate::from_hz(AUDIO_SAMPLE_RATE_HZ))
            .with_data_format(DataFormat::Data16Channel16)
            .with_channels(Channels::STEREO),
    )
    .unwrap()
    .with_mclk(peripherals.i2s_mclk_pin);
    let i2s_tx = i2s
        .i2s_tx
        .with_bclk(peripherals.i2s_bclk_pin)
        .with_ws(peripherals.i2s_ws_pin)
        .with_dout(peripherals.i2s_dout_pin)
        .build();
    let audio_tx_buf = dma_tx_buffer!(AUDIO_BUF_BYTES).unwrap();

    let tp_rst = Output::new(peripherals.tp_rst_pin, Level::High, OutputConfig::default());
    let tp_int = Input::new(
        peripherals.tp_int_pin,
        InputConfig::default().with_pull(Pull::Up),
    );
    let key_btn = Input::new(
        peripherals.key_btn_pin,
        InputConfig::default().with_pull(Pull::Up),
    );

    let audio_controller = AudioController;
    let fb = STRIP_FB.init(StripFramebuffer::new());
    let stage_buf = STAGE_BUF.init([0u8; STAGE_BUF_BYTES]);
    spawner.spawn(display_manager(spi, fb, stage_buf).unwrap());
    spawner.spawn(touch_manager(i2c_bus, tp_rst, tp_int, MESSAGE_CHANNEL.sender()).unwrap());
    spawner.spawn(
        audio_manager(i2s_tx, audio_tx_buf, audio_controller.get_signal()).unwrap(),
    );
    spawner.spawn(sound_button_manager(key_btn, MESSAGE_CHANNEL.sender()).unwrap());
    spawner.spawn(imu_manager(i2c_bus, MESSAGE_CHANNEL.sender()).unwrap());
    spawner.spawn(battery_monitor(i2c_bus, MESSAGE_CHANNEL.sender()).unwrap());

    info!("Tasks spawned");

    let _rng_periph = peripherals.rng;
    let rng = Rng::new();

    let mut state = State::new(rng.random());
    output_state(&mut state);

    let rx = MESSAGE_CHANNEL.receiver();
    let mut poll_first = PollFirst2::A;
    let mut futures_executor = heapless::Vec::<TimerFuture<Event>, MAX_EFFECTS>::new();

    info!("Initial UI drawn, entering event loop");

    loop {
        let result = round_robin_select::round_robin_select(
            &mut poll_first,
            rx.receive(),
            unbiased_select_slice(
                rng.random() as usize,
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

        let (pop_anim_effect, sound_effect) = event.resolve(&mut state);

        if let Some(effect) = pop_anim_effect {
            let Ok(()) = futures_executor.push(effect.resolve(())) else {
                panic!("Ran out of space in futures executor");
            };
        }

        if let Some(effect) = sound_effect {
            effect.resolve(&audio_controller);
        }

        output_state(&mut state);
    }
}

#[must_use]
#[derive(Debug, defmt::Format)]
pub struct PlaySound(pub SoundEffect);

impl Effect<&AudioController> for PlaySound {
    type Output = ();
    fn resolve(self, audio_controller: &AudioController) -> Self::Output {
        audio_controller.play(self.0);
    }
}

#[must_use]
#[derive(Debug, defmt::Format)]
pub enum StartTimerEffect {
    PopAnim {
        index: usize,
        started_at: Instant,
        next_at: Instant,
    },
    ResetAnim {
        sheet_gen: u32,
    },
}

impl Effect<()> for StartTimerEffect {
    type Output = TimerFuture<Event>;
    fn resolve(self, _: ()) -> Self::Output {
        match self {
            StartTimerEffect::PopAnim {
                index,
                started_at,
                next_at,
            } => timer_future_at(
                Event::Timer(TimerEvent::PopAnimStep { index, started_at }),
                next_at,
            ),
            StartTimerEffect::ResetAnim { sheet_gen } => timer_future_in(
                Event::Timer(TimerEvent::ResetAnimStep { sheet_gen }),
                RESET_WAVE_STEP_DUR,
            ),
        }
    }
}
