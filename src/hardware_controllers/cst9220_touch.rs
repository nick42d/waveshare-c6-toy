use crate::config_consts::{CST9220_ADDR, DISPLAY_H, DISPLAY_W};
use embassy_time::{Duration, Timer};
use esp_hal::gpio::Output;
use esp_hal::i2c::master::{Error as I2cError, I2c};

#[derive(Copy, Clone, Debug, PartialEq, Eq, defmt::Format)]
pub struct TouchPoint {
    pub x: u16,
    pub y: u16,
}

pub struct Cst9220TouchController<'a> {
    i2c: I2c<'a, esp_hal::Async>,
    rst_pin: Output<'a>,
}

impl<'a> Cst9220TouchController<'a> {
    pub fn new(i2c: I2c<'a, esp_hal::Async>, rst_pin: Output<'a>) -> Self {
        Self { i2c, rst_pin }
    }

    pub async fn reset(&mut self) {
        self.rst_pin.set_low();
        Timer::after(Duration::from_millis(10)).await;
        self.rst_pin.set_high();
        Timer::after(Duration::from_millis(50)).await;
    }

    /// Read up to 5 active touch points from the CST9220 over I2C.
    pub async fn read_touches(&mut self) -> Result<heapless::Vec<TouchPoint, 5>, I2cError> {
        let mut buf = [0u8; 28];
        self.i2c
            .write_read_async(CST9220_ADDR, &[0xD0, 0x00], &mut buf)
            .await?;
        // Acknowledge report so CST9220 clears its buffer for the next frame.
        self.i2c
            .write_async(CST9220_ADDR, &[0xD0, 0x00, 0xAB])
            .await?;

        let mut points = heapless::Vec::new();
        if buf[6] != 0xAB {
            return Ok(points);
        }

        let finger_num = (buf[5] & 0x7F).min(5) as usize;
        for i in 0..finger_num {
            let offset = if i == 0 { 0 } else { i * 5 + 2 };
            let status = buf[offset] & 0x0F;
            if status == 0x06 {
                let x = ((buf[offset + 1] as u16) << 4) | ((buf[offset + 3] as u16) >> 4);
                let y = ((buf[offset + 2] as u16) << 4) | ((buf[offset + 3] as u16) & 0x0F);
                if x < DISPLAY_W && y < DISPLAY_H {
                    let _ = points.push(TouchPoint { x, y });
                }
            }
        }
        Ok(points)
    }
}
