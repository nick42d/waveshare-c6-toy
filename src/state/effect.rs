use crate::{
    PlaySound, StartTimerEffect,
    bubble_wrap_ui::{BubbleVisual, hit_test_bubble},
    config_consts::{COMBO_WINDOW, MAX_COMBO, POP_ANIM_STEP_DUR, POP_ANIM_STEPS},
    hardware_controllers::{BatteryInfo, SoundEffect},
    state::{ActivePop, ScreenShown, State},
};
use effect_lite::Effect;
use embassy_time::Instant;

#[derive(Copy, Clone, Debug, defmt::Format)]
pub enum Event {
    Touch(TouchEvent),
    Button(ButtonEvent),
    Imu(ImuEvent),
    BatteryMonitorUpdate(BatteryInfo),
    Timer(TimerEvent),
}

#[derive(Copy, Clone, Debug, defmt::Format)]
pub enum TouchEvent {
    Point { x: u16, y: u16 },
    Released,
}

#[derive(Copy, Clone, Debug, defmt::Format)]
pub enum ButtonEvent {
    SoundToggle,
}

#[derive(Copy, Clone, Debug, defmt::Format)]
pub enum ImuEvent {
    Shaken,
    TiltChanged { dx: i8, dy: i8 },
}

#[derive(Copy, Clone, Debug, defmt::Format)]
pub enum TimerEvent {
    PopAnimStep { index: usize, started_at: Instant },
    ResetAnimStep { sheet_gen: u32 },
}

impl Effect<&mut State> for Event {
    type Output = (Option<StartTimerEffect>, Option<PlaySound>);

    fn resolve(self, state: &mut State) -> Self::Output {
        let mut timer_effect = None;
        let mut sound_effect = None;

        match self {
            Event::Button(ButtonEvent::SoundToggle) => {
                state.sound_enabled = !state.sound_enabled;
                if state.sound_enabled {
                    sound_effect = Some(PlaySound(SoundEffect::Pop {
                        pitch_seed: 7,
                        combo: 0,
                    }));
                }
            }
            Event::Imu(ImuEvent::Shaken) => {
                state.reset_sheet();
                timer_effect = Some(StartTimerEffect::ResetAnim {
                    sheet_gen: state.sheet_gen,
                });
                if state.sound_enabled {
                    sound_effect = Some(PlaySound(SoundEffect::SheetReset));
                }
            }
            Event::Imu(ImuEvent::TiltChanged { dx, dy }) => {
                state.tilt_x = dx;
                state.tilt_y = dy;
            }
            Event::Touch(TouchEvent::Point { x, y }) => match state.screen_shown {
                ScreenShown::AllPopped => {}
                ScreenShown::Playing => {
                    if let Some(index) = hit_test_bubble(state.crop, x, y)
                        && state.bubbles[index] == BubbleVisual::Unpopped
                        && let Some(slot) = state.active_pops.iter_mut().find(|s| s.is_none())
                    {
                        let now = Instant::now();
                        if state.round_started_at.is_none() {
                            state.round_started_at = Some(now);
                        }
                        if state
                            .last_pop_at
                            .is_some_and(|prev| now.saturating_duration_since(prev) <= COMBO_WINDOW)
                        {
                            state.combo_count = (state.combo_count + 1).min(MAX_COMBO);
                        } else {
                            state.combo_count = 0;
                        }
                        state.last_pop_at = Some(now);
                        state.bubbles[index] = BubbleVisual::Popping(0);
                        *slot = Some(ActivePop {
                            index,
                            started_at: now,
                        });
                        state.total_popped += 1;
                        if state.sound_enabled {
                            let pitch_seed = ((state.total_popped as u8).wrapping_mul(5))
                                .wrapping_add(index as u8);
                            sound_effect = Some(PlaySound(SoundEffect::Pop {
                                pitch_seed,
                                combo: state.combo_count,
                            }));
                        }
                        timer_effect = Some(StartTimerEffect::PopAnim {
                            index,
                            started_at: now,
                            next_at: now + POP_ANIM_STEP_DUR,
                        });
                    }
                }
            },
            Event::Touch(TouchEvent::Released) => {}
            Event::BatteryMonitorUpdate(info) => {
                state.battery = Some(info);
            }
            Event::Timer(TimerEvent::PopAnimStep { index, started_at }) => {
                (timer_effect, sound_effect) = resolve_pop_anim_step(index, started_at, state);
            }
            Event::Timer(TimerEvent::ResetAnimStep { sheet_gen }) => {
                if sheet_gen == state.sheet_gen && state.advance_reset_wave() {
                    timer_effect = Some(StartTimerEffect::ResetAnim { sheet_gen });
                }
            }
        }

        (timer_effect, sound_effect)
    }
}

fn resolve_pop_anim_step(
    index: usize,
    started_at: Instant,
    state: &mut State,
) -> (Option<StartTimerEffect>, Option<PlaySound>) {
    let mut pop_anim_effect = None;
    let mut sound_effect = None;

    if let Some(slot) = state
        .active_pops
        .iter_mut()
        .find(|s| matches!(s, Some(pop) if pop.index == index && pop.started_at == started_at))
        && let BubbleVisual::Popping(step) = state.bubbles[index]
    {
        let next_step = step + 1;
        if next_step >= POP_ANIM_STEPS {
            state.bubbles[index] = BubbleVisual::Popped;
            *slot = None;
            if state.all_playable_popped() {
                state.sheets_popped += 1;
                if let Some(started) = state.round_started_at {
                    let elapsed_ms =
                        Instant::now().saturating_duration_since(started).as_millis() as u32;
                    state.last_clear_ms = Some(elapsed_ms);
                    let new_best = state.best_clear_ms.is_none_or(|best| elapsed_ms < best);
                    if new_best {
                        state.best_clear_ms = Some(elapsed_ms);
                    }
                    state.is_new_best = new_best;
                }
                state.screen_shown = ScreenShown::AllPopped;
                if state.sound_enabled {
                    sound_effect = Some(PlaySound(SoundEffect::AllPopped));
                }
            }
        } else {
            state.bubbles[index] = BubbleVisual::Popping(next_step);
            pop_anim_effect = Some(StartTimerEffect::PopAnim {
                index,
                started_at,
                next_at: started_at + POP_ANIM_STEP_DUR * (next_step as u32 + 1),
            });
        }
    }

    (pop_anim_effect, sound_effect)
}
