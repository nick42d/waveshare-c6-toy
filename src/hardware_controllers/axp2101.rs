use crate::config_consts::AXP2101_ADDR;
use embassy_time::{Duration, Timer};
use esp_hal::i2c::master::I2c;

pub struct Axp2101Controller;

impl Axp2101Controller {
    /// Power-cycle ALDO3 (3.3V) to reset the CO5300 AMOLED panel.
    pub async fn reset_display_power(i2c: &mut I2c<'_, esp_hal::Blocking>) {
        // Reg 0x94 = ALDO3 voltage: (3300mV - 500mV) / 100mV = 28 (0x1C)
        i2c.write(AXP2101_ADDR, &[0x94, 0x1C]).unwrap();

        // Reg 0x90 bit 2 = ALDO3 enable. Toggle off -> on to reset CO5300.
        let mut ldo_en = [0u8; 1];
        i2c.write_read(AXP2101_ADDR, &[0x90], &mut ldo_en).unwrap();
        i2c.write(AXP2101_ADDR, &[0x90, ldo_en[0] & !0x04]).unwrap();
        Timer::after(Duration::from_millis(20)).await;
        i2c.write(AXP2101_ADDR, &[0x90, ldo_en[0] | 0x04]).unwrap();
        Timer::after(Duration::from_millis(150)).await;
    }
}
