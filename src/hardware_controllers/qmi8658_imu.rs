use crate::config_consts::SHAKE_MAG_SQ_THRESHOLD;
use esp_hal::i2c::master::{Error as I2cError, I2c};
use qmi8658a::asynch::Qmi8658a;
use qmi8658a::{ALTERNATIVE_DEVICE_ADDRESS, AccelFullScale, AccelOdr};

pub struct Qmi8658ImuController;

impl Qmi8658ImuController {
    /// Initialize the QMI8658 6-axis IMU for +/-8g accelerometer readings via `qmi8658a`.
    pub async fn init(i2c: &mut I2c<'_, esp_hal::Async>) -> Result<u8, I2cError> {
        let mut imu = Qmi8658a::with_address(i2c, ALTERNATIVE_DEVICE_ADDRESS);
        let who_am_i = imu.who_am_i().await?;
        imu.configure_interface().await?;
        imu.set_accel(AccelFullScale::G8, AccelOdr::Hz112).await?;
        imu.set_sensors(true, false).await?;
        Ok(who_am_i)
    }

    /// Check `STATUS0` data-ready bit for accelerometer output.
    pub async fn is_accel_ready(i2c: &mut I2c<'_, esp_hal::Async>) -> Result<bool, I2cError> {
        let mut imu = Qmi8658a::with_address(i2c, ALTERNATIVE_DEVICE_ADDRESS);
        Ok(imu.status().await?.a_da())
    }

    /// Burst-read raw 16-bit `(ax, ay, az)` accelerometer samples.
    pub async fn read_accel(
        i2c: &mut I2c<'_, esp_hal::Async>,
    ) -> Result<(i16, i16, i16), I2cError> {
        let mut imu = Qmi8658a::with_address(i2c, ALTERNATIVE_DEVICE_ADDRESS);
        let [ax, ay, az] = imu.read_acceleration().await?.raw;
        Ok((ax, ay, az))
    }

    pub const fn is_shake(ax: i16, ay: i16, az: i16) -> bool {
        let x = ax as i64;
        let y = ay as i64;
        let z = az as i64;
        x * x + y * y + z * z > SHAKE_MAG_SQ_THRESHOLD
    }
}
