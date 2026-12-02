use crate::{
    ui::DisplayState,
    config_consts::{
        COMBO_WINDOW, FULL_CELL_SIZE, FULL_GRID_COLS, FULL_GRID_ROWS, FULL_ROW_STEP,
        MAX_ACTIVE_POPS, MAX_BUBBLES, MAX_COMBO,
    },
    grid::{BubbleVisual, CropOffset, is_bubble_playable},
    hardware_controllers::{AudioSettings, BatteryInfo, VolumeLevel},
};
use embassy_time::Instant;

pub mod effect;

#[derive(Copy, Clone, PartialEq, Eq, defmt::Format)]
pub struct ActivePop {
    pub index: usize,
    pub started_at: Instant,
}

#[derive(Copy, Clone, PartialEq, Eq, Default, defmt::Format)]
pub enum ScreenShown {
    #[default]
    Playing,
    AllPopped,
}

#[derive(Default, defmt::Format)]
pub struct RoundStats {
    pub started_at: Option<Instant>,
    pub last_pop_at: Option<Instant>,
    pub combo_count: u8,
    pub last_clear_ms: Option<u32>,
    pub best_clear_ms: Option<u32>,
    pub is_new_best: bool,
}

impl RoundStats {
    pub fn record_pop(&mut self, now: Instant) {
        if self.started_at.is_none() {
            self.started_at = Some(now);
        }
        if self
            .last_pop_at
            .is_some_and(|prev| now.saturating_duration_since(prev) <= COMBO_WINDOW)
        {
            self.combo_count = (self.combo_count + 1).min(MAX_COMBO);
        } else {
            self.combo_count = 0;
        }
        self.last_pop_at = Some(now);
    }

    pub fn record_clear(&mut self, now: Instant) {
        let Some(started) = self.started_at else {
            return;
        };
        let elapsed_ms = now.saturating_duration_since(started).as_millis() as u32;
        self.last_clear_ms = Some(elapsed_ms);
        let new_best = self.best_clear_ms.is_none_or(|best| elapsed_ms < best);
        if new_best {
            self.best_clear_ms = Some(elapsed_ms);
        }
        self.is_new_best = new_best;
    }

    pub fn reset_round(&mut self) {
        self.started_at = None;
        self.last_pop_at = None;
        self.combo_count = 0;
        self.is_new_best = false;
    }
}

#[derive(defmt::Format)]
pub struct State {
    pub bubbles: [BubbleVisual; MAX_BUBBLES],
    pub active_pops: [Option<ActivePop>; MAX_ACTIVE_POPS],
    pub sheets_popped: u32,
    pub total_popped: u32,
    pub sound_enabled: bool,
    pub volume: VolumeLevel,
    pub battery: Option<BatteryInfo>,
    pub tilt_x: i8,
    pub tilt_y: i8,
    pub crop: CropOffset,
    pub sheet_gen: u32,
    pub reset_wave_row: Option<u8>,
    rng_state: u32,
    pub round: RoundStats,
    pub screen_shown: ScreenShown,
    pub last_display_state: Option<alloc::boxed::Box<DisplayState>>,
}

impl State {
    pub fn new(rng_seed: u32, audio: AudioSettings, initial_tilt: (i8, i8)) -> Self {
        let mut rng_state = if rng_seed == 0 { 0x1234_5678 } else { rng_seed };
        let crop = Self::random_crop_from(&mut rng_state);
        Self {
            bubbles: [BubbleVisual::Unpopped; MAX_BUBBLES],
            active_pops: [None; MAX_ACTIVE_POPS],
            sheets_popped: 0,
            total_popped: 0,
            sound_enabled: audio.sound_enabled,
            volume: audio.volume,
            battery: None,
            tilt_x: initial_tilt.0,
            tilt_y: initial_tilt.1,
            crop,
            sheet_gen: rng_state,
            reset_wave_row: None,
            rng_state,
            round: RoundStats::default(),
            screen_shown: ScreenShown::Playing,
            last_display_state: None,
        }
    }

    fn random_crop_from(rng_state: &mut u32) -> CropOffset {
        let mut rng = fastrand::Rng::with_seed(*rng_state as u64);
        let span_x = (FULL_CELL_SIZE / 2) as u32;
        let span_y = (FULL_ROW_STEP / 2) as u32;
        let ox = rng.u32(0..span_x) as i32 * 2;
        let oy = rng.u32(0..span_y) as i32 * 2;
        *rng_state = rng.u32(..);
        CropOffset { x: ox, y: oy }
    }

    pub fn all_playable_popped(&self) -> bool {
        (0..MAX_BUBBLES)
            .filter(|&i| is_bubble_playable(self.crop, i))
            .all(|i| self.bubbles[i] == BubbleVisual::Popped)
    }

    pub fn reset_sheet(&mut self) {
        self.bubbles.fill(BubbleVisual::Popped);
        self.bubbles[..FULL_GRID_COLS].fill(BubbleVisual::Inflating(0));
        self.reset_wave_row = Some(1);
        self.active_pops.fill(None);
        self.crop = Self::random_crop_from(&mut self.rng_state);
        self.sheet_gen = self.rng_state;
        self.round.reset_round();
        self.screen_shown = ScreenShown::Playing;
    }

    pub fn advance_reset_wave(&mut self) -> bool {
        for b in &mut self.bubbles {
            *b = match *b {
                BubbleVisual::Inflating(0) => BubbleVisual::Inflating(1),
                BubbleVisual::Inflating(1) => BubbleVisual::Inflating(2),
                BubbleVisual::Inflating(_) => BubbleVisual::Unpopped,
                other => other,
            };
        }
        if let Some(row) = self.reset_wave_row {
            let start = row as usize * FULL_GRID_COLS;
            let end = (start + FULL_GRID_COLS).min(MAX_BUBBLES);
            self.bubbles[start..end].fill(BubbleVisual::Inflating(0));
            self.reset_wave_row = (row + 1 < FULL_GRID_ROWS as u8).then_some(row + 1);
        }
        self.reset_wave_row.is_some()
            || self
                .bubbles
                .iter()
                .any(|b| matches!(b, BubbleVisual::Inflating(_)))
    }

    pub fn audio_settings(&self) -> AudioSettings {
        AudioSettings {
            sound_enabled: self.sound_enabled,
            volume: self.volume,
        }
    }

    pub fn to_display_state(&self) -> DisplayState {
        match self.screen_shown {
            ScreenShown::Playing => {
                let (popped_count, playable_count) = self
                    .bubbles
                    .iter()
                    .enumerate()
                    .filter(|&(i, _)| is_bubble_playable(self.crop, i))
                    .fold((0u8, 0u8), |(popped, playable), (_, visual)| {
                        let is_popped = u8::from(matches!(visual, BubbleVisual::Popped));
                        (popped + is_popped, playable + 1)
                    });
                DisplayState::Playing {
                    bubbles: self.bubbles,
                    popped_count,
                    playable_count,
                    sheets_popped: self.sheets_popped,
                    sound_enabled: self.sound_enabled,
                    volume: self.volume,
                    battery: self.battery,
                    tilt_x: self.tilt_x,
                    tilt_y: self.tilt_y,
                    crop: self.crop,
                    sheet_gen: self.sheet_gen,
                }
            }
            ScreenShown::AllPopped => DisplayState::AllPopped {
                sheets_popped: self.sheets_popped,
                total_popped: self.total_popped,
                last_clear_ms: self.round.last_clear_ms,
                best_clear_ms: self.round.best_clear_ms,
                is_new_best: self.round.is_new_best,
            },
        }
    }

    /// Returns the next display frame if it differs from the last emitted frame.
    pub fn take_changed_display_state(&mut self) -> Option<alloc::boxed::Box<DisplayState>> {
        let next = self.to_display_state();
        if self.last_display_state.as_deref() == Some(&next) {
            return None;
        }
        let boxed = alloc::boxed::Box::new(next.clone());
        match self.last_display_state {
            Some(ref mut prev) => **prev = next,
            None => self.last_display_state = Some(alloc::boxed::Box::new(next)),
        }
        Some(boxed)
    }
}
