use crate::{
    DISPLAY_SIGNAL,
    bubble_wrap_ui::{BubbleVisual, DisplayState, SheetOrigin},
    config_consts::{SHEET_MAX_X, SHEET_MAX_Y, SHEET_MIN_X, SHEET_MIN_Y, TOTAL_BUBBLES},
    hardware_controllers::BatteryInfo,
};
use embassy_time::Instant;

pub mod effect;

#[derive(Copy, Clone, PartialEq, Eq, Default, defmt::Format)]
pub enum BubbleState {
    #[default]
    Unpopped,
    Popping {
        step: u8,
        started_at: Instant,
    },
    Popped,
}

impl BubbleState {
    pub fn to_visual(self) -> BubbleVisual {
        match self {
            BubbleState::Unpopped => BubbleVisual::Unpopped,
            BubbleState::Popping { step, .. } => BubbleVisual::Popping(step),
            BubbleState::Popped => BubbleVisual::Popped,
        }
    }
}

#[derive(Copy, Clone, PartialEq, Eq, Default, defmt::Format)]
pub enum ScreenShown {
    #[default]
    Playing,
    AllPopped,
}

#[derive(defmt::Format)]
pub struct State {
    pub bubbles: [BubbleState; TOTAL_BUBBLES],
    pub sheets_popped: u32,
    pub total_popped: u32,
    pub sound_enabled: bool,
    pub battery: Option<BatteryInfo>,
    pub tilt_x: i8,
    pub tilt_y: i8,
    pub sheet_origin: SheetOrigin,
    rng_state: u32,
    pub round_started_at: Option<Instant>,
    pub last_pop_at: Option<Instant>,
    pub combo_count: u8,
    pub last_clear_ms: Option<u32>,
    pub best_clear_ms: Option<u32>,
    pub is_new_best: bool,
    pub screen_shown: ScreenShown,
    pub last_display_state: Option<DisplayState>,
}

impl State {
    pub fn new(rng_seed: u32) -> Self {
        let mut rng_state = if rng_seed == 0 { 0x1234_5678 } else { rng_seed };
        let sheet_origin = Self::random_sheet_origin_from(&mut rng_state);
        Self {
            bubbles: [BubbleState::Unpopped; TOTAL_BUBBLES],
            sheets_popped: 0,
            total_popped: 0,
            sound_enabled: true,
            battery: None,
            tilt_x: 0,
            tilt_y: 0,
            sheet_origin,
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

    fn random_sheet_origin_from(rng_state: &mut u32) -> SheetOrigin {
        let mut x = *rng_state;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        *rng_state = x;
        let span_x = ((SHEET_MAX_X - SHEET_MIN_X) / 2 + 1) as u32;
        let span_y = ((SHEET_MAX_Y - SHEET_MIN_Y) / 2 + 1) as u32;
        let ox = SHEET_MIN_X + (x % span_x) as i32 * 2;
        let oy = SHEET_MIN_Y + ((x >> 8) % span_y) as i32 * 2;
        SheetOrigin { x: ox, y: oy }
    }

    pub fn reset_sheet(&mut self) {
        self.bubbles = [BubbleState::Unpopped; TOTAL_BUBBLES];
        self.sheet_origin = Self::random_sheet_origin_from(&mut self.rng_state);
        self.round_started_at = None;
        self.last_pop_at = None;
        self.combo_count = 0;
        self.is_new_best = false;
        self.screen_shown = ScreenShown::Playing;
    }

    pub fn to_display_state(&self) -> DisplayState {
        match self.screen_shown {
            ScreenShown::Playing => {
                let mut visuals = [BubbleVisual::Unpopped; TOTAL_BUBBLES];
                let mut popped_count = 0u8;
                for (i, bubble) in self.bubbles.iter().enumerate() {
                    visuals[i] = bubble.to_visual();
                    if matches!(bubble, BubbleState::Popped) {
                        popped_count += 1;
                    }
                }
                DisplayState::Playing {
                    bubbles: visuals,
                    popped_count,
                    sheets_popped: self.sheets_popped,
                    sound_enabled: self.sound_enabled,
                    battery: self.battery,
                    tilt_x: self.tilt_x,
                    tilt_y: self.tilt_y,
                    sheet_origin: self.sheet_origin,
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
    if state.last_display_state.as_ref() != Some(&next_display_state) {
        DISPLAY_SIGNAL.signal(next_display_state.clone());
        state.last_display_state = Some(next_display_state);
    }
}
