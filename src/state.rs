use crate::{
    config_consts::{
        COMBO_WINDOW, FULL_GRID_COLS, FULL_GRID_ROWS, INFLATE_ANIM_STEPS, MAX_ACTIVE_POPS,
        MAX_BUBBLES, MAX_COMBO,
    },
    grid::{Bubble, BubbleStyle, BubbleVisual, CropOffset, is_bubble_playable},
    hardware_controllers::{AudioSettings, BatteryInfo, VolumeLevel},
    ui::{CelebrationScreen, DisplayState, HeaderState},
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

fn box_array<T, const N: usize>(iter: impl Iterator<Item = T>) -> alloc::boxed::Box<[T; N]> {
    let mut v = alloc::vec::Vec::with_capacity(N);
    v.extend(iter.take(N));
    v.into_boxed_slice().try_into().ok().unwrap()
}

#[derive(defmt::Format)]
pub struct State {
    pub bubbles: alloc::boxed::Box<[Bubble; MAX_BUBBLES]>,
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
    pub round: RoundStats,
    pub screen_shown: ScreenShown,
    pub celebration_tick: u16,
    pub last_display_state: Option<alloc::boxed::Box<DisplayState>>,
}

impl State {
    pub fn new(
        audio: AudioSettings,
        crop: CropOffset,
        mut next_style: impl FnMut() -> BubbleStyle,
    ) -> Self {
        Self {
            bubbles: box_array((0..MAX_BUBBLES).map(|i| Bubble {
                visual: if is_bubble_playable(crop, i) {
                    BubbleVisual::Unpopped
                } else {
                    BubbleVisual::Popped
                },
                style: next_style(),
            })),
            active_pops: [None; MAX_ACTIVE_POPS],
            sheets_popped: 0,
            total_popped: 0,
            sound_enabled: audio.sound_enabled,
            volume: audio.volume,
            battery: None,
            tilt_x: 0,
            tilt_y: 0,
            crop,
            sheet_gen: 0,
            reset_wave_row: None,
            round: RoundStats::default(),
            screen_shown: ScreenShown::Playing,
            celebration_tick: 0,
            last_display_state: None,
        }
    }

    pub fn all_playable_popped(&self) -> bool {
        (0..MAX_BUBBLES)
            .filter(|&i| is_bubble_playable(self.crop, i))
            .all(|i| self.bubbles[i].visual == BubbleVisual::Popped)
    }

    pub fn reset_sheet(&mut self) {
        for b in self.bubbles.iter_mut() {
            b.visual = BubbleVisual::Popped;
        }
        for b in &mut self.bubbles[..FULL_GRID_COLS] {
            b.visual = BubbleVisual::Inflating(0);
        }
        self.reset_wave_row = Some(1);
        self.active_pops.fill(None);
        self.sheet_gen = self.sheet_gen.wrapping_add(1);
        self.round.reset_round();
        self.screen_shown = ScreenShown::Playing;
        self.celebration_tick = 0;
    }

    pub fn set_sheet_layout(
        &mut self,
        crop: CropOffset,
        mut next_style: impl FnMut() -> BubbleStyle,
    ) {
        self.crop = crop;
        for (i, b) in self.bubbles.iter_mut().enumerate() {
            b.style = next_style();
            if self.reset_wave_row == Some(1) {
                b.visual = if i < FULL_GRID_COLS && is_bubble_playable(crop, i) {
                    BubbleVisual::Inflating(0)
                } else {
                    BubbleVisual::Popped
                };
            }
        }
    }

    pub fn advance_reset_wave(&mut self) -> bool {
        for b in self.bubbles.iter_mut() {
            b.visual = match b.visual {
                BubbleVisual::Inflating(step) if step + 1 < INFLATE_ANIM_STEPS => {
                    BubbleVisual::Inflating(step + 1)
                }
                BubbleVisual::Inflating(_) => BubbleVisual::Unpopped,
                other => other,
            };
        }
        if let Some(row) = self.reset_wave_row {
            let start = row as usize * FULL_GRID_COLS;
            let end = (start + FULL_GRID_COLS).min(MAX_BUBBLES);
            for (offset, b) in self.bubbles[start..end].iter_mut().enumerate() {
                if is_bubble_playable(self.crop, start + offset) {
                    b.visual = BubbleVisual::Inflating(0);
                }
            }
            self.reset_wave_row = (row + 1 < FULL_GRID_ROWS as u8).then_some(row + 1);
        }
        self.reset_wave_row.is_some()
            || self
                .bubbles
                .iter()
                .any(|b| matches!(b.visual, BubbleVisual::Inflating(_)))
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
                    .fold((0u8, 0u8), |(popped, playable), (_, bubble)| {
                        let is_popped = u8::from(matches!(bubble.visual, BubbleVisual::Popped));
                        (popped + is_popped, playable + 1)
                    });
                DisplayState::Playing {
                    bubbles: box_array(self.bubbles.iter().copied()),
                    header: HeaderState {
                        popped_count,
                        playable_count,
                        sheets_popped: self.sheets_popped,
                        sound_enabled: self.sound_enabled,
                        volume: self.volume,
                        battery: self.battery,
                    },
                    tilt_x: self.tilt_x,
                    tilt_y: self.tilt_y,
                    crop: self.crop,
                    sheet_gen: self.sheet_gen,
                }
            }
            ScreenShown::AllPopped => DisplayState::AllPopped(CelebrationScreen {
                sheets_popped: self.sheets_popped,
                total_popped: self.total_popped,
                last_clear_ms: self.round.last_clear_ms,
                best_clear_ms: self.round.best_clear_ms,
                is_new_best: self.round.is_new_best,
                tilt_x: self.tilt_x,
                tilt_y: self.tilt_y,
                anim_tick: self.celebration_tick,
            }),
        }
    }

    /// Returns the next display frame if it differs from the last emitted frame.
    pub fn take_changed_display_state(&mut self) -> Option<alloc::boxed::Box<DisplayState>> {
        let boxed = alloc::boxed::Box::new(self.to_display_state());
        if self.last_display_state.as_deref() == Some(&*boxed) {
            return None;
        }
        match self.last_display_state {
            Some(ref mut prev) => prev.clone_from(&boxed),
            None => self.last_display_state = Some(boxed.clone()),
        }
        Some(boxed)
    }
}
