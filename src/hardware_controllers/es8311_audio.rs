pub use crate::audio_synth::{AUDIO_BUF_BYTES, AudioSink, SoundEffect, VolumeLevel};
use crate::audio_synth::synthesize_pcm;
use crate::config_consts::AUDIO_SAMPLE_RATE_HZ;
use defmt::{info, warn};
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::signal::Signal;
use embassy_time::{Duration, Timer};
use es8311_async::{Config, DEFAULT_ADDRESS, Es8311};
use esp_hal::dma::DmaTxBuf;
use esp_hal::i2c::master::I2c;
use esp_hal::i2s::master::I2sTx;

#[derive(Copy, Clone, Debug, PartialEq, Eq, defmt::Format)]
pub struct AudioRequest {
    pub effect: SoundEffect,
    pub volume: VolumeLevel,
}

/// Lightweight handle for resolving `PlaySound` effects from the main event
/// loop without holding the I2S peripheral directly.
pub struct AudioController<'a>(pub &'a Signal<CriticalSectionRawMutex, AudioRequest>);

impl AudioSink for AudioController<'_> {
    fn play(&self, effect: SoundEffect, volume: VolumeLevel) {
        self.0.signal(AudioRequest { effect, volume });
    }
}

pub struct Es8311AudioController<'a> {
    i2s_tx: Option<I2sTx<'a, esp_hal::Blocking>>,
    tx_buf: Option<DmaTxBuf>,
}

impl<'a> Es8311AudioController<'a> {
    pub fn new(i2s_tx: I2sTx<'a, esp_hal::Blocking>, tx_buf: DmaTxBuf) -> Self {
        Self {
            i2s_tx: Some(i2s_tx),
            tx_buf: Some(tx_buf),
        }
    }

    /// Configure the ES8311 mono DAC over I2C for 16 kHz, 16-bit Philips I2S
    /// slave playback via `es8311-async`, muted until audio is played.
    pub async fn init_codec(i2c: &mut I2c<'_, esp_hal::Async>, initial_volume: VolumeLevel) {
        let mut codec = Es8311::new(i2c, DEFAULT_ADDRESS);
        let cfg = Config {
            sample_rate: AUDIO_SAMPLE_RATE_HZ,
            mclk_hz: 256 * AUDIO_SAMPLE_RATE_HZ,
        };
        if let Err(e) = codec.init(cfg).await {
            warn!(
                "ES8311 init failed: {:?}",
                defmt::Debug2Format(&e)
            );
            return;
        }
        if let Err(e) = codec.set_dac_mute(true).await {
            warn!(
                "ES8311 initial mute failed: {:?}",
                defmt::Debug2Format(&e)
            );
        }
        if let Err(e) = codec.set_dac_volume_db(initial_volume.db()).await {
            warn!(
                "ES8311 initial volume failed: {:?}",
                defmt::Debug2Format(&e)
            );
        }
        info!("ES8311 audio codec initialized");
    }

    /// Mute or unmute the ES8311 DAC over async I2C.
    pub async fn set_muted(i2c: &mut I2c<'_, esp_hal::Async>, muted: bool) {
        let mut codec = Es8311::new(i2c, DEFAULT_ADDRESS);
        if let Err(e) = codec.set_dac_mute(muted).await {
            warn!(
                "ES8311 I2C mute write failed: {:?}",
                defmt::Debug2Format(&e)
            );
        }
    }

    /// Update the ES8311 DAC volume over async I2C.
    pub async fn set_volume(i2c: &mut I2c<'_, esp_hal::Async>, volume: VolumeLevel) {
        let mut codec = Es8311::new(i2c, DEFAULT_ADDRESS);
        if let Err(e) = codec.set_dac_volume_db(volume.db()).await {
            warn!(
                "ES8311 I2C volume write failed: {:?}",
                defmt::Debug2Format(&e)
            );
        }
    }

    /// Synthesize and stream a sound effect over I2S DMA.
    pub async fn play(&mut self, effect: SoundEffect) {
        let (Some(i2s_tx), Some(mut tx_buf)) = (self.i2s_tx.take(), self.tx_buf.take()) else {
            return;
        };

        let byte_len = synthesize_pcm(effect, tx_buf.as_mut_slice());
        tx_buf.set_length(byte_len);

        match i2s_tx.write(tx_buf) {
            Ok(transfer) => {
                while !transfer.is_done() {
                    Timer::after(Duration::from_millis(5)).await;
                }
                let (res, returned_tx, returned_buf) = transfer.wait();
                if let Err(e) = res {
                    warn!("I2S DMA transfer error: {}", e);
                }
                self.i2s_tx = Some(returned_tx);
                self.tx_buf = Some(returned_buf);
            }
            Err((err, returned_tx, returned_buf)) => {
                warn!("I2S write start error: {}", err);
                self.i2s_tx = Some(returned_tx);
                self.tx_buf = Some(returned_buf);
            }
        }
    }
}
