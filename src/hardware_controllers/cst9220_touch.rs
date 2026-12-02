use crate::config_consts::{DISPLAY_H, DISPLAY_W};
use cst92xx::{CST92xx, Error as CstError};
use embassy_time::Delay;
use esp_hal::gpio::Output;

#[derive(Copy, Clone, Debug, PartialEq, Eq, defmt::Format)]
pub struct TouchPoint {
    pub track_id: u8,
    pub x: u16,
    pub y: u16,
}

pub struct Cst9220TouchController<'a, I2C> {
    driver: CST92xx<I2C, Delay, Output<'a>>,
}

impl<'a, I2C> Cst9220TouchController<'a, I2C>
where
    I2C: embedded_hal_async::i2c::I2c,
{
    pub fn new(i2c: I2C, rst_pin: Output<'a>) -> Self {
        Self {
            driver: CST92xx::new(i2c, Delay).with_reset(rst_pin),
        }
    }

    pub async fn init(&mut self) -> Result<(), CstError<I2C::Error>> {
        self.driver.init().await
    }

    /// Read up to 5 active touch points from the CST9220 via `cst92xx`.
    pub async fn read_touches(
        &mut self,
    ) -> Result<heapless::Vec<TouchPoint, 5>, CstError<I2C::Error>> {
        let raw = self.driver.touches().await?;
        let points = raw
            .into_iter()
            .flatten()
            .filter(|pt| pt.x < DISPLAY_W && pt.y < DISPLAY_H && pt.track_id < 8)
            .map(|pt| TouchPoint {
                track_id: pt.track_id,
                x: pt.x,
                y: pt.y,
            })
            .collect();
        Ok(points)
    }
}
