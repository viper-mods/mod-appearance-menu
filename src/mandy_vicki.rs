//! Curated **Mandy & Vicki** 33 mix-and-match outfits & pieces (clothing/swimwear/footwear/accessories
//! ONLY — never touches body, head, hair, skin, nails, brows, lashes, piercings, or nipples).
//!
//! Exposed natively inside Lucia/Mandy/Vicki's Safehouse Wardrobe (auto-yielding whenever external
//! `bbc_mods.dll` is installed) and in Appearance Menu.

pub const BASE_VARIANT: u32 = 0x44E2_1C90; // joaat("base")

#[derive(Clone, Copy, Debug)]
pub struct MvEntry {
    pub label: &'static str,
    /// `true` = full outfit (strips worn non-body clothing first); `false` = single mix-and-match piece.
    pub full_outfit: bool,
    /// Piece hashes to equip (all use `BASE_VARIANT`).
    pub pieces: &'static [u32],
}

pub const MV_CATALOG: &[MvEntry] = &[
    // --- Mandy's Bikini & mix-and-match ---
    MvEntry {
        label: "Mandy's Bikini",
        full_outfit: true,
        pieces: &[0x662D_9BF7, 0x191C_995C, 0x9690_A6D0, 0xBCB9_EEF9],
    },
    MvEntry {
        label: "Mandy's Bikini Top",
        full_outfit: false,
        pieces: &[0x662D_9BF7],
    },
    MvEntry {
        label: "Mandy's Bikini Bottom",
        full_outfit: false,
        pieces: &[0x191C_995C],
    },
    // --- Vicki's Bikinis, Fishnets & mix-and-match ---
    MvEntry {
        label: "Vicki's G-String Bikini",
        full_outfit: true,
        pieces: &[0x4A3A_9B7B, 0xD4EB_5470, 0xFB74_931B, 0x5981_B546, 0x0358_22C8],
    },
    MvEntry {
        label: "Vicki's Fishnet Bikini",
        full_outfit: true,
        pieces: &[0xAA0B_C8D2, 0x5445_1FCD, 0x11A1_BDCF, 0x18B3_299A, 0xB987_1841, 0x5981_B546],
    },
    MvEntry {
        label: "Vicki's Bikini & Hotpants",
        full_outfit: true,
        pieces: &[0x1DA8_D37C, 0x8927_E475, 0xCB81_CBEF, 0x2BEF_8F94, 0x7D9F_739F],
    },
    MvEntry {
        label: "Vicki's Fishnet Stockings",
        full_outfit: true,
        pieces: &[0x11A1_BDCF, 0x5445_1FCD, 0x18B3_299A, 0xB987_1841, 0x5981_B546],
    },
    MvEntry {
        label: "Vicki's Corset & X-Pasties",
        full_outfit: true,
        pieces: &[0xFE94_1CCF, 0x8445_3F32, 0x11A1_BDCF, 0xD4EB_5470, 0xF964_2950, 0x5981_B546],
    },
    MvEntry {
        label: "Vicki's X-Pasties (Tape)",
        full_outfit: false,
        pieces: &[0xFE94_1CCF],
    },
    MvEntry {
        label: "Vicki's Black Corset",
        full_outfit: false,
        pieces: &[0x8445_3F32],
    },
    MvEntry {
        label: "Vicki's G-String Bikini Top",
        full_outfit: false,
        pieces: &[0x4A3A_9B7B],
    },
    MvEntry {
        label: "Vicki's G-String",
        full_outfit: false,
        pieces: &[0xD4EB_5470],
    },
    MvEntry {
        label: "Vicki's Fishnet Top",
        full_outfit: false,
        pieces: &[0x11A1_BDCF],
    },
    MvEntry {
        label: "Vicki's Fishnet Stockings (Bottom)",
        full_outfit: false,
        pieces: &[0x18B3_299A],
    },
    MvEntry {
        label: "Vicki's Hotpants",
        full_outfit: false,
        pieces: &[0x8927_E475],
    },
    // --- Mandy's Outfits ---
    MvEntry {
        label: "Mandy - Tank & Jean Shorts",
        full_outfit: true,
        pieces: &[0x00F9_06AE, 0xF7B4_7268, 0xE043_FC8F, 0x2BEF_8F94, 0xBCB9_EEF9, 0x4C86_26CC, 0x9A93_3FC0],
    },
    MvEntry {
        label: "Mandy - Track Shorts & Tank",
        full_outfit: true,
        pieces: &[0x61AD_21EF, 0xCB95_73B8, 0x0578_91BC],
    },
    MvEntry {
        label: "Mandy - Crop Tee & Leggings",
        full_outfit: true,
        pieces: &[0x8871_00B9, 0x7C6C_19E0, 0xA3D8_46FC, 0x4C86_26CC, 0xE0F6_28FC],
    },
    MvEntry {
        label: "Mandy - Cropped Tank & Shades",
        full_outfit: true,
        pieces: &[0xD7FD_97FB, 0x255D_A35F, 0x2BEF_8F94, 0x4C86_26CC, 0x9E71_D9B2, 0xAA7A_4BD8],
    },
    MvEntry {
        label: "Mandy - Zip Hoodie & Shorts",
        full_outfit: true,
        pieces: &[0x614C_DDF5, 0xEA10_17FB, 0x0F04_1BFD, 0xBCB9_EEF9],
    },
    MvEntry {
        label: "Mandy - Cropped Tank & Denim",
        full_outfit: true,
        pieces: &[0x8824_CE5A, 0x9ACE_2691, 0x0F04_1BFD, 0xCB5B_A5DB, 0x4C86_26CC],
    },
    MvEntry {
        label: "Mandy - Bikini Top & Shorts",
        full_outfit: true,
        pieces: &[0xA285_E721, 0xDFBF_3156, 0x0F04_1BFD, 0xCB5B_A5DB, 0x4C86_26CC, 0x09B9_91C8],
    },
    MvEntry {
        label: "Mandy - Crop Tee & Denim Shorts",
        full_outfit: true,
        pieces: &[0x808A_45FC, 0x515A_25C4, 0x0F04_1BFD, 0xCB5B_A5DB, 0x4C86_26CC],
    },
    // --- Vicki's Outfits ---
    MvEntry {
        label: "Vicki - Cropped Tank & Shades",
        full_outfit: true,
        pieces: &[0x0505_C0FB, 0xC679_FDE8, 0x2BEF_8F94, 0x740E_5646, 0x96BE_1377, 0x25F7_F467],
    },
    MvEntry {
        label: "Vicki - Tied Shirt & Boots",
        full_outfit: true,
        pieces: &[0xAECE_8040, 0x4CB0_48C7, 0xC05E_42C8, 0x112B_02CC, 0x2BFB_2B15, 0xA617_FC3F, 0x25F7_F467],
    },
    MvEntry {
        label: "Vicki - Cropped Tank & Boots",
        full_outfit: true,
        pieces: &[0x0505_C0FB, 0x25A8_2663, 0x112B_02CC, 0xF55C_61E5, 0x11D8_B4D8, 0x0F7C_9D2B],
    },
    MvEntry {
        label: "Vicki - Casual Tank & Sneakers",
        full_outfit: true,
        pieces: &[0x3757_7D7D, 0xCD98_5A30, 0xD014_5B07, 0xA617_FC3F, 0x25F7_F467],
    },
    MvEntry {
        label: "Vicki - Jeans & Bandana",
        full_outfit: true,
        pieces: &[0x532C_D958, 0x42DF_9030, 0x2BEF_8F94, 0x9529_1F3D, 0xA617_FC3F, 0x25F7_F467],
    },
    MvEntry {
        label: "Vicki - Aviators & Logger Boots",
        full_outfit: true,
        pieces: &[0x0505_C0FB, 0x25A8_2663, 0x112B_02CC, 0x740E_5646],
    },
    MvEntry {
        label: "Vicki - Sports Tank & Chinos",
        full_outfit: true,
        pieces: &[0xEEAE_616A, 0x48BB_6D10, 0x2BEF_8F94, 0x7D9F_739F, 0xA617_FC3F, 0x25F7_F467],
    },
    MvEntry {
        label: "Vicki - Loose Tank & Boots",
        full_outfit: true,
        pieces: &[0x84E4_6B10, 0xF92E_C956, 0x112B_02CC, 0xA617_FC3F, 0x25F7_F467],
    },
    MvEntry {
        label: "Vicki - Casual Tank & Chinos",
        full_outfit: true,
        pieces: &[0x7415_E5FD, 0x48BB_6D10, 0x2BEF_8F94, 0xA617_FC3F, 0x25F7_F467],
    },
    MvEntry {
        label: "Vicki - Bandana & Jean Shorts",
        full_outfit: true,
        pieces: &[0xF851_C44B, 0xF92E_C956, 0x2BEF_8F94, 0x9529_1F3D, 0xA617_FC3F, 0x25F7_F467],
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mandy_vicki_catalog_has_all_33_unique_entries() {
        assert_eq!(MV_CATALOG.len(), 33);
        for (i, a) in MV_CATALOG.iter().enumerate() {
            assert!(!a.label.is_empty());
            assert!(!a.pieces.is_empty());
            for b in &MV_CATALOG[i + 1..] {
                assert_ne!(a.label, b.label, "duplicate Mandy & Vicki label {}", a.label);
            }
        }
    }
}
