use crate::hardware_controllers::VolumeLevel;
use defmt::{info, warn};
use embedded_storage::nor_flash::{NorFlash, ReadNorFlash};
use esp_bootloader_esp_idf::partitions::{
    DataPartitionSubType, PARTITION_TABLE_MAX_LEN, PartitionType, read_partition_table,
};
use esp_hal::peripherals::FLASH;
use esp_storage::FlashStorage;

const MAGIC_0: u8 = 0xB5;
const MAGIC_1: u8 = 0xA1;
const RECORD_SIZE: usize = 4;
const SECTOR_SIZE: u32 = FlashStorage::SECTOR_SIZE;
const SLOTS_PER_SECTOR: usize = SECTOR_SIZE as usize / RECORD_SIZE;

#[derive(Copy, Clone, Debug, PartialEq, Eq, defmt::Format)]
pub struct AudioSettings {
    pub sound_enabled: bool,
    pub volume: VolumeLevel,
}

impl Default for AudioSettings {
    fn default() -> Self {
        Self {
            sound_enabled: true,
            volume: VolumeLevel::High,
        }
    }
}

fn encode_record(settings: AudioSettings) -> [u8; RECORD_SIZE] {
    let vol_bits: u8 = match settings.volume {
        VolumeLevel::Low => 0,
        VolumeLevel::Medium => 1,
        VolumeLevel::High => 2,
    };
    let flags = (settings.sound_enabled as u8) | (vol_bits << 1);
    let checksum = MAGIC_0 ^ MAGIC_1 ^ flags;
    [MAGIC_0, MAGIC_1, flags, checksum]
}

fn decode_record(bytes: [u8; RECORD_SIZE]) -> Option<AudioSettings> {
    if bytes[0] != MAGIC_0 || bytes[1] != MAGIC_1 || (bytes[0] ^ bytes[1] ^ bytes[2]) != bytes[3] {
        return None;
    }
    let sound_enabled = (bytes[2] & 0x01) != 0;
    let volume = match (bytes[2] >> 1) & 0x03 {
        0 => VolumeLevel::Low,
        1 => VolumeLevel::Medium,
        2 => VolumeLevel::High,
        _ => return None,
    };
    Some(AudioSettings {
        sound_enabled,
        volume,
    })
}

/// Append-only wear-leveled store for `AudioSettings` in the first 4 KB sector
/// of the ESP-IDF `nvs` data partition.
pub struct AudioSettingsStore<'d> {
    flash: FlashStorage<'d>,
    sector_offset: Option<u32>,
    next_slot: usize,
    current: AudioSettings,
}

impl<'d> AudioSettingsStore<'d> {
    pub fn init(flash_periph: FLASH<'d>) -> Self {
        let mut flash = FlashStorage::new(flash_periph);
        let mut pt_buf = alloc::vec![0u8; PARTITION_TABLE_MAX_LEN];
        let sector_offset = match read_partition_table(&mut flash, &mut pt_buf) {
            Ok(pt) => pt
                .find_partition(PartitionType::Data(DataPartitionSubType::Nvs))
                .ok()
                .flatten()
                .filter(|p| p.len() >= SECTOR_SIZE)
                .map(|p| p.offset()),
            Err(e) => {
                warn!("Failed to read partition table: {:?}", e);
                None
            }
        };

        let Some(base) = sector_offset else {
            warn!("No NVS partition found; audio settings will not persist");
            return Self {
                flash,
                sector_offset: None,
                next_slot: SLOTS_PER_SECTOR,
                current: AudioSettings::default(),
            };
        };

        let (current, next_slot) = Self::scan_sector(&mut flash, base);
        info!(
            "AudioSettingsStore ready (nvs={:#x}, slot={}, settings={:?})",
            base, next_slot, current
        );
        Self {
            flash,
            sector_offset: Some(base),
            next_slot,
            current,
        }
    }

    fn scan_sector(flash: &mut FlashStorage<'d>, base: u32) -> (AudioSettings, usize) {
        let mut recovered: Option<AudioSettings> = None;
        let mut next_slot = SLOTS_PER_SECTOR;
        let mut buf = [0u8; 64];

        'scan: for chunk_offset in (0..SECTOR_SIZE).step_by(buf.len()) {
            if let Err(e) = ReadNorFlash::read(flash, base + chunk_offset, &mut buf) {
                warn!("Flash read error scanning audio settings: {:?}", e);
                return (AudioSettings::default(), SLOTS_PER_SECTOR);
            }
            for (i, &rec) in buf.as_chunks::<RECORD_SIZE>().0.iter().enumerate() {
                let slot_idx = (chunk_offset as usize / RECORD_SIZE) + i;
                if rec == [0xFF; RECORD_SIZE] {
                    next_slot = slot_idx;
                    break 'scan;
                }
                match decode_record(rec) {
                    Some(settings) => recovered = Some(settings),
                    None => {
                        // Foreign/corrupt bytes in sector; force erase on next save.
                        return (recovered.unwrap_or_default(), SLOTS_PER_SECTOR);
                    }
                }
            }
        }

        (recovered.unwrap_or_default(), next_slot)
    }

    pub fn current(&self) -> AudioSettings {
        self.current
    }

    pub fn save(&mut self, settings: AudioSettings) {
        if settings == self.current {
            return;
        }
        let Some(base) = self.sector_offset else {
            self.current = settings;
            return;
        };

        if self.next_slot >= SLOTS_PER_SECTOR {
            if let Err(e) = NorFlash::erase(&mut self.flash, base, base + SECTOR_SIZE) {
                warn!("Flash erase error saving audio settings: {:?}", e);
                self.current = settings;
                return;
            }
            self.next_slot = 0;
        }

        let offset = base + (self.next_slot * RECORD_SIZE) as u32;
        let record = encode_record(settings);
        if let Err(e) = NorFlash::write(&mut self.flash, offset, &record) {
            warn!("Flash write error saving audio settings: {:?}", e);
            self.next_slot = SLOTS_PER_SECTOR;
            self.current = settings;
            return;
        }
        self.next_slot += 1;
        self.current = settings;
    }
}
