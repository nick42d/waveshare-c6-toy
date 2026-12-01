use crate::config_consts::{DISPLAY_BRIGHTNESS_ON, DISPLAY_H, DISPLAY_W};
use core::convert::Infallible;
use embassy_time::{Duration, Timer};
use embedded_graphics::{
    framebuffer::Framebuffer,
    pixelcolor::{
        Rgb565,
        raw::{BigEndian, RawData, RawU16},
    },
    prelude::*,
    primitives::Rectangle,
};
use esp_hal::spi::master::{Address, Command, DataMode, Spi};

pub const STRIP_H: usize = 32;
pub const DISPLAY_W_USIZE: usize = DISPLAY_W as usize;
pub const STRIP_BYTES: usize = DISPLAY_W_USIZE * STRIP_H * 2;

pub type StripFramebuffer =
    Framebuffer<Rgb565, RawU16, BigEndian, DISPLAY_W_USIZE, STRIP_H, STRIP_BYTES>;

/// DrawTarget adapter that maps 480x480 screen coordinates into a 480x16 strip
/// framebuffer so `embedded-graphics` can render without allocating 460 KB of
/// SRAM.
pub struct StripDrawTarget<'a> {
    fb: &'a mut StripFramebuffer,
    strip_y: i32,
}

impl<'a> StripDrawTarget<'a> {
    pub fn new(fb: &'a mut StripFramebuffer, strip_y: i32) -> Self {
        Self { fb, strip_y }
    }

    pub const fn strip_rect(&self) -> Rectangle {
        Rectangle::new(
            Point::new(0, self.strip_y),
            Size::new(DISPLAY_W as u32, STRIP_H as u32),
        )
    }

    #[inline]
    fn put_pixel(&mut self, x: i32, y: i32, color: Rgb565) {
        let local_y = y - self.strip_y;
        if x < 0 || x >= DISPLAY_W as i32 || local_y < 0 || local_y >= STRIP_H as i32 {
            return;
        }
        let idx = (local_y as usize * DISPLAY_W_USIZE + x as usize) * 2;
        let [hi, lo] = RawU16::from(color).into_inner().to_be_bytes();
        let data = self.fb.data_mut();
        data[idx] = hi;
        data[idx + 1] = lo;
    }
}

impl OriginDimensions for StripDrawTarget<'_> {
    fn size(&self) -> Size {
        Size::new(DISPLAY_W as u32, DISPLAY_H as u32)
    }
}

impl DrawTarget for StripDrawTarget<'_> {
    type Color = Rgb565;
    type Error = Infallible;

    fn draw_iter<I>(&mut self, pixels: I) -> Result<(), Self::Error>
    where
        I: IntoIterator<Item = Pixel<Self::Color>>,
    {
        for Pixel(point, color) in pixels {
            self.put_pixel(point.x, point.y, color);
        }
        Ok(())
    }

    fn fill_solid(&mut self, area: &Rectangle, color: Self::Color) -> Result<(), Self::Error> {
        let strip_rect = Rectangle::new(
            Point::new(0, self.strip_y),
            Size::new(DISPLAY_W as u32, STRIP_H as u32),
        );
        let clipped = area.intersection(&strip_rect);
        if clipped.size.width == 0 || clipped.size.height == 0 {
            return Ok(());
        }
        let [hi, lo] = RawU16::from(color).into_inner().to_be_bytes();
        let x_start = clipped.top_left.x as usize;
        let x_end = x_start + clipped.size.width as usize;
        let y_start = (clipped.top_left.y - self.strip_y) as usize;
        let y_end = y_start + clipped.size.height as usize;
        let data = self.fb.data_mut();
        for row in y_start..y_end {
            let row_offset = row * DISPLAY_W_USIZE * 2;
            for col in x_start..x_end {
                let idx = row_offset + col * 2;
                data[idx] = hi;
                data[idx + 1] = lo;
            }
        }
        Ok(())
    }
}

pub struct Co5300DisplayController<'a> {
    spi: Spi<'a, esp_hal::Blocking>,
    framebuffer: &'a mut StripFramebuffer,
    is_sleeping: bool,
    current_brightness: u8,
}

impl<'a> Co5300DisplayController<'a> {
    pub fn new(spi: Spi<'a, esp_hal::Blocking>, framebuffer: &'a mut StripFramebuffer) -> Self {
        Self {
            spi,
            framebuffer,
            is_sleeping: false,
            current_brightness: DISPLAY_BRIGHTNESS_ON,
        }
    }

    /// Send a 1-line QSPI command + optional parameters to the CO5300.
    fn cmd(&mut self, cmd: u8, data: &[u8]) {
        self.spi
            .half_duplex_write(
                DataMode::Single,
                Command::_8Bit(0x02, DataMode::Single),
                Address::_24Bit((cmd as u32) << 8, DataMode::Single),
                0,
                data,
            )
            .unwrap();
    }

    /// Run the minimal CO5300 AMOLED init sequence.
    pub async fn init(&mut self) {
        self.cmd(0x11, &[]); // Sleep Out
        Timer::after(Duration::from_millis(120)).await;
        self.cmd(0xFE, &[0x00]); // User command set
        self.cmd(0xC4, &[0x80]); // Enable QSPI mode
        self.cmd(0x3A, &[0x55]); // 16-bit RGB565
        self.cmd(0x35, &[0x00]); // Tearing effect on
        self.cmd(0x53, &[0x20]); // Enable brightness control
        self.cmd(0x51, &[DISPLAY_BRIGHTNESS_ON]); // Max brightness
        self.cmd(0x63, &[0xFF]); // Max HBM brightness
        self.cmd(0x29, &[]); // Display On
        Timer::after(Duration::from_millis(20)).await;
        self.is_sleeping = false;
        self.current_brightness = DISPLAY_BRIGHTNESS_ON;
    }

    pub fn turn_off_display(&mut self) {
        if self.current_brightness != 0 {
            self.current_brightness = 0;
            self.cmd(0x51, &[0]);
        }
        if !self.is_sleeping {
            self.is_sleeping = true;
            self.cmd(0x28, &[]); // Display Off
        }
    }

    pub fn turn_on_display(&mut self, brightness: u8) {
        if self.is_sleeping {
            self.is_sleeping = false;
            self.cmd(0x29, &[]); // Display On
        }
        if self.current_brightness != brightness {
            self.current_brightness = brightness;
            self.cmd(0x51, &[brightness]);
        }
    }

    /// Render the entire 480x480 screen in 16px horizontal strips.
    pub fn draw_full_screen(&mut self, mut draw_fn: impl FnMut(&mut StripDrawTarget<'_>)) {
        let full = Rectangle::new(Point::zero(), Size::new(DISPLAY_W as u32, DISPLAY_H as u32));
        self.draw_region(full, move |target| draw_fn(target));
    }

    /// Render and flush only the specified screen region (2px-aligned for
    /// CO5300).
    pub fn draw_region(
        &mut self,
        area: Rectangle,
        mut draw_fn: impl FnMut(&mut StripDrawTarget<'_>),
    ) {
        let screen = Rectangle::new(Point::zero(), Size::new(DISPLAY_W as u32, DISPLAY_H as u32));
        let clipped = area.intersection(&screen);
        if clipped.size.width == 0 || clipped.size.height == 0 {
            return;
        }

        // Align window to even start / odd end coordinates as required by CO5300.
        let x0 = (clipped.top_left.x as u16) & !1;
        let x1 = (((clipped.top_left.x + clipped.size.width as i32 - 1) as u16) | 1)
            .min(DISPLAY_W - 1);
        let y0 = (clipped.top_left.y as u16) & !1;
        let y1 = (((clipped.top_left.y + clipped.size.height as i32 - 1) as u16) | 1)
            .min(DISPLAY_H - 1);

        let mut strip_y = (y0 as i32) - (y0 as i32 % STRIP_H as i32);
        while strip_y <= y1 as i32 {
            let strip_top = strip_y.max(y0 as i32) as u16;
            let strip_bot = (strip_y + STRIP_H as i32 - 1).min(y1 as i32) as u16;

            {
                let mut target = StripDrawTarget::new(self.framebuffer, strip_y);
                draw_fn(&mut target);
            }

            self.flush_strip_region(x0, strip_top, x1, strip_bot, strip_y);
            strip_y += STRIP_H as i32;
        }
    }

    fn flush_strip_region(
        &mut self,
        x0: u16,
        y0: u16,
        x1: u16,
        y1: u16,
        strip_y: i32,
    ) {
        let x0_b = x0.to_be_bytes();
        let x1_b = x1.to_be_bytes();
        self.cmd(0x2A, &[x0_b[0], x0_b[1], x1_b[0], x1_b[1]]);

        let y0_b = y0.to_be_bytes();
        let y1_b = y1.to_be_bytes();
        self.cmd(0x2B, &[y0_b[0], y0_b[1], y1_b[0], y1_b[1]]);

        let data = self.framebuffer.data();
        let mut chunk = [0u8; 64];
        let mut chunk_len = 0usize;
        let mut first_write = true;

        for y in y0..=y1 {
            let local_y = (y as i32 - strip_y) as usize;
            let row_start = (local_y * DISPLAY_W_USIZE + x0 as usize) * 2;
            let row_end = (local_y * DISPLAY_W_USIZE + x1 as usize + 1) * 2;
            let mut cursor = row_start;
            while cursor < row_end {
                let take = (64 - chunk_len).min(row_end - cursor);
                chunk[chunk_len..chunk_len + take].copy_from_slice(&data[cursor..cursor + take]);
                chunk_len += take;
                cursor += take;

                if chunk_len == 64 {
                    let ram_cmd: u32 = if first_write { 0x2C } else { 0x3C };
                    first_write = false;
                    self.spi
                        .half_duplex_write(
                            DataMode::Quad,
                            Command::_8Bit(0x32, DataMode::Single),
                            Address::_24Bit(ram_cmd << 8, DataMode::Single),
                            0,
                            &chunk,
                        )
                        .unwrap();
                    chunk_len = 0;
                }
            }
        }

        if chunk_len > 0 {
            let ram_cmd: u32 = if first_write { 0x2C } else { 0x3C };
            self.spi
                .half_duplex_write(
                    DataMode::Quad,
                    Command::_8Bit(0x32, DataMode::Single),
                    Address::_24Bit(ram_cmd << 8, DataMode::Single),
                    0,
                    &chunk[..chunk_len],
                )
                .unwrap();
        }
    }
}
