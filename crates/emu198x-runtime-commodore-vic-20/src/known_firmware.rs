//! The published dumps of the VIC-20 firmware, by chip, size and SHA-1.
//!
//! The names and checksums are those of MAME's ROM sets `vic20` and `vic20p`.
//! `emu198x-shell` finds a chip by them whatever its file is called, on its own
//! or in a set's zip.

use emu198x_shell::{DumpPart, KnownFirmware};

use crate::profiles::{BASIC_FIRMWARE_ID, CHAR_FIRMWARE_ID, KERNAL_FIRMWARE_ID, Model};

const BASIC: DumpPart = DumpPart::whole(
    "901486-01.ue11",
    0x2000,
    "587d1e90950675ab6b12d91248a3f0d640d02e8d",
);
const CHARACTERS: DumpPart = DumpPart::whole(
    "901460-03.ud7",
    0x1000,
    "4fd85ab6647ee2ac7ba40f729323f2472d35b9b4",
);

const NTSC: &[KnownFirmware] = &[
    KnownFirmware::new(
        KERNAL_FIRMWARE_ID,
        &[DumpPart::whole(
            "901486-06.ue12",
            0x2000,
            "06de7ec017a5e78bd6746d89c2ecebb646efeb19",
        )],
    ),
    KnownFirmware::new(BASIC_FIRMWARE_ID, &[BASIC]),
    KnownFirmware::new(CHAR_FIRMWARE_ID, &[CHARACTERS]),
];
const PAL: &[KnownFirmware] = &[
    KnownFirmware::new(
        KERNAL_FIRMWARE_ID,
        &[DumpPart::whole(
            "901486-07.ue12",
            0x2000,
            "ce0137ed69f003a299f43538fa9eee27898e621e",
        )],
    ),
    KnownFirmware::new(BASIC_FIRMWARE_ID, &[BASIC]),
    KnownFirmware::new(CHAR_FIRMWARE_ID, &[CHARACTERS]),
];

pub(crate) const fn known_firmware(model: Model) -> &'static [KnownFirmware] {
    match model {
        Model::Vic20Ntsc => NTSC,
        Model::Vic20Pal => PAL,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_dump_is_for_an_image_its_model_takes() {
        for model in Model::ALL {
            let sources = model.firmware_sources();
            for entry in known_firmware(model) {
                assert!(
                    sources.iter().any(|source| source.id == entry.id),
                    "{model:?}: {}",
                    entry.id
                );
                assert_eq!(
                    entry.image_size(),
                    if entry.id == CHAR_FIRMWARE_ID {
                        0x1000
                    } else {
                        0x2000
                    },
                    "{model:?}: {}",
                    entry.id
                );
                for part in entry.parts {
                    assert!(part.offset + part.length <= part.size, "{}", part.chip);
                    assert_eq!(part.sha1.len(), 40, "{}", part.chip);
                }
            }
        }
    }
}
