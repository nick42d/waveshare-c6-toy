use crate::config_consts::ES8311_ADDR;
use defmt::{info, warn};
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::signal::Signal;
use embassy_time::{Duration, Timer};
use esp_hal::dma::DmaTxBuf;
use esp_hal::i2c::master::I2c;
use esp_hal::i2s::master::I2sTx;

pub const AUDIO_BUF_BYTES: usize = 8192;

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

    pub const fn dac_register(self) -> u8 {
        match self {
            Self::Low => 0x93,
            Self::Medium => 0xA7,
            Self::High => 0xBF,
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
    /// slave playback.
    pub fn init_codec(i2c: &mut I2c<'_, esp_hal::Blocking>, initial_volume: VolumeLevel) {
        // Register sequence for ES8311 16kHz 16-bit I2S slave DAC output (MCLK = 256 * Fs = 4.096MHz).
        let init_seq: &[(u8, u8)] = &[
            (0x00, 0x1F), // Soft reset
            (0x00, 0x80), // Power on, slave I2S mode
            (0x01, 0x3F), // Enable all clocks, MCLK from pin
            (0x02, 0x00), // MCLK pre-divider = 1, mult = 1
            (0x03, 0x10), // Single-speed mode, fs_mode = 0
            (0x04, 0x10), // LRCK divider
            (0x05, 0x00), // ADC/DAC clock div
            (0x06, 0x03), // BCLK divider
            (0x07, 0x00), // Tri-state off
            (0x08, 0xFF), // LRCK divider low
            (0x09, 0x0C), // SDP IN: 16-bit Philips I2S
            (0x0D, 0x01), // Power up analog / VMID
            (0x0E, 0x02), // Enable analog PGA / DAC ref
            (0x12, 0x00), // Enable DAC
            (0x13, 0x10), // Route DAC to output driver
            (0x31, 0x60), // Mute DAC while idle (DAC_DSMMUTE | DAC_DEMMUTE)
            (0x32, initial_volume.dac_register()), // DAC volume
        ];

        for &(reg, val) in init_seq {
            if let Err(e) = i2c.write(ES8311_ADDR, &[reg, val]) {
                warn!("ES8311 I2C init write reg {:#04x} failed: {}", reg, e);
                return;
            }
        }
        info!("ES8311 audio codec initialized");
    }

    /// Mute or unmute the ES8311 DAC over async I2C (`0x60` = muted, `0x00` = unmuted).
    pub async fn set_muted(i2c: &mut I2c<'_, esp_hal::Async>, muted: bool) {
        let val = if muted { 0x60 } else { 0x00 };
        if let Err(e) = i2c.write_async(ES8311_ADDR, &[0x31, val]).await {
            warn!("ES8311 I2C mute write failed: {}", e);
        }
    }

    /// Update the ES8311 DAC volume register over async I2C.
    pub async fn set_volume(i2c: &mut I2c<'_, esp_hal::Async>, volume: VolumeLevel) {
        if let Err(e) = i2c
            .write_async(ES8311_ADDR, &[0x32, volume.dac_register()])
            .await
        {
            warn!("ES8311 I2C volume write failed: {}", e);
        }
    }

    /// Synthesize and stream a sound effect over I2S DMA.
    pub async fn play(&mut self, effect: SoundEffect) {
        let (Some(mut i2s_tx), Some(mut tx_buf)) = (self.i2s_tx.take(), self.tx_buf.take()) else {
            return;
        };

        let mut balloon = match effect {
            SoundEffect::SheetReset => {
                let chunk_frames = tx_buf.as_mut_slice().len() / 4;
                Some(BalloonSynth::new(chunk_frames * BALLOON_INFLATE_CHUNKS))
            }
            _ => None,
        };
        let mut chunks_left = if balloon.is_some() {
            BALLOON_INFLATE_CHUNKS
        } else {
            1
        };

        while chunks_left > 0 {
            chunks_left -= 1;
            let slice = tx_buf.as_mut_slice();
            let frames = match (&mut balloon, effect) {
                (Some(synth), _) => synth.fill_chunk(slice),
                (None, SoundEffect::Pop { pitch_seed, combo }) => {
                    synth_pop(pitch_seed, combo, slice, (slice.len() / 4).min(800))
                }
                (None, _) => synth_chime(slice, (slice.len() / 4).min(2048)),
            };
            let ok;
            (i2s_tx, tx_buf, ok) = stream_chunk(i2s_tx, tx_buf, frames * 4).await;
            if !ok {
                break;
            }
        }

        self.i2s_tx = Some(i2s_tx);
        self.tx_buf = Some(tx_buf);
    }
}

async fn stream_chunk(
    i2s_tx: I2sTx<'_, esp_hal::Blocking>,
    mut tx_buf: DmaTxBuf,
    byte_len: usize,
) -> (I2sTx<'_, esp_hal::Blocking>, DmaTxBuf, bool) {
    tx_buf.set_length(byte_len);
    match i2s_tx.write(tx_buf) {
        Ok(transfer) => {
            while !transfer.is_done() {
                Timer::after(Duration::from_millis(5)).await;
            }
            let (res, returned_tx, returned_buf) = transfer.wait();
            if let Err(e) = res {
                warn!("I2S DMA transfer error: {}", e);
                return (returned_tx, returned_buf, false);
            }
            (returned_tx, returned_buf, true)
        }
        Err((err, returned_tx, returned_buf)) => {
            warn!("I2S write start error: {}", err);
            (returned_tx, returned_buf, false)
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

const BALLOON_INFLATE_CHUNKS: usize = 6;

#[inline]
fn write_stereo_frame(out: &mut [u8], frame_idx: usize, sample: i16) {
    let [lo, hi] = sample.to_le_bytes();
    let base = frame_idx * 4;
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
        let tone = SINE_LUT[((phase >> 6) & 63) as usize] as i32;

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
        let tone = SINE_LUT[((phase >> 6) & 63) as usize] as i32;
        let sample = (tone * env) / (note_len as i32 * 2);
        write_stereo_frame(out, i, sample.clamp(-32767, 32767) as i16);
    }
    frames
}

/// Streaming balloon-inflation synthesizer: band-passed breathy airflow +
/// rising rubbery resonance tone across the reset wave.
struct BalloonSynth {
    noise: fastrand::Rng,
    lp_fast: i32,
    lp_slow: i32,
    phase: u32,
    frame: usize,
    total_frames: usize,
}

impl BalloonSynth {
    fn new(total_frames: usize) -> Self {
        Self {
            noise: fastrand::Rng::with_seed(0x5A3C_9911),
            lp_fast: 0,
            lp_slow: 0,
            phase: 0,
            frame: 0,
            total_frames: total_frames.max(1),
        }
    }

    fn fill_chunk(&mut self, out: &mut [u8]) -> usize {
        const FADE_IN_FRAMES: usize = 1920; // 120 ms at 16 kHz
        const FADE_OUT_FRAMES: usize = 2400; // 150 ms at 16 kHz
        let frames = out.len() / 4;
        for i in 0..frames {
            let idx = self.frame;
            self.frame += 1;

            let raw = (self.noise.i16(..) as i32) / 3;
            self.lp_fast += (raw - self.lp_fast) / 4;
            self.lp_slow += (raw - self.lp_slow) / 16;
            let breath = self.lp_fast - self.lp_slow;

            // Rising rubbery tone: ~155 Hz (step 40) -> ~450 Hz (step 115)
            let step = 40 + ((idx as u32 * 75) / self.total_frames as u32);
            self.phase = self.phase.wrapping_add(step);
            let tone = SINE_LUT[((self.phase >> 6) & 63) as usize] as i32;

            let env = if idx < FADE_IN_FRAMES {
                idx as i32 * 256 / FADE_IN_FRAMES as i32
            } else if idx + FADE_OUT_FRAMES >= self.total_frames {
                let rem = self.total_frames.saturating_sub(idx + 1);
                rem as i32 * 256 / FADE_OUT_FRAMES as i32
            } else {
                256
            };

            let mixed = (breath * 3 / 4) + (tone / 5);
            let sample = (mixed * env) / 256;
            write_stereo_frame(out, i, sample.clamp(-32767, 32767) as i16);
        }
        frames
    }
}
