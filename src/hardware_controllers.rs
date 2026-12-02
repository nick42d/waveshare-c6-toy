use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::mutex::Mutex;
use esp_hal::i2c::master::I2c;

pub type SharedI2cBus = Mutex<CriticalSectionRawMutex, I2c<'static, esp_hal::Async>>;

pub use axp2101::{Axp2101Controller, BatteryInfo};
pub use co5300_display::{Co5300DisplayController, SPI_DMA_TX_BYTES, StripFramebuffer};
pub use cst9220_touch::Cst9220TouchController;
pub use es8311_audio::{
    AUDIO_BUF_BYTES, AudioController, AudioRequest, Es8311AudioController, SoundEffect, VolumeLevel,
};
pub use qmi8658_imu::Qmi8658ImuController;
pub use settings_store::{AudioSettings, AudioSettingsStore};

pub mod axp2101;
pub mod co5300_display;
pub mod cst9220_touch;
pub mod es8311_audio;
pub mod qmi8658_imu;
pub mod settings_store;
