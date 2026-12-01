use crate::{
    DISPLAY_SIGNAL,
    bubble_wrap_ui::{BubbleVisual, CropOffset, DisplayState, is_bubble_playable},
    config_consts::{FULL_CELL_SIZE, FULL_GRID_COLS, FULL_GRID_ROWS, FULL_ROW_STEP, MAX_BUBBLES},
    hardware_controllers::BatteryInfo,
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

#[derive(defmt::Format)]
pub struct State {
    pub bubbles: [BubbleVisual; MAX_BUBBLES],
    pub active_pops: [Option<ActivePop>; 8],
    pub sheets_popped: u32,
    pub total_popped: u32,
    pub sound_enabled: bool,
    pub battery: Option<BatteryInfo>,
    pub tilt_x: i8,
    pub tilt_y: i8,
    pub crop: CropOffset,
    pub sheet_gen: u32,
    pub reset_wave_row: Option<u8>,
    rng_state: u32,
    pub round_started_at: Option<Instant>,
    pub last_pop_at: Option<Instant>,
    pub combo_count: u8,
    pub last_clear_ms: Option<u32>,
    pub best_clear_ms: Option<u32>,
    pub is_new_best: bool,
    pub screen_shown: ScreenShown,
    pub last_display_state: Option<alloc::boxed::Box<DisplayState>>,
}

impl State {
    pub fn new(rng_seed: u32) -> Self {
        let mut rng_state = if rng_seed == 0 { 0x1234_5678 } else { rng_seed };
        let crop = Self::random_crop_from(&mut rng_state);
        Self {
            bubbles: [BubbleVisual::Unpopped; MAX_BUBBLES],
            active_pops: [None; 8],
            sheets_popped: 0,
            total_popped: 0,
            sound_enabled: true,
            battery: None,
            tilt_x: 0,
            tilt_y: 0,
            crop,
            sheet_gen: rng_state,
            reset_wave_row: None,
            rng_state,
            round_started_at: None,
            last_pop_at: None,
            combo_count: 0,
            last_clear_ms: None,
            best_clear_ms: None,
            is_new_best: false,
            screen_shown: ScreenShown::Playing,
            last_display_state: None,
        }
    }

    fn random_crop_from(rng_state: &mut u32) -> CropOffset {
        let mut x = *rng_state;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        *rng_state = x;
        let span_x = (FULL_CELL_SIZE / 2) as u32;
        let span_y = (FULL_ROW_STEP / 2) as u32;
        let ox = (x % span_x) as i32 * 2;
        let oy = ((x >> 8) % span_y) as i32 * 2;
        CropOffset { x: ox, y: oy }
    }

    pub fn playable_count(&self) -> u8 {
        let mut count = 0u8;
        for i in 0..MAX_BUBBLES {
            if is_bubble_playable(self.crop, i) {
                count += 1;
            }
        }
        count
    }

    pub fn all_playable_popped(&self) -> bool {
        for i in 0..MAX_BUBBLES {
            if is_bubble_playable(self.crop, i) && self.bubbles[i] != BubbleVisual::Popped {
                return false;
            }
        }
        true
    }

    pub fn reset_sheet(&mut self) {
        self.bubbles = [BubbleVisual::Popped; MAX_BUBBLES];
        for b in &mut self.bubbles[..FULL_GRID_COLS] {
            *b = BubbleVisual::Inflating(0);
        }
        self.reset_wave_row = Some(1);
        self.active_pops = [None; 8];
        self.crop = Self::random_crop_from(&mut self.rng_state);
        self.sheet_gen = self.rng_state;
        self.round_started_at = None;
        self.last_pop_at = None;
        self.combo_count = 0;
        self.is_new_best = false;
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
            for b in &mut self.bubbles[start..end] {
                *b = BubbleVisual::Inflating(0);
            }
            self.reset_wave_row = if row + 1 < FULL_GRID_ROWS as u8 {
                Some(row + 1)
            } else {
                None
            };
        }
        self.reset_wave_row.is_some()
            || self
                .bubbles
                .iter()
                .any(|b| matches!(b, BubbleVisual::Inflating(_)))
    }

    pub fn to_display_state(&self) -> DisplayState {
        match self.screen_shown {
            ScreenShown::Playing => {
                let mut popped_count = 0u8;
                let mut playable_count = 0u8;
                for (i, visual) in self.bubbles.iter().enumerate() {
                    if is_bubble_playable(self.crop, i) {
                        playable_count += 1;
                        if matches!(visual, BubbleVisual::Popped) {
                            popped_count += 1;
                        }
                    }
                }
                DisplayState::Playing {
                    bubbles: self.bubbles,
                    popped_count,
                    playable_count,
                    sheets_popped: self.sheets_popped,
                    sound_enabled: self.sound_enabled,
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
                last_clear_ms: self.last_clear_ms,
                best_clear_ms: self.best_clear_ms,
                is_new_best: self.is_new_best,
            },
        }
    }
}

pub fn output_state(state: &mut State) {
    let next_display_state = state.to_display_state();
    if state.last_display_state.as_deref() != Some(&next_display_state) {
        DISPLAY_SIGNAL.signal(alloc::boxed::Box::new(next_display_state.clone()));
        match state.last_display_state {
            Some(ref mut boxed) => **boxed = next_display_state,
            None => state.last_display_state = Some(alloc::boxed::Box::new(next_display_state)),
        }
    }
}
