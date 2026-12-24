//! The published dumps of the VIC-20 firmware, by chip, size and SHA-1.
//!
//! The names and checksums are those of MAME's ROM sets `vic20`, `vic20p` and
//! `c1541`.
//! `emu198x-shell` finds a chip by them whatever its file is called, on its own
//! or in a set's zip.

use emu198x_shell::{DumpPart, KnownFirmware};

use crate::profiles::{
    BASIC_FIRMWARE_ID, CHAR_FIRMWARE_ID, DRIVE_1541_FIRMWARE_ID, KERNAL_FIRMWARE_ID, Model,
};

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
    KnownFirmware::new(
        DRIVE_1541_FIRMWARE_ID,
        &[DumpPart::whole(
            "251968-03.u4",
            0x4000,
            "d3b78c3dbac55f5199f33f3fe0036439811f7fb3",
        )],
    ),
    KnownFirmware::new(
        DRIVE_1541_FIRMWARE_ID,
        &[DumpPart::whole(
            "251968-02.ua2",
            0x4000,
            "38a7a489c7bbc8661cf63476bf1eb07b38b1c704",
        )],
    ),
    KnownFirmware::new(
        DRIVE_1541_FIRMWARE_ID,
        &[DumpPart::whole(
            "251968-01.ua2",
            0x4000,
            "8e893932de8cce244117fcea4c46b7c39c6a7765",
        )],
    ),
    KnownFirmware::new(
        DRIVE_1541_FIRMWARE_ID,
        &[
            DumpPart::whole(
                "325302-01.uab4",
                0x2000,
                "8e0547430135ba462525c224e76356bd3d430f11",
            ),
            DumpPart::whole(
                "901229-05 ae.uab5",
                0x2000,
                "f5d60777440829e46dc91285e662ba072acd2d8b",
            ),
        ],
    ),
    KnownFirmware::new(
        DRIVE_1541_FIRMWARE_ID,
        &[
            DumpPart::whole(
                "325302-01.uab4",
                0x2000,
                "8e0547430135ba462525c224e76356bd3d430f11",
            ),
            DumpPart::whole(
                "901229-03.uab5",
                0x2000,
                "03d17bd745066f1ead801c5183ac1d3af7809744",
            ),
        ],
    ),
    KnownFirmware::new(
        DRIVE_1541_FIRMWARE_ID,
        &[
            DumpPart::whole(
                "325302-01.uab4",
                0x2000,
                "8e0547430135ba462525c224e76356bd3d430f11",
            ),
            DumpPart::whole(
                "901229-02.uab5",
                0x2000,
                "91321142e226168b1139c30c83896933f317d000",
            ),
        ],
    ),
    KnownFirmware::new(
        DRIVE_1541_FIRMWARE_ID,
        &[
            DumpPart::whole(
                "325302-01.uab4",
                0x2000,
                "8e0547430135ba462525c224e76356bd3d430f11",
            ),
            DumpPart::whole(
                "901229-01.uab5",
                0x2000,
                "7a1054c6156b51c25410caec0f609efb079d3a77",
            ),
        ],
    ),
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
    KnownFirmware::new(
        DRIVE_1541_FIRMWARE_ID,
        &[DumpPart::whole(
            "251968-03.u4",
            0x4000,
            "d3b78c3dbac55f5199f33f3fe0036439811f7fb3",
        )],
    ),
    KnownFirmware::new(
        DRIVE_1541_FIRMWARE_ID,
        &[DumpPart::whole(
            "251968-02.ua2",
            0x4000,
            "38a7a489c7bbc8661cf63476bf1eb07b38b1c704",
        )],
    ),
    KnownFirmware::new(
        DRIVE_1541_FIRMWARE_ID,
        &[DumpPart::whole(
            "251968-01.ua2",
            0x4000,
            "8e893932de8cce244117fcea4c46b7c39c6a7765",
        )],
    ),
    KnownFirmware::new(
        DRIVE_1541_FIRMWARE_ID,
        &[
            DumpPart::whole(
                "325302-01.uab4",
                0x2000,
                "8e0547430135ba462525c224e76356bd3d430f11",
            ),
            DumpPart::whole(
                "901229-05 ae.uab5",
                0x2000,
                "f5d60777440829e46dc91285e662ba072acd2d8b",
            ),
        ],
    ),
    KnownFirmware::new(
        DRIVE_1541_FIRMWARE_ID,
        &[
            DumpPart::whole(
                "325302-01.uab4",
                0x2000,
                "8e0547430135ba462525c224e76356bd3d430f11",
            ),
            DumpPart::whole(
                "901229-03.uab5",
                0x2000,
                "03d17bd745066f1ead801c5183ac1d3af7809744",
            ),
        ],
    ),
    KnownFirmware::new(
        DRIVE_1541_FIRMWARE_ID,
        &[
            DumpPart::whole(
                "325302-01.uab4",
                0x2000,
                "8e0547430135ba462525c224e76356bd3d430f11",
            ),
            DumpPart::whole(
                "901229-02.uab5",
                0x2000,
                "91321142e226168b1139c30c83896933f317d000",
            ),
        ],
    ),
    KnownFirmware::new(
        DRIVE_1541_FIRMWARE_ID,
        &[
            DumpPart::whole(
                "325302-01.uab4",
                0x2000,
                "8e0547430135ba462525c224e76356bd3d430f11",
            ),
            DumpPart::whole(
                "901229-01.uab5",
                0x2000,
                "7a1054c6156b51c25410caec0f609efb079d3a77",
            ),
        ],
    ),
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
                    match entry.id {
                        CHAR_FIRMWARE_ID => 0x1000,
                        DRIVE_1541_FIRMWARE_ID => 0x4000,
                        _ => 0x2000,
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
