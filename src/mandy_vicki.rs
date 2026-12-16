//! 1:1 `no_std` verbatim port of `fxceless/bbc-mods` (`mods/undress-wardrobe/src/wardrobe.rs`, GPL-3.0-or-later)
//! Mandy & Vicki Safehouse Wardrobe Catalog + Atomic Clothing Engine.
//!
//! Uses GTA VI's native atomic clothing composer (`wardrobe_naked::put_pieces_atomic`) on the
//! script thread under `RVA_NATIVES_LOCK`, with cross-character pack streaming via
//! `char_swap::load_wardrobe_pack(1/2/3)`, preview/commit/revert state machine, and mix-and-match
//! persistence so hovering/selecting Mandy & Vicki outfits NEVER touches `SHOP_MENU` native
//! colorway popups (`thin strapped crop tank`) or conflicts with `Body Studio` / `Jewelry`!

use alloc::collections::VecDeque;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use crate::upstream_rva::SyncMutex as Mutex;

use crate::upstream_rva::{self as rva, CharacterSlot, base, is_valid_ptr};
use crate::wardrobe_naked::{self, BASE_VARIANT, FULL_NAKED_STRIP, Step, WornPiece};

const SLOT_BODYNIPPLES: u32 = 0x560b_fb65;
const SLOT_AREOLAS: u32 = 0x0458_b227;
const LUCIA_NIPPLES: u32 = 0xc4a5_0ff5;
const MANDY_NIPPLES: u32 = 0x768f_20fb;
const VICKI_NIPPLES: u32 = 0xc4f3_abea;
const VICKI_AREOLAS: u32 = 0xb6eb_5ca8;
const VICKI_STAGE_SKIN: u32 = 0xce4d_ee0e;

const SLOT_TSHIRTS: u32 = 0xb717_4333;
const SLOT_TANKTOPS: u32 = 0x3f50_f104;
const SLOT_SHIRTS: u32 = 0x1b3e_549c;
const SLOT_HOODIES: u32 = 0x70d4_be6a;
const SLOT_PANTS: u32 = 0x1d4c_528a;
const SLOT_SHORTS: u32 = 0x9173_11a8;
const SLOT_SKIRTS: u32 = 0xa0e3_ab7f;
const SLOT_SHOES: u32 = 0xd7c6_badd;
const SLOT_BOOTS: u32 = 0x777e_c6ef;
const SLOT_BRAS: u32 = 0xa997_270c;
const SLOT_BASETOPS: u32 = 0x3459_6ce1;
const SLOT_LINGERIE: u32 = 0xb26e_035d;
const SLOT_SWIMSUIT: u32 = 0x1fa3_2872;
const SLOT_UNDIES: u32 = 0x768b_c00a;
const SLOT_BASEBOTTOMS: u32 = 0x4e34_7dc1;
const SLOT_NECKLACES: u32 = 0x284f_1925;
const SLOT_BRACELETS: u32 = 0xe42f_a6f7;
const SLOT_WATCHES: u32 = 0x7fe8_4e9e;
const SLOT_SHADES: u32 = 0xd49a_5421;
const SLOT_BANDANAS: u32 = 0xb8f8_d0ae;
const SLOT_RINGS: u32 = 0x7939_aa29;
const SLOT_TAPES: u32 = 0xb448_9362;

const TOP_OUTER_SLOTS: &[u32] = &[
    SLOT_TSHIRTS, SLOT_TANKTOPS, SLOT_SHIRTS, SLOT_HOODIES,
    0xb82d_0dba, 0xac64_1c9a, 0x690f_fee0, 0x96b7_9275,
    0xe067_789f, 0xac82_ad6b, SLOT_SWIMSUIT, SLOT_LINGERIE,
];

const BRA_PIECE_STRIP: &[u32] = &[
    SLOT_TSHIRTS, SLOT_TANKTOPS, SLOT_SHIRTS, SLOT_HOODIES,
    0xb82d_0dba, 0xac64_1c9a, 0x690f_fee0, 0x96b7_9275,
    0xe067_789f, 0xac82_ad6b, SLOT_SWIMSUIT, SLOT_LINGERIE,
    SLOT_BRAS, SLOT_BASETOPS,
];

const TAPE_PIECE_STRIP: &[u32] = &[
    SLOT_TSHIRTS, SLOT_TANKTOPS, SLOT_SHIRTS, SLOT_HOODIES,
    0xb82d_0dba, 0xac64_1c9a, 0x690f_fee0, 0x96b7_9275,
    0xe067_789f, 0xac82_ad6b, SLOT_SWIMSUIT, SLOT_LINGERIE,
    SLOT_TAPES,
];

const CORSET_PIECE_STRIP: &[u32] = &[
    SLOT_TSHIRTS, SLOT_TANKTOPS, SLOT_SHIRTS, SLOT_HOODIES,
    0xb82d_0dba, 0xac64_1c9a, 0x690f_fee0, 0x96b7_9275,
    0xe067_789f, 0xac82_ad6b, SLOT_SWIMSUIT, SLOT_LINGERIE,
    SLOT_BRAS,
];

const UNDIES_PIECE_STRIP: &[u32] = &[
    SLOT_PANTS, SLOT_SHORTS, SLOT_SKIRTS, SLOT_SWIMSUIT, SLOT_LINGERIE, SLOT_UNDIES, SLOT_BASEBOTTOMS,
];

const BASEBOTTOM_PIECE_STRIP: &[u32] = &[
    SLOT_PANTS, SLOT_SHORTS, SLOT_SKIRTS, SLOT_SWIMSUIT, SLOT_BASEBOTTOMS,
];

const SHORTS_PIECE_STRIP: &[u32] = &[
    SLOT_PANTS, SLOT_SHORTS, SLOT_SKIRTS, SLOT_SWIMSUIT,
];

#[derive(Clone, Copy)]
pub struct MvEntry {
    pub label: &'static str,
    pub pack: u8,
    pub strip_slots: &'static [u32],
    pub topless: bool,
    pub pieces: &'static [(u32, u32)],
}

pub const MV_CATALOG: &[MvEntry] = &[
    MvEntry {
        label: "Mandy's Bikini",
        pack: 1,
        strip_slots: FULL_NAKED_STRIP,
        topless: false,
        pieces: &[
            (0x662d_9bf7, SLOT_BRAS),
            (0x191c_995c, SLOT_UNDIES),
            (0x9690_a6d0, SLOT_SHOES),
            (0xbcb9_eef9, SLOT_NECKLACES),
        ],
    },
    MvEntry {
        label: "Mandy's Bikini Top",
        pack: 1,
        strip_slots: BRA_PIECE_STRIP,
        topless: false,
        pieces: &[(0x662d_9bf7, SLOT_BRAS)],
    },
    MvEntry {
        label: "Mandy's Bikini Bottom",
        pack: 1,
        strip_slots: UNDIES_PIECE_STRIP,
        topless: false,
        pieces: &[(0x191c_995c, SLOT_UNDIES)],
    },
    MvEntry {
        label: "Vicki's G-String Bikini",
        pack: 2,
        strip_slots: FULL_NAKED_STRIP,
        topless: false,
        pieces: &[
            (0x4a3a_9b7b, SLOT_BRAS),
            (0xd4eb_5470, SLOT_UNDIES),
            (0xfb74_931b, SLOT_BOOTS),
            (0x5981_b546, SLOT_NECKLACES),
            (0x0358_22c8, SLOT_BRACELETS),
        ],
    },
    MvEntry {
        label: "Vicki's Fishnet Bikini",
        pack: 2,
        strip_slots: FULL_NAKED_STRIP,
        topless: false,
        pieces: &[
            (0xaa0b_c8d2, SLOT_BRAS),
            (0x5445_1fcd, SLOT_UNDIES),
            (0x11a1_bdcf, SLOT_BASETOPS),
            (0x18b3_299a, SLOT_BASEBOTTOMS),
            (0xb987_1841, SLOT_BOOTS),
            (0x5981_b546, SLOT_NECKLACES),
        ],
    },
    MvEntry {
        label: "Vicki's Bikini & Hotpants",
        pack: 2,
        strip_slots: FULL_NAKED_STRIP,
        topless: false,
        pieces: &[
            (0x1da8_d37c, SLOT_BRAS),
            (0x8927_e475, SLOT_SHORTS),
            (0xcb81_cbef, SLOT_BANDANAS),
            (0x2bef_8f94, SLOT_SHOES),
            (0x7d9f_739f, SLOT_SHADES),
        ],
    },
    MvEntry {
        label: "Vicki's Fishnet Stockings",
        pack: 2,
        strip_slots: FULL_NAKED_STRIP,
        topless: true,
        pieces: &[
            (0x11a1_bdcf, SLOT_BASETOPS),
            (0x5445_1fcd, SLOT_UNDIES),
            (0x18b3_299a, SLOT_BASEBOTTOMS),
            (0xb987_1841, SLOT_BOOTS),
            (0x5981_b546, SLOT_NECKLACES),
        ],
    },
    MvEntry {
        label: "Vicki's Corset & X-Pasties",
        pack: 3,
        strip_slots: FULL_NAKED_STRIP,
        topless: false,
        pieces: &[
            (0xfe94_1ccf, SLOT_TAPES),
            (0x8445_3f32, SLOT_BRAS),
            (0x11a1_bdcf, SLOT_BASETOPS),
            (0xd4eb_5470, SLOT_UNDIES),
            (0xf964_2950, SLOT_BOOTS),
            (0x5981_b546, SLOT_NECKLACES),
        ],
    },
    MvEntry {
        label: "Vicki's X-Pasties (Tape)",
        pack: 3,
        strip_slots: TAPE_PIECE_STRIP,
        topless: false,
        pieces: &[(0xfe94_1ccf, SLOT_TAPES)],
    },
    MvEntry {
        label: "Vicki's Black Corset",
        pack: 3,
        strip_slots: CORSET_PIECE_STRIP,
        topless: false,
        pieces: &[(0x8445_3f32, SLOT_BRAS)],
    },
    MvEntry {
        label: "Vicki's G-String Bikini Top",
        pack: 2,
        strip_slots: BRA_PIECE_STRIP,
        topless: false,
        pieces: &[(0x4a3a_9b7b, SLOT_BRAS)],
    },
    MvEntry {
        label: "Vicki's G-String",
        pack: 2,
        strip_slots: UNDIES_PIECE_STRIP,
        topless: false,
        pieces: &[(0xd4eb_5470, SLOT_UNDIES)],
    },
    MvEntry {
        label: "Vicki's Fishnet Top",
        pack: 2,
        strip_slots: TOP_OUTER_SLOTS,
        topless: false,
        pieces: &[(0x11a1_bdcf, SLOT_BASETOPS)],
    },
    MvEntry {
        label: "Vicki's Fishnet Stockings (Bottom)",
        pack: 2,
        strip_slots: BASEBOTTOM_PIECE_STRIP,
        topless: false,
        pieces: &[(0x18b3_299a, SLOT_BASEBOTTOMS)],
    },
    MvEntry {
        label: "Vicki's Hotpants",
        pack: 2,
        strip_slots: SHORTS_PIECE_STRIP,
        topless: false,
        pieces: &[(0x8927_e475, SLOT_SHORTS)],
    },
    MvEntry {
        label: "Mandy - Tank & Jean Shorts",
        pack: 1,
        strip_slots: FULL_NAKED_STRIP,
        topless: false,
        pieces: &[
            (0x00f9_06ae, SLOT_TANKTOPS),
            (0xf7b4_7268, SLOT_SHORTS),
            (0xe043_fc8f, SLOT_UNDIES),
            (0x2bef_8f94, SLOT_SHOES),
            (0xbcb9_eef9, SLOT_NECKLACES),
            (0x4c86_26cc, SLOT_WATCHES),
            (0x9a93_3fc0, SLOT_BRACELETS),
        ],
    },
    MvEntry {
        label: "Mandy - Track Shorts & Tank",
        pack: 1,
        strip_slots: FULL_NAKED_STRIP,
        topless: false,
        pieces: &[
            (0x61ad_21ef, SLOT_TANKTOPS),
            (0xcb95_73b8, SLOT_SHORTS),
            (0x0578_91bc, SLOT_SHOES),
        ],
    },
    MvEntry {
        label: "Mandy - Crop Tee & Leggings",
        pack: 1,
        strip_slots: FULL_NAKED_STRIP,
        topless: false,
        pieces: &[
            (0x8871_00b9, SLOT_TSHIRTS),
            (0x7c6c_19e0, SLOT_BASEBOTTOMS),
            (0xa3d8_46fc, SLOT_SHOES),
            (0x4c86_26cc, SLOT_WATCHES),
            (0xe0f6_28fc, SLOT_BRACELETS),
        ],
    },
    MvEntry {
        label: "Mandy - Cropped Tank & Shades",
        pack: 1,
        strip_slots: FULL_NAKED_STRIP,
        topless: false,
        pieces: &[
            (0xd7fd_97fb, SLOT_TANKTOPS),
            (0x255d_a35f, SLOT_SHORTS),
            (0x2bef_8f94, SLOT_SHOES),
            (0x4c86_26cc, SLOT_WATCHES),
            (0x9e71_d9b2, SLOT_BRACELETS),
            (0xaa7a_4bd8, SLOT_SHADES),
        ],
    },
    MvEntry {
        label: "Mandy - Zip Hoodie & Shorts",
        pack: 1,
        strip_slots: FULL_NAKED_STRIP,
        topless: false,
        pieces: &[
            (0x614c_ddf5, SLOT_HOODIES),
            (0xea10_17fb, SLOT_BASEBOTTOMS),
            (0x0f04_1bfd, SLOT_SHOES),
            (0xbcb9_eef9, SLOT_NECKLACES),
        ],
    },
    MvEntry {
        label: "Mandy - Cropped Tank & Denim",
        pack: 1,
        strip_slots: FULL_NAKED_STRIP,
        topless: false,
        pieces: &[
            (0x8824_ce5a, SLOT_TANKTOPS),
            (0x9ace_2691, SLOT_SHORTS),
            (0x0f04_1bfd, SLOT_SHOES),
            (0xcb5b_a5db, SLOT_NECKLACES),
            (0x4c86_26cc, SLOT_WATCHES),
        ],
    },
    MvEntry {
        label: "Mandy - Bikini Top & Shorts",
        pack: 1,
        strip_slots: FULL_NAKED_STRIP,
        topless: false,
        pieces: &[
            (0xa285_e721, SLOT_BRAS),
            (0xdfbf_3156, SLOT_SHORTS),
            (0x0f04_1bfd, SLOT_SHOES),
            (0xcb5b_a5db, SLOT_NECKLACES),
            (0x4c86_26cc, SLOT_WATCHES),
            (0x09b9_91c8, SLOT_SHADES),
        ],
    },
    MvEntry {
        label: "Mandy - Crop Tee & Denim Shorts",
        pack: 1,
        strip_slots: FULL_NAKED_STRIP,
        topless: false,
        pieces: &[
            (0x808a_45fc, SLOT_TSHIRTS),
            (0x515a_25c4, SLOT_SHORTS),
            (0x0f04_1bfd, SLOT_SHOES),
            (0xcb5b_a5db, SLOT_NECKLACES),
            (0x4c86_26cc, SLOT_WATCHES),
        ],
    },
    MvEntry {
        label: "Vicki - Cropped Tank & Shades",
        pack: 2,
        strip_slots: FULL_NAKED_STRIP,
        topless: false,
        pieces: &[
            (0x0505_c0fb, SLOT_TANKTOPS),
            (0xc679_fde8, SLOT_SHORTS),
            (0x2bef_8f94, SLOT_SHOES),
            (0x740e_5646, SLOT_SHADES),
            (0x96be_1377, SLOT_NECKLACES),
            (0x25f7_f467, SLOT_BRACELETS),
        ],
    },
    MvEntry {
        label: "Vicki - Tied Shirt & Boots",
        pack: 2,
        strip_slots: FULL_NAKED_STRIP,
        topless: false,
        pieces: &[
            (0xaece_8040, SLOT_SHIRTS),
            (0x4cb0_48c7, SLOT_TANKTOPS),
            (0xc05e_42c8, SLOT_SHORTS),
            (0x112b_02cc, SLOT_BOOTS),
            (0x2bfb_2b15, SLOT_BANDANAS),
            (0xa617_fc3f, SLOT_NECKLACES),
            (0x25f7_f467, SLOT_BRACELETS),
        ],
    },
    MvEntry {
        label: "Vicki - Cropped Tank & Boots",
        pack: 2,
        strip_slots: FULL_NAKED_STRIP,
        topless: false,
        pieces: &[
            (0x0505_c0fb, SLOT_TANKTOPS),
            (0x25a8_2663, SLOT_SHORTS),
            (0x112b_02cc, SLOT_BOOTS),
            (0xf55c_61e5, SLOT_NECKLACES),
            (0x11d8_b4d8, SLOT_BRACELETS),
            (0x0f7c_9d2b, SLOT_RINGS),
        ],
    },
    MvEntry {
        label: "Vicki - Casual Tank & Sneakers",
        pack: 2,
        strip_slots: FULL_NAKED_STRIP,
        topless: false,
        pieces: &[
            (0x3757_7d7d, SLOT_TANKTOPS),
            (0xcd98_5a30, SLOT_SHORTS),
            (0xd014_5b07, SLOT_SHOES),
            (0xa617_fc3f, SLOT_NECKLACES),
            (0x25f7_f467, SLOT_BRACELETS),
        ],
    },
    MvEntry {
        label: "Vicki - Jeans & Bandana",
        pack: 2,
        strip_slots: FULL_NAKED_STRIP,
        topless: false,
        pieces: &[
            (0x532c_d958, SLOT_TANKTOPS),
            (0x42df_9030, SLOT_PANTS),
            (0x2bef_8f94, SLOT_SHOES),
            (0x9529_1f3d, SLOT_BANDANAS),
            (0xa617_fc3f, SLOT_NECKLACES),
            (0x25f7_f467, SLOT_BRACELETS),
        ],
    },
    MvEntry {
        label: "Vicki - Aviators & Logger Boots",
        pack: 2,
        strip_slots: FULL_NAKED_STRIP,
        topless: false,
        pieces: &[
            (0x0505_c0fb, SLOT_TANKTOPS),
            (0x25a8_2663, SLOT_SHORTS),
            (0x112b_02cc, SLOT_BOOTS),
            (0x740e_5646, SLOT_SHADES),
        ],
    },
    MvEntry {
        label: "Vicki - Sports Tank & Chinos",
        pack: 2,
        strip_slots: FULL_NAKED_STRIP,
        topless: false,
        pieces: &[
            (0xeeae_616a, SLOT_TANKTOPS),
            (0x48bb_6d10, SLOT_SHORTS),
            (0x2bef_8f94, SLOT_SHOES),
            (0x7d9f_739f, SLOT_SHADES),
            (0xa617_fc3f, SLOT_NECKLACES),
            (0x25f7_f467, SLOT_BRACELETS),
        ],
    },
    MvEntry {
        label: "Vicki - Loose Tank & Boots",
        pack: 2,
        strip_slots: FULL_NAKED_STRIP,
        topless: false,
        pieces: &[
            (0x84e4_6b10, SLOT_TANKTOPS),
            (0xf92e_c956, SLOT_SHORTS),
            (0x112b_02cc, SLOT_BOOTS),
            (0xa617_fc3f, SLOT_NECKLACES),
            (0x25f7_f467, SLOT_BRACELETS),
        ],
    },
    MvEntry {
        label: "Vicki - Casual Tank & Chinos",
        pack: 2,
        strip_slots: FULL_NAKED_STRIP,
        topless: false,
        pieces: &[
            (0x7415_e5fd, SLOT_TANKTOPS),
            (0x48bb_6d10, SLOT_SHORTS),
            (0x2bef_8f94, SLOT_SHOES),
            (0xa617_fc3f, SLOT_NECKLACES),
            (0x25f7_f467, SLOT_BRACELETS),
        ],
    },
    MvEntry {
        label: "Vicki - Bandana & Jean Shorts",
        pack: 2,
        strip_slots: FULL_NAKED_STRIP,
        topless: false,
        pieces: &[
            (0xf851_c44b, SLOT_TANKTOPS),
            (0xf92e_c956, SLOT_SHORTS),
            (0x2bef_8f94, SLOT_SHOES),
            (0x9529_1f3d, SLOT_BANDANAS),
            (0xa617_fc3f, SLOT_NECKLACES),
            (0x25f7_f467, SLOT_BRACELETS),
        ],
    },
];

// =================================================================================================
// Live Atomic Mandy & Vicki Wardrobe Runtime (Verbatim bbc-mods)
// =================================================================================================

#[derive(Clone)]
struct PendingMv {
    idx: usize,
    commit: bool,
    run_after_ms: u64,
    retries: u8,
    pack_asked: bool,
}

#[derive(Default)]
struct MvRuntime {
    preview_dirty: bool,
    pre_preview_worn: Vec<WornPiece>,
    committed_idx: Option<usize>,
    pending: Option<PendingMv>,
    restore_pending: Option<(u64, u8)>,
    post_exit_checks: VecDeque<(u64, usize)>,
}

static LUCIA_PEDS: Mutex<Vec<(usize, u64)>> = Mutex::new(Vec::new());
static RT: Mutex<MvRuntime> = Mutex::new(MvRuntime {
    preview_dirty: false,
    pre_preview_worn: Vec::new(),
    committed_idx: None,
    pending: None,
    restore_pending: None,
    post_exit_checks: VecDeque::new(),
});
static HAS_WORK: AtomicBool = AtomicBool::new(false);
static LAST_PACK_PRELOAD_MS: AtomicU64 = AtomicU64::new(0);

pub fn note_lucia_ped(ped: usize) {
    if !is_valid_ptr(ped) {
        return;
    }
    let now = rva::now_ms();
    let mut list = LUCIA_PEDS.lock();
    list.retain(|&(_, t)| now.saturating_sub(t) < 60_000);
    if let Some(e) = list.iter_mut().find(|(p, _)| *p == ped) {
        e.1 = now;
    } else if list.len() < 16 {
        list.push((ped, now));
    }
}

pub fn on_wrong_body_outfit_replaced(_ped: usize, _rejected: &[(u32, u32)]) {}

pub fn on_session_start() {
    let mut rt = RT.lock();
    rt.preview_dirty = false;
    rt.pre_preview_worn.clear();
    rt.committed_idx = None;
    rt.pending = None;
    rt.restore_pending = None;
    rt.post_exit_checks.clear();
    HAS_WORK.store(false, Ordering::Release);
}

pub fn on_character_swapped() {
    let mut rt = RT.lock();
    rt.preview_dirty = false;
    rt.pre_preview_worn.clear();
    rt.committed_idx = None;
    rt.pending = None;
    rt.restore_pending = None;
    rt.post_exit_checks.clear();
    HAS_WORK.store(false, Ordering::Release);
}

pub fn preload_packs_for_wardrobe(now_ms: u64) {
    let prev = LAST_PACK_PRELOAD_MS.load(Ordering::Acquire);
    if now_ms.saturating_sub(prev) < 15_000 {
        return;
    }
    LAST_PACK_PRELOAD_MS.store(now_ms, Ordering::Release);
    crate::char_swap::load_wardrobe_pack(1);
    crate::char_swap::load_wardrobe_pack(2);
    crate::char_swap::load_wardrobe_pack(3);
}

pub fn on_mv_focus(idx: usize, now_ms: u64) {
    if idx >= MV_CATALOG.len() {
        return;
    }
    preload_packs_for_wardrobe(now_ms);
    let mut rt = RT.lock();
    if !rt.preview_dirty {
        if let Some(pp) = rva::local_player_ped() {
            rt.pre_preview_worn = wardrobe_naked::worn(pp)
                .into_iter()
                .filter(|p| FULL_NAKED_STRIP.contains(&p.slot))
                .collect();
        }
        rt.preview_dirty = true;
    }
    rt.restore_pending = None;
    rt.pending = Some(PendingMv {
        idx,
        commit: false,
        run_after_ms: now_ms,
        retries: 0,
        pack_asked: false,
    });
    HAS_WORK.store(true, Ordering::Release);
}

pub fn on_mv_select(idx: usize, now_ms: u64) {
    if idx >= MV_CATALOG.len() {
        return;
    }
    preload_packs_for_wardrobe(now_ms);
    wardrobe_naked::on_other_clothing_selected();
    let mut rt = RT.lock();
    rt.preview_dirty = false;
    rt.pre_preview_worn.clear();
    rt.committed_idx = Some(idx);
    rt.restore_pending = None;
    rt.pending = Some(PendingMv {
        idx,
        commit: true,
        run_after_ms: now_ms,
        retries: 0,
        pack_asked: false,
    });
    HAS_WORK.store(true, Ordering::Release);
}

pub fn on_mv_leave_tab(now_ms: u64) {
    let mut rt = RT.lock();
    rt.pending = None;
    if rt.preview_dirty {
        rt.preview_dirty = false;
        if !rt.pre_preview_worn.is_empty() {
            rt.restore_pending = Some((now_ms.saturating_add(40), 0));
            HAS_WORK.store(true, Ordering::Release);
        }
    }
}

pub fn on_wardrobe_exit(now_ms: u64) {
    let mut rt = RT.lock();
    rt.pending = None;
    if rt.preview_dirty {
        rt.preview_dirty = false;
        if !rt.pre_preview_worn.is_empty() {
            rt.restore_pending = Some((now_ms.saturating_add(80), 0));
            HAS_WORK.store(true, Ordering::Release);
        }
    } else if let Some(idx) = rt.committed_idx.take() {
        rt.post_exit_checks.clear();
        rt.post_exit_checks.push_back((now_ms.saturating_add(250), idx));
        rt.post_exit_checks.push_back((now_ms.saturating_add(800), idx));
        HAS_WORK.store(true, Ordering::Release);
    }
}

fn collect_female_targets() -> Vec<(usize, CharacterSlot)> {
    let mut out = wardrobe_naked::target_peds_for_player();
    let now = rva::now_ms();
    let saved = LUCIA_PEDS.lock().clone();
    for (ped, t) in saved {
        if now.saturating_sub(t) < 20_000
            && is_valid_ptr(ped)
            && !out.iter().any(|&(p, _)| p == ped)
        {
            if let Some(slot) = rva::identify_ped(ped) {
                if !slot.is_male() {
                    out.push((ped, slot));
                }
            }
        }
    }
    out
}

fn build_mv_steps(ped: usize, slot: CharacterSlot, entry: &MvEntry) -> (Vec<Step>, bool) {
    let cur = wardrobe_naked::worn(ped);
    let mut steps = Vec::new();
    let mut missing_pack = false;

    for &(item, _) in entry.pieces {
        if !wardrobe_naked::item_def_exists(item) {
            missing_pack = true;
        }
    }
    if missing_pack {
        return (steps, true);
    }

    for p in &cur {
        if entry.strip_slots.contains(&p.slot)
            && !entry.pieces.iter().any(|&(item, _)| item == p.item)
        {
            steps.push(Step {
                item: p.item,
                variant: p.variant,
                add: false,
            });
        }
    }
    for &(item, _) in entry.pieces {
        if !cur.iter().any(|p| p.item == item) {
            steps.push(Step {
                item,
                variant: BASE_VARIANT,
                add: true,
            });
        }
    }
    if entry.topless {
        let has_nip = cur.iter().any(|p| p.slot == SLOT_BODYNIPPLES);
        if !has_nip {
            let nip = match slot {
                CharacterSlot::Mandy if wardrobe_naked::item_def_exists(MANDY_NIPPLES) => MANDY_NIPPLES,
                CharacterSlot::Vicki if wardrobe_naked::item_def_exists(VICKI_NIPPLES) => VICKI_NIPPLES,
                _ => LUCIA_NIPPLES,
            };
            if wardrobe_naked::item_def_exists(nip) {
                steps.push(Step {
                    item: nip,
                    variant: BASE_VARIANT,
                    add: true,
                });
            }
            if slot == CharacterSlot::Vicki && wardrobe_naked::item_def_exists(VICKI_AREOLAS) {
                if !cur.iter().any(|p| p.slot == SLOT_AREOLAS) {
                    steps.push(Step {
                        item: VICKI_AREOLAS,
                        variant: BASE_VARIANT,
                        add: true,
                    });
                }
            }
            if slot == CharacterSlot::Vicki && wardrobe_naked::item_def_exists(VICKI_STAGE_SKIN) {
                if !cur.iter().any(|p| p.item == VICKI_STAGE_SKIN) {
                    steps.push(Step {
                        item: VICKI_STAGE_SKIN,
                        variant: BASE_VARIANT,
                        add: true,
                    });
                }
            }
        }
    }

    (steps, false)
}

/// Script-thread tick (`rage::scrThread::UpdateAll`).
pub fn tick(now_ms: u64) {
    if !HAS_WORK.load(Ordering::Acquire) {
        return;
    }
    let b = base();
    if b == 0
        || crate::wardrobe_native::current_script_ctx() == 0
        || !crate::wardrobe_native::have_natives_unlock()
    {
        return;
    }

    let (pending, restore, post_check) = {
        let mut rt = RT.lock();
        let pend = match &rt.pending {
            Some(p) if now_ms >= p.run_after_ms => rt.pending.take(),
            _ => None,
        };
        let rest = match rt.restore_pending {
            Some((at, retries)) if now_ms >= at => {
                rt.restore_pending = None;
                Some((retries, rt.pre_preview_worn.clone()))
            }
            _ => None,
        };
        let post = match rt.post_exit_checks.front().copied() {
            Some((at, idx)) if now_ms >= at => {
                rt.post_exit_checks.pop_front();
                Some(idx)
            }
            _ => None,
        };
        if rt.pending.is_none() && rt.restore_pending.is_none() && rt.post_exit_checks.is_empty() {
            HAS_WORK.store(false, Ordering::Release);
        }
        (pend, rest, post)
    };

    if pending.is_none() && restore.is_none() && post_check.is_none() {
        return;
    }

    unsafe {
        let lock: extern "system" fn(usize) = core::mem::transmute(b + rva::RVA_LOCK);
        let unlock: extern "system" fn(usize) = core::mem::transmute(b + rva::RVA_UNLOCK);
        lock(b + rva::RVA_NATIVES_LOCK);

        if let Some(mut p) = pending {
            if let Some(entry) = MV_CATALOG.get(p.idx) {
                let targets = collect_female_targets();
                let mut busy = false;
                let mut missing = false;
                for (ped, slot) in targets {
                    if slot.is_male() {
                        continue;
                    }
                    let (steps, need_pack) = build_mv_steps(ped, slot, entry);
                    if need_pack {
                        missing = true;
                        if !p.pack_asked {
                            crate::char_swap::load_wardrobe_pack(entry.pack);
                            p.pack_asked = true;
                        }
                        continue;
                    }
                    if !steps.is_empty() {
                        if let Err(3) = wardrobe_naked::put_pieces_atomic(ped, &steps) {
                            busy = true;
                        }
                    }
                }
                if (busy || missing) && p.retries < 20 {
                    p.retries += 1;
                    p.run_after_ms = now_ms.saturating_add(if missing { 200 } else { 75 });
                    let mut rt = RT.lock();
                    if rt.pending.is_none() {
                        rt.pending = Some(p);
                        HAS_WORK.store(true, Ordering::Release);
                    }
                }
            }
        }

        if let Some((retries, snap)) = restore {
            let targets = collect_female_targets();
            let mut busy = false;
            for (ped, slot) in targets {
                if slot.is_male() {
                    continue;
                }
                let cur = wardrobe_naked::worn(ped);
                let mut steps = Vec::new();
                for p in &cur {
                    if FULL_NAKED_STRIP.contains(&p.slot)
                        && !snap.iter().any(|s| s.item == p.item && s.slot == p.slot)
                    {
                        steps.push(Step {
                            item: p.item,
                            variant: p.variant,
                            add: false,
                        });
                    }
                }
                for p in &snap {
                    if !cur.iter().any(|c| c.item == p.item && c.slot == p.slot)
                        && wardrobe_naked::item_def_exists(p.item)
                    {
                        steps.push(Step {
                            item: p.item,
                            variant: if p.variant != 0 { p.variant } else { BASE_VARIANT },
                            add: true,
                        });
                    }
                }
                if !steps.is_empty() {
                    if let Err(3) = wardrobe_naked::put_pieces_atomic(ped, &steps) {
                        busy = true;
                    }
                }
            }
            if busy && retries < 12 {
                let mut rt = RT.lock();
                if rt.restore_pending.is_none() {
                    rt.restore_pending = Some((now_ms.saturating_add(80), retries + 1));
                    HAS_WORK.store(true, Ordering::Release);
                }
            } else {
                RT.lock().pre_preview_worn.clear();
            }
        }

        if let Some(idx) = post_check {
            if let Some(entry) = MV_CATALOG.get(idx) {
                for (ped, slot) in collect_female_targets() {
                    if slot.is_male() {
                        continue;
                    }
                    let (steps, missing) = build_mv_steps(ped, slot, entry);
                    if !missing && !steps.is_empty() {
                        let _ = wardrobe_naked::put_pieces_atomic(ped, &steps);
                    }
                }
            }
        }

        unlock(b + rva::RVA_NATIVES_LOCK);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_matches_upstream_33_entries_with_valid_packs() {
        assert_eq!(MV_CATALOG.len(), 33);
        for e in MV_CATALOG {
            assert!(!e.label.is_empty());
            assert!(!e.pieces.is_empty());
            assert!((1..=3).contains(&e.pack));
        }
    }
}
