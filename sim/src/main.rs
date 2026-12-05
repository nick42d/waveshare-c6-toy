extern crate alloc;

use core::num::NonZero;
use core::pin::Pin;
use std::time::{Duration, Instant};

use embassy_futures::poll_once;
use embedded_graphics::{pixelcolor::Rgb565, prelude::*};
use embedded_graphics_simulator::{
    OutputSettingsBuilder, SimulatorDisplay, SimulatorEvent, Window, sdl2::Keycode,
};
use rodio::{DeviceSinkBuilder, Player, buffer::SamplesBuffer};

#[allow(dead_code)]
#[path = "../../src/audio_synth.rs"]
mod audio_synth;
#[allow(dead_code)]
#[path = "../../src/config_consts.rs"]
mod config_consts;
#[allow(dead_code)]
#[path = "../../src/grid.rs"]
mod grid;
#[allow(dead_code)]
#[path = "../../src/state/mod.rs"]
mod state;
#[allow(dead_code)]
#[path = "../../src/ui/mod.rs"]
mod ui;
#[allow(dead_code)]
#[path = "../../src/utils.rs"]
mod utils;

use audio_synth::{
    AUDIO_BUF_BYTES, AudioSettings, AudioSink, BatteryInfo, SoundEffect, VolumeLevel,
    synthesize_pcm,
};
use config_consts::{AUDIO_SAMPLE_RATE_HZ, DISPLAY_H, DISPLAY_W, TILT_MAX_STEPS};
use grid::{BubbleStyle, CropOffset};
use state::State;
use state::effect::{ButtonEvent, Event, ImuEvent, TouchEvent};
use ui::draw;
use utils::TimerFuture;

// Minimal no-op defmt global logger so `#[derive(defmt::Format)]` on shared
// embedded types links cleanly on desktop.
#[defmt::global_logger]
struct SimDefmtLogger;

unsafe impl defmt::Logger for SimDefmtLogger {
    fn acquire() {}
    unsafe fn flush() {}
    unsafe fn release() {}
    unsafe fn write(_bytes: &[u8]) {}
}

struct SimAudio {
    _stream: Option<rodio::MixerDeviceSink>,
    mixer: Option<rodio::mixer::Mixer>,
}

impl SimAudio {
    fn new() -> Self {
        match DeviceSinkBuilder::open_default_sink() {
            Ok(mut stream) => {
                stream.log_on_drop(false);
                let mixer = stream.mixer().clone();
                Self {
                    _stream: Some(stream),
                    mixer: Some(mixer),
                }
            }
            Err(err) => {
                eprintln!("Audio output unavailable ({err}); running muted.");
                Self {
                    _stream: None,
                    mixer: None,
                }
            }
        }
    }
}

impl AudioSink for SimAudio {
    fn play(&self, effect: SoundEffect, volume: VolumeLevel) {
        let Some(mixer) = &self.mixer else {
            return;
        };
        let mut bytes = vec![0u8; AUDIO_BUF_BYTES];
        let used = synthesize_pcm(effect, &mut bytes);
        let gain = match volume {
            VolumeLevel::Low => 0.08_f32,
            VolumeLevel::Medium => 0.25_f32,
            VolumeLevel::High => 0.80_f32,
        };
        let samples: Vec<f32> = bytes[..used]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&[lo, hi]| {
                let s = i16::from_le_bytes([lo, hi]);
                (f32::from(s) / 32768.0) * gain
            })
            .collect();
        let player = Player::connect_new(mixer);
        player.append(SamplesBuffer::new(
            NonZero::new(2).unwrap(),
            NonZero::new(AUDIO_SAMPLE_RATE_HZ).unwrap(),
            samples,
        ));
        player.detach();
    }
}

fn dispatch_event(
    event: Event,
    state: &mut State,
    rng: &mut fastrand::Rng,
    audio: &SimAudio,
    timers: &mut Vec<TimerFuture<Event>>,
) {
    let effects = effect_lite::Effect::resolve(event, state);
    if effects.regenerate_sheet {
        state.set_sheet_layout(CropOffset::random(rng), || BubbleStyle::random(rng));
    }
    if let Some(timer_eff) = effects.timer {
        timers.push(effect_lite::Effect::resolve(timer_eff, ()));
    }
    if let Some(sound_eff) = effects.sound {
        effect_lite::Effect::resolve(sound_eff, audio);
    }
}

fn print_controls() {
    println!("Waveshare C6 Bubble Wrap Desktop Simulator");
    println!("  Left-click        Tap / pop bubble");
    println!("  Space / R         Shake to reset sheet");
    println!("  Arrows / WASD     Tilt board (glare & AllPopped parallax)");
    println!("  C                 Center tilt (0, 0)");
    println!("  M                 Mute / unmute (KEY button)");
    println!("  V                 Cycle volume Low/Med/High (BOOT button)");
    println!("  U                 Toggle USB charging bolt");
    println!("  B                 Cycle battery level (100/75/45/15/USB-only)");
    println!("  Esc / Q           Quit");
}

fn main() {
    print_controls();

    let mut display = SimulatorDisplay::<Rgb565>::new(Size::new(
        u32::from(DISPLAY_W),
        u32::from(DISPLAY_H),
    ));
    let output_settings = OutputSettingsBuilder::new().scale(1).build();
    let mut window = Window::new("Waveshare C6 Bubble Wrap Simulator", &output_settings);

    let audio = SimAudio::new();
    let mut rng = fastrand::Rng::new();
    let mut state = State::new(
        AudioSettings::default(),
        CropOffset::random(&mut rng),
        || BubbleStyle::random(&mut rng),
    );

    let battery_levels = [Some(100u8), Some(75), Some(45), Some(15), None];
    let mut battery_idx = 0usize;
    let mut usb_connected = true;
    let mut timers: Vec<TimerFuture<Event>> = Vec::new();

    let initial_battery = BatteryInfo {
        present: true,
        percent: 100,
        charging: usb_connected,
    };
    dispatch_event(
        Event::BatteryMonitorUpdate(initial_battery),
        &mut state,
        &mut rng,
        &audio,
        &mut timers,
    );

    if let Some(frame) = state.take_changed_display_state() {
        let clip = display.bounding_box();
        draw(&frame, clip, &mut display);
    }
    window.update(&display);

    let max_tilt = TILT_MAX_STEPS as i8;
    let frame_dur = Duration::from_millis(16);

    'running: loop {
        let tick_start = Instant::now();

        for sim_event in window.events() {
            match sim_event {
                SimulatorEvent::Quit => break 'running,
                SimulatorEvent::MouseButtonDown { point, .. } => {
                    if point.x >= 0
                        && point.y >= 0
                        && point.x < i32::from(DISPLAY_W)
                        && point.y < i32::from(DISPLAY_H)
                    {
                        dispatch_event(
                            Event::Touch(TouchEvent::Point {
                                x: point.x as u16,
                                y: point.y as u16,
                            }),
                            &mut state,
                            &mut rng,
                            &audio,
                            &mut timers,
                        );
                    }
                }
                SimulatorEvent::KeyDown { keycode, .. } => match keycode {
                    Keycode::Escape | Keycode::Q => break 'running,
                    Keycode::Space | Keycode::R => dispatch_event(
                        Event::Imu(ImuEvent::Shaken),
                        &mut state,
                        &mut rng,
                        &audio,
                        &mut timers,
                    ),
                    Keycode::M => dispatch_event(
                        Event::Button(ButtonEvent::SoundToggle),
                        &mut state,
                        &mut rng,
                        &audio,
                        &mut timers,
                    ),
                    Keycode::V => dispatch_event(
                        Event::Button(ButtonEvent::VolumeCycle),
                        &mut state,
                        &mut rng,
                        &audio,
                        &mut timers,
                    ),
                    Keycode::Left | Keycode::A => {
                        let dx = (state.tilt_x - 2).clamp(-max_tilt, max_tilt);
                        dispatch_event(
                            Event::Imu(ImuEvent::TiltChanged {
                                dx,
                                dy: state.tilt_y,
                            }),
                            &mut state,
                            &mut rng,
                            &audio,
                            &mut timers,
                        );
                    }
                    Keycode::Right | Keycode::D => {
                        let dx = (state.tilt_x + 2).clamp(-max_tilt, max_tilt);
                        dispatch_event(
                            Event::Imu(ImuEvent::TiltChanged {
                                dx,
                                dy: state.tilt_y,
                            }),
                            &mut state,
                            &mut rng,
                            &audio,
                            &mut timers,
                        );
                    }
                    Keycode::Up | Keycode::W => {
                        let dy = (state.tilt_y - 2).clamp(-max_tilt, max_tilt);
                        dispatch_event(
                            Event::Imu(ImuEvent::TiltChanged {
                                dx: state.tilt_x,
                                dy,
                            }),
                            &mut state,
                            &mut rng,
                            &audio,
                            &mut timers,
                        );
                    }
                    Keycode::Down | Keycode::S => {
                        let dy = (state.tilt_y + 2).clamp(-max_tilt, max_tilt);
                        dispatch_event(
                            Event::Imu(ImuEvent::TiltChanged {
                                dx: state.tilt_x,
                                dy,
                            }),
                            &mut state,
                            &mut rng,
                            &audio,
                            &mut timers,
                        );
                    }
                    Keycode::C => dispatch_event(
                        Event::Imu(ImuEvent::TiltChanged { dx: 0, dy: 0 }),
                        &mut state,
                        &mut rng,
                        &audio,
                        &mut timers,
                    ),
                    Keycode::U => {
                        usb_connected = !usb_connected;
                        let pct = battery_levels[battery_idx];
                        dispatch_event(
                            Event::BatteryMonitorUpdate(BatteryInfo {
                                present: pct.is_some(),
                                percent: pct.unwrap_or(0),
                                charging: usb_connected,
                            }),
                            &mut state,
                            &mut rng,
                            &audio,
                            &mut timers,
                        );
                    }
                    Keycode::B => {
                        battery_idx = (battery_idx + 1) % battery_levels.len();
                        let pct = battery_levels[battery_idx];
                        dispatch_event(
                            Event::BatteryMonitorUpdate(BatteryInfo {
                                present: pct.is_some(),
                                percent: pct.unwrap_or(0),
                                charging: usb_connected,
                            }),
                            &mut state,
                            &mut rng,
                            &audio,
                            &mut timers,
                        );
                    }
                    _ => {}
                },
                _ => {}
            }
        }

        let mut i = 0;
        while i < timers.len() {
            if let core::task::Poll::Ready(ev) = poll_once(Pin::new(&mut timers[i])) {
                timers.swap_remove(i);
                dispatch_event(ev, &mut state, &mut rng, &audio, &mut timers);
            } else {
                i += 1;
            }
        }

        if let Some(frame) = state.take_changed_display_state() {
            let clip = display.bounding_box();
            draw(&frame, clip, &mut display);
            window.update(&display);
        }

        let elapsed = tick_start.elapsed();
        if elapsed < frame_dur {
            std::thread::sleep(frame_dur - elapsed);
        }
    }
}
