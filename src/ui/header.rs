use crate::config_consts::{
    BATTERY_BOLT_COLOUR, BATTERY_LOW_COLOUR, BATTERY_LOW_THRESHOLD_PCT, BATTERY_OK_COLOUR,
    HEADER_ACCENT_COLOUR, HEADER_BG_COLOUR, HEADER_TEXT_COLOUR, SPEAKER_OFF_COLOUR,
    SPEAKER_ON_COLOUR,
};
use crate::hardware_controllers::{BatteryInfo, VolumeLevel};
use crate::ui::header_rect;
use core::fmt::Write;
use embedded_graphics::{
    mono_font::{MonoTextStyle, ascii::FONT_10X20},
    pixelcolor::Rgb565,
    prelude::*,
    primitives::{Arc, Line, PrimitiveStyle, Rectangle, Triangle},
    text::{Alignment, Text},
};

const TEXT_X: i32 = 28;
const COUNT_Y: i32 = 30;
const SHEETS_Y: i32 = 52;
const BATTERY_X: i32 = 332;
const BATTERY_Y: i32 = 25;
const BATTERY_W: u32 = 36;
const BATTERY_H: u32 = 18;
const SPEAKER_X: i32 = 414;
const SPEAKER_Y: i32 = 26;
const SPEAKER_WAVE_DIAMETERS: [u32; 3] = [10, 18, 26];
const SPEAKER_ARC_START_DEG: f32 = -55.0;
const SPEAKER_ARC_SWEEP_DEG: f32 = 110.0;

#[derive(Copy, Clone, PartialEq, Eq, defmt::Format)]
pub struct HeaderState {
    pub popped_count: u8,
    pub playable_count: u8,
    pub sheets_popped: u32,
    pub sound_enabled: bool,
    pub volume: VolumeLevel,
    pub battery: Option<BatteryInfo>,
}

pub struct HeaderBar(pub HeaderState);

impl HeaderBar {
    pub fn draw<D>(&self, display: &mut D)
    where
        D: DrawTarget<Color = Rgb565>,
        D::Error: core::fmt::Debug,
    {
        let s = self.0;
        header_rect()
            .into_styled(PrimitiveStyle::with_fill(HEADER_BG_COLOUR))
            .draw(display)
            .unwrap();

        let title_style = MonoTextStyle::new(&FONT_10X20, HEADER_TEXT_COLOUR);
        let sub_style = MonoTextStyle::new(&FONT_10X20, HEADER_ACCENT_COLOUR);

        let mut count_str = heapless::String::<20>::new();
        core::write!(&mut count_str, "Popped: {}/{}", s.popped_count, s.playable_count).unwrap();
        Text::new(&count_str, Point::new(TEXT_X, COUNT_Y), title_style)
            .draw(display)
            .unwrap();

        let mut sheets_str = heapless::String::<20>::new();
        core::write!(&mut sheets_str, "Sheets: {}", s.sheets_popped).unwrap();
        Text::new(&sheets_str, Point::new(TEXT_X, SHEETS_Y), sub_style)
            .draw(display)
            .unwrap();

        if let Some(info) = s.battery {
            BatteryWidget(info).draw(display);
        }
        SpeakerWidget {
            enabled: s.sound_enabled,
            volume: s.volume,
        }
        .draw(display);
    }
}

fn battery_fill_colour(percent: u8) -> Rgb565 {
    if percent <= BATTERY_LOW_THRESHOLD_PCT {
        BATTERY_LOW_COLOUR
    } else {
        BATTERY_OK_COLOUR
    }
}

fn battery_fill_width(percent: u8, max_fill: u32) -> u32 {
    if percent == 0 {
        0
    } else {
        (max_fill * percent as u32 / 100).max(2)
    }
}

struct BatteryWidget(BatteryInfo);

impl BatteryWidget {
    fn draw<D>(&self, display: &mut D)
    where
        D: DrawTarget<Color = Rgb565>,
        D::Error: core::fmt::Debug,
    {
        let info = self.0;
        Rectangle::new(
            Point::new(BATTERY_X, BATTERY_Y),
            Size::new(BATTERY_W, BATTERY_H),
        )
        .into_styled(PrimitiveStyle::with_stroke(HEADER_TEXT_COLOUR, 1))
        .draw(display)
        .unwrap();
        Rectangle::new(
            Point::new(BATTERY_X + BATTERY_W as i32, BATTERY_Y + 5),
            Size::new(3, 8),
        )
        .into_styled(PrimitiveStyle::with_fill(HEADER_TEXT_COLOUR))
        .draw(display)
        .unwrap();

        let mut label = heapless::String::<6>::new();
        let label_colour = if info.present {
            let fill_colour = battery_fill_colour(info.percent);
            let fill_w = battery_fill_width(info.percent, BATTERY_W - 4);
            if fill_w > 0 {
                Rectangle::new(
                    Point::new(BATTERY_X + 2, BATTERY_Y + 2),
                    Size::new(fill_w, BATTERY_H - 4),
                )
                .into_styled(PrimitiveStyle::with_fill(fill_colour))
                .draw(display)
                .unwrap();
            }
            core::write!(&mut label, "{}%", info.percent).unwrap();
            HEADER_TEXT_COLOUR
        } else {
            label.push_str("USB").unwrap();
            HEADER_ACCENT_COLOUR
        };

        Text::with_alignment(
            &label,
            Point::new(BATTERY_X - 8, BATTERY_Y + 15),
            MonoTextStyle::new(&FONT_10X20, label_colour),
            Alignment::Right,
        )
        .draw(display)
        .unwrap();

        if info.charging {
            draw_charging_bolt(BATTERY_X + BATTERY_W as i32 + 7, BATTERY_Y - 1, display);
        }
    }
}

fn draw_charging_bolt<D>(lx: i32, ly: i32, display: &mut D)
where
    D: DrawTarget<Color = Rgb565>,
    D::Error: core::fmt::Debug,
{
    Triangle::new(
        Point::new(lx + 5, ly),
        Point::new(lx, ly + 10),
        Point::new(lx + 6, ly + 10),
    )
    .into_styled(PrimitiveStyle::with_fill(BATTERY_BOLT_COLOUR))
    .draw(display)
    .unwrap();
    Triangle::new(
        Point::new(lx + 4, ly + 8),
        Point::new(lx + 10, ly + 8),
        Point::new(lx + 4, ly + 19),
    )
    .into_styled(PrimitiveStyle::with_fill(BATTERY_BOLT_COLOUR))
    .draw(display)
    .unwrap();
}

struct SpeakerWidget {
    enabled: bool,
    volume: VolumeLevel,
}

impl SpeakerWidget {
    fn draw<D>(&self, display: &mut D)
    where
        D: DrawTarget<Color = Rgb565>,
        D::Error: core::fmt::Debug,
    {
        let colour = if self.enabled {
            SPEAKER_ON_COLOUR
        } else {
            SPEAKER_OFF_COLOUR
        };
        Rectangle::new(Point::new(SPEAKER_X, SPEAKER_Y + 6), Size::new(7, 10))
            .into_styled(PrimitiveStyle::with_fill(colour))
            .draw(display)
            .unwrap();
        Triangle::new(
            Point::new(SPEAKER_X + 7, SPEAKER_Y + 6),
            Point::new(SPEAKER_X + 15, SPEAKER_Y),
            Point::new(SPEAKER_X + 15, SPEAKER_Y + 22),
        )
        .into_styled(PrimitiveStyle::with_fill(colour))
        .draw(display)
        .unwrap();
        Triangle::new(
            Point::new(SPEAKER_X + 7, SPEAKER_Y + 6),
            Point::new(SPEAKER_X + 7, SPEAKER_Y + 16),
            Point::new(SPEAKER_X + 15, SPEAKER_Y + 22),
        )
        .into_styled(PrimitiveStyle::with_fill(colour))
        .draw(display)
        .unwrap();

        draw_speaker_waves(SPEAKER_X, SPEAKER_Y, self.enabled, self.volume, colour, display);
    }
}

fn draw_speaker_waves<D>(
    x: i32,
    y: i32,
    sound_enabled: bool,
    volume: VolumeLevel,
    colour: Rgb565,
    display: &mut D,
) where
    D: DrawTarget<Color = Rgb565>,
    D::Error: core::fmt::Debug,
{
    let stroke = PrimitiveStyle::with_stroke(colour, 2);
    if sound_enabled {
        for &diameter in &SPEAKER_WAVE_DIAMETERS[..volume.wave_count() as usize] {
            Arc::with_center(
                Point::new(x + 16, y + 11),
                diameter,
                SPEAKER_ARC_START_DEG.deg(),
                SPEAKER_ARC_SWEEP_DEG.deg(),
            )
            .into_styled(stroke)
            .draw(display)
            .unwrap();
        }
    } else {
        Line::new(Point::new(x + 19, y + 5), Point::new(x + 29, y + 17))
            .into_styled(stroke)
            .draw(display)
            .unwrap();
        Line::new(Point::new(x + 29, y + 5), Point::new(x + 19, y + 17))
            .into_styled(stroke)
            .draw(display)
            .unwrap();
    }
}
