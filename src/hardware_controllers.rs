use crate::board_peripherals::BusPeripherals;
use crate::config_consts::{AUDIO_SAMPLE_RATE_HZ, DISPLAY_SPI_FREQ_MHZ};
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::mutex::Mutex;
use esp_hal::dma::{DmaRxBuf, DmaTxBuf};
use esp_hal::gpio::{Input, InputConfig, Level, Output, OutputConfig, Pull};
use esp_hal::i2c::master::I2c;
use esp_hal::i2s::master::{Channels, DataFormat, I2s, I2sTx, TdmConfig};
use esp_hal::spi::Mode;
use esp_hal::spi::master::{Config as SpiConfig, Spi, SpiDma};
use esp_hal::time::Rate;

pub type SharedI2cBus = Mutex<CriticalSectionRawMutex, I2c<'static, esp_hal::Async>>;

pub struct BoardBuses {
    pub spi: SpiDma<'static, esp_hal::Async>,
    pub i2s_tx: I2sTx<'static, esp_hal::Blocking>,
    pub tp_rst: Output<'static>,
    pub tp_int: Input<'static>,
    pub key_btn: Input<'static>,
    pub boot_btn: Input<'static>,
}

/// Configure QSPI display DMA, I2S audio TX, and touch/button GPIO pins.
pub fn init_board_buses(
    periph: BusPeripherals,
    spi_rx_buf: DmaRxBuf,
    spi_tx_buf: DmaTxBuf,
) -> BoardBuses {
    let spi = Spi::new(
        periph.spi2,
        SpiConfig::default()
            .with_frequency(Rate::from_mhz(DISPLAY_SPI_FREQ_MHZ))
            .with_mode(Mode::_0),
    )
    .unwrap()
    .with_sck(periph.lcd_sck_pin)
    .with_cs(periph.lcd_cs_pin)
    .with_sio0(periph.lcd_sio0_pin)
    .with_sio1(periph.lcd_sio1_pin)
    .with_sio2(periph.lcd_sio2_pin)
    .with_sio3(periph.lcd_sio3_pin)
    .with_dma(periph.dma_ch1)
    .with_buffers(spi_rx_buf, spi_tx_buf)
    .into_async();

    let i2s = I2s::new(
        periph.i2s0,
        periph.dma_ch0,
        TdmConfig::new_tdm_philips()
            .with_sample_rate(Rate::from_hz(AUDIO_SAMPLE_RATE_HZ))
            .with_data_format(DataFormat::Data16Channel16)
            .with_channels(Channels::STEREO),
    )
    .unwrap()
    .with_mclk(periph.i2s_mclk_pin);
    let i2s_tx = i2s
        .i2s_tx
        .with_bclk(periph.i2s_bclk_pin)
        .with_ws(periph.i2s_ws_pin)
        .with_dout(periph.i2s_dout_pin)
        .build();

    BoardBuses {
        spi,
        i2s_tx,
        tp_rst: Output::new(periph.tp_rst_pin, Level::High, OutputConfig::default()),
        tp_int: Input::new(
            periph.tp_int_pin,
            InputConfig::default().with_pull(Pull::Up),
        ),
        key_btn: Input::new(
            periph.key_btn_pin,
            InputConfig::default().with_pull(Pull::Up),
        ),
        boot_btn: Input::new(
            periph.boot_btn_pin,
            InputConfig::default().with_pull(Pull::Up),
        ),
    }
}

pub use crate::audio_synth::BatteryInfo;
pub use axp2101::Axp2101Controller;
pub use co5300_display::{Co5300DisplayController, SPI_DMA_TX_BYTES, StripFramebuffer};
pub use cst9220_touch::Cst9220TouchController;
pub use es8311_audio::{
    AUDIO_BUF_BYTES, AudioController, AudioRequest, Es8311AudioController, VolumeLevel,
};
pub use qmi8658_imu::Qmi8658ImuController;
pub use settings_store::AudioSettingsStore;

pub mod axp2101;
pub mod co5300_display;
pub mod cst9220_touch;
pub mod es8311_audio;
pub mod qmi8658_imu;
pub mod settings_store;
