use embassy_time::Duration;
use embedded_graphics::{
    pixelcolor::Rgb565,
    prelude::{RgbColor, WebColors},
};
use esp_hal::peripherals::{
    DMA_CH0, DMA_CH1, FLASH, FROM_CPU_INTR0, GPIO0, GPIO1, GPIO2, GPIO3, GPIO4, GPIO5, GPIO7,
    GPIO8, GPIO9, GPIO10, GPIO11, GPIO15, GPIO19, GPIO20, GPIO22, GPIO23, I2C0, I2S0, SPI2,
    TIMG0,
};

// Display, I2C, and audio speeds
pub const DISPLAY_W: u16 = 480;
pub const DISPLAY_H: u16 = 480;
pub const DISPLAY_SPI_FREQ_MHZ: u32 = 40;
pub const I2C_FREQ_KHZ: u32 = 400;
pub const AUDIO_SAMPLE_RATE_HZ: u32 = 16_000;

// Full-bleed bubble wrap grid and header layout (even-aligned for CO5300)
pub const FULL_GRID_COLS: usize = 9;
pub const FULL_GRID_ROWS: usize = 8;
pub const MAX_BUBBLES: usize = FULL_GRID_COLS * FULL_GRID_ROWS;
pub const MAX_ACTIVE_POPS: usize = 8;
pub const FULL_CELL_SIZE: i32 = 76;
pub const FULL_ROW_STEP: i32 = 66;
pub const FULL_BUBBLE_DIAMETER: u32 = 66;
pub const BUBBLE_BOUNDS_SIZE: u32 = 96;
pub const BUBBLE_PLAYABLE_MARGIN: i32 = 4;
pub const BUBBLE_HIT_SLACK: i32 = 10;
pub const HEADER_H: u32 = 64;

// Timing, IMU, and brightness
pub const POP_ANIM_STEPS: u8 = 5;
pub const POP_ANIM_STEP_DUR: Duration = Duration::from_millis(75);
pub const INFLATE_SCALES_PCT: &[u32] = &[30, 44, 58, 72, 85, 95, 103, 100];
pub const INFLATE_ANIM_STEPS: u8 = INFLATE_SCALES_PCT.len() as u8;
pub const RESET_WAVE_STEP_DUR: Duration = Duration::from_millis(55);
pub const CELEBRATION_ANIM_TICK_DUR: Duration = Duration::from_millis(60);
pub const COMBO_WINDOW: Duration = Duration::from_millis(450);
pub const MAX_COMBO: u8 = 12;
pub const BATTERY_LOW_THRESHOLD_PCT: u8 = 20;
pub const DISPLAY_BRIGHTNESS_ON: u8 = 0xFF;
pub const DISPLAY_MIN_FRAME_INTERVAL: Duration = Duration::from_millis(33);
pub const TOUCH_RELEASE_TIMEOUT: Duration = Duration::from_millis(25);
pub const BATTERY_POLL_INTERVAL: Duration = Duration::from_secs(1);
pub const BUTTON_DEBOUNCE_DUR: Duration = Duration::from_millis(50);
pub const SHAKE_POLL_INTERVAL: Duration = Duration::from_millis(25);
pub const SHAKE_COOLDOWN_DUR: Duration = Duration::from_millis(1000);
pub const TILT_UPDATE_INTERVAL: Duration = Duration::from_millis(50);
pub const TILT_STEP_LSB: i16 = 320;
pub const TILT_HYSTERESIS_LSB: i16 = 120;
pub const TILT_MAX_STEPS: i16 = 6;
// 2.3g threshold at +/-8g (4096 LSB/g): (4096 * 23 / 10)^2 = 9420^2
pub const SHAKE_MAG_SQ_THRESHOLD: i64 = (4096 * 23 / 10) * (4096 * 23 / 10);

// Colour palette
pub const BACKGROUND_COLOUR: Rgb565 = Rgb565::new(2, 5, 4);
pub const SHEET_BG_COLOUR: Rgb565 = Rgb565::new(4, 12, 11);
pub const HEADER_BG_COLOUR: Rgb565 = Rgb565::new(3, 8, 6);
pub const HEADER_TEXT_COLOUR: Rgb565 = Rgb565::WHITE;
pub const HEADER_ACCENT_COLOUR: Rgb565 = Rgb565::CSS_AQUAMARINE;
pub const BATTERY_OK_COLOUR: Rgb565 = Rgb565::CSS_LIME_GREEN;
pub const BATTERY_LOW_COLOUR: Rgb565 = Rgb565::CSS_TOMATO;
pub const BATTERY_BOLT_COLOUR: Rgb565 = Rgb565::CSS_GOLD;
pub const SPEAKER_ON_COLOUR: Rgb565 = Rgb565::CSS_AQUAMARINE;
pub const SPEAKER_OFF_COLOUR: Rgb565 = Rgb565::CSS_TOMATO;
pub const BUBBLE_FILL_COLOUR: Rgb565 = Rgb565::new(6, 26, 24);
pub const BUBBLE_CORE_COLOUR: Rgb565 = Rgb565::new(9, 34, 30);
pub const BUBBLE_RIM_COLOUR: Rgb565 = Rgb565::CSS_CYAN;
pub const BUBBLE_SHADOW_COLOUR: Rgb565 = Rgb565::new(2, 8, 8);
pub const BUBBLE_HIGHLIGHT_COLOUR: Rgb565 = Rgb565::WHITE;
pub const BUBBLE_POPPING_FLASH_COLOUR: Rgb565 = Rgb565::CSS_LIGHT_CYAN;
pub const BUBBLE_POPPING_RING_COLOUR: Rgb565 = Rgb565::CSS_LIGHT_CYAN;
pub const BUBBLE_POPPING_SPARK_COLOUR: Rgb565 = Rgb565::WHITE;
pub const BUBBLE_POPPED_FILL_COLOUR: Rgb565 = Rgb565::new(3, 9, 8);
pub const BUBBLE_POPPED_RIM_COLOUR: Rgb565 = Rgb565::new(7, 16, 14);
pub const CELEBRATION_TEXT_COLOUR: Rgb565 = Rgb565::CSS_GOLD;
pub const CONFETTI_COLOURS: [Rgb565; 6] = [
    Rgb565::CSS_AQUAMARINE,
    Rgb565::CSS_GOLD,
    Rgb565::CSS_CYAN,
    Rgb565::CSS_HOT_PINK,
    Rgb565::CSS_LIGHT_GREEN,
    Rgb565::CSS_ORANGE,
];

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
