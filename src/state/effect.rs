use crate::{
    config_consts::{POP_ANIM_STEP_DUR, POP_ANIM_STEPS, RESET_WAVE_STEP_DUR},
    grid::{BubbleVisual, hit_test_bubble},
    hardware_controllers::{AudioController, BatteryInfo, SoundEffect, VolumeLevel},
    state::{ActivePop, ScreenShown, State},
    utils::{TimerFuture, timer_future_at, timer_future_in},
};
use effect_lite::Effect;
use embassy_time::Instant;

#[must_use]
#[derive(Debug, defmt::Format)]
pub struct PlaySound(pub SoundEffect, pub VolumeLevel);

impl Effect<&AudioController<'_>> for PlaySound {
    type Output = ();
    fn resolve(self, audio_controller: &AudioController<'_>) -> Self::Output {
        audio_controller.play(self.0, self.1);
    }
}

#[must_use]
#[derive(Debug, defmt::Format)]
pub enum StartTimerEffect {
    PopAnim {
        index: usize,
        started_at: Instant,
        next_at: Instant,
    },
    ResetAnim {
        sheet_gen: u32,
    },
}

impl Effect<()> for StartTimerEffect {
    type Output = TimerFuture<Event>;
    fn resolve(self, _: ()) -> Self::Output {
        match self {
            StartTimerEffect::PopAnim {
                index,
                started_at,
                next_at,
            } => timer_future_at(
                Event::Timer(TimerEvent::PopAnimStep { index, started_at }),
                next_at,
            ),
            StartTimerEffect::ResetAnim { sheet_gen } => timer_future_in(
                Event::Timer(TimerEvent::ResetAnimStep { sheet_gen }),
                RESET_WAVE_STEP_DUR,
            ),
        }
    }
}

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
}

#[derive(Copy, Clone, Debug, defmt::Format)]
pub enum ButtonEvent {
    SoundToggle,
    VolumeCycle,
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
    type Output = (Option<StartTimerEffect>, Option<PlaySound>, bool);

    fn resolve(self, state: &mut State) -> Self::Output {
        match self {
            Event::Button(ButtonEvent::SoundToggle) => {
                state.sound_enabled = !state.sound_enabled;
                let sound = state.sound_enabled.then_some(PlaySound(
                    SoundEffect::Pop {
                        pitch_seed: 7,
                        combo: 0,
                    },
                    state.volume,
                ));
                (None, sound, false)
            }
            Event::Button(ButtonEvent::VolumeCycle) => {
                state.volume = state.volume.next();
                state.sound_enabled = true;
                let sound = Some(PlaySound(
                    SoundEffect::Pop {
                        pitch_seed: 7,
                        combo: 0,
                    },
                    state.volume,
                ));
                (None, sound, false)
            }
            Event::Imu(ImuEvent::Shaken) => {
                state.reset_sheet();
                let timer = StartTimerEffect::ResetAnim {
                    sheet_gen: state.sheet_gen,
                };
                let sound = state
                    .sound_enabled
                    .then_some(PlaySound(SoundEffect::SheetReset, state.volume));
                (Some(timer), sound, true)
            }
            Event::Imu(ImuEvent::TiltChanged { dx, dy }) => {
                state.tilt_x = dx;
                state.tilt_y = dy;
                (None, None, false)
            }
            Event::Touch(TouchEvent::Point { x, y }) => {
                let (timer, sound) = resolve_touch_point(x, y, state);
                (timer, sound, false)
            }
            Event::BatteryMonitorUpdate(info) => {
                state.battery = Some(info);
                (None, None, false)
            }
            Event::Timer(TimerEvent::PopAnimStep { index, started_at }) => {
                let (timer, sound) = resolve_pop_anim_step(index, started_at, state);
                (timer, sound, false)
            }
            Event::Timer(TimerEvent::ResetAnimStep { sheet_gen }) => {
                let timer = (sheet_gen == state.sheet_gen && state.advance_reset_wave())
                    .then_some(StartTimerEffect::ResetAnim { sheet_gen });
                (timer, None, false)
            }
        }
    }
}

fn resolve_touch_point(
    x: u16,
    y: u16,
    state: &mut State,
) -> (Option<StartTimerEffect>, Option<PlaySound>) {
    if state.screen_shown != ScreenShown::Playing {
        return (None, None);
    }
    let Some(index) = hit_test_bubble(state.crop, x, y) else {
        return (None, None);
    };
    if state.bubbles[index].visual != BubbleVisual::Unpopped {
        return (None, None);
    }
    let Some(slot) = state.active_pops.iter_mut().find(|s| s.is_none()) else {
        return (None, None);
    };

    let now = Instant::now();
    state.round.record_pop(now);
    state.bubbles[index].visual = BubbleVisual::Popping(0);
    *slot = Some(ActivePop {
        index,
        started_at: now,
    });
    state.total_popped += 1;

    let sound = state.sound_enabled.then(|| {
        let pitch_seed = ((state.total_popped as u8).wrapping_mul(5)).wrapping_add(index as u8);
        PlaySound(
            SoundEffect::Pop {
                pitch_seed,
                combo: state.round.combo_count,
            },
            state.volume,
        )
    });
    let timer = Some(StartTimerEffect::PopAnim {
        index,
        started_at: now,
        next_at: now + POP_ANIM_STEP_DUR,
    });
    (timer, sound)
}

fn resolve_pop_anim_step(
    index: usize,
    started_at: Instant,
    state: &mut State,
) -> (Option<StartTimerEffect>, Option<PlaySound>) {
    let Some(slot) = state
        .active_pops
        .iter_mut()
        .find(|s| matches!(s, Some(pop) if pop.index == index && pop.started_at == started_at))
    else {
        return (None, None);
    };
    let BubbleVisual::Popping(step) = state.bubbles[index].visual else {
        return (None, None);
    };

    let next_step = step + 1;
    if next_step < POP_ANIM_STEPS {
        state.bubbles[index].visual = BubbleVisual::Popping(next_step);
        let timer = Some(StartTimerEffect::PopAnim {
            index,
            started_at,
            next_at: started_at + POP_ANIM_STEP_DUR * (next_step as u32 + 1),
        });
        return (timer, None);
    }

    state.bubbles[index].visual = BubbleVisual::Popped;
    *slot = None;
    if !state.all_playable_popped() {
        return (None, None);
    }

    state.sheets_popped += 1;
    state.round.record_clear(Instant::now());
    state.screen_shown = ScreenShown::AllPopped;
    let sound = state
        .sound_enabled
        .then_some(PlaySound(SoundEffect::AllPopped, state.volume));
    (None, sound)
}
