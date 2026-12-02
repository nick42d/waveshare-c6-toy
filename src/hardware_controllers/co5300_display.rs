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
use esp_hal::spi::master::{Address, Command, DataMode, SpiDma};

pub const STRIP_H: usize = 120;
pub const DISPLAY_W_USIZE: usize = DISPLAY_W as usize;
pub const STRIP_BYTES: usize = DISPLAY_W_USIZE * STRIP_H * 2;
pub const SPI_DMA_TX_BYTES: usize = 16_384;

pub type StripFramebuffer =
    Framebuffer<Rgb565, RawU16, BigEndian, DISPLAY_W_USIZE, STRIP_H, STRIP_BYTES>;

/// DrawTarget adapter that maps 480x480 screen coordinates into a 480x32 strip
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
        let strip_rect = self.strip_rect();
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
    spi: SpiDma<'a, esp_hal::Async>,
    framebuffer: &'a mut StripFramebuffer,
}

impl<'a> Co5300DisplayController<'a> {
    pub fn new(spi: SpiDma<'a, esp_hal::Async>, framebuffer: &'a mut StripFramebuffer) -> Self {
        Self { spi, framebuffer }
    }

    /// Send a 1-line QSPI command + optional parameters to the CO5300.
    async fn cmd(&mut self, cmd: u8, data: &[u8]) {
        self.spi
            .half_duplex_write_async(
                DataMode::Single,
                Command::_8Bit(0x02, DataMode::Single),
                Address::_24Bit((cmd as u32) << 8, DataMode::Single),
                0,
                data,
            )
            .await
            .unwrap();
    }

    /// Run the minimal CO5300 AMOLED init sequence.
    pub async fn init(&mut self) {
        self.cmd(0x11, &[]).await; // Sleep Out
        Timer::after(Duration::from_millis(120)).await;
        self.cmd(0xFE, &[0x00]).await; // User command set
        self.cmd(0xC4, &[0x80]).await; // Enable QSPI mode
        self.cmd(0x3A, &[0x55]).await; // 16-bit RGB565
        self.cmd(0x35, &[0x00]).await; // Tearing effect on
        self.cmd(0x53, &[0x20]).await; // Enable brightness control
        self.cmd(0x51, &[DISPLAY_BRIGHTNESS_ON]).await; // Max brightness
        self.cmd(0x63, &[0xFF]).await; // Max HBM brightness
        self.cmd(0x29, &[]).await; // Display On
        Timer::after(Duration::from_millis(20)).await;
    }

    /// Render the entire 480x480 screen in 32px horizontal strips.
    pub async fn draw_full_screen(&mut self, mut draw_fn: impl FnMut(&mut StripDrawTarget<'_>)) {
        let full = Rectangle::new(Point::zero(), Size::new(DISPLAY_W as u32, DISPLAY_H as u32));
        self.draw_region(full, move |target| draw_fn(target)).await;
    }

    /// Render and flush a full-width horizontal band covering `area`
    /// (2px-aligned for CO5300) using async QSPI DMA.
    pub async fn draw_region(
        &mut self,
        area: Rectangle,
        mut draw_fn: impl FnMut(&mut StripDrawTarget<'_>),
    ) {
        let screen = Rectangle::new(Point::zero(), Size::new(DISPLAY_W as u32, DISPLAY_H as u32));
        let clipped = area.intersection(&screen);
        if clipped.size.width == 0 || clipped.size.height == 0 {
            return;
        }

        // Align vertical window to even start / odd end coordinates for CO5300.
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

            self.flush_strip_band(strip_top, strip_bot, strip_y).await;
            strip_y += STRIP_H as i32;
        }
    }

    async fn flush_strip_band(&mut self, y0: u16, y1: u16, strip_y: i32) {
        let x1_b = (DISPLAY_W - 1).to_be_bytes();
        self.cmd(0x2A, &[0, 0, x1_b[0], x1_b[1]]).await;

        let y0_b = y0.to_be_bytes();
        let y1_b = y1.to_be_bytes();
        self.cmd(0x2B, &[y0_b[0], y0_b[1], y1_b[0], y1_b[1]]).await;

        let local_y0 = (y0 as i32 - strip_y) as usize;
        let local_y1 = (y1 as i32 - strip_y) as usize;
        let start = local_y0 * DISPLAY_W_USIZE * 2;
        let end = (local_y1 + 1) * DISPLAY_W_USIZE * 2;
        let mut offset = start;
        let mut first = true;
        while offset < end {
            let chunk_end = (offset + SPI_DMA_TX_BYTES).min(end);
            // Copy slice bounds and call write_qspi_pixels without borrowing self twice.
            let ram_cmd: u32 = if first { 0x2C } else { 0x3C };
            first = false;
            self.spi
                .half_duplex_write_async(
                    DataMode::Quad,
                    Command::_8Bit(0x32, DataMode::Single),
                    Address::_24Bit(ram_cmd << 8, DataMode::Single),
                    0,
                    &self.framebuffer.data()[offset..chunk_end],
                )
                .await
                .unwrap();
            offset = chunk_end;
        }
    }
}
