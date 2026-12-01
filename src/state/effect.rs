use crate::{
    StartPopAnimTimer,
    bubble_wrap_ui::hit_test_bubble,
    config_consts::{POP_ANIM_STEP_DUR, POP_ANIM_STEPS},
    state::{BubbleState, ScreenShown, State},
};
use effect_lite::Effect;
use embassy_time::Instant;

#[derive(Copy, Clone, Debug, defmt::Format)]
pub enum Event {
    Touch(TouchEvent),
    Timer(TimerEvent),
}

#[derive(Copy, Clone, Debug, defmt::Format)]
pub enum TouchEvent {
    Point { x: u16, y: u16 },
    Released,
}

#[derive(Copy, Clone, Debug, defmt::Format)]
pub enum TimerEvent {
    PopAnimStep { index: usize, started_at: Instant },
}

impl Effect<&mut State> for Event {
    type Output = Option<StartPopAnimTimer>;

    fn resolve(self, state: &mut State) -> Self::Output {
        let mut pop_anim_effect = None;

        match self {
            Event::Touch(TouchEvent::Point { x, y }) => match state.screen_shown {
                ScreenShown::AllPopped => {}
                ScreenShown::Playing => {
                    if let Some(index) = hit_test_bubble(x, y)
                        && state.bubbles[index] == BubbleState::Unpopped
                    {
                        let now = Instant::now();
                        state.bubbles[index] = BubbleState::Popping {
                            step: 0,
                            started_at: now,
                        };
                        state.total_popped += 1;
                        pop_anim_effect = Some(StartPopAnimTimer {
                            index,
                            started_at: now,
                            next_at: now + POP_ANIM_STEP_DUR,
                        });
                    }
                }
            },
            Event::Touch(TouchEvent::Released) => {}
            Event::Timer(TimerEvent::PopAnimStep { index, started_at }) => {
                if let Some(BubbleState::Popping {
                    step,
                    started_at: bubble_started_at,
                }) = state.bubbles.get(index).copied()
                    && bubble_started_at == started_at
                {
                    let next_step = step + 1;
                    if next_step >= POP_ANIM_STEPS {
                        state.bubbles[index] = BubbleState::Popped;
                        if state
                            .bubbles
                            .iter()
                            .all(|b| matches!(b, BubbleState::Popped))
                        {
                            state.sheets_popped += 1;
                            state.screen_shown = ScreenShown::AllPopped;
                        }
                    } else {
                        state.bubbles[index] = BubbleState::Popping {
                            step: next_step,
                            started_at,
                        };
                        pop_anim_effect = Some(StartPopAnimTimer {
                            index,
                            started_at,
                            next_at: started_at + POP_ANIM_STEP_DUR * (next_step as u32 + 1),
                        });
                    }
                }
            }
        }

        pop_anim_effect
    }
}
