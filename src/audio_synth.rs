use crate::config_consts::AUDIO_SAMPLE_RATE_HZ;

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
pub struct BatteryInfo {
    pub present: bool,
    pub percent: u8,
    pub charging: bool,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, defmt::Format)]
pub struct AudioSettings {
    pub sound_enabled: bool,
    pub volume: VolumeLevel,
}

impl Default for AudioSettings {
    fn default() -> Self {
        Self {
            sound_enabled: true,
            volume: VolumeLevel::High,
        }
    }
}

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

pub trait AudioSink {
    fn play(&self, effect: SoundEffect, volume: VolumeLevel);
}

/// 64-sample signed sine lookup table (-32767..=32767).
const SINE_LUT: [i16; 64] = [
    0, 3211, 6392, 9511, 12539, 15446, 18204, 20787, 23170, 25329, 27245, 28898, 30273, 31356,
    32137, 32609, 32767, 32609, 32137, 31356, 30273, 28898, 27245, 25329, 23170, 20787, 18204,
    15446, 12539, 9511, 6392, 3211, 0, -3211, -6392, -9511, -12539, -15446, -18204, -20787, -23170,
    -25329, -27245, -28898, -30273, -31356, -32137, -32609, -32767, -32609, -32137, -31356, -30273,
    -28898, -27245, -25329, -23170, -20787, -18204, -15446, -12539, -9511, -6392, -3211,
];

pub fn synthesize_pcm(effect: SoundEffect, out: &mut [u8]) -> usize {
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
