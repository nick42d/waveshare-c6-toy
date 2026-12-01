use crate::{
    DISPLAY_SIGNAL,
    bubble_wrap_ui::{BubbleVisual, DisplayState},
    config_consts::TOTAL_BUBBLES,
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
    pub screen_shown: ScreenShown,
    pub last_display_state: Option<DisplayState>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            bubbles: [BubbleState::Unpopped; TOTAL_BUBBLES],
            sheets_popped: 0,
            total_popped: 0,
            sound_enabled: true,
            screen_shown: ScreenShown::Playing,
            last_display_state: None,
        }
    }
}

impl State {
    pub fn reset_sheet(&mut self) {
        self.bubbles = [BubbleState::Unpopped; TOTAL_BUBBLES];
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
                }
            }
            ScreenShown::AllPopped => DisplayState::AllPopped {
                sheets_popped: self.sheets_popped,
                total_popped: self.total_popped,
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
