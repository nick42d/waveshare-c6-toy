use crate::config_consts::{
    BUBBLE_BOUNDS_SIZE, BUBBLE_FILL_VARIANTS, BUBBLE_HIT_SLACK, BUBBLE_PLAYABLE_MARGIN, DISPLAY_H,
    DISPLAY_W, FULL_BUBBLE_DIAMETER, FULL_CELL_SIZE, FULL_GRID_COLS, FULL_ROW_STEP, HEADER_H,
    MAX_BUBBLES,
};
use embedded_graphics::{
    pixelcolor::Rgb565,
    prelude::{Point, Size},
    primitives::Rectangle,
};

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

/// Deterministic per-bubble visual variation derived from `(sheet_gen, index)`.
#[derive(Copy, Clone)]
pub struct BubbleVariation {
    pub jitter: Point,
    pub wobble_w: i32,
    pub wobble_h: i32,
    pub fill_colour: Rgb565,
    pub unpopped_crease: usize,
    pub popped_crease: usize,
}

impl BubbleVariation {
    pub fn for_bubble(sheet_gen: u32, index: usize) -> Self {
        let mut rng = fastrand::Rng::with_seed((sheet_gen as u64) ^ ((index as u64 + 1) << 32));
        Self {
            jitter: Point::new(rng.i32(-2..=2), rng.i32(-2..=2)),
            wobble_w: rng.i32(-5..=4),
            wobble_h: rng.i32(-5..=4),
            fill_colour: BUBBLE_FILL_VARIANTS[rng.usize(0..BUBBLE_FILL_VARIANTS.len())],
            unpopped_crease: rng.usize(0..6),
            popped_crease: rng.usize(0..4),
        }
    }

    pub fn dome_size(self, base_diameter: u32) -> Size {
        Size::new(
            (base_diameter as i32 + self.wobble_w) as u32,
            (base_diameter as i32 + self.wobble_h) as u32,
        )
    }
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

pub fn hit_test_bubble(crop: CropOffset, x: u16, y: u16) -> Option<usize> {
    let x = x as i32;
    let y = y as i32;
    if y < HEADER_H as i32 {
        return None;
    }
    let hit_radius = (FULL_BUBBLE_DIAMETER as i32 / 2) + BUBBLE_HIT_SLACK;
    let max_dist_sq = hit_radius * hit_radius;
    (0..MAX_BUBBLES)
        .filter(|&i| is_bubble_playable(crop, i))
        .filter_map(|i| {
            let c = bubble_center(crop, i);
            let dx = x - c.x;
            let dy = y - c.y;
            let dist_sq = dx * dx + dy * dy;
            (dist_sq <= max_dist_sq).then_some((i, dist_sq))
        })
        .min_by_key(|&(_, dist_sq)| dist_sq)
        .map(|(i, _)| i)
}
