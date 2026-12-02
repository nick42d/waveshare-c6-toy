use crate::config_consts::{
    BUBBLE_BOUNDS_SIZE, BUBBLE_FILL_COLOUR, BUBBLE_HIT_SLACK, BUBBLE_PLAYABLE_MARGIN, DISPLAY_H,
    DISPLAY_W, FULL_BUBBLE_DIAMETER, FULL_CELL_SIZE, FULL_GRID_COLS, FULL_ROW_STEP, HEADER_H,
    MAX_BUBBLES,
};
use embedded_graphics::{
    pixelcolor::Rgb565,
    prelude::{Point, Size},
    primitives::Rectangle,
};
use esp_hal::rng::Rng;

#[derive(Copy, Clone, PartialEq, Eq, Debug, defmt::Format)]
pub enum BubbleVisual {
    Unpopped,
    Popping(u8),
    Popped,
    Inflating(u8),
}

#[derive(Copy, Clone, PartialEq, Eq, Debug, defmt::Format)]
pub struct CropOffset {
    pub x: i32,
    pub y: i32,
}

impl CropOffset {
    pub fn random(rng: &Rng) -> Self {
        let span_x = (FULL_CELL_SIZE / 2) as u32;
        let span_y = (FULL_ROW_STEP / 2) as u32;
        let ox = (rng.random() % span_x) as i32 * 2;
        let oy = (rng.random() % span_y) as i32 * 2;
        Self { x: ox, y: oy }
    }
}

#[derive(Copy, Clone, PartialEq, Eq, Debug, defmt::Format)]
pub enum BubbleTint {
    Standard,
    Deep,
    Light,
}

impl BubbleTint {
    pub const ALL: [Self; 3] = [Self::Standard, Self::Deep, Self::Light];

    pub const fn colour(self) -> Rgb565 {
        match self {
            Self::Standard => BUBBLE_FILL_COLOUR,
            Self::Deep => Rgb565::new(5, 24, 23),
            Self::Light => Rgb565::new(7, 29, 26),
        }
    }
}

#[derive(Copy, Clone, PartialEq, Eq, Debug, defmt::Format)]
pub enum UnpoppedCrease {
    DiagonalPair,
    TopArcBottom,
    LeftSweep,
    ThreeCorner,
    CrossSweep,
    BottomArcTop,
}

impl UnpoppedCrease {
    pub const ALL: [Self; 6] = [
        Self::DiagonalPair,
        Self::TopArcBottom,
        Self::LeftSweep,
        Self::ThreeCorner,
        Self::CrossSweep,
        Self::BottomArcTop,
    ];
}

#[derive(Copy, Clone, PartialEq, Eq, Debug, defmt::Format)]
pub enum PoppedCrease {
    CrossSlash,
    WideX,
    VerticalSplit,
    SkewedStar,
}

impl PoppedCrease {
    pub const ALL: [Self; 4] = [
        Self::CrossSlash,
        Self::WideX,
        Self::VerticalSplit,
        Self::SkewedStar,
    ];
}

#[derive(Copy, Clone, PartialEq, Eq, Debug, defmt::Format)]
pub struct BubbleStyle {
    pub jitter_x: i8,
    pub jitter_y: i8,
    pub wobble_w: i8,
    pub wobble_h: i8,
    pub tint: BubbleTint,
    pub unpopped_crease: UnpoppedCrease,
    pub popped_crease: PoppedCrease,
}

const JITTER_SPAN: u32 = 5;
const JITTER_MIN: i8 = -2;
const WOBBLE_SPAN: u32 = 10;
const WOBBLE_MIN: i8 = -5;

fn pick<T: Copy>(items: &[T], rand: u32) -> T {
    items[(rand as usize) % items.len()]
}

impl BubbleStyle {
    pub fn random(rng: &Rng) -> Self {
        let r0 = rng.random();
        let r1 = rng.random();
        Self {
            jitter_x: (r0 % JITTER_SPAN) as i8 + JITTER_MIN,
            jitter_y: ((r0 >> 3) % JITTER_SPAN) as i8 + JITTER_MIN,
            wobble_w: ((r0 >> 6) % WOBBLE_SPAN) as i8 + WOBBLE_MIN,
            wobble_h: ((r0 >> 10) % WOBBLE_SPAN) as i8 + WOBBLE_MIN,
            tint: pick(&BubbleTint::ALL, r1),
            unpopped_crease: pick(&UnpoppedCrease::ALL, r1 >> 4),
            popped_crease: pick(&PoppedCrease::ALL, r1 >> 8),
        }
    }

    pub const fn jitter(self) -> Point {
        Point::new(self.jitter_x as i32, self.jitter_y as i32)
    }

    pub const fn dome_size(self, base_diameter: u32) -> Size {
        Size::new(
            (base_diameter as i32 + self.wobble_w as i32) as u32,
            (base_diameter as i32 + self.wobble_h as i32) as u32,
        )
    }
}

#[derive(Copy, Clone, PartialEq, Eq, Debug, defmt::Format)]
pub struct Bubble {
    pub visual: BubbleVisual,
    pub style: BubbleStyle,
}

pub const fn playfield_rect() -> Rectangle {
    Rectangle::new(
        Point::new(0, HEADER_H as i32),
        Size::new(DISPLAY_W as u32, DISPLAY_H as u32 - HEADER_H),
    )
}

pub const fn bubble_center(crop: CropOffset, index: usize) -> Point {
    let row = (index / FULL_GRID_COLS) as i32;
    let col = (index % FULL_GRID_COLS) as i32;
    let stagger_x = if row % 2 == 1 { FULL_CELL_SIZE / 2 } else { 0 };
    let cx = crop.x - FULL_CELL_SIZE + col * FULL_CELL_SIZE - stagger_x + FULL_CELL_SIZE / 2;
    let cy = HEADER_H as i32 + crop.y - FULL_ROW_STEP + row * FULL_ROW_STEP;
    Point::new(cx, cy)
}

pub const fn bubble_bounds_rect(crop: CropOffset, index: usize) -> Rectangle {
    Rectangle::with_center(
        bubble_center(crop, index),
        Size::new(BUBBLE_BOUNDS_SIZE, BUBBLE_BOUNDS_SIZE),
    )
}

pub const fn is_bubble_playable(crop: CropOffset, index: usize) -> bool {
    let c = bubble_center(crop, index);
    c.x >= BUBBLE_PLAYABLE_MARGIN
        && c.x <= DISPLAY_W as i32 - BUBBLE_PLAYABLE_MARGIN
        && c.y >= HEADER_H as i32 + BUBBLE_PLAYABLE_MARGIN
        && c.y <= DISPLAY_H as i32 - BUBBLE_PLAYABLE_MARGIN
}

pub fn hit_test_bubble(
    crop: CropOffset,
    bubbles: &[Bubble; MAX_BUBBLES],
    x: u16,
    y: u16,
) -> Option<usize> {
    let x = x as i32;
    let y = y as i32;
    if y < HEADER_H as i32 {
        return None;
    }
    let hit_radius = (FULL_BUBBLE_DIAMETER as i32 / 2) + BUBBLE_HIT_SLACK;
    let max_dist_sq = hit_radius * hit_radius;
    (0..MAX_BUBBLES)
        .filter(|&i| is_bubble_playable(crop, i) && bubbles[i].visual == BubbleVisual::Unpopped)
        .filter_map(|i| {
            let c = bubble_center(crop, i) + bubbles[i].style.jitter();
            let dx = x - c.x;
            let dy = y - c.y;
            let dist_sq = dx * dx + dy * dy;
            (dist_sq <= max_dist_sq).then_some((i, dist_sq))
        })
        .min_by_key(|&(_, dist_sq)| dist_sq)
        .map(|(i, _)| i)
}
