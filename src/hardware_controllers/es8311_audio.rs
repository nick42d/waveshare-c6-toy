use crate::config_consts::AUDIO_SAMPLE_RATE_HZ;
use defmt::{info, warn};
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::signal::Signal;
use embassy_time::{Duration, Timer};
use es8311_async::{Config, DEFAULT_ADDRESS, Es8311};
use esp_hal::dma::DmaTxBuf;
use esp_hal::i2c::master::I2c;
use esp_hal::i2s::master::I2sTx;

const STEREO_FRAME_BYTES: usize = 4;

const fn ms_to_frames(ms: usize) -> usize {
    (AUDIO_SAMPLE_RATE_HZ as usize * ms) / 1000
}

const POP_FRAMES: usize = ms_to_frames(50);
const CHIME_FRAMES: usize = ms_to_frames(128);
const BALLOON_FRAMES: usize = ms_to_frames(768);
const BALLOON_FADE_IN_FRAMES: usize = ms_to_frames(120);
const BALLOON_FADE_OUT_FRAMES: usize = ms_to_frames(150);

pub const AUDIO_BUF_BYTES: usize = BALLOON_FRAMES * STEREO_FRAME_BYTES;

#[derive(Copy, Clone, Debug, PartialEq, Eq, defmt::Format)]
pub enum VolumeLevel {
    Low,
    Medium,
    High,
}

impl VolumeLevel {
    pub const fn next(self) -> Self {
        match self {
            Self::Low => Self::Medium,
            Self::Medium => Self::High,
            Self::High => Self::Low,
        }
    }

    pub const fn db(self) -> i8 {
        match self {
            Self::Low => -22,
            Self::Medium => -12,
            Self::High => 0,
        }
    }

    pub const fn wave_count(self) -> u8 {
        match self {
            Self::Low => 1,
            Self::Medium => 2,
            Self::High => 3,
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, defmt::Format)]
pub enum SoundEffect {
    Pop { pitch_seed: u8, combo: u8 },
    AllPopped,
    SheetReset,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, defmt::Format)]
pub struct AudioRequest {
    pub effect: SoundEffect,
    pub volume: VolumeLevel,
}

/// Lightweight handle for resolving `PlaySound` effects from the main event
/// loop without holding the I2S peripheral directly.
pub struct AudioController<'a>(pub &'a Signal<CriticalSectionRawMutex, AudioRequest>);

impl AudioController<'_> {
    pub fn play(&self, effect: SoundEffect, volume: VolumeLevel) {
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

/// 64-sample signed sine lookup table (-32767..=32767).
const SINE_LUT: [i16; 64] = [
    0, 3211, 6392, 9511, 12539, 15446, 18204, 20787, 23170, 25329, 27245, 28898, 30273, 31356,
    32137, 32609, 32767, 32609, 32137, 31356, 30273, 28898, 27245, 25329, 23170, 20787, 18204,
    15446, 12539, 9511, 6392, 3211, 0, -3211, -6392, -9511, -12539, -15446, -18204, -20787, -23170,
    -25329, -27245, -28898, -30273, -31356, -32137, -32609, -32767, -32609, -32137, -31356, -30273,
    -28898, -27245, -25329, -23170, -20787, -18204, -15446, -12539, -9511, -6392, -3211,
];

fn synthesize_pcm(effect: SoundEffect, out: &mut [u8]) -> usize {
    let max_frames = out.len() / STEREO_FRAME_BYTES;
    let frames = match effect {
        SoundEffect::Pop { pitch_seed, combo } => {
            synth_pop(pitch_seed, combo, out, max_frames.min(POP_FRAMES))
        }
        SoundEffect::AllPopped => synth_chime(out, max_frames.min(CHIME_FRAMES)),
        SoundEffect::SheetReset => synth_balloon_inflate(out, max_frames.min(BALLOON_FRAMES)),
    };
    frames * STEREO_FRAME_BYTES
}

#[inline]
fn sine_sample(phase: u32) -> i32 {
    SINE_LUT[((phase >> 6) & 63) as usize] as i32
}

#[inline]
fn write_stereo_frame(out: &mut [u8], frame_idx: usize, sample: i16) {
    let [lo, hi] = sample.to_le_bytes();
    let base = frame_idx * STEREO_FRAME_BYTES;
    out[base] = lo;
    out[base + 1] = hi;
    out[base + 2] = lo;
    out[base + 3] = hi;
}

/// Crisp bubble pop: rapid downward frequency sweep + short air-burst noise.
fn synth_pop(pitch_seed: u8, combo: u8, out: &mut [u8], frames: usize) -> usize {
    let mut phase: u32 = 0;
    let mut noise = fastrand::Rng::with_seed(0xA5A5_1337 ^ ((pitch_seed as u64) << 16));
    // Start frequency rises with rapid pop combo for a musical cascade.
    let start_step: u32 = 140 + ((pitch_seed as u32 & 0x0F) * 4) + (combo as u32 * 8);
    let end_step: u32 = 36 + (combo as u32 * 3);
    for i in 0..frames {
        let env = (frames - i) as i32;
        let step = end_step + (start_step * (frames - i) as u32) / frames as u32;
        phase = phase.wrapping_add(step);
        let tone = sine_sample(phase);

        let click = if i < 120 {
            (noise.i16(..) as i32) * (120 - i as i32) / 240
        } else {
            0
        };

        let sample = ((tone * env) / frames as i32 + click) * 3 / 4;
        write_stereo_frame(out, i, sample.clamp(-32767, 32767) as i16);
    }
    frames
}

/// Ascending 3-note celebratory chime.
fn synth_chime(out: &mut [u8], frames: usize) -> usize {
    const NOTE_STEPS: [u32; 3] = [134, 169, 201]; // ~523 Hz, ~659 Hz, ~784 Hz
    let note_len = frames / 3;
    let mut phase: u32 = 0;
    for i in 0..frames {
        let note_idx = (i / note_len).min(2);
        let local_i = i - note_idx * note_len;
        let env = (note_len - local_i) as i32;
        phase = phase.wrapping_add(NOTE_STEPS[note_idx]);
        let tone = sine_sample(phase);
        let sample = (tone * env) / (note_len as i32 * 2);
        write_stereo_frame(out, i, sample.clamp(-32767, 32767) as i16);
    }
    frames
}

/// Balloon inflation sound: band-passed breathy airflow + rising rubbery
/// resonance tone across the reset wave.
fn synth_balloon_inflate(out: &mut [u8], frames: usize) -> usize {
    let mut noise = fastrand::Rng::with_seed(0x5A3C_9911);
    let mut lp_fast: i32 = 0;
    let mut lp_slow: i32 = 0;
    let mut phase: u32 = 0;
    let total = frames.max(1);

    for i in 0..frames {
        let raw = (noise.i16(..) as i32) / 3;
        lp_fast += (raw - lp_fast) / 4;
        lp_slow += (raw - lp_slow) / 16;
        let breath = lp_fast - lp_slow;

        // Rising rubbery tone: ~155 Hz (step 40) -> ~450 Hz (step 115)
        let step = 40 + ((i as u32 * 75) / total as u32);
        phase = phase.wrapping_add(step);
        let tone = sine_sample(phase);

        let env = if i < BALLOON_FADE_IN_FRAMES {
            i as i32 * 256 / BALLOON_FADE_IN_FRAMES as i32
        } else if i + BALLOON_FADE_OUT_FRAMES >= total {
            let rem = total.saturating_sub(i + 1);
            rem as i32 * 256 / BALLOON_FADE_OUT_FRAMES as i32
        } else {
            256
        };

        let mixed = (breath * 3 / 4) + (tone / 5);
        let sample = (mixed * env) / 256;
        write_stereo_frame(out, i, sample.clamp(-32767, 32767) as i16);
    }
    frames
}
