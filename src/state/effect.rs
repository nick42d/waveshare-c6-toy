use crate::{
    config_consts::{
        CELEBRATION_ANIM_TICK_DUR, POP_ANIM_STEP_DUR, POP_ANIM_STEPS, RESET_WAVE_STEP_DUR,
    },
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
    CelebrationTick {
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
            StartTimerEffect::CelebrationTick { sheet_gen } => timer_future_in(
                Event::Timer(TimerEvent::CelebrationTick { sheet_gen }),
                CELEBRATION_ANIM_TICK_DUR,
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
    CelebrationTick { sheet_gen: u32 },
}

#[derive(Debug, Default, defmt::Format)]
pub struct ResolveEffects {
    pub timer: Option<StartTimerEffect>,
    pub sound: Option<PlaySound>,
    pub regenerate_sheet: bool,
}

impl ResolveEffects {
    const fn none() -> Self {
        Self {
            timer: None,
            sound: None,
            regenerate_sheet: false,
        }
    }
}

impl Effect<&mut State> for Event {
    type Output = ResolveEffects;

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
                ResolveEffects {
                    sound,
                    ..ResolveEffects::none()
                }
            }
            Event::Button(ButtonEvent::VolumeCycle) => {
                state.volume = state.volume.next();
                state.sound_enabled = true;
                ResolveEffects {
                    sound: Some(PlaySound(
                        SoundEffect::Pop {
                            pitch_seed: 7,
                            combo: 0,
                        },
                        state.volume,
                    )),
                    ..ResolveEffects::none()
                }
            }
            Event::Imu(ImuEvent::Shaken) => {
                state.reset_sheet();
                ResolveEffects {
                    timer: Some(StartTimerEffect::ResetAnim {
                        sheet_gen: state.sheet_gen,
                    }),
                    sound: state
                        .sound_enabled
                        .then_some(PlaySound(SoundEffect::SheetReset, state.volume)),
                    regenerate_sheet: true,
                }
            }
            Event::Imu(ImuEvent::TiltChanged { dx, dy }) => {
                state.tilt_x = dx;
                state.tilt_y = dy;
                ResolveEffects::none()
            }
            Event::Touch(TouchEvent::Point { x, y }) => resolve_touch_point(x, y, state),
            Event::BatteryMonitorUpdate(info) => {
                state.battery = Some(info);
                ResolveEffects::none()
            }
            Event::Timer(TimerEvent::PopAnimStep { index, started_at }) => {
                resolve_pop_anim_step(index, started_at, state)
            }
            Event::Timer(TimerEvent::ResetAnimStep { sheet_gen }) => ResolveEffects {
                timer: (sheet_gen == state.sheet_gen && state.advance_reset_wave())
                    .then_some(StartTimerEffect::ResetAnim { sheet_gen }),
                ..ResolveEffects::none()
            },
            Event::Timer(TimerEvent::CelebrationTick { sheet_gen }) => {
                if state.screen_shown == ScreenShown::AllPopped && sheet_gen == state.sheet_gen {
                    state.celebration_tick = state.celebration_tick.wrapping_add(1);
                    ResolveEffects {
                        timer: Some(StartTimerEffect::CelebrationTick { sheet_gen }),
                        ..ResolveEffects::none()
                    }
                } else {
                    ResolveEffects::none()
                }
            }
        }
    }
}

fn resolve_touch_point(x: u16, y: u16, state: &mut State) -> ResolveEffects {
    if state.screen_shown != ScreenShown::Playing {
        return ResolveEffects::none();
    }
    let Some(index) = hit_test_bubble(state.crop, &state.bubbles, x, y) else {
        return ResolveEffects::none();
    };
    let Some(slot) = state.active_pops.iter_mut().find(|s| s.is_none()) else {
        return ResolveEffects::none();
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
    ResolveEffects {
        timer,
        sound,
        regenerate_sheet: false,
    }
}

fn resolve_pop_anim_step(index: usize, started_at: Instant, state: &mut State) -> ResolveEffects {
    let Some(slot) = state
        .active_pops
        .iter_mut()
        .find(|s| matches!(s, Some(pop) if pop.index == index && pop.started_at == started_at))
    else {
        return ResolveEffects::none();
    };
    let BubbleVisual::Popping(step) = state.bubbles[index].visual else {
        return ResolveEffects::none();
    };

    let next_step = step + 1;
    if next_step < POP_ANIM_STEPS {
        state.bubbles[index].visual = BubbleVisual::Popping(next_step);
        return ResolveEffects {
            timer: Some(StartTimerEffect::PopAnim {
                index,
                started_at,
                next_at: started_at + POP_ANIM_STEP_DUR * (next_step as u32 + 1),
            }),
            ..ResolveEffects::none()
        };
    }

    state.bubbles[index].visual = BubbleVisual::Popped;
    *slot = None;
    if !state.all_playable_popped() {
        return ResolveEffects::none();
    }

    state.sheets_popped += 1;
    state.round.record_clear(Instant::now());
    state.screen_shown = ScreenShown::AllPopped;
    state.celebration_tick = 0;
    ResolveEffects {
        timer: Some(StartTimerEffect::CelebrationTick {
            sheet_gen: state.sheet_gen,
        }),
        sound: state
            .sound_enabled
            .then_some(PlaySound(SoundEffect::AllPopped, state.volume)),
        regenerate_sheet: false,
    }
}
