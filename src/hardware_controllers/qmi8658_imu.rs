use crate::config_consts::{QMI8658_ADDR, SHAKE_MAG_SQ_THRESHOLD};
use esp_hal::i2c::master::{Error as I2cError, I2c};

const REG_WHO_AM_I: u8 = 0x00;
const REG_CTRL1: u8 = 0x02;
const REG_CTRL2: u8 = 0x03;
const REG_CTRL7: u8 = 0x08;
const REG_STATUS0: u8 = 0x2E;
const REG_AX_L: u8 = 0x35;

pub struct Qmi8658ImuController;

impl Qmi8658ImuController {
    /// Initialize the QMI8658 6-axis IMU for +/-8g accelerometer readings.
    pub async fn init(i2c: &mut I2c<'_, esp_hal::Async>) -> Result<u8, I2cError> {
        let mut who_am_i = [0u8; 1];
        i2c.write_read_async(QMI8658_ADDR, &[REG_WHO_AM_I], &mut who_am_i)
            .await?;
        // Enable address auto-increment
        i2c.write_async(QMI8658_ADDR, &[REG_CTRL1, 0x60]).await?;
        // Accelerometer: +/-8g range, ~125Hz ODR
        i2c.write_async(QMI8658_ADDR, &[REG_CTRL2, 0x23]).await?;
        // Enable accelerometer only
        i2c.write_async(QMI8658_ADDR, &[REG_CTRL7, 0x01]).await?;
        Ok(who_am_i[0])
    }

    /// Check `STATUS0` data-ready bit for accelerometer output.
    pub async fn is_accel_ready(i2c: &mut I2c<'_, esp_hal::Async>) -> Result<bool, I2cError> {
        let mut status = [0u8; 1];
        i2c.write_read_async(QMI8658_ADDR, &[REG_STATUS0], &mut status)
            .await?;
        Ok((status[0] & 0x01) != 0)
    }

    /// Burst-read raw 16-bit (ax, ay, az) accelerometer samples.
    pub async fn read_accel(
        i2c: &mut I2c<'_, esp_hal::Async>,
    ) -> Result<(i16, i16, i16), I2cError> {
        let mut raw = [0u8; 6];
        i2c.write_read_async(QMI8658_ADDR, &[REG_AX_L], &mut raw)
            .await?;
        let ax = i16::from_le_bytes([raw[0], raw[1]]);
        let ay = i16::from_le_bytes([raw[2], raw[3]]);
        let az = i16::from_le_bytes([raw[4], raw[5]]);
        Ok((ax, ay, az))
    }

    pub const fn is_shake(ax: i16, ay: i16, az: i16) -> bool {
        let x = ax as i64;
        let y = ay as i64;
        let z = az as i64;
        x * x + y * y + z * z > SHAKE_MAG_SQ_THRESHOLD
    }
}
