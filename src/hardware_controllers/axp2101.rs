use axp2101_dd::{Axp2101, Axp2101Async, AxpError, LdoId};
use embassy_time::{Duration, Timer};
use esp_hal::i2c::master::I2c;

#[derive(Copy, Clone, PartialEq, Eq, Debug, defmt::Format)]
pub struct BatteryInfo {
    pub present: bool,
    pub percent: u8,
    pub charging: bool,
}

pub struct Axp2101Controller;

impl Axp2101Controller {
    /// Power-cycle ALDO3 (3.3V) to reset the CO5300 AMOLED panel.
    pub async fn reset_display_power(i2c: &mut I2c<'_, esp_hal::Blocking>) {
        let mut axp = Axp2101::new(i2c);
        axp.set_ldo_voltage_mv(LdoId::Aldo3, 3300).unwrap();
        axp.set_ldo_enable(LdoId::Aldo3, false).unwrap();
        Timer::after(Duration::from_millis(20)).await;
        axp.set_ldo_enable(LdoId::Aldo3, true).unwrap();
        Timer::after(Duration::from_millis(150)).await;
    }

    /// Read battery presence, charge state, and fuel-gauge percentage.
    pub async fn read_battery<I2C>(i2c: I2C) -> Result<BatteryInfo, AxpError<I2C::Error>>
    where
        I2C: embedded_hal_async::i2c::I2c,
        I2C::Error: core::fmt::Debug,
    {
        let mut axp = Axp2101Async::new(i2c);
        let present = axp.is_battery_present().await?;
        let charging = axp.is_charging().await? || axp.is_vbus_good().await?;
        let percent = if present {
            axp.get_battery_level().await?.min(100)
        } else {
            0
        };

        Ok(BatteryInfo {
            present,
            percent,
            charging,
        })
    }
}
