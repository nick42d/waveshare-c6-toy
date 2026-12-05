use esp_hal::peripherals::{
    DMA_CH0, DMA_CH1, FLASH, FROM_CPU_INTR0, GPIO0, GPIO1, GPIO2, GPIO3, GPIO4, GPIO5, GPIO7,
    GPIO8, GPIO9, GPIO10, GPIO11, GPIO15, GPIO19, GPIO20, GPIO22, GPIO23, I2C0, I2S0, SPI2,
    TIMG0,
};

// By constraining all peripherals used in the project to this struct, it gives
// the reader a single source of truth for connecting wiring.
pub struct WaveshareC6Peripherals {
    pub timg0: TIMG0<'static>,
    pub from_cpu_intr0: FROM_CPU_INTR0<'static>,
    pub i2c0: I2C0<'static>,
    pub spi2: SPI2<'static>,
    pub i2s0: I2S0<'static>,
    pub dma_ch0: DMA_CH0<'static>,
    pub dma_ch1: DMA_CH1<'static>,
    pub flash: FLASH<'static>,

    pub lcd_sck_pin: GPIO0<'static>,
    pub lcd_sio0_pin: GPIO1<'static>,
    pub lcd_sio1_pin: GPIO2<'static>,
    pub lcd_sio2_pin: GPIO3<'static>,
    pub lcd_sio3_pin: GPIO4<'static>,
    pub lcd_cs_pin: GPIO15<'static>,

    pub tp_int_pin: GPIO5<'static>,
    pub i2c_scl_pin: GPIO7<'static>,
    pub i2c_sda_pin: GPIO8<'static>,
    pub boot_btn_pin: GPIO9<'static>,
    pub key_btn_pin: GPIO10<'static>,
    pub tp_rst_pin: GPIO11<'static>,

    pub i2s_mclk_pin: GPIO19<'static>,
    pub i2s_bclk_pin: GPIO20<'static>,
    pub i2s_ws_pin: GPIO22<'static>,
    pub i2s_dout_pin: GPIO23<'static>,
}

pub struct SystemPeripherals {
    pub timg0: TIMG0<'static>,
    pub from_cpu_intr0: FROM_CPU_INTR0<'static>,
    pub i2c0: I2C0<'static>,
    pub i2c_scl_pin: GPIO7<'static>,
    pub i2c_sda_pin: GPIO8<'static>,
    pub flash: FLASH<'static>,
}

pub struct BusPeripherals {
    pub spi2: SPI2<'static>,
    pub i2s0: I2S0<'static>,
    pub dma_ch0: DMA_CH0<'static>,
    pub dma_ch1: DMA_CH1<'static>,
    pub lcd_sck_pin: GPIO0<'static>,
    pub lcd_sio0_pin: GPIO1<'static>,
    pub lcd_sio1_pin: GPIO2<'static>,
    pub lcd_sio2_pin: GPIO3<'static>,
    pub lcd_sio3_pin: GPIO4<'static>,
    pub lcd_cs_pin: GPIO15<'static>,
    pub tp_int_pin: GPIO5<'static>,
    pub boot_btn_pin: GPIO9<'static>,
    pub key_btn_pin: GPIO10<'static>,
    pub tp_rst_pin: GPIO11<'static>,
    pub i2s_mclk_pin: GPIO19<'static>,
    pub i2s_bclk_pin: GPIO20<'static>,
    pub i2s_ws_pin: GPIO22<'static>,
    pub i2s_dout_pin: GPIO23<'static>,
}

impl WaveshareC6Peripherals {
    pub const fn into_parts(self) -> (SystemPeripherals, BusPeripherals) {
        (
            SystemPeripherals {
                timg0: self.timg0,
                from_cpu_intr0: self.from_cpu_intr0,
                i2c0: self.i2c0,
                i2c_scl_pin: self.i2c_scl_pin,
                i2c_sda_pin: self.i2c_sda_pin,
                flash: self.flash,
            },
            BusPeripherals {
                spi2: self.spi2,
                i2s0: self.i2s0,
                dma_ch0: self.dma_ch0,
                dma_ch1: self.dma_ch1,
                lcd_sck_pin: self.lcd_sck_pin,
                lcd_sio0_pin: self.lcd_sio0_pin,
                lcd_sio1_pin: self.lcd_sio1_pin,
                lcd_sio2_pin: self.lcd_sio2_pin,
                lcd_sio3_pin: self.lcd_sio3_pin,
                lcd_cs_pin: self.lcd_cs_pin,
                tp_int_pin: self.tp_int_pin,
                boot_btn_pin: self.boot_btn_pin,
                key_btn_pin: self.key_btn_pin,
                tp_rst_pin: self.tp_rst_pin,
                i2s_mclk_pin: self.i2s_mclk_pin,
                i2s_bclk_pin: self.i2s_bclk_pin,
                i2s_ws_pin: self.i2s_ws_pin,
                i2s_dout_pin: self.i2s_dout_pin,
            },
        )
    }
}

pub const fn assign_peripherals(
    peripherals: esp_hal::peripherals::Peripherals,
) -> WaveshareC6Peripherals {
    WaveshareC6Peripherals {
        timg0: peripherals.TIMG0,
        from_cpu_intr0: peripherals.FROM_CPU_INTR0,
        i2c0: peripherals.I2C0,
        spi2: peripherals.SPI2,
        i2s0: peripherals.I2S0,
        dma_ch0: peripherals.DMA_CH0,
        dma_ch1: peripherals.DMA_CH1,
        flash: peripherals.FLASH,
        lcd_sck_pin: peripherals.GPIO0,
        lcd_sio0_pin: peripherals.GPIO1,
        lcd_sio1_pin: peripherals.GPIO2,
        lcd_sio2_pin: peripherals.GPIO3,
        lcd_sio3_pin: peripherals.GPIO4,
        lcd_cs_pin: peripherals.GPIO15,
        tp_int_pin: peripherals.GPIO5,
        i2c_scl_pin: peripherals.GPIO7,
        i2c_sda_pin: peripherals.GPIO8,
        boot_btn_pin: peripherals.GPIO9,
        key_btn_pin: peripherals.GPIO10,
        tp_rst_pin: peripherals.GPIO11,
        i2s_mclk_pin: peripherals.GPIO19,
        i2s_bclk_pin: peripherals.GPIO20,
        i2s_ws_pin: peripherals.GPIO22,
        i2s_dout_pin: peripherals.GPIO23,
    }
}
