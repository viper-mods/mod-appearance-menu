//! Native GTA VI (1.0.2.1) Safehouse Wardrobe Integration (`CAT_WARDROBE = 0xD1F7_F979`,
//! `NODE_WARDROBE = 0x8B4A_FEEF`, `CHAN_SHOP_MENU = 0x4CE0_2008`).
//!
//! Injects a native `"Appearance Menu"` tab (`0xA99E_3000`, completely disjoint from `bbc-mods`'s
//! `0xBEBE_xxxx` namespace) with **browsable category submenus** directly into Jason & Lucia's
//! safehouse wardrobe:
//!
//! `NODE_WARDROBE` -> `"Appearance Menu"` (`0xA99E_3000`) -> Categories (`0xA99E_3010..`) ->
//! individual browsable pieces, presets, favorites, NPC outfits, and tools (`0xA99E_3100..`).
//!
//! Hovering an item inside any submenu previews it LIVE on both `player_ped` and the onscreen
//! Safehouse Wardrobe preview/clone ped; pressing Select equips/commits it (or cycles color/style
//! variants on an already-worn multi-variant piece), and pressing Back returns cleanly to the
//! category list while restoring any uncommitted hover preview.
//!
//! Safety & True Coexistence (`bbc-mods` v0.7.27/v0.7.28 / `undress-wardrobe` / `vi_body` /
//! `Extended Shops`):
//! - Uses cross-DLL `E9 rel32` / `FF 25 abs64` hook chaining (`detour_or_chain`, zero Windows
//!   imports via `viper_rt::win32::api()`) on all 3 sites (`RVA_TEXT_LOOKUP`, `RVA_UI_PUSH_EVENT`,
//!   `RVA_CAT_SUBCATS`), so `"Appearance Menu"` coexists side-by-side with `bbc-mods`'s
//!   `"Body Studio"`, `"Mandy and Vicki"`, and `"Naked"` options with zero double-hook corruption.
//! - Splices ONLY `TXT_TAB_AM` (`0xA99E_3000`) into/out of `NODE_WARDROBE.kids` (never truncating
//!   tabs added by external mods) and re-syncs the live `AM_TAB_IDX` & `TOTAL_TABS` after chaining
//!   to `orig_cat_subcats(...)` so RB/LB tab wraparound works across all tabs.
//! - Never executes outfit/streaming natives inside UI hooks: `hook_ui_push_event` and
//!   `hook_cat_subcats` only post lock-free atomic commands drained on VIper's script thread.

use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};

use viper::appearance::Item;

/// Disjoint hash namespace (`0xA99E_3000..=0xA99E_37FF`) — never collides with `bbc-mods` (`0xBEBE_xxxx`).
pub const TXT_NAMESPACE_MASK: u32 = 0xFFFF_F800;
pub const TXT_TAB_AM: u32 = 0xA99E_3000;
pub const TXT_TAB_BS: u32 = 0xA99E_3001;
pub const TXT_TAB_MV: u32 = 0xA99E_3002;
pub const TXT_OUTFIT_NAKED: u32 = 0xA99E_3003;
pub const TXT_OUTFIT_NAKED_EQ: u32 = 0xA99E_3004;
pub const TXT_CAT_BASE: u32 = 0xA99E_3010;
/// Ping-pong label hash banks for 1:1 `VICBBE` live-redrawing `Body Studio` slider rows (`0..56`).
pub const TXT_BS_ROW_A: u32 = 0xA99E_3040;
pub const TXT_BS_ROW_B: u32 = 0xA99E_3080;
pub const TXT_LEAF_BASE: u32 = 0xA99E_3100;

/// Case-kept `joaat("shop_controller_menu")`: the live UI data root for Wardrobes and clothing shops.
pub(crate) const SHOP_ROOT: u32 = 0x37A2_5411;

pub const MAX_CATS: usize = 16;
/// Categories `0..14` live inside the `"Appearance Menu"` 2-level tab.
pub const MAX_AM_CATS: usize = 14;
/// Dedicated flat 1-level top-level `"Body Studio"` tab slot (`TXT_TAB_BS`).
pub const CAT_IDX_BS: usize = 14;
/// Dedicated flat 1-level top-level `"Mandy and Vicki"` tab slot (`TXT_TAB_MV`).
pub const CAT_IDX_MV: usize = 15;
/// Safe ceiling for direct leaf rows in top-level `Body Studio` / `Mandy and Vicki` tabs
/// (stays strictly under GTA VI's 64-row UI tab pool limit and fits `0x3040..0x3078` / `0x3080..0x30B8`).
pub const MAX_FLAT_TAB_LEAVES: usize = 56;
pub const MAX_LEAVES_PER_CAT: usize = 96;
const LABEL_SLOTS: usize = 0x700; // covers 0x000..=0x6FF (1 tab + 16 cats + 16*96=1536 leaves <= 0x800)
const LABEL_CAP: usize = 96;

/// Native `CatalogNode` (`0x38` bytes), verified against GTA VI 1.0.2.1 `0x143e9b500`.
#[repr(C)]
pub struct CatalogNode {
    pub hash: u32,
    pub meta: [u8; 13],
    pub _pad0: [u8; 7],
    pub kids: *mut *mut CatalogNode,
    pub num_kids: u16,
    pub cap_kids: u16,
    pub _pad1: u32,
    pub items: *mut u8,
    pub num_items: u16,
    pub cap_items: u16,
    pub _pad2: u32,
}

const _: () = assert!(core::mem::size_of::<CatalogNode>() == 0x38);
const _: () = assert!(((TXT_CAT_BASE + MAX_CATS as u32) & 0x7FF) <= (TXT_BS_ROW_A & 0x7FF));
const _: () = assert!(TXT_BS_ROW_A + MAX_FLAT_TAB_LEAVES as u32 <= TXT_BS_ROW_B);
const _: () = assert!(TXT_BS_ROW_B + MAX_FLAT_TAB_LEAVES as u32 <= TXT_LEAF_BASE);
const _: () =
    assert!(((TXT_LEAF_BASE & 0x7FF) as usize) + MAX_CATS * MAX_LEAVES_PER_CAT <= LABEL_SLOTS);
const _: () = assert!(LABEL_SLOTS <= 0x800);

/// Returns the custom `CTheText` / `CatalogNode` hash for category `cat_idx`.
#[inline]
pub const fn cat_hash(cat_idx: usize) -> u32 {
    TXT_CAT_BASE + cat_idx as u32
}

/// Decodes a category `CatalogNode` hash back to its `0..MAX_CATS` index.
#[inline]
pub const fn decode_cat_hash(hash: u32) -> Option<usize> {
    if hash >= TXT_CAT_BASE && hash < TXT_CAT_BASE + MAX_CATS as u32 {
        Some((hash - TXT_CAT_BASE) as usize)
    } else {
        None
    }
}

/// Returns the custom `CTheText` / `CatalogNode` hash for `(cat_idx, item_idx)`.
#[inline]
pub const fn leaf_hash(cat_idx: usize, item_idx: usize) -> u32 {
    TXT_LEAF_BASE + (cat_idx * MAX_LEAVES_PER_CAT + item_idx) as u32
}

/// Returns the current ping-pong label hash for `Body Studio` row `idx` (`parity`: false=A, true=B).
#[inline]
pub const fn bs_row_hash(idx: usize, parity: bool) -> u32 {
    if parity {
        TXT_BS_ROW_B + idx as u32
    } else {
        TXT_BS_ROW_A + idx as u32
    }
}

/// Decodes a `Body Studio` ping-pong row hash back to `0..MAX_FLAT_TAB_LEAVES`.
#[inline]
pub const fn decode_bs_row_hash(hash: u32) -> Option<usize> {
    if hash >= TXT_BS_ROW_A && hash < TXT_BS_ROW_A + MAX_FLAT_TAB_LEAVES as u32 {
        Some((hash - TXT_BS_ROW_A) as usize)
    } else if hash >= TXT_BS_ROW_B && hash < TXT_BS_ROW_B + MAX_FLAT_TAB_LEAVES as u32 {
        Some((hash - TXT_BS_ROW_B) as usize)
    } else {
        None
    }
}

/// Exact 1:1 `VICBBE` 8-segment ASCII slider bar (`[--------]` to `[========]`).
pub fn slider_bar(val: f32, lo: f32, hi: f32) -> &'static str {
    const BARS: [&str; 9] = [
        "[--------]",
        "[=-------]",
        "[==------]",
        "[===-----]",
        "[====----]",
        "[=====---]",
        "[======--]",
        "[=======-]",
        "[========]",
    ];
    let span = (hi - lo).max(0.001);
    let t = ((val - lo) / span).clamp(0.0, 1.0);
    let filled = (t * 8.0 + 0.5) as usize;
    BARS[filled.min(8)]
}

/// Decodes a leaf `CatalogNode` / `CTheText` hash back to `(cat_idx, item_idx)`.
#[inline]
pub const fn decode_leaf_hash(hash: u32) -> Option<(usize, usize)> {
    if let Some(ri) = decode_bs_row_hash(hash) {
        return Some((CAT_IDX_BS, ri));
    }
    if hash >= TXT_LEAF_BASE {
        let off = (hash - TXT_LEAF_BASE) as usize;
        let cat = off / MAX_LEAVES_PER_CAT;
        let idx = off % MAX_LEAVES_PER_CAT;
        if cat < MAX_CATS && idx < MAX_LEAVES_PER_CAT {
            return Some((cat, idx));
        }
    }
    None
}

#[inline]
const fn pack_idx(cat: u32, idx: u32) -> u32 {
    ((cat & 0xFFFF) << 16) | (idx & 0xFFFF)
}

#[inline]
const fn unpack_idx(packed: u32) -> (usize, usize) {
    (((packed >> 16) & 0xFFFF) as usize, (packed & 0xFFFF) as usize)
}

/// One browsable category submenu shown inside the native `"Appearance Menu"` wardrobe tab.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NativeCategory {
    pub label: String,
    pub entries: Vec<NativeEntry>,
}

/// What hovering or selecting a leaf entry inside a native `"Appearance Menu"` submenu does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NativeEntry {
    /// Equip a browsable catalog piece (hover previews live on the Wardrobe clone ped; Select
    /// commits it, or cycles its next color/style variant if already wearing that piece).
    Piece {
        label: String,
        piece_idx: usize,
        variant: u32,
    },
    /// Apply a saved file or launcher preset by path/name (hover previews live; Select commits).
    Preset {
        label: String,
        path: String,
        launcher_idx: Option<usize>,
    },
    /// Equip a single favorited clothing or non-CBBE body item (hover previews live; Select
    /// commits or cycles variants if already wearing that piece).
    FavoriteItem {
        label: String,
        item: Item,
    },
    /// Equip a curated NPC clothing set (hover previews live; Select commits).
    NpcSet {
        label: String,
        set_idx: usize,
    },
    /// Cycle the color/style variant of a specific currently worn clothing piece (Select only).
    CyclePieceVariant {
        label: String,
        hash: u32,
    },
    /// Strip all worn MetaPed `bodyshape*` morph pieces so external CBBE / `vi_body` presets
    /// never flash or fight old Appearance Menu body-shape morphs saved on the ped (Select only).
    ClearBodyShapeMorphs {
        label: String,
    },
    /// Shave / remove body & genital hair and persist `Removed` in `body_hair.txt` (Select only).
    ShaveBodyHair {
        label: String,
    },
    /// Restore the character's original outfit from before Appearance Menu edits (Select only).
    RestoreOriginal {
        label: String,
    },
    /// Native `Mat34V` ped height multiplier (`50..=200` = `0.50x..=2.00x`, `100` = Restore to Vanilla).
    /// Hover previews live on both `player_ped` and the Safehouse Wardrobe mirror ped; Select commits.
    HeightScale {
        label: String,
        scale_x100: u16,
    },
    /// Independent Head Size Scale (`25..=300` = `25%..=300%`, `100` = Restore to Vanilla).
    /// Hover previews live on both `player_ped` and the Safehouse Wardrobe mirror ped; Select commits.
    HeadScale {
        label: String,
        scale_x100: u16,
    },
    /// Bone-based Face Sculptor starter preset (`0` = Restore Face to Vanilla, `1..` = curated styles).
    /// Hover previews live on both `player_ped` and the Safehouse Wardrobe mirror ped; Select commits.
    FacePreset {
        label: String,
        preset_idx: usize,
    },
    /// Breast Jiggle Physics multiplier (`0..=250` = `0%..=250%`, `100` = Vanilla).
    /// Hover previews live on both `player_ped` and the Safehouse Wardrobe mirror ped; Select commits.
    BreastJiggle {
        label: String,
        scale_x100: u16,
    },
    /// Toggles `Reset scale during intimacy` (`yield_scale_in_intimacy`) live (Select only).
    ToggleYieldIntimacy {
        label: String,
    },
    /// Removes a specific currently worn clothing/accessory piece cleanly on Select (Select only).
    RemovePiece {
        label: String,
        hash: u32,
    },
    /// Strips all worn non-body clothing pieces cleanly on Select (Select only).
    StripAllClothing {
        label: String,
    },
    /// Built-in CBBE/HIMBO Body Studio starter preset (hover previews live; Select commits).
    BodyPreset {
        label: String,
        preset_idx: usize,
    },
    /// Standalone user VICBBE `.json` / BodySlide `.xml` preset (hover previews live; Select commits).
    VicbbePreset {
        label: String,
        idx: usize,
    },
    /// Native GTA VI `0x31266ed5` Skin Normal / Abs Tier (`Auto / Smooth / Athletic / Six-Pack Abs / Heavy`).
    NormalTier {
        label: String,
        tier: crate::sliders::NormalTier,
    },
    /// Swaps active female protagonist appearance between Lucia (`0`), Mandy (`1`), and Vicki (`2`).
    CharacterSwap {
        label: String,
        target: u8,
    },
    /// Equips clean Naked outfit with post-exit keep-naked verification (preserving saved body/genital hair).
    NakedOutfit {
        label: String,
    },
    /// Curated Mandy & Vicki mix-and-match outfit or piece (`0..33`, hover previews live; Select commits).
    MandyVicki {
        label: String,
        idx: usize,
    },
    /// 1:1 `VICBBE` Body Studio Preset Cycle row (Left/Right cycles installed gender-matched presets live).
    BodyPresetCycle {
        label: String,
    },
    /// 1:1 `VICBBE` Body Studio single-row horizontal slider (`Breasts: [====----] +0%`, Left/Right adjusts live!).
    BodySlider {
        label: String,
        channel_idx: usize,
    },
    /// 1:1 `VICBBE` Body Studio Skin Normal Tier cycle row (Left/Right cycles Auto/Smooth/Athletic/Six-Pack/Heavy).
    BodyNormalTierCycle {
        label: String,
    },
    /// 1:1 `VICBBE` Body Studio Uncapped Slider Range toggle row (Left/Right or Select toggles).
    BodyUncappedToggle {
        label: String,
    },
    /// Saves the active protagonist's current body sliders as a brand-new VICBBE `.json` preset.
    SaveNewBodyPreset {
        label: String,
    },
    /// Saves/updates the active protagonist's current body preset `.json`.
    SaveBodyPreset {
        label: String,
    },
    /// Resets the active protagonist's body sliders to Stock (0.00).
    ResetBodyStock {
        label: String,
    },
}

impl NativeEntry {
    pub fn label(&self) -> &str {
        match self {
            Self::Piece { label, .. }
            | Self::Preset { label, .. }
            | Self::FavoriteItem { label, .. }
            | Self::NpcSet { label, .. }
            | Self::CyclePieceVariant { label, .. }
            | Self::ClearBodyShapeMorphs { label }
            | Self::ShaveBodyHair { label }
            | Self::RestoreOriginal { label }
            | Self::HeightScale { label, .. }
            | Self::HeadScale { label, .. }
            | Self::FacePreset { label, .. }
            | Self::BreastJiggle { label, .. }
            | Self::ToggleYieldIntimacy { label }
            | Self::RemovePiece { label, .. }
            | Self::StripAllClothing { label }
            | Self::BodyPreset { label, .. }
            | Self::VicbbePreset { label, .. }
            | Self::NormalTier { label, .. }
            | Self::CharacterSwap { label, .. }
            | Self::NakedOutfit { label }
            | Self::MandyVicki { label, .. }
            | Self::BodyPresetCycle { label }
            | Self::BodySlider { label, .. }
            | Self::BodyNormalTierCycle { label }
            | Self::BodyUncappedToggle { label }
            | Self::SaveNewBodyPreset { label }
            | Self::SaveBodyPreset { label }
            | Self::ResetBodyStock { label } => label,
        }
    }

    /// Returns `true` if hovering this leaf row triggers live 3D preview on the Wardrobe clone ped
    /// (`false` for destructive/cycle/toggle tool rows that only fire on explicit Select).
    pub fn preview_on_hover(&self) -> bool {
        matches!(
            self,
            Self::Piece { .. }
                | Self::Preset { .. }
                | Self::FavoriteItem { .. }
                | Self::NpcSet { .. }
                | Self::HeightScale { .. }
                | Self::HeadScale { .. }
                | Self::FacePreset { .. }
                | Self::BreastJiggle { .. }
                | Self::BodyPreset { .. }
                | Self::VicbbePreset { .. }
                | Self::MandyVicki { .. }
        )
    }
}

/// Pending command posted by `hook_cat_subcats` / `hook_ui_push_event` and drained on the script thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PendingCommand {
    /// Player just entered the native Safehouse Wardrobe (sync categories + apply saved body/genital hair once).
    WardrobeOpened,
    /// Player just exited the native Safehouse Wardrobe (verify committed edits + saved hair stick).
    WardrobeExited,
    /// Player switched onto the `"Appearance Menu"` tab (or backed out of a leaf submenu to the AM
    /// Category list) — refreshes `Worn Pieces (Remove)` and `[Worn]` labels from the live ped outfit!
    EnteredAmTab,
    /// Hover preview of leaf `(cat, idx)` inside an open `"Appearance Menu"` category submenu.
    Preview { cat: usize, idx: usize },
    /// Explicit Select commit of leaf `(cat, idx)` inside an open `"Appearance Menu"` category submenu.
    Commit { cat: usize, idx: usize },
    /// Restore uncommitted hover preview when backing out of a submenu or switching tabs.
    RestorePreview,
    /// Player selected our native `Naked` option injected directly under GTA VI's `Outfits` tab.
    EquipNaked,
    /// Player pressed Left or Right on row `row` inside the 1:1 `Body Studio` Safehouse Wardrobe tab.
    BodyStudioStep { row: usize, right: bool, fine: bool },
    /// Player pressed Option (`X`) inside `Body Studio` to quick-save the active body preset.
    BodyStudioQuickSave,
    /// Player pressed ExtraOption (`Y`) inside `Body Studio` to reset the focused slider row.
    BodyStudioResetRow { row: usize },
}

/// Classification of the live bytes at a hook target before installing or chaining a detour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryKind {
    /// Pristine stock GTA VI 1.0.2.1 prologue bytes.
    Fresh,
    /// Already hooked with a 5-byte `0xE9 <rel32>` jump (e.g. `bbc-mods`, `vi_body`, MinHook).
    ChainedE9(usize),
    /// Already hooked with a 14-byte `FF 25 00 00 00 00 <abs64>` jump.
    ChainedFf25(usize),
    /// Unknown or incompatible prologue bytes (refuse safely without patching).
    Mismatch,
}

const JMP_FF25_PREFIX: [u8; 6] = [0xFF, 0x25, 0x00, 0x00, 0x00, 0x00];

/// Classifies `cur` (live bytes read at `target`) against `expected` (stock PIC prologue).
pub fn classify_entry_bytes(cur: &[u8], expected: &[u8], target: usize) -> EntryKind {
    if cur.len() < expected.len() || expected.len() < 5 {
        return EntryKind::Mismatch;
    }
    if &cur[..expected.len()] == expected {
        return EntryKind::Fresh;
    }
    if cur[0] == 0xE9 {
        let rel = i32::from_le_bytes([cur[1], cur[2], cur[3], cur[4]]);
        let dest = target.wrapping_add(5).wrapping_add_signed(rel as isize);
        if (0x1_0000..=0x7FFF_FFFF_FFFF).contains(&dest) {
            return EntryKind::ChainedE9(dest);
        }
        return EntryKind::Mismatch;
    }
    if cur.len() >= 14 && cur[0..6] == JMP_FF25_PREFIX {
        let dest = u64::from_le_bytes([
            cur[6], cur[7], cur[8], cur[9], cur[10], cur[11], cur[12], cur[13],
        ]) as usize;
        if (0x1_0000..=0x7FFF_FFFF_FFFF).contains(&dest) {
            return EntryKind::ChainedFf25(dest);
        }
        return EntryKind::Mismatch;
    }
    EntryKind::Mismatch
}

/// Encodes a 5-byte `jmp rel32` (`0xE9`) from `from` to `to`, or `None` if out of `±2 GiB` range.
pub fn encode_e9(from: usize, to: usize) -> Option<[u8; 5]> {
    let next = from.checked_add(5)?;
    let disp = i32::try_from(to as i128 - next as i128).ok()?;
    let mut out = [0xE9u8; 5];
    out[1..5].copy_from_slice(&disp.to_le_bytes());
    Some(out)
}

/// Encodes a 14-byte `jmp qword ptr [rip + 0]` (`FF 25 00 00 00 00 <abs64>`) to `to`.
pub fn encode_ff25(to: usize) -> [u8; 14] {
    let mut out = [0u8; 14];
    out[0..6].copy_from_slice(&JMP_FF25_PREFIX);
    out[6..14].copy_from_slice(&(to as u64).to_le_bytes());
    out
}

static ENABLED: AtomicBool = AtomicBool::new(true);
static INSTALLED: AtomicBool = AtomicBool::new(false);
static CHAINED: AtomicBool = AtomicBool::new(false);
static EXTERNAL_MOD: AtomicBool = AtomicBool::new(false);

static CAT_COUNT: AtomicU32 = AtomicU32::new(0);
static CAT_LEAF_COUNTS: [AtomicU32; MAX_CATS] = [const { AtomicU32::new(0) }; MAX_CATS];
static CAT_NODE_PTRS: [AtomicUsize; MAX_CATS] = [const { AtomicUsize::new(0) }; MAX_CATS];

// Disjoint non-clobbering command channels so a trailing `EV_ITEM_FOCUSED` preview or `Back`
// restore can NEVER overwrite and drop an explicit `Commit`!
static WARDROBE_OPENED_PENDING: AtomicBool = AtomicBool::new(false);
static WARDROBE_EXITED_PENDING: AtomicBool = AtomicBool::new(false);
static AM_TAB_ENTERED_PENDING: AtomicBool = AtomicBool::new(false);
static NAKED_PENDING: AtomicBool = AtomicBool::new(false);
static LAST_OPEN_MS: AtomicU64 = AtomicU64::new(0);

static SHOW_BS_TAB: AtomicBool = AtomicBool::new(false);
static SHOW_MV_TAB: AtomicBool = AtomicBool::new(false);
static SHOW_NAKED_OUTFIT: AtomicBool = AtomicBool::new(false);

static BS_TAB_IDX: AtomicU32 = AtomicU32::new(u32::MAX);
static MV_TAB_IDX: AtomicU32 = AtomicU32::new(u32::MAX);
static OUTFITS_TAB_IDX: AtomicU32 = AtomicU32::new(0);
static NAKED_OUTFIT_IDX: AtomicU32 = AtomicU32::new(u32::MAX);
static OUTFITS_FOCUSED_IDX: AtomicU32 = AtomicU32::new(0);

static BS_TAB_NODE_PTR: AtomicUsize = AtomicUsize::new(0);
static MV_TAB_NODE_PTR: AtomicUsize = AtomicUsize::new(0);
static OUTFITS_NODE_PTR: AtomicUsize = AtomicUsize::new(0);
static NAKED_NODE_PTR: AtomicUsize = AtomicUsize::new(0);
static BS_STEP_PENDING: AtomicU32 = AtomicU32::new(0);
static BS_QUICK_SAVE_PENDING: AtomicBool = AtomicBool::new(false);
static BS_RESET_ROW_PENDING: AtomicU32 = AtomicU32::new(u32::MAX);
static BS_LR_PREV: core::sync::atomic::AtomicU8 = core::sync::atomic::AtomicU8::new(0);
static BS_LR_HOLD_MS: AtomicU64 = AtomicU64::new(0);
static BS_LR_LAST_STEP_MS: AtomicU64 = AtomicU64::new(0);
static BS_ROW_HASH: [AtomicU32; MAX_FLAT_TAB_LEAVES] =
    [const { AtomicU32::new(0) }; MAX_FLAT_TAB_LEAVES];
static BS_ROW_DIRTY: [AtomicBool; MAX_FLAT_TAB_LEAVES] =
    [const { AtomicBool::new(false) }; MAX_FLAT_TAB_LEAVES];
/// Safe borrowed `ItemRef` pool ceiling per synthetic leaf (matches `bbc-mods/wardrobe.rs:1730`).
/// Combined with `INJECT_APPEARANCE_MENU_TAB = false` (injecting ONLY `Body Studio` + `Mandy and Vicki`
/// + `Outfits -> Naked` = <= 76 active leaves), total synthetic `ItemRef`s is <= 4,864 — 66x below
/// `beta.39`'s 320,628 overflow and 10x below GTA VI's `+0x690555 <- +0x51a437c` SHOP_MENU cap!
pub const MAX_POOL: usize = 64;
/// Per-vanilla-tab sampling budget when filling the fallback pool (distributes owned starter items
/// evenly across Tops, Bottoms, Footwear, Accessories, and Outfits for BOTH Lucia and Jason).
pub const PER_TAB_BUDGET: usize = 12;
/// Exact 1:1 `VICBBE` + `bbc-mods` Wardrobe layout: ONLY inject `Body Studio`, `Mandy and Vicki`,
/// and `Outfits -> Naked` into Safehouse Wardrobe (never the 848-entry `Appearance Menu` tab, which
/// overflowed GTA VI's `SHOP_MENU` node & `ItemRef` pool at `+0x690555` / `rbx = 0x2038`!).
pub const INJECT_APPEARANCE_MENU_TAB: bool = false;
/// Hard ceiling on total synthetic leaf nodes injected into any single Wardrobe catalog (`48 + 48 + 1`).
pub const MAX_SYNTHETIC_LEAVES_PER_CATALOG: usize = MAX_FLAT_TAB_LEAVES * 2 + 1;
/// Hard ceiling on total synthetic `ItemRef`s across all injected leaves in any single catalog.
pub const MAX_SYNTHETIC_ITEM_REFS_PER_CATALOG: usize = MAX_SYNTHETIC_LEAVES_PER_CATALOG * MAX_POOL;

static BS_LEAF_NODE_PTRS: [[AtomicUsize; MAX_FLAT_TAB_LEAVES]; 2] =
    [const { [const { AtomicUsize::new(0) }; MAX_FLAT_TAB_LEAVES] }; 2];
static MV_LEAF_NODE_PTRS: [[AtomicUsize; MAX_FLAT_TAB_LEAVES]; 2] =
    [const { [const { AtomicUsize::new(0) }; MAX_FLAT_TAB_LEAVES] }; 2];
static BS_LAST_ROW_TEXT: crate::upstream_rva::TryMutex<[[u8; LABEL_CAP]; MAX_FLAT_TAB_LEAVES]> =
    crate::upstream_rva::TryMutex::new([[0u8; LABEL_CAP]; MAX_FLAT_TAB_LEAVES]);
static NEED_SHOP_REDRAW: AtomicBool = AtomicBool::new(false);
static RESCAN_AFTER_MS: AtomicU64 = AtomicU64::new(0);
static LAST_RESCAN_MS: AtomicU64 = AtomicU64::new(0);
static LAST_VIS_COUNT: AtomicU32 = AtomicU32::new(0);
static RAW_BS_POS: AtomicU32 = AtomicU32::new(u32::MAX);
static RAW_MV_POS: AtomicU32 = AtomicU32::new(u32::MAX);
static RAW_AM_POS: AtomicU32 = AtomicU32::new(u32::MAX);
static RAW_TOTAL_TABS: AtomicU32 = AtomicU32::new(0);
static LAST_CATLIST_SIG: AtomicU64 = AtomicU64::new(u64::MAX);
static CAT_SLOT_POOL_WORN_HITS: [AtomicUsize; 2] = [const { AtomicUsize::new(0) }; 2];
static CAT_SLOT_POOL_RETRY_WORN_LEN: [AtomicUsize; 2] = [const { AtomicUsize::new(usize::MAX) }; 2];
static CAT_SLOT_LEAF_META: crate::upstream_rva::SyncMutex<[[u8; 13]; 2]> =
    crate::upstream_rva::SyncMutex::new([[0u8; 13]; 2]);

/// Exact 1:1 `VICBBE` visible tab index calculation from live `CategoryList.vis_count`.
///
/// When GTA VI hides a vanilla tab (e.g. `One Pieces` on Lucia, or Jason's 6th tab), raw
/// `wn.kids` indices are shifted by `+1` relative to the visible `CategoryList`!
/// Because our custom tabs sit at the end of `wn.kids`, `trailing = raw_total - 1 - raw_pos`
/// gives the exact number of visible tabs after `raw_pos`, so `vis_count - 1 - trailing` is
/// ALWAYS the exact visible tab bar index (eliminating all off-by-1 collisions with `Jewelry`,
/// `Body Studio`, `Mandy and Vicki`, and `Appearance Menu`!).
#[inline]
pub fn compute_visible_tab_idx(vis_count: u32, raw_pos: u32, raw_total: u32) -> u32 {
    if raw_pos == u32::MAX || raw_total == 0 || raw_pos >= raw_total {
        return u32::MAX;
    }
    let trailing = raw_total - 1 - raw_pos;
    if vis_count > trailing {
        vis_count - 1 - trailing
    } else {
        u32::MAX
    }
}

static COMMIT_PENDING: AtomicBool = AtomicBool::new(false);
static COMMIT_IDX: AtomicU32 = AtomicU32::new(0);

static RESTORE_PENDING: AtomicBool = AtomicBool::new(false);
static RESTORE_AT_MS: AtomicU64 = AtomicU64::new(0);

static PREVIEW_PENDING: AtomicBool = AtomicBool::new(false);
static PREVIEW_IDX: AtomicU32 = AtomicU32::new(0);
static PREVIEW_AT_MS: AtomicU64 = AtomicU64::new(0);

// Wardrobe UI state tracked across `hook_cat_subcats`, `hook_ui_push_event`, and `hook_text_lookup`.
static IN_WARDROBE: AtomicBool = AtomicBool::new(false);
static ON_AM_TAB: AtomicBool = AtomicBool::new(false);
static ACTIVE_CAT: AtomicU32 = AtomicU32::new(u32::MAX);
static PENDING_DRILL_CAT: AtomicU32 = AtomicU32::new(u32::MAX);
static LAST_CLOSED_CAT: AtomicU32 = AtomicU32::new(u32::MAX);
static TAB_BAR_VISIBLE: AtomicBool = AtomicBool::new(true);
static PREVIEW_DIRTY: AtomicBool = AtomicBool::new(false);
static FOCUSED_IDX: AtomicU32 = AtomicU32::new(0);
static CUR_TAB: AtomicU32 = AtomicU32::new(u32::MAX);
static AM_TAB_IDX: AtomicU32 = AtomicU32::new(u32::MAX);
static TOTAL_TABS: AtomicU32 = AtomicU32::new(0);
static WARDROBE_NODE_PTR: AtomicUsize = AtomicUsize::new(0);
static LAST_WARDROBE_CAT: AtomicU32 = AtomicU32::new(0);
static AM_TAB_NODE_PTR: AtomicUsize = AtomicUsize::new(0);
static TREE_INJECTED: AtomicBool = AtomicBool::new(false);
/// Per-catalog injection slots (`0 = Lucia 0xD1F7F979`, `1 = Jason 0x584369CB`) so querying both
/// catalogs within 2 ms NEVER re-allocates or mutates `kids` out from under `SHOP_MENU`!
static CAT_SLOT_INJECTED: [AtomicBool; 2] = [const { AtomicBool::new(false) }; 2];
static CAT_SLOT_WN: [AtomicUsize; 2] = [const { AtomicUsize::new(0) }; 2];
static CAT_SLOT_AM: [AtomicUsize; 2] = [const { AtomicUsize::new(0) }; 2];
static CAT_SLOT_BS: [AtomicUsize; 2] = [const { AtomicUsize::new(0) }; 2];
static CAT_SLOT_MV: [AtomicUsize; 2] = [const { AtomicUsize::new(0) }; 2];
static CAT_SLOT_OUTFITS: [AtomicUsize; 2] = [const { AtomicUsize::new(0) }; 2];
static CAT_SLOT_NAKED: [AtomicUsize; 2] = [const { AtomicUsize::new(0) }; 2];
static LAST_LOGGED_SYNC_SIG: AtomicU64 = AtomicU64::new(0);
static LAST_LOGGED_INJECT_SIG: AtomicU64 = AtomicU64::new(0);

// Currently worn item hashes published from `sync_native_wardrobe` so `collect_item_refs`
// prioritizes guaranteed-owned `ItemRef`s (matching `vi_body::build_pool_and_leaf_meta`) and
// GTA VI's `SHOP_MENU` NEVER hides our tabs due to unowned donor refs!
const MAX_WORN_HASHES: usize = 64;
static WORN_HASHES: [AtomicU32; MAX_WORN_HASHES] = [const { AtomicU32::new(0) }; MAX_WORN_HASHES];
static WORN_HASH_COUNT: AtomicU32 = AtomicU32::new(0);

/// Publishes the active protagonist's currently worn item hashes so synthetic Wardrobe leaves
/// borrow guaranteed-owned `ItemRef`s.
pub fn set_worn_hashes(hashes: &[u32]) {
    let n = hashes.len().min(MAX_WORN_HASHES);
    for (i, &h) in hashes.iter().take(n).enumerate() {
        WORN_HASHES[i].store(h, Ordering::Relaxed);
    }
    WORN_HASH_COUNT.store(n as u32, Ordering::Release);
}

#[inline]
fn is_worn_hash(h: u32) -> bool {
    if h == 0 {
        return false;
    }
    let n = (WORN_HASH_COUNT.load(Ordering::Acquire) as usize).min(MAX_WORN_HASHES);
    for i in 0..n {
        if WORN_HASHES[i].load(Ordering::Relaxed) == h {
            return true;
        }
    }
    false
}
static LAST_TAB_SWITCH_MS: AtomicU64 = AtomicU64::new(0);
static LAST_SELECT_MS: AtomicU64 = AtomicU64::new(0);
static LAST_ANY_SELECT_MS: AtomicU64 = AtomicU64::new(0);
static LAST_CAT_SELECT_MS: AtomicU64 = AtomicU64::new(0);
static LAST_BACK_MS: AtomicU64 = AtomicU64::new(0);
static ENTERED_CAT_AT_MS: AtomicU64 = AtomicU64::new(0);
// Scaleform live text-render ground truth (self-heals `ON_AM_TAB` / `ACTIVE_CAT` across cached
// submenus, external mod tab shifts, and save reloads).
static LAST_LEAF_RENDER_CAT: AtomicU32 = AtomicU32::new(u32::MAX);
static LAST_LEAF_RENDER_MS: AtomicU64 = AtomicU64::new(0);
static LAST_LEAF_RENDER_HASH: AtomicU32 = AtomicU32::new(0);
static LAST_CAT_RENDER_HASH: AtomicU32 = AtomicU32::new(0);
static LAST_CAT_RENDER_MS: AtomicU64 = AtomicU64::new(0);
static CAT_BURST_COUNT: AtomicU32 = AtomicU32::new(0);
static CAT_BURST_START_MS: AtomicU64 = AtomicU64::new(0);
/// Set whenever the user presses Select inside a NON-Appearance-Menu Safehouse Wardrobe tab
/// (`Outfits -> Naked`, `Mandy and Vicki`, vanilla tabs, `Body Studio`) so Appearance Menu clears
/// any earlier `native_committed` snapshot and NEVER overwrites their later external Wardrobe choice
/// when exiting the Safehouse Wardrobe!
static EXTERNAL_WARDROBE_COMMIT: AtomicBool = AtomicBool::new(false);

/// Returns `true` once if the user committed an outfit/piece in a non-AM Wardrobe tab since last check.
pub fn take_external_commit() -> bool {
    EXTERNAL_WARDROBE_COMMIT.swap(false, Ordering::AcqRel)
}

/// When `true` (Lucia's `KIND_BODY_HAIR` is persisted as `Removed`, `persist_body_hair` is On,
/// and the active player is on Lucia's model), `hook_req_add` (`0x141D8E120`) cleanly skips adding
/// `ITEM_FR1_PUBIC_HAIR` (`0x1058_A252`), preventing `bbc-mods` (`wardrobe_naked` / `undress` /
/// `intimacy`), GTA VI's Wardrobe mirror clone builder, and other mods from re-applying pubic hair
/// onto a shaved Lucia.
pub const ITEM_FR1_PUBIC_HAIR: u32 = 0x1058_A252;
static SHAVE_BLOCK_FR1_PUBIC: AtomicBool = AtomicBool::new(false);
static PLAYER_IS_LUCIA: AtomicBool = AtomicBool::new(true);
static REQ_ADD_INSTALLED: AtomicBool = AtomicBool::new(false);
static REQ_ADD_BLOCKED_COUNT: AtomicU32 = AtomicU32::new(0);

/// Enables or disables `RVA_REQ_ADD` filtering of Lucia's default pubic hair (`0x1058_A252`).
pub fn set_shave_block_fr1_pubic(block: bool) {
    SHAVE_BLOCK_FR1_PUBIC.store(block, Ordering::Release);
}

/// Returns `true` when Lucia's default pubic hair (`0x1058_A252`) is currently blocked as shaved.
#[inline]
pub(crate) fn is_shave_block_fr1_pubic() -> bool {
    SHAVE_BLOCK_FR1_PUBIC.load(Ordering::Acquire) && PLAYER_IS_LUCIA.load(Ordering::Acquire)
}

/// Tracks whether the active player is currently on Lucia's model so `hook_req_add` never filters
/// `0x1058_A252` while playing as Jason.
pub fn set_player_is_lucia(is_lucia: bool) {
    PLAYER_IS_LUCIA.store(is_lucia, Ordering::Release);
}

/// Pure helper deciding whether `req_add` should drop `piece_hash`.
#[inline]
pub fn should_block_req_add(piece_hash: u32) -> bool {
    piece_hash == ITEM_FR1_PUBIC_HAIR
        && SHAVE_BLOCK_FR1_PUBIC.load(Ordering::Acquire)
        && PLAYER_IS_LUCIA.load(Ordering::Acquire)
}

/// Clears transient Safehouse Wardrobe session/navigation state (called on save reloads, character
/// switches, and Wardrobe close) while preserving the injected `CatalogNode` tree and labels.
pub fn reset_session_state() {
    IN_WARDROBE.store(false, Ordering::Release);
    ON_AM_TAB.store(false, Ordering::Release);
    ACTIVE_CAT.store(u32::MAX, Ordering::Release);
    PENDING_DRILL_CAT.store(u32::MAX, Ordering::Release);
    LAST_CLOSED_CAT.store(u32::MAX, Ordering::Release);
    TAB_BAR_VISIBLE.store(true, Ordering::Release);
    PREVIEW_DIRTY.store(false, Ordering::Release);
    FOCUSED_IDX.store(0, Ordering::Release);
    CUR_TAB.store(u32::MAX, Ordering::Release);
    LAST_TAB_SWITCH_MS.store(0, Ordering::Release);
    LAST_SELECT_MS.store(0, Ordering::Release);
    LAST_ANY_SELECT_MS.store(0, Ordering::Release);
    LAST_CAT_SELECT_MS.store(0, Ordering::Release);
    LAST_BACK_MS.store(0, Ordering::Release);
    ENTERED_CAT_AT_MS.store(0, Ordering::Release);
    LAST_LEAF_RENDER_CAT.store(u32::MAX, Ordering::Release);
    LAST_LEAF_RENDER_MS.store(0, Ordering::Release);
    LAST_LEAF_RENDER_HASH.store(0, Ordering::Release);
    LAST_CAT_RENDER_HASH.store(0, Ordering::Release);
    LAST_CAT_RENDER_MS.store(0, Ordering::Release);
    CAT_BURST_COUNT.store(0, Ordering::Release);
    CAT_BURST_START_MS.store(0, Ordering::Release);
    EXTERNAL_WARDROBE_COMMIT.store(false, Ordering::Release);
    AM_TAB_ENTERED_PENDING.store(false, Ordering::Release);
    NAKED_PENDING.store(false, Ordering::Release);
    BS_STEP_PENDING.store(0, Ordering::Release);
    BS_QUICK_SAVE_PENDING.store(false, Ordering::Release);
    BS_RESET_ROW_PENDING.store(u32::MAX, Ordering::Release);
    BS_LR_PREV.store(0, Ordering::Release);
    NEED_SHOP_REDRAW.store(false, Ordering::Release);
    RESCAN_AFTER_MS.store(0, Ordering::Release);
    LAST_VIS_COUNT.store(0, Ordering::Release);
    LAST_CATLIST_SIG.store(u64::MAX, Ordering::Release);
    for d in &BS_ROW_DIRTY {
        d.store(false, Ordering::Release);
    }
    OUTFITS_FOCUSED_IDX.store(0, Ordering::Release);
    PREVIEW_PENDING.store(false, Ordering::Release);
    RESTORE_PENDING.store(false, Ordering::Release);
    #[cfg(all(not(test), target_os = "windows", target_arch = "x86_64"))]
    runtime::clear_live_items();
}

// Static UTF-8 null-terminated label table served lock-free by `hook_text_lookup` (.bss, 0 bytes on disk).
static mut LABEL_BUF: [[u8; LABEL_CAP]; LABEL_SLOTS] = [[0u8; LABEL_CAP]; LABEL_SLOTS];
static LABEL_READY: [AtomicBool; LABEL_SLOTS] = [const { AtomicBool::new(false) }; LABEL_SLOTS];

/// Returns `true` if our native safehouse wardrobe hooks are installed (fresh OR chained).
pub fn is_installed() -> bool {
    INSTALLED.load(Ordering::Acquire)
}

/// Returns `true` if our native wardrobe hooks chained cleanly alongside an external wardrobe mod.
pub fn is_chained() -> bool {
    CHAINED.load(Ordering::Acquire)
}

/// Returns `true` if an external wardrobe/shop mod (`bbc-mods` / `Extended Shops`) was detected.
pub fn external_wardrobe_detected() -> bool {
    EXTERNAL_MOD.load(Ordering::Acquire)
}

/// Returns `true` if the player is currently inside GTA VI's native Safehouse Wardrobe.
/// Used by `persist_tick` so background outfit/hair restores never fire while browsing the
/// Wardrobe or `bbc-mods` / `vi_body` Body Studio.
pub fn is_in_wardrobe() -> bool {
    IN_WARDROBE.load(Ordering::Acquire)
}

/// Returns `true` if there is any pending Wardrobe event/command waiting for the script thread.
pub fn has_pending() -> bool {
    WARDROBE_OPENED_PENDING.load(Ordering::Acquire)
        || WARDROBE_EXITED_PENDING.load(Ordering::Acquire)
        || AM_TAB_ENTERED_PENDING.load(Ordering::Acquire)
        || NAKED_PENDING.load(Ordering::Acquire)
        || BS_STEP_PENDING.load(Ordering::Acquire) != 0
        || BS_QUICK_SAVE_PENDING.load(Ordering::Acquire)
        || BS_RESET_ROW_PENDING.load(Ordering::Acquire) != u32::MAX
        || COMMIT_PENDING.load(Ordering::Acquire)
        || RESTORE_PENDING.load(Ordering::Acquire)
        || PREVIEW_PENDING.load(Ordering::Acquire)
}

/// Returns `true` when the player is currently viewing our standalone `Body Studio` Wardrobe tab.
pub fn is_on_body_studio_tab() -> bool {
    IN_WARDROBE.load(Ordering::Acquire)
        && ON_AM_TAB.load(Ordering::Acquire)
        && ACTIVE_CAT.load(Ordering::Acquire) == CAT_IDX_BS as u32
}

/// Polls Left/Right (direct XInput D-Pad + horizontal Left Stick, VIper game pad, and Keyboard
/// Left/Right/A/D + Shift/LT fine-step) while on the `Body Studio` Safehouse Wardrobe tab and
/// posts smooth auto-repeating `PendingCommand::BodyStudioStep` events (1:1 `VICBBE` timing).
pub fn poll_body_studio_lr(now_ms: u64) {
    if !is_on_body_studio_tab() {
        BS_LR_PREV.store(0, Ordering::Release);
        BS_LR_HOLD_MS.store(0, Ordering::Release);
        return;
    }
    let mut left = false;
    let mut right = false;
    let mut fine = false;

    // 1. Direct XInput poll (exact 1:1 `VICBBE` `poll_slider_lr` thresholds so D-Pad & Left Stick
    //    ALWAYS work inside `SHOP_MENU` even when GTA VI consumes pad input in menu mode!).
    #[cfg(all(not(test), target_os = "windows", target_arch = "x86_64"))]
    {
        for user_idx in 0..4u32 {
            if let Some(st) = viper_rt::win32::xinput_get_state(user_idx) {
                let lx = i32::from(st.gamepad.thumb_lx);
                let ly = i32::from(st.gamepad.thumb_ly);
                // Require clearly horizontal stick deflection so scrolling Up/Down never misfires Left/Right.
                let horiz_stick = lx.abs() > 16_000 && lx.abs() * 2 > ly.abs() * 3;
                if (st.gamepad.buttons & 0x0004) != 0 || (horiz_stick && lx < 0) {
                    left = true;
                }
                if (st.gamepad.buttons & 0x0008) != 0 || (horiz_stick && lx > 0) {
                    right = true;
                }
                if st.gamepad.left_trigger > 80 {
                    fine = true;
                }
                break;
            }
        }
    }

    // 2. Fallback to VIper's unified pad reader (DualSense / DirectInput / virtual controllers).
    if !left && !right {
        let pad = viper::pad::read_game_pad(now_ms);
        let lx = i32::from(pad.left_stick_x);
        let ly = i32::from(pad.left_stick_y);
        let horiz_stick = lx.abs() > 16_000 && lx.abs() * 2 > ly.abs() * 3;
        if (pad.buttons & viper::pad::BTN_DPAD_LEFT) != 0 || (horiz_stick && lx < 0) {
            left = true;
        }
        if (pad.buttons & viper::pad::BTN_DPAD_RIGHT) != 0 || (horiz_stick && lx > 0) {
            right = true;
        }
        if pad.left_trigger > 80 {
            fine = true;
        }
    }

    // 3. Keyboard arrows / A / D + Shift fine-step (only when game window has foreground focus).
    #[cfg(all(not(test), target_os = "windows", target_arch = "x86_64"))]
    if !left && !right && runtime::is_game_window_focused() {
        if let Some(api) = viper_rt::win32::api() {
            unsafe {
                // VK_LEFT = 0x25, VK_RIGHT = 0x27, 'A' = 0x41, 'D' = 0x44, VK_SHIFT = 0x10
                let kb_l = ((api.get_async_key_state)(0x25) as u16 & 0x8000) != 0
                    || ((api.get_async_key_state)(0x41) as u16 & 0x8000) != 0;
                let kb_r = ((api.get_async_key_state)(0x27) as u16 & 0x8000) != 0
                    || ((api.get_async_key_state)(0x44) as u16 & 0x8000) != 0;
                if kb_l {
                    left = true;
                }
                if kb_r {
                    right = true;
                }
                if ((api.get_async_key_state)(0x10) as u16 & 0x8000) != 0 {
                    fine = true;
                }
            }
        }
    }

    let dir: u8 = if left && right {
        0
    } else if left {
        1
    } else if right {
        2
    } else {
        0
    };
    let prev = BS_LR_PREV.swap(dir, Ordering::AcqRel);
    if dir == 0 {
        BS_LR_HOLD_MS.store(0, Ordering::Release);
        return;
    }
    let row = FOCUSED_IDX.load(Ordering::Acquire) as usize;
    let is_discrete = row == 0;
    let repeat_ms = if is_discrete { 240 } else { 85 };
    let fire = if dir != prev {
        BS_LR_HOLD_MS.store(now_ms, Ordering::Release);
        BS_LR_LAST_STEP_MS.store(now_ms, Ordering::Release);
        true
    } else {
        let held = now_ms.saturating_sub(BS_LR_HOLD_MS.load(Ordering::Acquire));
        let since = now_ms.saturating_sub(BS_LR_LAST_STEP_MS.load(Ordering::Acquire));
        if held >= 260 && since >= repeat_ms {
            BS_LR_LAST_STEP_MS.store(now_ms, Ordering::Release);
            true
        } else {
            false
        }
    };
    if fire && row < MAX_FLAT_TAB_LEAVES {
        let packed = ((row as u32) << 8) | (u32::from(fine) << 4) | u32::from(dir);
        BS_STEP_PENDING.store(packed, Ordering::Release);
    }
}

/// Updates a `Body Studio` row's label live at 60 FPS using verbatim `VICBBE` ping-pong hash
/// alternation (`TXT_BS_ROW_A + idx` <-> `TXT_BS_ROW_B + idx`).
///
/// While viewing `Body Studio`, stores the fresh text into `BS_LAST_ROW_TEXT[idx]` and marks
/// `BS_ROW_DIRTY[idx] = true` + `NEED_SHOP_REDRAW = true` so `flush_live_shop_redraw()` on
/// `rage::scrThread::UpdateAll` reads the live hash inside `shop_item`, flips to the opposite
/// ping-pong slot, and pushes `RVA_UI_REFRESH_FIELD` + `RVA_UI_REFRESH_OBJECT` +
/// `RVA_UI_LIST_CHANGED(index)` in-place without moving highlight/scroll!
pub fn update_bs_row_label_live(idx: usize, text: &str) {
    if idx >= MAX_FLAT_TAB_LEAVES {
        return;
    }
    let ha = bs_row_hash(idx, false);
    let hb = bs_row_hash(idx, true);
    let mut bytes_buf = [0u8; LABEL_CAP];
    let mut end = text.len().min(LABEL_CAP - 1);
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    for (i, &b) in text.as_bytes()[..end].iter().enumerate() {
        bytes_buf[i] = if b == 0 { b' ' } else { b };
    }
    let changed = {
        let mut last = BS_LAST_ROW_TEXT.lock();
        let diff = last[idx] != bytes_buf;
        if diff {
            last[idx] = bytes_buf;
        }
        diff
    };
    if !is_on_body_studio_tab() {
        set_label(ha, text);
        set_label(hb, text);
        BS_ROW_HASH[idx].store(ha, Ordering::Release);
        BS_ROW_DIRTY[idx].store(false, Ordering::Release);
        for slot in 0..2 {
            let node_ptr = BS_LEAF_NODE_PTRS[slot][idx].load(Ordering::Acquire);
            if node_ptr >= 0x1_0000 {
                unsafe {
                    (*(node_ptr as *mut CatalogNode)).hash = ha;
                }
            }
        }
    } else if changed {
        BS_ROW_DIRTY[idx].store(true, Ordering::Release);
        NEED_SHOP_REDRAW.store(true, Ordering::Release);
    }
}

/// 60 Hz script-thread tick called directly from `rage::scrThread::UpdateAll` (`0x03DE_C110`).
/// Drives native `OUTFITS -> Naked` discovery & atomic stripping, `Mandy and Vicki` live atomic
/// outfit switching, `Body Studio` D-Pad/Stick/Arrow scrubbing, and 60 FPS Scaleform live redraw!
pub fn on_script_tick(now_ms: u64) {
    let in_w = IN_WARDROBE.load(Ordering::Acquire);
    let cur_tab = CUR_TAB.load(Ordering::Acquire);
    let on_bs = is_on_body_studio_tab();

    crate::wardrobe_naked::tick(now_ms, in_w, cur_tab, on_bs);
    crate::mandy_vicki::tick(now_ms);

    if !on_bs {
        BS_LR_PREV.store(0, Ordering::Release);
        return;
    }

    #[cfg(all(not(test), target_os = "windows", target_arch = "x86_64"))]
    {
        let rescan_at = RESCAN_AFTER_MS.load(Ordering::Acquire);
        if rescan_at != 0 && now_ms >= rescan_at {
            RESCAN_AFTER_MS.store(0, Ordering::Release);
            let _ = runtime::rescan_shop_root_for_rows(current_script_ctx(), false);
        }
    }

    poll_body_studio_lr(now_ms);

    #[cfg(all(not(test), target_os = "windows", target_arch = "x86_64"))]
    runtime::flush_live_shop_redraw();
}

/// Updates whether the injected `"Appearance Menu"` tab is shown in the safehouse wardrobe.
pub fn set_enabled(on: bool) {
    ENABLED.store(on, Ordering::Release);
    if !on {
        ON_AM_TAB.store(false, Ordering::Release);
        ACTIVE_CAT.store(u32::MAX, Ordering::Release);
        PREVIEW_DIRTY.store(false, Ordering::Release);
        set_tab_visibility(false);
    } else if TREE_INJECTED.load(Ordering::Acquire)
        && (SHOW_BS_TAB.load(Ordering::Acquire)
            || SHOW_MV_TAB.load(Ordering::Acquire)
            || SHOW_NAKED_OUTFIT.load(Ordering::Acquire)
            || (INJECT_APPEARANCE_MENU_TAB && CAT_COUNT.load(Ordering::Acquire) > 0))
    {
        set_tab_visibility(true);
    }
}

/// Writes a null-terminated UTF-8 string into our static label buffer for `hash` (`0xA99E_3xxx`).
pub fn set_label(hash: u32, text: &str) {
    if (hash & TXT_NAMESPACE_MASK) != TXT_TAB_AM {
        return;
    }
    let slot = (hash & 0x7FF) as usize;
    if slot >= LABEL_SLOTS {
        return;
    }
    let mut end = text.len().min(LABEL_CAP - 1);
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    LABEL_READY[slot].store(false, Ordering::Release);
    // SAFETY: written only on the VIper script thread while `LABEL_READY[slot]` is false.
    unsafe {
        let dst = &mut (*core::ptr::addr_of_mut!(LABEL_BUF))[slot];
        dst.fill(0);
        for (i, &b) in text.as_bytes()[..end].iter().enumerate() {
            dst[i] = if b == 0 { b' ' } else { b };
        }
        dst[end] = 0;
    }
    LABEL_READY[slot].store(true, Ordering::Release);
}

/// Syncs the dynamic 2-level category -> leaf tree shown inside the native `"Appearance Menu"` tab.
pub fn sync_categories(categories: &[NativeCategory]) {
    set_label(TXT_TAB_AM, "Appearance Menu");
    set_label(TXT_TAB_BS, "Body Studio");
    set_label(TXT_TAB_MV, "Mandy and Vicki");
    set_label(TXT_OUTFIT_NAKED, "Naked");
    let cat_n = categories.len().min(MAX_AM_CATS);
    let mut total_leaves = 0usize;
    for (ci, cat) in categories.iter().take(cat_n).enumerate() {
        set_label(cat_hash(ci), &cat.label);
        let leaf_n = cat.entries.len().min(MAX_LEAVES_PER_CAT);
        for (li, entry) in cat.entries.iter().take(leaf_n).enumerate() {
            set_label(leaf_hash(ci, li), entry.label());
        }
        total_leaves += leaf_n;
        CAT_LEAF_COUNTS[ci].store(leaf_n as u32, Ordering::Release);
    }
    for ci in cat_n..MAX_AM_CATS {
        CAT_LEAF_COUNTS[ci].store(0, Ordering::Release);
    }
    CAT_COUNT.store(cat_n as u32, Ordering::Release);
    update_injected_counts(cat_n);
    if INJECT_APPEARANCE_MENU_TAB && TREE_INJECTED.load(Ordering::Acquire) && cat_n > 0 {
        let sig = ((cat_n as u64) << 32) | (total_leaves as u64);
        if LAST_LOGGED_SYNC_SIG.swap(sig, Ordering::AcqRel) != sig {
            #[cfg(not(test))]
            viper::log!(
                "wardrobe_native: synced {cat_n} categories ({total_leaves} entries) into live Wardrobe tree"
            );
        }
    }
    let _ = total_leaves;
}

/// Syncs the standalone top-level Safehouse Wardrobe tabs (`Body Studio`, `Mandy and Vicki`)
/// and the native `Outfits -> Naked` option (all auto-yielding when external `vi_body.dll` or
/// `bbc_mods.dll` is installed).
pub fn sync_standalone_tabs(
    bs_entries: &[NativeEntry],
    mv_entries: &[NativeEntry],
    show_naked: bool,
) {
    set_label(TXT_TAB_BS, "Body Studio");
    set_label(TXT_TAB_MV, "Mandy and Vicki");
    set_label(TXT_OUTFIT_NAKED, "Naked");

    let bs_n = bs_entries.len().min(MAX_FLAT_TAB_LEAVES);
    for (li, e) in bs_entries.iter().take(bs_n).enumerate() {
        update_bs_row_label_live(li, e.label());
        set_label(leaf_hash(CAT_IDX_BS, li), e.label());
    }
    CAT_LEAF_COUNTS[CAT_IDX_BS].store(bs_n as u32, Ordering::Release);
    SHOW_BS_TAB.store(bs_n > 0, Ordering::Release);

    let mv_n = mv_entries.len().min(MAX_FLAT_TAB_LEAVES);
    for (li, e) in mv_entries.iter().take(mv_n).enumerate() {
        set_label(leaf_hash(CAT_IDX_MV, li), e.label());
    }
    CAT_LEAF_COUNTS[CAT_IDX_MV].store(mv_n as u32, Ordering::Release);
    SHOW_MV_TAB.store(mv_n > 0, Ordering::Release);

    crate::wardrobe_naked::init_labels();
    SHOW_NAKED_OUTFIT.store(show_naked, Ordering::Release);
    update_injected_counts(CAT_COUNT.load(Ordering::Acquire) as usize);
}

/// Polls and takes the next ready command (draining lifecycle open/exit/tab-enter events and
/// immediate `Commit`s first so trailing hover previews or Back restores can NEVER drop a Commit!).
pub fn poll_command(now_ms: u64) -> Option<PendingCommand> {
    if WARDROBE_OPENED_PENDING.swap(false, Ordering::AcqRel) {
        return Some(PendingCommand::WardrobeOpened);
    }
    if WARDROBE_EXITED_PENDING.swap(false, Ordering::AcqRel) {
        return Some(PendingCommand::WardrobeExited);
    }
    if NAKED_PENDING.swap(false, Ordering::AcqRel) {
        return Some(PendingCommand::EquipNaked);
    }
    let bs_step = BS_STEP_PENDING.swap(0, Ordering::AcqRel);
    if bs_step != 0 {
        let row = (bs_step >> 8) as usize;
        let fine = ((bs_step >> 4) & 0xF) != 0;
        let right = (bs_step & 0xF) == 2;
        return Some(PendingCommand::BodyStudioStep { row, right, fine });
    }
    if BS_QUICK_SAVE_PENDING.swap(false, Ordering::AcqRel) {
        return Some(PendingCommand::BodyStudioQuickSave);
    }
    let bs_reset = BS_RESET_ROW_PENDING.swap(u32::MAX, Ordering::AcqRel);
    if bs_reset != u32::MAX {
        return Some(PendingCommand::BodyStudioResetRow {
            row: bs_reset as usize,
        });
    }
    if COMMIT_PENDING.swap(false, Ordering::AcqRel) {
        let (cat, idx) = unpack_idx(COMMIT_IDX.load(Ordering::Acquire));
        return Some(PendingCommand::Commit { cat, idx });
    }
    if AM_TAB_ENTERED_PENDING.swap(false, Ordering::AcqRel) {
        return Some(PendingCommand::EnteredAmTab);
    }
    if RESTORE_PENDING.load(Ordering::Acquire) && now_ms >= RESTORE_AT_MS.load(Ordering::Acquire) {
        if RESTORE_PENDING.swap(false, Ordering::AcqRel) {
            return Some(PendingCommand::RestorePreview);
        }
    }
    if PREVIEW_PENDING.load(Ordering::Acquire) && now_ms >= PREVIEW_AT_MS.load(Ordering::Acquire) {
        if PREVIEW_PENDING.swap(false, Ordering::AcqRel) {
            let (cat, idx) = unpack_idx(PREVIEW_IDX.load(Ordering::Acquire));
            return Some(PendingCommand::Preview { cat, idx });
        }
    }
    None
}

fn post_commit(packed: u32) {
    PREVIEW_PENDING.store(false, Ordering::Release);
    COMMIT_IDX.store(packed, Ordering::Release);
    COMMIT_PENDING.store(true, Ordering::Release);
}

fn post_preview(packed: u32, at_ms: u64) {
    PREVIEW_IDX.store(packed, Ordering::Release);
    PREVIEW_AT_MS.store(at_ms, Ordering::Release);
    PREVIEW_PENDING.store(true, Ordering::Release);
}

fn post_restore(at_ms: u64) {
    PREVIEW_PENDING.store(false, Ordering::Release);
    RESTORE_AT_MS.store(at_ms, Ordering::Release);
    RESTORE_PENDING.store(true, Ordering::Release);
}

/// Coexistence-safe child splice helper: adds or removes ONLY `target_hash` (`node_ptr`) from
/// `parent_ptr.kids`, preserving every vanilla and external mod tab/outfit!
unsafe fn splice_child_node(parent_ptr: usize, target_hash: u32, node_ptr: usize, show: bool) {
    if parent_ptr < 0x1_0000 {
        return;
    }
    let parent = &mut *(parent_ptr as *mut CatalogNode);
    let n = (parent.num_kids as usize).min(64);
    if parent.kids.is_null() {
        return;
    }
    let slice = core::slice::from_raw_parts_mut(parent.kids, n);
    let pos = slice
        .iter()
        .position(|&p| !p.is_null() && (*p).hash == target_hash);
    if show {
        if pos.is_some() || node_ptr < 0x1_0000 {
            return;
        }
        let mut next = Vec::with_capacity(n + 1);
        next.extend_from_slice(slice);
        next.push(node_ptr as *mut CatalogNode);
        let new_len = next.len() as u16;
        let leaked = alloc::boxed::Box::leak(next.into_boxed_slice());
        parent.kids = leaked.as_mut_ptr();
        parent.cap_kids = new_len;
        parent.num_kids = new_len;
    } else if let Some(i) = pos {
        for k in i..(n - 1) {
            slice[k] = slice[k + 1];
        }
        parent.num_kids = (n - 1) as u16;
    }
}

/// Coexistence-safe tab visibility splice: adds or removes ONLY our disjoint `0xA99E_3000..3003`
/// nodes (`Body Studio`, `Mandy and Vicki`, `Appearance Menu`, and `Outfits -> Naked`), preserving
/// any external mod tabs appended before or after ours.
fn set_tab_visibility(show: bool) {
    if !TREE_INJECTED.load(Ordering::Acquire) {
        return;
    }
    let wn_ptr = WARDROBE_NODE_PTR.load(Ordering::Acquire);
    if wn_ptr < 0x1_0000 {
        return;
    }
    let catalog = LAST_WARDROBE_CAT.load(Ordering::Acquire);
    let show_bs = show && SHOW_BS_TAB.load(Ordering::Acquire);
    let show_mv = show && SHOW_MV_TAB.load(Ordering::Acquire) && catalog == CAT_WARDROBE;
    let show_am = INJECT_APPEARANCE_MENU_TAB && show && CAT_COUNT.load(Ordering::Acquire) > 0;
    let show_naked = show && SHOW_NAKED_OUTFIT.load(Ordering::Acquire);

    // SAFETY: `wn_ptr` and `OUTFITS_NODE_PTR` are verified live `CatalogNode`s.
    unsafe {
        splice_child_node(
            wn_ptr,
            TXT_TAB_BS,
            BS_TAB_NODE_PTR.load(Ordering::Acquire),
            show_bs,
        );
        splice_child_node(
            wn_ptr,
            TXT_TAB_MV,
            MV_TAB_NODE_PTR.load(Ordering::Acquire),
            show_mv,
        );
        splice_child_node(
            wn_ptr,
            TXT_TAB_AM,
            AM_TAB_NODE_PTR.load(Ordering::Acquire),
            show_am,
        );
        splice_child_node(
            OUTFITS_NODE_PTR.load(Ordering::Acquire),
            TXT_OUTFIT_NAKED,
            NAKED_NODE_PTR.load(Ordering::Acquire),
            show_naked,
        );
    }
    refresh_live_tab_indices();
}

/// Refreshes `AM_TAB_IDX`, `BS_TAB_IDX`, `MV_TAB_IDX`, `OUTFITS_TAB_IDX`, `NAKED_OUTFIT_IDX`,
/// and `TOTAL_TABS` from the live `NODE_WARDROBE.kids` & `NODE_OUTFITS.kids` arrays, applying
/// `compute_visible_tab_idx(vis_count, raw_pos, raw_total)` whenever GTA VI's live `CategoryList`
/// visible tab count has been observed (preventing off-by-1 collisions with `Jewelry` when
/// `One Pieces` is hidden on Lucia or Jason's 6th tab is hidden!).
fn refresh_live_tab_indices() {
    let wn_ptr = WARDROBE_NODE_PTR.load(Ordering::Acquire);
    if wn_ptr < 0x1_0000 {
        return;
    }
    // SAFETY: `wn_ptr` is the verified live `NODE_WARDROBE`.
    unsafe {
        let wn = &*(wn_ptr as *const CatalogNode);
        let n = (wn.num_kids as usize).min(64);
        if wn.kids.is_null() {
            return;
        }
        let slice = core::slice::from_raw_parts(wn.kids, n);
        let mut raw_am = u32::MAX;
        let mut raw_bs = u32::MAX;
        let mut raw_mv = u32::MAX;
        let mut outfits_pos = 0u32;
        for (i, &p) in slice.iter().enumerate() {
            if p.is_null() {
                continue;
            }
            match (*p).hash {
                TXT_TAB_AM => raw_am = i as u32,
                TXT_TAB_BS => raw_bs = i as u32,
                TXT_TAB_MV => raw_mv = i as u32,
                0x0EBA_FD9B => outfits_pos = i as u32, // NODE_OUTFITS
                _ => {}
            }
        }
        let raw_total = n as u32;
        RAW_AM_POS.store(raw_am, Ordering::Release);
        RAW_BS_POS.store(raw_bs, Ordering::Release);
        RAW_MV_POS.store(raw_mv, Ordering::Release);
        RAW_TOTAL_TABS.store(raw_total, Ordering::Release);

        let vis_count = LAST_VIS_COUNT.load(Ordering::Acquire);
        if vis_count > 0 {
            AM_TAB_IDX.store(
                compute_visible_tab_idx(vis_count, raw_am, raw_total),
                Ordering::Release,
            );
            BS_TAB_IDX.store(
                compute_visible_tab_idx(vis_count, raw_bs, raw_total),
                Ordering::Release,
            );
            MV_TAB_IDX.store(
                compute_visible_tab_idx(vis_count, raw_mv, raw_total),
                Ordering::Release,
            );
            TOTAL_TABS.store(vis_count, Ordering::Release);
        } else {
            AM_TAB_IDX.store(raw_am, Ordering::Release);
            BS_TAB_IDX.store(raw_bs, Ordering::Release);
            MV_TAB_IDX.store(raw_mv, Ordering::Release);
            TOTAL_TABS.store(raw_total, Ordering::Release);
        }
        OUTFITS_TAB_IDX.store(outfits_pos, Ordering::Release);

        let on_ptr = OUTFITS_NODE_PTR.load(Ordering::Acquire);
        let mut naked_pos = u32::MAX;
        if on_ptr >= 0x1_0000 {
            let on = &*(on_ptr as *const CatalogNode);
            let on_n = (on.num_kids as usize).min(64);
            if !on.kids.is_null() {
                let oslice = core::slice::from_raw_parts(on.kids, on_n);
                if let Some(pos) = oslice
                    .iter()
                    .position(|&p| !p.is_null() && (*p).hash == TXT_OUTFIT_NAKED)
                {
                    naked_pos = pos as u32;
                }
            }
        }
        NAKED_OUTFIT_IDX.store(naked_pos, Ordering::Release);
    }
}

fn update_injected_counts(cat_count: usize) {
    if !TREE_INJECTED.load(Ordering::Acquire) {
        return;
    }
    let bs_n = (CAT_LEAF_COUNTS[CAT_IDX_BS].load(Ordering::Acquire) as usize)
        .min(MAX_FLAT_TAB_LEAVES) as u16;
    let mv_n = (CAT_LEAF_COUNTS[CAT_IDX_MV].load(Ordering::Acquire) as usize)
        .min(MAX_FLAT_TAB_LEAVES) as u16;
    // SAFETY: `CAT_SLOT_BS`, `CAT_SLOT_MV`, `AM_TAB_NODE_PTR`, and `CAT_NODE_PTRS[ci]` are
    // our leaked static `CatalogNode`s with fixed capacities `MAX_FLAT_TAB_LEAVES` / `MAX_AM_CATS`.
    unsafe {
        for slot in 0..2 {
            let bs_ptr = CAT_SLOT_BS[slot].load(Ordering::Acquire);
            if bs_ptr >= 0x1_0000 {
                let bn = &mut *(bs_ptr as *mut CatalogNode);
                bn.num_kids = bs_n;
            }
            let mv_ptr = CAT_SLOT_MV[slot].load(Ordering::Acquire);
            if mv_ptr >= 0x1_0000 {
                let mn = &mut *(mv_ptr as *mut CatalogNode);
                mn.num_kids = mv_n;
            }
        }
        if INJECT_APPEARANCE_MENU_TAB {
            let tab_ptr = AM_TAB_NODE_PTR.load(Ordering::Acquire);
            if tab_ptr >= 0x1_0000 {
                let clamped_cats = cat_count.min(MAX_AM_CATS) as u16;
                for ci in 0..MAX_AM_CATS {
                    let cp = CAT_NODE_PTRS[ci].load(Ordering::Acquire);
                    if cp >= 0x1_0000 {
                        let cn = &mut *(cp as *mut CatalogNode);
                        cn.num_kids = (CAT_LEAF_COUNTS[ci].load(Ordering::Acquire) as usize)
                            .min(MAX_LEAVES_PER_CAT) as u16;
                    }
                }
                let tn = &mut *(tab_ptr as *mut CatalogNode);
                tn.num_kids = clamped_cats;
            }
        }
    }
    set_tab_visibility(ENABLED.load(Ordering::Acquire));
}

/// Removes ONLY `TXT_TAB_AM` from `NODE_WARDROBE.kids` cleanly on mod unload (preserving any
/// external mod tabs).
pub fn shutdown() {
    ENABLED.store(false, Ordering::Release);
    SHAVE_BLOCK_FR1_PUBIC.store(false, Ordering::Release);
    reset_session_state();
    COMMIT_PENDING.store(false, Ordering::Release);
    WARDROBE_OPENED_PENDING.store(false, Ordering::Release);
    WARDROBE_EXITED_PENDING.store(false, Ordering::Release);
    set_tab_visibility(false);
}

// Catalog & SHOP_MENU event hashes shared by runtime hooks and state-machine unit tests.
const CAT_WARDROBE: u32 = 0xD1F7_F979;
const CAT_WARDROBE_JASON: u32 = 0x5843_69CB;

#[inline]
fn is_wardrobe_catalog(catalog: u32) -> bool {
    catalog == CAT_WARDROBE || catalog == CAT_WARDROBE_JASON
}
const NODE_WARDROBE: u32 = 0x8B4A_FEEF;
const CHAN_SHOP_MENU: u32 = 0x4CE0_2008;
const EV_ITEM_FOCUSED: u32 = 0x9847_50E7;
const EV_ITEM_SELECTED: u32 = 0xB841_988C;
const EV_SCREEN_HOTKEY: u32 = 0x7344_6E9B;
const EV_HOTKEY_ACTION: u32 = 0x3710_4AFD;
const EV_TAB_NEXT: u32 = 0x29EB_385C;
const EV_TAB_PREV: u32 = 0xD4E9_057D;
const TAB_GROUP_ID: u32 = 0x26D9_6F23;
const HK_SELECT_LO: u32 = 0xAE6E_6837;
const HK_SELECT_KEPT: u32 = 0x8D53_25BC;
const HK_BACK_LO: u32 = 0x32CE_DAF3;
const HK_BACK_KEPT: u32 = 0xD27D_430A;
const HK_EXIT_LO: u32 = 0x728E_4B44;
const HK_EXIT_KEPT: u32 = 0x7D8F_BFBA;

const fn joaat_lower_const(s: &[u8]) -> u32 {
    let mut h = 0u32;
    let mut i = 0;
    while i < s.len() {
        let mut b = s[i];
        if b >= b'A' && b <= b'Z' {
            b += 32;
        }
        h = h.wrapping_add(b as u32);
        h = h.wrapping_add(h << 10);
        h ^= h >> 6;
        i += 1;
    }
    h = h.wrapping_add(h << 3);
    h ^= h >> 11;
    h.wrapping_add(h << 15)
}

const fn joaat_raw_const(s: &[u8]) -> u32 {
    let mut h = 0u32;
    let mut i = 0;
    while i < s.len() {
        h = h.wrapping_add(s[i] as u32);
        h = h.wrapping_add(h << 10);
        h ^= h >> 6;
        i += 1;
    }
    h = h.wrapping_add(h << 3);
    h ^= h >> 11;
    h.wrapping_add(h << 15)
}

const HK_ADJUST_STEPPER_LO: u32 = joaat_lower_const(b"ADJUST_STEPPER");
const HK_ADJUST_STEPPER_RAW: u32 = joaat_raw_const(b"ADJUST_STEPPER");
const HK_CYCLE_LO: u32 = joaat_lower_const(b"Cycle");
const HK_CYCLE_RAW: u32 = joaat_raw_const(b"Cycle");
const HK_OPTION_LO: u32 = joaat_lower_const(b"OptionButtonPressed");
const HK_OPTION_RAW: u32 = joaat_raw_const(b"OptionButtonPressed");
const HK_EXTRA_OPT_LO: u32 = joaat_lower_const(b"ExtraOptionButtonPressed");
const HK_EXTRA_OPT_RAW: u32 = joaat_raw_const(b"ExtraOptionButtonPressed");

#[inline]
fn is_select_hk(h: u32) -> bool {
    matches!(h, HK_SELECT_LO | HK_SELECT_KEPT)
}

#[inline]
fn is_back_hk(h: u32) -> bool {
    matches!(h, HK_BACK_LO | HK_BACK_KEPT)
}

#[inline]
fn is_exit_hk(h: u32) -> bool {
    matches!(h, HK_EXIT_LO | HK_EXIT_KEPT)
}

#[inline]
fn is_adjust_hk(h: u32) -> bool {
    matches!(
        h,
        HK_ADJUST_STEPPER_LO | HK_ADJUST_STEPPER_RAW | HK_CYCLE_LO | HK_CYCLE_RAW
    )
}

#[inline]
fn is_option_hk(h: u32) -> bool {
    matches!(h, HK_OPTION_LO | HK_OPTION_RAW)
}

#[inline]
fn is_extra_option_hk(h: u32) -> bool {
    matches!(h, HK_EXTRA_OPT_LO | HK_EXTRA_OPT_RAW)
}

fn enter_bs_tab(now: u64) {
    let prev = ACTIVE_CAT.swap(CAT_IDX_BS as u32, Ordering::AcqRel);
    if prev == CAT_IDX_MV as u32 {
        crate::mandy_vicki::on_mv_leave_tab(now);
    }
    if PREVIEW_DIRTY.swap(false, Ordering::AcqRel) {
        post_restore(now.saturating_add(100));
    }
    ON_AM_TAB.store(true, Ordering::Release);
    PENDING_DRILL_CAT.store(u32::MAX, Ordering::Release);
    LAST_LEAF_RENDER_CAT.store(u32::MAX, Ordering::Release);
    FOCUSED_IDX.store(0, Ordering::Release);
    ENTERED_CAT_AT_MS.store(now, Ordering::Release);
    if prev != CAT_IDX_BS as u32 {
        #[cfg(all(not(test), target_os = "windows", target_arch = "x86_64"))]
        runtime::clear_live_items();
        RESCAN_AFTER_MS.store(now.saturating_add(220), Ordering::Release);
        crate::wardrobe_naked::on_body_tab_entered(now);
    }
}

fn enter_mv_tab(now: u64) {
    let prev = ACTIVE_CAT.swap(CAT_IDX_MV as u32, Ordering::AcqRel);
    if prev == CAT_IDX_BS as u32 {
        leave_bs_cleanup();
    }
    if PREVIEW_DIRTY.swap(false, Ordering::AcqRel) {
        post_restore(now.saturating_add(100));
    }
    ON_AM_TAB.store(true, Ordering::Release);
    PENDING_DRILL_CAT.store(u32::MAX, Ordering::Release);
    LAST_LEAF_RENDER_CAT.store(u32::MAX, Ordering::Release);
    FOCUSED_IDX.store(0, Ordering::Release);
    ENTERED_CAT_AT_MS.store(now, Ordering::Release);
}

fn leave_bs_cleanup() {
    #[cfg(all(not(test), target_os = "windows", target_arch = "x86_64"))]
    runtime::clear_live_items();
    for d in &BS_ROW_DIRTY {
        d.store(false, Ordering::Release);
    }
    NEED_SHOP_REDRAW.store(false, Ordering::Release);
    RESCAN_AFTER_MS.store(0, Ordering::Release);
    BS_LR_PREV.store(0, Ordering::Release);
}

fn leave_am_tab_at(restore_if_dirty: bool, now: u64) {
    let prev = ACTIVE_CAT.swap(u32::MAX, Ordering::AcqRel);
    if prev != u32::MAX {
        LAST_CLOSED_CAT.store(prev, Ordering::Release);
    }
    if prev == CAT_IDX_BS as u32 {
        leave_bs_cleanup();
    } else if prev == CAT_IDX_MV as u32 {
        crate::mandy_vicki::on_mv_leave_tab(now);
    }
    PENDING_DRILL_CAT.store(u32::MAX, Ordering::Release);
    LAST_LEAF_RENDER_CAT.store(u32::MAX, Ordering::Release);
    if ON_AM_TAB.swap(false, Ordering::AcqRel) {
        if restore_if_dirty && PREVIEW_DIRTY.swap(false, Ordering::AcqRel) {
            post_restore(now.saturating_add(120));
        } else {
            PREVIEW_DIRTY.store(false, Ordering::Release);
        }
    }
}

/// Self-heals `ON_AM_TAB` and `ACTIVE_CAT` directly from Scaleform's live `CTheText::Lookup`
/// requests whenever our synthetic category (`0xA99E_3010..`) or leaf (`0xA99E_3100..`) labels
/// are rendered on screen. Because `GET_CATALOG_SUBCATEGORIES` never calls `CTheText::Lookup`,
/// seeing our leaf hashes rendered guarantees the player is viewing that Appearance Menu submenu —
/// even across cached submenus, external `bbc-mods` tab shifts, or save reloads.
fn observe_text_lookup(hash: u32, now: u64) {
    if !ENABLED.load(Ordering::Acquire) || !IN_WARDROBE.load(Ordering::Acquire) {
        return;
    }
    let am_idx = AM_TAB_IDX.load(Ordering::Acquire);
    let bs_idx = BS_TAB_IDX.load(Ordering::Acquire);
    let mv_idx = MV_TAB_IDX.load(Ordering::Acquire);
    let cur_tab = CUR_TAB.load(Ordering::Acquire);
    let on_am = am_idx != u32::MAX && cur_tab == am_idx;
    let on_bs = bs_idx != u32::MAX && cur_tab == bs_idx;
    let on_mv = mv_idx != u32::MAX && cur_tab == mv_idx;
    let on_different_tab = (am_idx != u32::MAX || bs_idx != u32::MAX || mv_idx != u32::MAX)
        && !on_am
        && !on_bs
        && !on_mv;

    if let Some((ci, _li)) = decode_leaf_hash(hash) {
        if on_different_tab || !ON_AM_TAB.load(Ordering::Acquire) {
            // Never allow cached/background Scaleform text lookups from a previously visited
            // Appearance Menu submenu (e.g. `Height Scale`) to hijack sibling tabs like
            // external `Body Studio` (tab 7) or `Mandy and Vicki` (tab 8)!
            return;
        }
        // Flat top-level tabs (`Body Studio` = 14, `Mandy and Vicki` = 15) only match their own leaves.
        if (on_bs && ci != CAT_IDX_BS)
            || (on_mv && ci != CAT_IDX_MV)
            || (on_am && ci >= MAX_AM_CATS)
        {
            return;
        }
        let cat_u32 = ci as u32;
        let pending_cat = PENDING_DRILL_CAT.load(Ordering::Acquire);
        let matches_pending = pending_cat == cat_u32;
        let prev = ACTIVE_CAT.load(Ordering::Acquire);
        if prev == cat_u32 {
            LAST_LEAF_RENDER_CAT.store(cat_u32, Ordering::Release);
            LAST_LEAF_RENDER_HASH.store(hash, Ordering::Release);
            LAST_LEAF_RENDER_MS.store(now, Ordering::Release);
            return;
        }
        // CRITICAL: when the user explicitly clicked a different category (`pending_cat != u32::MAX`),
        // Scaleform flushes cached `CTheText::Lookup` leaf hashes from the PREVIOUS category right
        // before drawing `pending_cat`! NEVER let `C_prev` steal `ACTIVE_CAT` from `pending_cat`!
        if pending_cat != u32::MAX && !matches_pending {
            return;
        }
        let last_back = LAST_BACK_MS.load(Ordering::Acquire);
        // Also ignore residual cached leaves from the category the player just backed out of
        // unless they explicitly re-selected that same category (`matches_pending`).
        if !matches_pending
            && cat_u32 == LAST_CLOSED_CAT.load(Ordering::Acquire)
            && now.saturating_sub(last_back) <= 1500
        {
            return;
        }
        let prev_leaf_cat = LAST_LEAF_RENDER_CAT.swap(cat_u32, Ordering::AcqRel);
        let prev_leaf_hash = LAST_LEAF_RENDER_HASH.swap(hash, Ordering::AcqRel);
        let prev_leaf_ms = LAST_LEAF_RENDER_MS.swap(now, Ordering::AcqRel);
        let last_sel = LAST_CAT_SELECT_MS
            .load(Ordering::Acquire)
            .max(LAST_ANY_SELECT_MS.load(Ordering::Acquire));
        let recent_select_leaf_burst = pending_cat == u32::MAX
            && prev_leaf_cat == cat_u32
            && prev_leaf_hash != 0
            && prev_leaf_hash != hash
            && now.saturating_sub(prev_leaf_ms) <= 150
            && now.saturating_sub(last_sel) <= 1500
            && last_sel >= last_back
            && now.saturating_sub(last_back) > 250;
        if prev == u32::MAX && (matches_pending || recent_select_leaf_burst) {
            ACTIVE_CAT.store(cat_u32, Ordering::Release);
            PENDING_DRILL_CAT.store(u32::MAX, Ordering::Release);
            TAB_BAR_VISIBLE.store(false, Ordering::Release);
            PREVIEW_DIRTY.store(false, Ordering::Release);
            ENTERED_CAT_AT_MS.store(now, Ordering::Release);
            FOCUSED_IDX.store(0, Ordering::Release);
        }
    } else if decode_cat_hash(hash).is_some() {
        // Inside a leaf submenu, GTA VI's header breadcrumb only looks up ONE `cat_hash`
        // (the active category's title). On the top-level Category list, Scaleform looks up
        // MULTIPLE distinct `cat_hash`es within a few milliseconds!
        let prev_h = LAST_CAT_RENDER_HASH.swap(hash, Ordering::AcqRel);
        let prev_ms = LAST_CAT_RENDER_MS.swap(now, Ordering::AcqRel);
        let burst_n = if prev_h != 0 && prev_h != hash && now.saturating_sub(prev_ms) <= 150 {
            let start = CAT_BURST_START_MS.load(Ordering::Acquire);
            if start == 0 || now.saturating_sub(start) > 250 {
                CAT_BURST_START_MS.store(now, Ordering::Release);
                CAT_BURST_COUNT.store(2, Ordering::Release);
                2
            } else {
                CAT_BURST_COUNT.fetch_add(1, Ordering::AcqRel).saturating_add(1)
            }
        } else if prev_h != hash {
            CAT_BURST_START_MS.store(now, Ordering::Release);
            CAT_BURST_COUNT.store(1, Ordering::Release);
            1
        } else {
            CAT_BURST_COUNT.load(Ordering::Acquire)
        };

        // If `CUR_TAB` had drifted (e.g. after `Outfits -> Naked` auto-returned to the tab bar
        // without sending `Back`), a genuine burst of >= 3 distinct `cat_hash`es right after a
        // tab switch / Back press proves Scaleform is rendering the `Appearance Menu` Category list!
        if on_different_tab {
            let last_nav = LAST_TAB_SWITCH_MS
                .load(Ordering::Acquire)
                .max(LAST_BACK_MS.load(Ordering::Acquire));
            if burst_n >= 3 && now.saturating_sub(last_nav) <= 2500 {
                if am_idx != u32::MAX {
                    CUR_TAB.store(am_idx, Ordering::Release);
                }
                if !ON_AM_TAB.swap(true, Ordering::AcqRel) {
                    AM_TAB_ENTERED_PENDING.store(true, Ordering::Release);
                }
                ACTIVE_CAT.store(u32::MAX, Ordering::Release);
                PENDING_DRILL_CAT.store(u32::MAX, Ordering::Release);
                TAB_BAR_VISIBLE.store(true, Ordering::Release);
            }
            return;
        }
        if prev_h != 0 && prev_h != hash && now.saturating_sub(prev_ms) <= 250 {
            let cur_active = ACTIVE_CAT.load(Ordering::Acquire);
            let last_back = LAST_BACK_MS.load(Ordering::Acquire);
            let last_cat_sel = LAST_CAT_SELECT_MS
                .load(Ordering::Acquire)
                .max(LAST_ANY_SELECT_MS.load(Ordering::Acquire));
            let backed_out = last_back > 0 && last_back > last_cat_sel;
            if cur_active == u32::MAX {
                ON_AM_TAB.store(true, Ordering::Release);
                TAB_BAR_VISIBLE.store(true, Ordering::Release);
                if am_idx != u32::MAX {
                    CUR_TAB.store(am_idx, Ordering::Release);
                }
            } else if backed_out
                || (now.saturating_sub(LAST_LEAF_RENDER_MS.load(Ordering::Acquire)) > 300
                    && now.saturating_sub(last_back) <= 1500)
            {
                // Confirmed backed out to the top-level Category list.
                LAST_CLOSED_CAT.store(cur_active, Ordering::Release);
                ACTIVE_CAT.store(u32::MAX, Ordering::Release);
                PENDING_DRILL_CAT.store(u32::MAX, Ordering::Release);
                LAST_LEAF_RENDER_CAT.store(u32::MAX, Ordering::Release);
                ON_AM_TAB.store(true, Ordering::Release);
                TAB_BAR_VISIBLE.store(true, Ordering::Release);
                AM_TAB_ENTERED_PENDING.store(true, Ordering::Release);
                if am_idx != u32::MAX {
                    CUR_TAB.store(am_idx, Ordering::Release);
                }
            }
        }
    }
}

/// Core state transition for `GET_CATALOG_SUBCATEGORIES(catalog, path, flags)`.
/// Returns `true` when the caller should re-sync live tab indices & visibility after `orig(...)`.
fn handle_cat_subcats(catalog: u32, count: u32, elems: [u32; 3], now: u64, show: bool) -> bool {
    if is_wardrobe_catalog(catalog) {
        if count == 1 && elems[0] == NODE_WARDROBE {
            let was_in = IN_WARDROBE.swap(true, Ordering::AcqRel);
            TAB_BAR_VISIBLE.store(true, Ordering::Release);
            CUR_TAB.store(0, Ordering::Release);
            ENTERED_CAT_AT_MS.store(0, Ordering::Release);
            LAST_LEAF_RENDER_MS.store(0, Ordering::Release);
            LAST_CAT_RENDER_HASH.store(0, Ordering::Release);
            leave_am_tab_at(true, now);
            crate::wardrobe_naked::on_wardrobe_preloaded();
            let prev_open = LAST_OPEN_MS.load(Ordering::Acquire);
            if !was_in || now.saturating_sub(prev_open) >= 2500 {
                LAST_OPEN_MS.store(now, Ordering::Release);
                WARDROBE_OPENED_PENDING.store(true, Ordering::Release);
            }
            return true;
        } else if count == 2 && elems[0] == NODE_WARDROBE && elems[1] == TXT_TAB_AM {
            let cur_cat = ACTIVE_CAT.load(Ordering::Acquire);
            let last_sw = LAST_TAB_SWITCH_MS.load(Ordering::Acquire);
            let last_back = LAST_BACK_MS.load(Ordering::Acquire);
            if cur_cat != u32::MAX {
                // CRITICAL: only leave `ACTIVE_CAT` if the user actually pressed Back or switched
                // tabs *after* entering `cur_cat`! Background `SHOP_MENU` refreshes right after
                // opening or equipping inside a category must NEVER wipe `ACTIVE_CAT`.
                let entered_at = ENTERED_CAT_AT_MS.load(Ordering::Acquire);
                if (last_back >= entered_at && now.saturating_sub(last_back) <= 1000)
                    || (last_sw >= entered_at && now.saturating_sub(last_sw) <= 600)
                {
                    LAST_CLOSED_CAT.store(cur_cat, Ordering::Release);
                    ACTIVE_CAT.store(u32::MAX, Ordering::Release);
                    PENDING_DRILL_CAT.store(u32::MAX, Ordering::Release);
                    LAST_LEAF_RENDER_CAT.store(u32::MAX, Ordering::Release);
                    TAB_BAR_VISIBLE.store(true, Ordering::Release);
                    ON_AM_TAB.store(true, Ordering::Release);
                    AM_TAB_ENTERED_PENDING.store(true, Ordering::Release);
                    if PREVIEW_DIRTY.swap(false, Ordering::AcqRel) {
                        post_restore(now.saturating_add(100));
                    }
                }
            } else if show
                && IN_WARDROBE.load(Ordering::Acquire)
                && (now.saturating_sub(last_sw) <= 1000
                    || (AM_TAB_IDX.load(Ordering::Acquire) != u32::MAX
                        && CUR_TAB.load(Ordering::Acquire) == AM_TAB_IDX.load(Ordering::Acquire)))
            {
                let am_idx = AM_TAB_IDX.load(Ordering::Acquire);
                if am_idx != u32::MAX {
                    CUR_TAB.store(am_idx, Ordering::Release);
                }
                TAB_BAR_VISIBLE.store(true, Ordering::Release);
                ON_AM_TAB.store(true, Ordering::Release);
                FOCUSED_IDX.store(0, Ordering::Release);
            }
        } else if count >= 3 && elems[0] == NODE_WARDROBE && elems[1] == TXT_TAB_AM {
            // Native catalog prefetches can arrive for several categories after a single
            // click. An explicit selection owns the transition. Repeated reads of an open
            // category must not reset focus or discard a pending preview either.
            if let Some(cat_idx) = decode_cat_hash(elems[2]) {
                let pending = PENDING_DRILL_CAT.load(Ordering::Acquire);
                let last_sel = LAST_ANY_SELECT_MS.load(Ordering::Acquire)
                    .max(LAST_CAT_SELECT_MS.load(Ordering::Acquire));
                let recover = pending == u32::MAX
                    && last_sel > LAST_BACK_MS.load(Ordering::Acquire)
                    && last_sel > LAST_TAB_SWITCH_MS.load(Ordering::Acquire)
                    && now.saturating_sub(last_sel) <= 1500;
                if (pending == cat_idx as u32 || recover)
                    && ACTIVE_CAT.compare_exchange(u32::MAX, cat_idx as u32, Ordering::AcqRel, Ordering::Acquire).is_ok()
                {
                    ON_AM_TAB.store(true, Ordering::Release);
                    PENDING_DRILL_CAT.store(u32::MAX, Ordering::Release);
                    TAB_BAR_VISIBLE.store(false, Ordering::Release);
                    FOCUSED_IDX.store(0, Ordering::Release);
                    PREVIEW_DIRTY.store(false, Ordering::Release);
                    ENTERED_CAT_AT_MS.store(now, Ordering::Release);
                }
            }
        } else if count == 2 && elems[0] == NODE_WARDROBE && (elems[1] == TXT_TAB_BS || elems[1] == TXT_TAB_MV) {
            // Flat 1-level top-level tab (`Body Studio` or `Mandy and Vicki`): leaves are directly
            // under the tab, and the top tab bar stays visible so RB/LB continue switching tabs!
            let last_sw = LAST_TAB_SWITCH_MS.load(Ordering::Acquire);
            let is_bs = elems[1] == TXT_TAB_BS;
            let target_tab = if is_bs {
                BS_TAB_IDX.load(Ordering::Acquire)
            } else {
                MV_TAB_IDX.load(Ordering::Acquire)
            };
            if show
                && IN_WARDROBE.load(Ordering::Acquire)
                && (now.saturating_sub(last_sw) <= 350
                    || (target_tab != u32::MAX && CUR_TAB.load(Ordering::Acquire) == target_tab))
            {
                if target_tab != u32::MAX {
                    CUR_TAB.store(target_tab, Ordering::Release);
                }
                TAB_BAR_VISIBLE.store(true, Ordering::Release);
                if is_bs {
                    enter_bs_tab(now);
                } else {
                    enter_mv_tab(now);
                }
            }
        } else if count >= 2 && elems[0] == NODE_WARDROBE && elems[1] != TXT_TAB_AM {
            let last_sw = LAST_TAB_SWITCH_MS.load(Ordering::Acquire);
            let last_back = LAST_BACK_MS.load(Ordering::Acquire);
            let last_sel = LAST_ANY_SELECT_MS.load(Ordering::Acquire);
            let bs_idx = BS_TAB_IDX.load(Ordering::Acquire);
            let mv_idx = MV_TAB_IDX.load(Ordering::Acquire);
            let cur_tab = CUR_TAB.load(Ordering::Acquire);
            let on_custom_flat = (bs_idx != u32::MAX && cur_tab == bs_idx)
                || (mv_idx != u32::MAX && cur_tab == mv_idx);
            if count >= 3 {
                // Only hide tab bar / leave AM on user-driven native drill-down (ignore pre-scans).
                if now.saturating_sub(last_sel) <= 1500 && !on_custom_flat {
                    TAB_BAR_VISIBLE.store(false, Ordering::Release);
                    leave_am_tab_at(true, now);
                }
            } else if (now.saturating_sub(last_sw) <= 350 || now.saturating_sub(last_back) <= 1000)
                && !on_custom_flat
            {
                // Never kick the user out of `Body Studio` / `Mandy and Vicki` due to GTA VI
                // pre-fetching an adjacent tab (e.g. `OUTFITS` / `ACCESSORIES`) 9 ms after switching!
                TAB_BAR_VISIBLE.store(true, Ordering::Release);
                leave_am_tab_at(true, now);
            }
        }
    } else if !ON_AM_TAB.load(Ordering::Acquire) && IN_WARDROBE.swap(false, Ordering::AcqRel) {
        TAB_BAR_VISIBLE.store(true, Ordering::Release);
        leave_am_tab_at(false, now);
    }
    false
}

/// Core `CHAN_SHOP_MENU` event handler shared by `hook_ui_push_event` and unit tests.
/// Returns `true` if the event MUST be swallowed (never forwarded to GTA VI's `SHOP_MENU` or
/// downstream hooks), `false` to pass through.
fn handle_shop_menu_event(ev: [u32; 6], now: u64, refresh_tabs: impl FnOnce()) -> bool {
    if !ENABLED.load(Ordering::Acquire) {
        return false;
    }

    // 1. Exit hotkey always closes our Wardrobe session cleanly.
    if (ev[0] == EV_ITEM_SELECTED && is_exit_hk(ev[2]))
        || (matches!(ev[0], EV_SCREEN_HOTKEY | EV_HOTKEY_ACTION)
            && (is_exit_hk(ev[1]) || is_exit_hk(ev[2])))
    {
        let was_in = IN_WARDROBE.swap(false, Ordering::AcqRel);
        leave_am_tab_at(false, now);
        crate::wardrobe_naked::on_wardrobe_exit(now);
        crate::mandy_vicki::on_wardrobe_exit(now);
        reset_session_state();
        if was_in {
            WARDROBE_EXITED_PENDING.store(true, Ordering::Release);
        }
        return false;
    }

    // 2. Top-level tab bar direct click/focus.
    if matches!(ev[0], EV_ITEM_SELECTED | EV_ITEM_FOCUSED) && ev[2] == TAB_GROUP_ID {
        LAST_TAB_SWITCH_MS.store(now, Ordering::Release);
        refresh_tabs();
        let am_idx = AM_TAB_IDX.load(Ordering::Acquire);
        let bs_idx = BS_TAB_IDX.load(Ordering::Acquire);
        let mv_idx = MV_TAB_IDX.load(Ordering::Acquire);
        TAB_BAR_VISIBLE.store(true, Ordering::Release);
        CUR_TAB.store(ev[1], Ordering::Release);
        crate::wardrobe_naked::on_tab_changed(ev[1], now);
        if IN_WARDROBE.load(Ordering::Acquire) {
            if am_idx != u32::MAX && ev[1] == am_idx {
                let prev_cat = ACTIVE_CAT.swap(u32::MAX, Ordering::AcqRel);
                if prev_cat == CAT_IDX_BS as u32 {
                    leave_bs_cleanup();
                } else if prev_cat == CAT_IDX_MV as u32 {
                    crate::mandy_vicki::on_mv_leave_tab(now);
                }
                if !ON_AM_TAB.swap(true, Ordering::AcqRel) {
                    AM_TAB_ENTERED_PENDING.store(true, Ordering::Release);
                }
                PENDING_DRILL_CAT.store(u32::MAX, Ordering::Release);
                LAST_LEAF_RENDER_CAT.store(u32::MAX, Ordering::Release);
                FOCUSED_IDX.store(0, Ordering::Release);
            } else if bs_idx != u32::MAX && ev[1] == bs_idx {
                enter_bs_tab(now);
            } else if mv_idx != u32::MAX && ev[1] == mv_idx {
                enter_mv_tab(now);
            } else {
                leave_am_tab_at(true, now);
                OUTFITS_FOCUSED_IDX.store(0, Ordering::Release);
            }
        }
        return false;
    }

    // 3. RB / LB tab switching.
    if matches!(ev[0], EV_TAB_NEXT | EV_TAB_PREV) {
        LAST_TAB_SWITCH_MS.store(now, Ordering::Release);
        refresh_tabs();
        let am_idx = AM_TAB_IDX.load(Ordering::Acquire);
        let bs_idx = BS_TAB_IDX.load(Ordering::Acquire);
        let mv_idx = MV_TAB_IDX.load(Ordering::Acquire);
        let total = TOTAL_TABS.load(Ordering::Acquire);
        let prev = CUR_TAB.load(Ordering::Acquire);
        let cur_active = ACTIVE_CAT.load(Ordering::Acquire);
        let tab_bar_can_switch = cur_active == u32::MAX
            || cur_active == CAT_IDX_BS as u32
            || cur_active == CAT_IDX_MV as u32;
        if IN_WARDROBE.load(Ordering::Acquire)
            && tab_bar_can_switch
            && total > 1
            && prev < total
        {
            TAB_BAR_VISIBLE.store(true, Ordering::Release);
            let next = if ev[0] == EV_TAB_NEXT {
                (prev + 1) % total
            } else {
                (prev + total - 1) % total
            };
            CUR_TAB.store(next, Ordering::Release);
            crate::wardrobe_naked::on_tab_changed(next, now);
            if am_idx != u32::MAX && next == am_idx {
                let prev_cat = ACTIVE_CAT.swap(u32::MAX, Ordering::AcqRel);
                if prev_cat == CAT_IDX_BS as u32 {
                    leave_bs_cleanup();
                } else if prev_cat == CAT_IDX_MV as u32 {
                    crate::mandy_vicki::on_mv_leave_tab(now);
                }
                if !ON_AM_TAB.swap(true, Ordering::AcqRel) {
                    AM_TAB_ENTERED_PENDING.store(true, Ordering::Release);
                }
                PENDING_DRILL_CAT.store(u32::MAX, Ordering::Release);
                LAST_LEAF_RENDER_CAT.store(u32::MAX, Ordering::Release);
                FOCUSED_IDX.store(0, Ordering::Release);
            } else if bs_idx != u32::MAX && next == bs_idx {
                enter_bs_tab(now);
            } else if mv_idx != u32::MAX && next == mv_idx {
                enter_mv_tab(now);
            } else {
                leave_am_tab_at(true, now);
                OUTFITS_FOCUSED_IDX.store(0, Ordering::Release);
            }
        }
        return false;
    }

    let is_back = (ev[0] == EV_ITEM_SELECTED && is_back_hk(ev[2]))
        || (matches!(ev[0], EV_SCREEN_HOTKEY | EV_HOTKEY_ACTION)
            && (is_back_hk(ev[1]) || is_back_hk(ev[2])));
    let is_select = (ev[0] == EV_ITEM_SELECTED && !is_back && ev[2] != TAB_GROUP_ID)
        || (matches!(ev[0], EV_SCREEN_HOTKEY | EV_HOTKEY_ACTION)
            && (is_select_hk(ev[1]) || is_select_hk(ev[2])));

    if IN_WARDROBE.load(Ordering::Acquire) {
        // Intercept our standalone `Outfits -> Naked` option verbatim via `wardrobe_naked`.
        if !ON_AM_TAB.load(Ordering::Acquire)
            && SHOW_NAKED_OUTFIT.load(Ordering::Acquire)
            && CUR_TAB.load(Ordering::Acquire) == OUTFITS_TAB_IDX.load(Ordering::Acquire)
        {
            if ev[0] == EV_ITEM_FOCUSED && ev[2] != TAB_GROUP_ID {
                OUTFITS_FOCUSED_IDX.store(ev[1], Ordering::Release);
                crate::wardrobe_naked::on_outfits_focus(ev[1] as usize, now);
            } else if is_back {
                crate::wardrobe_naked::on_outfits_back_or_exit(false, now);
            } else if is_select {
                let explicit_idx = (ev[0] == EV_ITEM_SELECTED).then_some(ev[1] as usize);
                if crate::wardrobe_naked::on_outfits_select(explicit_idx, now) {
                    EXTERNAL_WARDROBE_COMMIT.store(true, Ordering::Release);
                    return true;
                }
                // Fallback for unit-test / pre-scan path when `SHOP_ROOT` live scan isn't active.
                let naked_idx = NAKED_OUTFIT_IDX.load(Ordering::Acquire);
                let idx = if ev[0] == EV_ITEM_SELECTED {
                    ev[1]
                } else {
                    OUTFITS_FOCUSED_IDX.load(Ordering::Acquire)
                };
                if naked_idx != u32::MAX && idx == naked_idx {
                    let since_sel = now.saturating_sub(LAST_SELECT_MS.load(Ordering::Acquire));
                    if since_sel >= 160 {
                        LAST_SELECT_MS.store(now, Ordering::Release);
                        NAKED_PENDING.store(true, Ordering::Release);
                    }
                    return true;
                }
            }
        }
        if is_back {
            LAST_BACK_MS.store(now, Ordering::Release);
            if !ON_AM_TAB.load(Ordering::Acquire) {
                // Never leave `TAB_BAR_VISIBLE` stuck `false` after backing out of a native tab!
                TAB_BAR_VISIBLE.store(true, Ordering::Release);
            }
        } else if is_select {
            LAST_ANY_SELECT_MS.store(now, Ordering::Release);
            if !ON_AM_TAB.load(Ordering::Acquire) {
                if CUR_TAB.load(Ordering::Acquire) != OUTFITS_TAB_IDX.load(Ordering::Acquire) {
                    crate::wardrobe_naked::on_other_clothing_selected();
                }
                // User selected something inside a non-AM Wardrobe tab (`Outfits`,
                // external `Mandy and Vicki`, vanilla clothing, external `Body Studio`): clear any
                // earlier AM exit-preserve snapshot so exiting Wardrobe NEVER clobbers their latest choice!
                EXTERNAL_WARDROBE_COMMIT.store(true, Ordering::Release);
            }
        }
    }

    if !ON_AM_TAB.load(Ordering::Acquire) {
        return false;
    }

    let active_cat = ACTIVE_CAT.load(Ordering::Acquire);
    if active_cat == u32::MAX {
        // Top-level Category list inside `"Appearance Menu"`:
        // record the category index being opened and pass Select through so GTA VI opens the submenu.
        match ev[0] {
            EV_ITEM_FOCUSED if ev[2] != TAB_GROUP_ID => {
                FOCUSED_IDX.store(ev[1], Ordering::Release);
            }
            _ if is_back => {
                leave_am_tab_at(true, now);
            }
            _ if is_select => {
                // Guard against GTA VI firing a paired `EV_SCREEN_HOTKEY(HK_SELECT)` 0–20 ms after
                // `EV_ITEM_SELECTED(ci)` overwriting `PENDING_DRILL_CAT` with a stale `FOCUSED_IDX`.
                let prev_pending = PENDING_DRILL_CAT.load(Ordering::Acquire);
                let prev_sel_ms = LAST_CAT_SELECT_MS.load(Ordering::Acquire);
                if prev_pending == u32::MAX || now.saturating_sub(prev_sel_ms) >= 120 {
                    let cat_n = CAT_COUNT.load(Ordering::Acquire);
                    let ci = if ev[0] == EV_ITEM_SELECTED && ev[1] < cat_n {
                        ev[1]
                    } else {
                        FOCUSED_IDX.load(Ordering::Acquire)
                    };
                    if ci < cat_n {
                        PENDING_DRILL_CAT.store(ci, Ordering::Release);
                    }
                    LAST_CAT_SELECT_MS.store(now, Ordering::Release);
                }
            }
            _ => {}
        }
        return false;
    }

    if (active_cat as usize) < MAX_CATS {
        // Inside a browsable Category submenu (`active_cat`) or flat top-level tab (`BS` / `MV`):
        // Select ALWAYS swallows so GTA VI's `SHOP_MENU` can NEVER drill into our synthetic leaf's
        // borrowed `pool_ptr` store screen (e.g. `thin strapped crop tank` color choice UI!).
        let count = CAT_LEAF_COUNTS[active_cat as usize].load(Ordering::Acquire);
        let is_bs = active_cat == CAT_IDX_BS as u32;
        let is_mv = active_cat == CAT_IDX_MV as u32;
        match ev[0] {
            EV_ITEM_FOCUSED if ev[2] != TAB_GROUP_ID => {
                if ev[1] < count {
                    if is_bs {
                        // Body Studio: track focused slider row immediately with zero debounce!
                        FOCUSED_IDX.store(ev[1], Ordering::Release);
                    } else if is_mv {
                        // Mandy and Vicki: verbatim `bbc-mods` live atomic outfit preview on focus!
                        FOCUSED_IDX.store(ev[1], Ordering::Release);
                        crate::mandy_vicki::on_mv_focus(ev[1] as usize, now);
                    } else if now.saturating_sub(LAST_SELECT_MS.load(Ordering::Acquire)) >= 350 {
                        FOCUSED_IDX.store(ev[1], Ordering::Release);
                        PREVIEW_DIRTY.store(true, Ordering::Release);
                        post_preview(pack_idx(active_cat, ev[1]), now.saturating_add(120));
                    }
                }
            }
            EV_SCREEN_HOTKEY | EV_HOTKEY_ACTION
                if is_bs && (is_adjust_hk(ev[1]) || is_adjust_hk(ev[2])) =>
            {
                let prev_step = BS_LR_LAST_STEP_MS.load(Ordering::Acquire);
                if now.saturating_sub(prev_step) >= 50 {
                    BS_LR_LAST_STEP_MS.store(now, Ordering::Release);
                    let row = FOCUSED_IDX.load(Ordering::Acquire) as usize;
                    if row < MAX_FLAT_TAB_LEAVES {
                        let dir: u32 = if (ev[3] as i32) < 0 { 1 } else { 2 };
                        BS_STEP_PENDING.store(((row as u32) << 8) | dir, Ordering::Release);
                    }
                }
                return true;
            }
            EV_SCREEN_HOTKEY | EV_HOTKEY_ACTION
                if is_bs && (is_option_hk(ev[1]) || is_option_hk(ev[2])) =>
            {
                BS_QUICK_SAVE_PENDING.store(true, Ordering::Release);
                return true;
            }
            EV_SCREEN_HOTKEY | EV_HOTKEY_ACTION
                if is_bs && (is_extra_option_hk(ev[1]) || is_extra_option_hk(ev[2])) =>
            {
                let row = FOCUSED_IDX.load(Ordering::Acquire);
                if (row as usize) < MAX_FLAT_TAB_LEAVES {
                    BS_RESET_ROW_PENDING.store(row, Ordering::Release);
                }
                return true;
            }
            _ if is_back => {
                if is_bs || is_mv {
                    // Top-level 1-level flat tab (`Body Studio` or `Mandy and Vicki`):
                    // Back exits the Wardrobe cleanly after restoring any uncommitted hover preview.
                    leave_am_tab_at(true, now);
                    crate::wardrobe_naked::on_outfits_back_or_exit(false, now);
                } else {
                    LAST_CLOSED_CAT.store(active_cat, Ordering::Release);
                    ACTIVE_CAT.store(u32::MAX, Ordering::Release);
                    PENDING_DRILL_CAT.store(u32::MAX, Ordering::Release);
                    LAST_LEAF_RENDER_CAT.store(u32::MAX, Ordering::Release);
                    TAB_BAR_VISIBLE.store(true, Ordering::Release);
                    FOCUSED_IDX.store(0, Ordering::Release);
                    AM_TAB_ENTERED_PENDING.store(true, Ordering::Release);
                    if PREVIEW_DIRTY.swap(false, Ordering::AcqRel) {
                        post_restore(now.saturating_add(100));
                    }
                }
            }
            _ if is_select => {
                let entered_at = ENTERED_CAT_AT_MS.load(Ordering::Acquire);
                let since_enter = now.saturating_sub(entered_at);
                let since_sel = now.saturating_sub(LAST_SELECT_MS.load(Ordering::Acquire));
                let idx = if ev[0] == EV_ITEM_SELECTED && ev[1] < count {
                    ev[1]
                } else {
                    FOCUSED_IDX.load(Ordering::Acquire)
                };
                if since_enter >= 200 && since_sel >= 160 && idx < count {
                    LAST_SELECT_MS.store(now, Ordering::Release);
                    PREVIEW_DIRTY.store(false, Ordering::Release);
                    if is_mv {
                        // Commit directly via verbatim `bbc-mods` atomic composer AND also post
                        // `Commit` for telemetry / non-Windows unit tests!
                        crate::mandy_vicki::on_mv_select(idx as usize, now);
                        EXTERNAL_WARDROBE_COMMIT.store(true, Ordering::Release);
                        post_commit(pack_idx(active_cat, idx));
                    } else {
                        post_commit(pack_idx(active_cat, idx));
                    }
                }
                // Always swallow Select inside any Appearance Menu / Body Studio / Mandy & Vicki leaf!
                return true;
            }
            _ => {}
        }
    }
    false
}

/// Pure label lookup helper shared by `hook_text_lookup` and unit tests.
pub extern "system" fn lookup_local_label(hash: u32) -> *const u8 {
    if (hash & TXT_NAMESPACE_MASK) != TXT_TAB_AM {
        return core::ptr::null();
    }
    let slot = (hash & 0x7FF) as usize;
    if slot >= LABEL_SLOTS || !LABEL_READY[slot].load(Ordering::Acquire) {
        return core::ptr::null();
    }
    // SAFETY: `LABEL_BUF[slot]` is static, null-terminated, and written before `LABEL_READY[slot]` Release.
    unsafe { (*core::ptr::addr_of!(LABEL_BUF))[slot].as_ptr() }
}

/// Builds a concise, ASCII-safe display label for a native wardrobe row (max 56 chars; strips
/// `<` and `>` because GTA VI's Scaleform text parser interprets angle brackets as XML tags).
pub fn format_row_label(prefix: &str, name: &str) -> String {
    let mut out = String::new();
    if !prefix.is_empty() {
        out.push_str(prefix);
        out.push_str(": ");
    }
    let max_body = 56usize.saturating_sub(out.len()).max(16);
    let clean: String = name
        .chars()
        .filter(|&c| c >= ' ' && c != '\x7f' && c != '<' && c != '>')
        .take(max_body)
        .collect();
    out.push_str(clean.trim());
    if out.is_empty() {
        out.push_str("Item");
    }
    out
}

#[cfg(all(not(test), target_os = "windows", target_arch = "x86_64"))]
mod runtime {
    use super::*;
    use alloc::boxed::Box;
    use alloc::format;
    use core::ffi::c_void;
    use viper_rt::hooks;
    use viper_rt::sys;
    use viper_rt::win32::{
        self, MEM_COMMIT, MEM_RESERVE, PAGE_EXECUTE_READ, PAGE_EXECUTE_READWRITE, PAGE_READWRITE,
    };

    // Verified GTA VI 1.0.2.1 Wardrobe / SHOP_MENU & outfit composer RVAs & PIC prologues (0 RIP-relative bytes!).
    const RVA_CATALOG_TREE: usize = 0x0ABB_8E50;
    const RVA_CAT_FIND_ROOT: usize = 0x05EB_BD30;
    const RVA_CAT_SUBCATS: u32 = 0x03E9_B500;
    const RVA_UI_PUSH_EVENT: u32 = 0x01B9_6760;
    const RVA_TEXT_LOOKUP: u32 = 0x0375_D280;
    const RVA_REQ_ADD: u32 = 0x01D8_E120;
    const RVA_UI_MGR_PTR: usize = 0x09E2_4DA8;
    const RVA_UI_EVENT: u32 = 0x056B_6B10;
    const RVA_UI_REPLY: u32 = 0x0230_C540;
    const RVA_UI_LIST_CHANGED: u32 = 0x044D_1230;
    const RVA_UI_LIST_ADD: u32 = 0x044D_13A0;
    const RVA_UI_LIST_REFRESH: u32 = 0x044D_14C0;
    const RVA_UI_REFRESH_FIELD: usize = 0x044D_1200;
    const RVA_UI_REFRESH_OBJECT: usize = 0x044D_11D0;
    const RVA_NATIVES_LOCK_FN: usize = 0x0000_4B40;
    const RVA_NATIVES_UNLOCK_FN: usize = 0x04D9_DAB0;
    const RVA_NATIVES_LOCK_OBJ: usize = 0x0AAD_44E0;

    const PROLOGUE_UI_EVENT: &[u8] = &[0x41, 0x56, 0x56, 0x57, 0x53];
    const PROLOGUE_UI_REPLY: &[u8] = &[0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x40];
    const PROLOGUE_UI_LIST_CHANGED: &[u8] = &[0x41, 0x56, 0x56, 0x57, 0x55];
    const PROLOGUE_UI_LIST_OP: &[u8] = &[0x41, 0x56, 0x56, 0x57, 0x53];
    const PROLOGUE_UI_REFRESH: &[u8] = &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x48, 0x89];
    const PROLOGUE_NATIVES_UNLOCK: &[u8] = &[0x48, 0x8B, 0x01, 0xFF, 0x49, 0x10];

    // 16-byte PIC prologue at `0x143E9B500` (all pushes + `sub rsp, 0x58`).
    const PROLOGUE_CAT_SUBCATS: &[u8] = &[
        0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC,
        0x58,
    ];
    // 19-byte PIC prologue at `0x141B96760` (all pushes + `sub rsp, 0x178`).
    const PROLOGUE_UI_PUSH_EVENT: &[u8] = &[
        0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xEC,
        0x78, 0x01, 0x00, 0x00,
    ];
    // 12-byte PIC prologue at `0x14375D280` (`push rsi; push rdi; push rbx; sub rsp, 0x40; xor r9d,r9d; xor esi,esi`).
    // Matches `bbc-mods` (`pause_entries.rs` / `vi_body`) byte-for-byte with 0 RIP-relative ops!
    const PROLOGUE_TEXT_LOOKUP: &[u8] = &[
        0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x40, 0x45, 0x31, 0xC9, 0x31, 0xF6,
    ];
    // 19-byte PIC prologue at `0x141D8E120` (all pushes + `sub rsp, 0x28; mov rsi, rcx`).
    const PROLOGUE_REQ_ADD: &[u8] = &[
        0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC,
        0x28, 0x48, 0x89, 0xCE,
    ];

    // Verified GTA VI 1.0.2.1 `CatalogNode.meta` defaults (also borrowed dynamically from `NODE_TOPS`).
    const FALLBACK_TAB_META: [u8; 13] = [0x24, 0x5C, 0xEE, 0xBA, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    const FALLBACK_SUBCAT_META: [u8; 13] = [0x34, 0xE4, 0xFD, 0xB9, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    const FALLBACK_LEAF_META: [u8; 13] = [0x9A, 0x4F, 0xBA, 0x89, 0, 0, 0, 0, 0, 0, 0, 0, 0];

    // Donor vanilla node hashes verified against GTA VI 1.0.2.1.
    const NODE_OUTFITS: u32 = 0x0EBA_FD9B;
    const NODE_ONE_PIECES: u32 = 0xA907_7E07;
    const NODE_TOPS: u32 = 0xF037_FB2C;

    const LABEL_TEXT_WORD_MASK: u64 = 1u64 << 10; // +0x28: Scaleform `shop_item.LabelText` hash field

    #[derive(Clone, Copy)]
    struct LiveShopItem {
        root_hash: u32,
        is_object: bool,
        addr: usize,
        expected_hdr: u64,
        word_mask: u64,
        list_obj: usize,
        list_index: u32,
    }

    #[inline]
    const fn empty_live_item() -> LiveShopItem {
        LiveShopItem {
            root_hash: 0,
            is_object: false,
            addr: 0,
            expected_hdr: 0,
            word_mask: 0,
            list_obj: 0,
            list_index: u32::MAX,
        }
    }

    static ORIG_CAT_SUBCATS: AtomicUsize = AtomicUsize::new(0);
    static ORIG_UI_PUSH_EVENT: AtomicUsize = AtomicUsize::new(0);
    static ORIG_TEXT_LOOKUP: AtomicUsize = AtomicUsize::new(0);
    static ORIG_REQ_ADD: AtomicUsize = AtomicUsize::new(0);
    static IN_OUR_UI_REFRESH: AtomicBool = AtomicBool::new(false);
    static IN_FLUSH_REDRAW: AtomicBool = AtomicBool::new(false);

    static HAVE_REFRESH_FIELD: AtomicBool = AtomicBool::new(false);
    static HAVE_REFRESH_OBJECT: AtomicBool = AtomicBool::new(false);
    static HAVE_LIST_CHANGED: AtomicBool = AtomicBool::new(false);
    static HAVE_NATIVES_UNLOCK: AtomicBool = AtomicBool::new(false);

    static SHOP_CTX: AtomicUsize = AtomicUsize::new(0);
    static LIVE_LIST_OBJ: AtomicUsize = AtomicUsize::new(0);
    static LIVE_LIST_FIELD: AtomicUsize = AtomicUsize::new(0);
    static LIVE_LIST_ROOT_OFF: AtomicUsize = AtomicUsize::new(usize::MAX);
    static LOGGED_FIRST_ROW: AtomicBool = AtomicBool::new(false);
    static LOGGED_RESCAN_SUMMARY: AtomicBool = AtomicBool::new(false);
    static LOGGED_LIVE_REDRAW: AtomicBool = AtomicBool::new(false);

    static LIVE_ITEMS: crate::upstream_rva::TryMutex<[LiveShopItem; MAX_FLAT_TAB_LEAVES]> =
        crate::upstream_rva::TryMutex::new([empty_live_item(); MAX_FLAT_TAB_LEAVES]);

    #[unsafe(no_mangle)]
    static VIPER_AM_ORIG_UI_EVENT: AtomicUsize = AtomicUsize::new(0);
    #[unsafe(no_mangle)]
    static VIPER_AM_ORIG_UI_REPLY: AtomicUsize = AtomicUsize::new(0);
    #[unsafe(no_mangle)]
    static VIPER_AM_ORIG_LIST_CHANGED: AtomicUsize = AtomicUsize::new(0);
    #[unsafe(no_mangle)]
    static VIPER_AM_ORIG_LIST_ADD: AtomicUsize = AtomicUsize::new(0);
    #[unsafe(no_mangle)]
    static VIPER_AM_ORIG_LIST_REFRESH: AtomicUsize = AtomicUsize::new(0);

    unsafe extern "C" {
        fn viper_am_ui_event_stub();
        fn viper_am_ui_reply_stub();
        fn viper_am_list_changed_stub();
        fn viper_am_list_add_stub();
        fn viper_am_list_refresh_stub();
    }

    core::arch::global_asm!(
        ".p2align 4",
        ".globl viper_am_ui_event_stub",
        "viper_am_ui_event_stub:",
        "push rcx", "push rdx", "push r8", "push r9", "push rax", "push r10", "push r11",
        "sub rsp, 0x60",
        "movups [rsp + 0x20], xmm0", "movups [rsp + 0x30], xmm1",
        "movups [rsp + 0x40], xmm2", "movups [rsp + 0x50], xmm3",
        "mov rcx, rdx",
        "mov rdx, r8",
        "call {event_cb}",
        "movups xmm0, [rsp + 0x20]", "movups xmm1, [rsp + 0x30]",
        "movups xmm2, [rsp + 0x40]", "movups xmm3, [rsp + 0x50]",
        "add rsp, 0x60",
        "pop r11", "pop r10", "pop rax", "pop r9", "pop r8", "pop rdx", "pop rcx",
        "jmp qword ptr [rip + VIPER_AM_ORIG_UI_EVENT]",

        ".p2align 4",
        ".globl viper_am_ui_reply_stub",
        "viper_am_ui_reply_stub:",
        "push rcx", "push rdx", "push r8", "push r9", "push rax", "push r10", "push r11",
        "sub rsp, 0x60",
        "movups [rsp + 0x20], xmm0", "movups [rsp + 0x30], xmm1",
        "movups [rsp + 0x40], xmm2", "movups [rsp + 0x50], xmm3",
        "mov rcx, rdx",
        "mov rdx, r8",
        "call {reply_cb}",
        "movups xmm0, [rsp + 0x20]", "movups xmm1, [rsp + 0x30]",
        "movups xmm2, [rsp + 0x40]", "movups xmm3, [rsp + 0x50]",
        "add rsp, 0x60",
        "pop r11", "pop r10", "pop rax", "pop r9", "pop r8", "pop rdx", "pop rcx",
        "jmp qword ptr [rip + VIPER_AM_ORIG_UI_REPLY]",

        ".p2align 4",
        ".globl viper_am_list_changed_stub",
        "viper_am_list_changed_stub:",
        "push rcx", "push rdx", "push r8", "push r9", "push rax", "push r10", "push r11",
        "sub rsp, 0x60",
        "movups [rsp + 0x20], xmm0", "movups [rsp + 0x30], xmm1",
        "movups [rsp + 0x40], xmm2", "movups [rsp + 0x50], xmm3",
        "mov r9d, 5",
        "call {list_cb}",
        "movups xmm0, [rsp + 0x20]", "movups xmm1, [rsp + 0x30]",
        "movups xmm2, [rsp + 0x40]", "movups xmm3, [rsp + 0x50]",
        "add rsp, 0x60",
        "pop r11", "pop r10", "pop rax", "pop r9", "pop r8", "pop rdx", "pop rcx",
        "jmp qword ptr [rip + VIPER_AM_ORIG_LIST_CHANGED]",

        ".p2align 4",
        ".globl viper_am_list_add_stub",
        "viper_am_list_add_stub:",
        "push rcx", "push rdx", "push r8", "push r9", "push rax", "push r10", "push r11",
        "sub rsp, 0x60",
        "movups [rsp + 0x20], xmm0", "movups [rsp + 0x30], xmm1",
        "movups [rsp + 0x40], xmm2", "movups [rsp + 0x50], xmm3",
        "xor r8d, r8d",
        "mov r9d, 1",
        "call {list_cb}",
        "movups xmm0, [rsp + 0x20]", "movups xmm1, [rsp + 0x30]",
        "movups xmm2, [rsp + 0x40]", "movups xmm3, [rsp + 0x50]",
        "add rsp, 0x60",
        "pop r11", "pop r10", "pop rax", "pop r9", "pop r8", "pop rdx", "pop rcx",
        "jmp qword ptr [rip + VIPER_AM_ORIG_LIST_ADD]",

        ".p2align 4",
        ".globl viper_am_list_refresh_stub",
        "viper_am_list_refresh_stub:",
        "push rcx", "push rdx", "push r8", "push r9", "push rax", "push r10", "push r11",
        "sub rsp, 0x60",
        "movups [rsp + 0x20], xmm0", "movups [rsp + 0x30], xmm1",
        "movups [rsp + 0x40], xmm2", "movups [rsp + 0x50], xmm3",
        "xor r8d, r8d",
        "mov r9d, 2",
        "call {list_cb}",
        "movups xmm0, [rsp + 0x20]", "movups xmm1, [rsp + 0x30]",
        "movups xmm2, [rsp + 0x40]", "movups xmm3, [rsp + 0x50]",
        "add rsp, 0x60",
        "pop r11", "pop r10", "pop rax", "pop r9", "pop r8", "pop rdx", "pop rcx",
        "jmp qword ptr [rip + VIPER_AM_ORIG_LIST_REFRESH]",

        event_cb = sym on_ui_event_cb,
        reply_cb = sym on_ui_reply_cb,
        list_cb = sym on_ui_list_cb,
    );

    pub(super) fn have_refresh_field() -> bool {
        HAVE_REFRESH_FIELD.load(Ordering::Relaxed)
    }
    pub(super) fn have_refresh_object() -> bool {
        HAVE_REFRESH_OBJECT.load(Ordering::Relaxed)
    }
    pub(super) fn have_list_changed() -> bool {
        HAVE_LIST_CHANGED.load(Ordering::Relaxed)
    }
    pub(super) fn have_natives_unlock() -> bool {
        HAVE_NATIVES_UNLOCK.load(Ordering::Relaxed)
    }
    pub(super) fn set_in_our_refresh(v: bool) {
        IN_OUR_UI_REFRESH.store(v, Ordering::Release);
    }

    pub(super) fn is_game_window_focused() -> bool {
        // Resolve `GetForegroundWindow`, `GetWindowThreadProcessId`, `GetCurrentProcessId` lazily
        // via PEB exports (zero Windows imports!).
        static INIT: AtomicBool = AtomicBool::new(false);
        static FN_GET_FG: AtomicUsize = AtomicUsize::new(0);
        static FN_GET_WTPID: AtomicUsize = AtomicUsize::new(0);
        static FN_GET_CPID: AtomicUsize = AtomicUsize::new(0);
        if !INIT.swap(true, Ordering::AcqRel) {
            unsafe {
                if let Some(p) = win32::resolve_proc("user32.dll", "GetForegroundWindow") {
                    FN_GET_FG.store(p as usize, Ordering::Release);
                }
                if let Some(p) = win32::resolve_proc("user32.dll", "GetWindowThreadProcessId") {
                    FN_GET_WTPID.store(p as usize, Ordering::Release);
                }
                if let Some(p) = win32::resolve_proc("kernel32.dll", "GetCurrentProcessId") {
                    FN_GET_CPID.store(p as usize, Ordering::Release);
                }
            }
        }
        let fg_p = FN_GET_FG.load(Ordering::Acquire);
        let wt_p = FN_GET_WTPID.load(Ordering::Acquire);
        let cp_p = FN_GET_CPID.load(Ordering::Acquire);
        if fg_p == 0 || wt_p == 0 || cp_p == 0 {
            return true;
        }
        unsafe {
            let get_fg: extern "win64" fn() -> usize = core::mem::transmute(fg_p);
            let get_wtpid: extern "win64" fn(usize, *mut u32) -> u32 = core::mem::transmute(wt_p);
            let get_cpid: extern "win64" fn() -> u32 = core::mem::transmute(cp_p);
            let fg = get_fg();
            if fg == 0 {
                return true;
            }
            let mut pid = 0u32;
            get_wtpid(fg, &mut pid);
            pid == 0 || pid == get_cpid()
        }
    }

    #[inline]
    fn read_safe<T: Copy>(at: usize) -> Option<T> {
        crate::upstream_rva::read_safe::<T>(at)
    }

    #[inline]
    fn current_row_hash(i: usize) -> u32 {
        let h = BS_ROW_HASH[i].load(Ordering::Acquire);
        if h != 0 { h } else { bs_row_hash(i, false) }
    }

    pub(super) fn clear_live_items() {
        LIVE_LIST_OBJ.store(0, Ordering::Release);
        LIVE_LIST_FIELD.store(0, Ordering::Release);
        LIVE_LIST_ROOT_OFF.store(usize::MAX, Ordering::Release);
        if let Some(mut items) = LIVE_ITEMS.try_lock() {
            for it in items.iter_mut() {
                *it = empty_live_item();
            }
        }
    }

    #[inline]
    fn has_valid_live_list_for_ctx(ctx_hint: usize) -> bool {
        let list_obj = LIVE_LIST_OBJ.load(Ordering::Acquire);
        let root_off = LIVE_LIST_ROOT_OFF.load(Ordering::Acquire);
        if list_obj == 0 || root_off == usize::MAX {
            return false;
        }
        if let Some((_, live_root, _)) = resolve_live_shop_root(ctx_hint) {
            if (0x1_0000_0000..0x7FFF_FFFF_FFFF).contains(&live_root) {
                return read_safe::<usize>(live_root + root_off) == Some(list_obj);
            }
        }
        let list_field = LIVE_LIST_FIELD.load(Ordering::Acquire);
        list_field != 0 && read_safe::<usize>(list_field) == Some(list_obj)
    }

    #[inline]
    fn has_valid_live_list() -> bool {
        has_valid_live_list_for_ctx(0)
    }

    #[inline]
    fn item_quality(it: LiveShopItem) -> u8 {
        if it.addr == 0 || it.word_mask == 0 {
            return 0;
        }
        let has_list = valid_ptr(it.list_obj) && it.list_index != u32::MAX;
        let has_label_off = (it.word_mask & LABEL_TEXT_WORD_MASK) != 0;
        match (has_list, has_label_off) {
            (true, true) => 4,
            (true, false) => 2,
            (false, true) => 3,
            (false, false) => 1,
        }
    }

    fn inspect_shop_item_obj(
        root_hash: u32,
        addr: usize,
        list_obj: usize,
        list_index: u32,
    ) -> Option<(usize, LiveShopItem)> {
        if !valid_ptr(addr) {
            return None;
        }
        let mut words = [0u32; 64];
        let n_words = if let Some(w64) = read_safe::<[u32; 64]>(addr) {
            words = w64;
            64
        } else if let Some(w16) = read_safe::<[u32; 16]>(addr) {
            words[..16].copy_from_slice(&w16);
            16
        } else {
            return None;
        };

        let mut matched_row: Option<usize> = None;
        let mut word_mask: u64 = 0;
        for wi in 0..n_words {
            if let Some(ri) = decode_bs_row_hash(words[wi]) {
                match matched_row {
                    None => {
                        matched_row = Some(ri);
                        word_mask |= 1u64 << wi;
                    }
                    Some(prev) if prev == ri => {
                        word_mask |= 1u64 << wi;
                    }
                    _ => {}
                }
            }
        }
        let ri = matched_row?;
        let hdr = read_safe::<u64>(addr)?;
        Some((
            ri,
            LiveShopItem {
                root_hash,
                is_object: true,
                addr,
                expected_hdr: hdr,
                word_mask,
                list_obj,
                list_index,
            },
        ))
    }

    fn collect_script_list_rows(
        root_hash: u32,
        list_ptr: usize,
        depth: u8,
        budget: &mut usize,
        out: &mut [LiveShopItem; MAX_FLAT_TAB_LEAVES],
    ) -> usize {
        if depth > 3 || *budget == 0 || !(0x1_0000_0000..0x7FFF_FFFF_FFFF).contains(&list_ptr) {
            return 0;
        }
        *budget -= 1;
        let mut hits = 0usize;
        let record = |out: &mut [LiveShopItem; MAX_FLAT_TAB_LEAVES], ri: usize, cand: LiveShopItem| {
            if item_quality(cand) >= item_quality(out[ri]) {
                out[ri] = cand;
            }
        };

        if let (Some(elems_ptr), Some(cnt), Some(cap)) = (
            read_safe::<usize>(list_ptr + 0x08),
            read_safe::<u32>(list_ptr + 0x10),
            read_safe::<u32>(list_ptr + 0x14),
        ) {
            if (0x1_0000_0000..0x7FFF_FFFF_FFFF).contains(&elems_ptr)
                && (1..=64).contains(&cnt)
                && cap >= cnt
                && cap <= 256
            {
                let n = (cnt as usize).min(64);
                let has_arr_hdr = read_safe::<u32>(elems_ptr + 0x08).is_some_and(|x| x >= cnt && x <= 256)
                    && read_safe::<u32>(elems_ptr + 0x0C).is_some_and(|c| c >= cnt && c <= 256);
                let candidates: &[usize] = if has_arr_hdr {
                    &[elems_ptr + 0x28, elems_ptr]
                } else {
                    &[elems_ptr, elems_ptr + 0x28]
                };
                for &data_base in candidates {
                    let mut base_hits = 0usize;
                    for k in 0..n {
                        if let Some(elem) = read_safe::<usize>(data_base + k * 8) {
                            if (0x1_0000_0000..0x7FFF_FFFF_FFFF).contains(&elem) {
                                if let Some((ri, item)) = inspect_shop_item_obj(root_hash, elem, list_ptr, k as u32) {
                                    record(out, ri, item);
                                    base_hits += 1;
                                }
                            }
                        }
                    }
                    if base_hits > 0 {
                        hits += base_hits;
                        return hits;
                    }
                    if depth < 2 {
                        for k in 0..n {
                            if *budget == 0 {
                                break;
                            }
                            if let Some(elem) = read_safe::<usize>(data_base + k * 8) {
                                if (0x1_0000_0000..0x7FFF_FFFF_FFFF).contains(&elem) {
                                    if let Some(qs) = read_safe::<[usize; 12]>(elem) {
                                        for &q in &qs[1..] {
                                            if *budget == 0 {
                                                break;
                                            }
                                            if (0x1_0000_0000..0x7FFF_FFFF_FFFF).contains(&q) {
                                                if let Some((ri, item)) =
                                                    inspect_shop_item_obj(root_hash, q, list_ptr, k as u32)
                                                {
                                                    record(out, ri, item);
                                                    base_hits += 1;
                                                } else {
                                                    base_hits += collect_script_list_rows(
                                                        root_hash,
                                                        q,
                                                        depth + 1,
                                                        budget,
                                                        out,
                                                    );
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    if base_hits > 0 {
                        hits += base_hits;
                        return hits;
                    }
                }
            }
        }

        if let (Some(cnt), Some(cap)) = (read_safe::<u32>(list_ptr + 0x08), read_safe::<u32>(list_ptr + 0x0C)) {
            if (1..=64).contains(&cnt) && cap >= cnt && cap <= 128 {
                let n = (cnt as usize).min(64);
                for k in 0..n {
                    if let Some(elem) = read_safe::<usize>(list_ptr + 0x28 + k * 8) {
                        if (0x1_0000_0000..0x7FFF_FFFF_FFFF).contains(&elem) {
                            if let Some((ri, item)) = inspect_shop_item_obj(root_hash, elem, list_ptr, k as u32) {
                                record(out, ri, item);
                                hits += 1;
                            } else if let Some(inner) = read_safe::<usize>(elem + 0x08) {
                                if (0x1_0000_0000..0x7FFF_FFFF_FFFF).contains(&inner) {
                                    if let Some((ri, item)) =
                                        inspect_shop_item_obj(root_hash, inner, list_ptr, k as u32)
                                    {
                                        record(out, ri, item);
                                        hits += 1;
                                    }
                                }
                            }
                        }
                    }
                }
                if hits > 0 {
                    return hits;
                }
            }
        }

        if depth < 2 {
            if let Some(qs) = read_safe::<[usize; 8]>(list_ptr) {
                for &q in &qs[1..] {
                    if *budget == 0 {
                        break;
                    }
                    if (0x1_0000_0000..0x7FFF_FFFF_FFFF).contains(&q) {
                        if let Some((ri, item)) = inspect_shop_item_obj(root_hash, q, list_ptr, u32::MAX) {
                            record(out, ri, item);
                            hits += 1;
                        } else {
                            hits += collect_script_list_rows(root_hash, q, depth + 1, budget, out);
                        }
                    }
                }
            }
        }
        hits
    }

    fn scan_and_capture(
        is_object: bool,
        root_hash: u32,
        addr: usize,
        allow_write: bool,
        list_obj: usize,
        list_index: u32,
    ) -> bool {
        if !valid_ptr(addr) {
            return false;
        }
        if has_valid_live_list() {
            let primary = LIVE_LIST_OBJ.load(Ordering::Acquire);
            if list_obj != primary {
                return false;
            }
        }
        if !is_object {
            if let Some(w0) = read_safe::<u32>(addr) {
                if let Some(ri) = decode_bs_row_hash(w0) {
                    let ctx = current_script_ctx();
                    if ctx != 0 {
                        SHOP_CTX.store(ctx, Ordering::Release);
                    }
                    let neighbor = read_safe::<u32>(addr + 4).unwrap_or(0) as u64;
                    let cand = LiveShopItem {
                        root_hash,
                        is_object: false,
                        addr,
                        expected_hdr: neighbor,
                        word_mask: 1,
                        list_obj,
                        list_index,
                    };
                    if let Some(mut items) = LIVE_ITEMS.try_lock() {
                        let prev = items[ri];
                        let prev_live = prev.addr != 0
                            && (!prev.is_object || read_safe::<u64>(prev.addr) == Some(prev.expected_hdr));
                        if !prev_live || item_quality(cand) >= item_quality(prev) {
                            items[ri] = cand;
                        }
                    }
                    if allow_write {
                        let want_h = current_row_hash(ri);
                        if w0 != want_h {
                            unsafe { (addr as *mut u32).write_unaligned(want_h) };
                        }
                    }
                    if !LOGGED_FIRST_ROW.swap(true, Ordering::AcqRel) {
                        viper::log!(
                            "wardrobe_native: captured live Body Studio field row[{ri}] root={root_hash:#010x} at {addr:#x} (ctx={ctx:#x})"
                        );
                    }
                    return true;
                }
            }
        }

        let Some((ri, cand)) = inspect_shop_item_obj(root_hash, addr, list_obj, list_index) else {
            return false;
        };
        let ctx = current_script_ctx();
        if ctx != 0 {
            SHOP_CTX.store(ctx, Ordering::Release);
        }
        if let Some(mut items) = LIVE_ITEMS.try_lock() {
            let prev = items[ri];
            let prev_live = prev.addr != 0
                && (!prev.is_object || read_safe::<u64>(prev.addr) == Some(prev.expected_hdr));
            if !prev_live || item_quality(cand) >= item_quality(prev) {
                items[ri] = cand;
            }
        }
        if allow_write {
            let want_h = current_row_hash(ri);
            for wi in 0..64 {
                if (cand.word_mask & (1u64 << wi)) != 0 {
                    let fa = addr + wi * 4;
                    if read_safe::<u32>(fa).is_some_and(|cur| cur != want_h && decode_bs_row_hash(cur) == Some(ri)) {
                        unsafe { (fa as *mut u32).write_unaligned(want_h) };
                    }
                }
            }
        }
        if !LOGGED_FIRST_ROW.swap(true, Ordering::AcqRel) {
            viper::log!(
                "wardrobe_native: captured live Body Studio obj row[{ri}] root={root_hash:#010x} at {addr:#x} (mask={:#x}, list={list_obj:#x}[{list_index}], ctx={ctx:#x})",
                cand.word_mask
            );
        }
        true
    }

    fn scan_script_list(root_hash: u32, list_ptr: usize, depth: u8, budget: &mut usize, allow_write: bool) -> usize {
        if depth > 3 || *budget == 0 || !(0x1_0000_0000..0x7FFF_FFFF_FFFF).contains(&list_ptr) {
            return 0;
        }
        *budget -= 1;
        let mut hits = 0usize;

        if let (Some(elems_ptr), Some(cnt), Some(cap)) = (
            read_safe::<usize>(list_ptr + 0x08),
            read_safe::<u32>(list_ptr + 0x10),
            read_safe::<u32>(list_ptr + 0x14),
        ) {
            if (0x1_0000_0000..0x7FFF_FFFF_FFFF).contains(&elems_ptr)
                && (1..=64).contains(&cnt)
                && cap >= cnt
                && cap <= 256
            {
                let n = (cnt as usize).min(64);
                let has_arr_hdr = read_safe::<u32>(elems_ptr + 0x08).is_some_and(|x| x >= cnt && x <= 256)
                    && read_safe::<u32>(elems_ptr + 0x0C).is_some_and(|c| c >= cnt && c <= 256);
                let candidates: &[usize] = if has_arr_hdr {
                    &[elems_ptr + 0x28, elems_ptr]
                } else {
                    &[elems_ptr, elems_ptr + 0x28]
                };
                for &data_base in candidates {
                    let mut base_hits = 0usize;
                    for k in 0..n {
                        if let Some(elem) = read_safe::<usize>(data_base + k * 8) {
                            if (0x1_0000_0000..0x7FFF_FFFF_FFFF).contains(&elem)
                                && scan_and_capture(true, root_hash, elem, allow_write, list_ptr, k as u32)
                            {
                                base_hits += 1;
                            }
                        }
                    }
                    if base_hits > 0 {
                        hits += base_hits;
                        return hits;
                    }
                    if depth < 2 {
                        for k in 0..n {
                            if *budget == 0 {
                                break;
                            }
                            if let Some(elem) = read_safe::<usize>(data_base + k * 8) {
                                if (0x1_0000_0000..0x7FFF_FFFF_FFFF).contains(&elem) {
                                    if let Some(qs) = read_safe::<[usize; 12]>(elem) {
                                        for &q in &qs[1..] {
                                            if *budget == 0 {
                                                break;
                                            }
                                            if (0x1_0000_0000..0x7FFF_FFFF_FFFF).contains(&q) {
                                                if scan_and_capture(true, root_hash, q, allow_write, list_ptr, k as u32) {
                                                    base_hits += 1;
                                                } else {
                                                    base_hits += scan_script_list(root_hash, q, depth + 1, budget, allow_write);
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    if base_hits > 0 {
                        hits += base_hits;
                        return hits;
                    }
                }
            }
        }

        if let (Some(cnt), Some(cap)) = (read_safe::<u32>(list_ptr + 0x08), read_safe::<u32>(list_ptr + 0x0C)) {
            if (1..=64).contains(&cnt) && cap >= cnt && cap <= 128 {
                let n = (cnt as usize).min(64);
                for k in 0..n {
                    if let Some(elem) = read_safe::<usize>(list_ptr + 0x28 + k * 8) {
                        if (0x1_0000_0000..0x7FFF_FFFF_FFFF).contains(&elem) {
                            if scan_and_capture(true, root_hash, elem, allow_write, list_ptr, k as u32) {
                                hits += 1;
                            } else if let Some(inner) = read_safe::<usize>(elem + 0x08) {
                                if (0x1_0000_0000..0x7FFF_FFFF_FFFF).contains(&inner)
                                    && scan_and_capture(true, root_hash, inner, allow_write, list_ptr, k as u32)
                                {
                                    hits += 1;
                                }
                            }
                        }
                    }
                }
                if hits > 0 {
                    return hits;
                }
            }
        }

        if depth < 2 {
            if let Some(qs) = read_safe::<[usize; 8]>(list_ptr) {
                for &q in &qs[1..] {
                    if *budget == 0 {
                        break;
                    }
                    if (0x1_0000_0000..0x7FFF_FFFF_FFFF).contains(&q) {
                        if scan_and_capture(true, root_hash, q, allow_write, list_ptr, u32::MAX) {
                            hits += 1;
                        } else {
                            hits += scan_script_list(root_hash, q, depth + 1, budget, allow_write);
                        }
                    }
                }
            }
        }
        hits
    }

    pub(super) fn resolve_live_shop_root(ctx_hint: usize) -> Option<(usize, usize, u32)> {
        let b = hooks::game_base();
        if b == 0 {
            return None;
        }
        let ui_mgr = read_safe::<usize>(b + RVA_UI_MGR_PTR)?;
        if !valid_ptr(ui_mgr) {
            return None;
        }
        let num_groups = read_safe::<u32>(ui_mgr + 0x18)? as usize;
        let table = read_safe::<usize>(ui_mgr + 0x20)?;
        if num_groups == 0 || num_groups > 1024 || !valid_ptr(table) {
            return None;
        }
        let mut binding = 0usize;
        for g in 0..num_groups {
            let group = table + g * 0x190;
            let Some(ctrl) = read_safe::<[u8; 16]>(group) else {
                break;
            };
            for s in 0..16 {
                if (ctrl[s] & 0x80) == 0 {
                    let entry = group + 0x10 + s * 0x18;
                    if read_safe::<u32>(entry) == Some(SHOP_ROOT) {
                        binding = read_safe::<usize>(entry + 0x08).unwrap_or(0);
                        break;
                    }
                }
            }
            if binding != 0 {
                break;
            }
        }
        if !valid_ptr(binding) {
            return None;
        }
        let gc_handle = read_safe::<u32>(binding + 0x4C0)?;
        if (gc_handle & 0x8000_0000) == 0 {
            return None;
        }
        let ctx = if ctx_hint != 0 {
            ctx_hint
        } else {
            let sc = SHOP_CTX.load(Ordering::Acquire);
            if sc != 0 { sc } else { current_script_ctx() }
        };
        if !valid_ptr(ctx) {
            return Some((binding, 0, gc_handle));
        }
        let kind = (gc_handle & 0x0F) as usize;
        let idx = ((gc_handle >> 4) & 0xFFFF) as usize;
        let tbl_off = 0x1590 + kind * 0x40;
        let table_ptr = read_safe::<usize>(ctx + tbl_off)?;
        let stride = read_safe::<u32>(ctx + tbl_off + 0x0C)? as usize;
        if !valid_ptr(table_ptr) || stride == 0 || stride > 64 {
            return Some((binding, 0, gc_handle));
        }
        let raw = read_safe::<u64>(table_ptr + idx * stride)?;
        let live_root = (raw & 0x00FF_FFFF_FFFF_FFFF) as usize;
        Some((binding, live_root, gc_handle))
    }

    pub(super) fn rescan_shop_root_for_rows(ctx_hint: usize, trigger_redraw: bool) -> usize {
        let resolved = resolve_live_shop_root(ctx_hint);
        let (binding, live_root, gc_handle) = resolved.unwrap_or((0, 0, 0));
        let active_len = (CAT_LEAF_COUNTS[CAT_IDX_BS].load(Ordering::Acquire) as usize)
            .min(MAX_FLAT_TAB_LEAVES);
        let mut found = 0usize;
        let mut budget = 4096usize;
        let mut best_score = 0usize;
        let mut best_unique = 0usize;
        let mut best_label_hits = 0usize;
        let mut best_list_obj = 0usize;
        let mut best_list_field = 0usize;
        let mut best_list_off = usize::MAX;
        let mut best_rows = [empty_live_item(); MAX_FLAT_TAB_LEAVES];

        if (0x1_0000_0000..0x7FFF_FFFF_FFFF).contains(&live_root) {
            for off in (0..0xC00).step_by(8) {
                if budget == 0 {
                    break;
                }
                let field_addr = live_root + off;
                if let Some(p) = read_safe::<usize>(field_addr) {
                    if (0x1_0000_0000..0x7FFF_FFFF_FFFF).contains(&p) {
                        let mut cand = [empty_live_item(); MAX_FLAT_TAB_LEAVES];
                        let sub_hits = if let Some((ri, item)) = inspect_shop_item_obj(SHOP_ROOT, p, 0, u32::MAX) {
                            cand[ri] = item;
                            1
                        } else {
                            collect_script_list_rows(SHOP_ROOT, p, 0, &mut budget, &mut cand)
                        };
                        if sub_hits > 0 {
                            found += sub_hits;
                            let mut unique = 0usize;
                            let mut list_hits = 0usize;
                            let mut label_list_hits = 0usize;
                            for it in &cand {
                                if it.addr != 0 {
                                    unique += 1;
                                    if valid_ptr(it.list_obj) && it.list_index != u32::MAX {
                                        list_hits += 1;
                                        if (it.word_mask & LABEL_TEXT_WORD_MASK) != 0 {
                                            label_list_hits += 1;
                                        }
                                    }
                                }
                            }
                            let score = label_list_hits * 10_000 + list_hits * 100 + unique;
                            if score > best_score {
                                best_score = score;
                                best_unique = unique;
                                best_label_hits = label_list_hits;
                                best_list_obj = if list_hits > 0 { p } else { 0 };
                                best_list_field = if list_hits > 0 { field_addr } else { 0 };
                                best_list_off = if list_hits > 0 { off } else { usize::MAX };
                                best_rows = cand;
                            }
                            if active_len > 0 && label_list_hits >= active_len {
                                break;
                            }
                        }
                    }
                }
            }
        }

        if best_unique > 0 {
            if let Some(mut items) = LIVE_ITEMS.try_lock() {
                *items = best_rows;
            }
            LIVE_LIST_OBJ.store(best_list_obj, Ordering::Release);
            LIVE_LIST_FIELD.store(best_list_field, Ordering::Release);
            LIVE_LIST_ROOT_OFF.store(best_list_off, Ordering::Release);
            if !LOGGED_RESCAN_SUMMARY.swap(true, Ordering::AcqRel) {
                viper::log!(
                    "wardrobe_native: live SHOP_ROOT={live_root:#x} (binding={binding:#x}, handle={gc_handle:#x}) -> captured {best_unique}/{active_len} live Body Studio row(s) (label_0x28={best_label_hits}, ItemSource={best_list_obj:#x})"
                );
            }
            if trigger_redraw {
                NEED_SHOP_REDRAW.store(true, Ordering::Release);
            }
        }
        found
    }

    extern "C" fn on_ui_list_cb(root_hash: u32, list_obj: usize, _index: u32, _op: u32) {
        if IN_OUR_UI_REFRESH.load(Ordering::Acquire) || !IN_WARDROBE.load(Ordering::Relaxed) {
            return;
        }
        if root_hash == 0 || !valid_ptr(list_obj) {
            return;
        }
        if root_hash == SHOP_ROOT {
            let ctx = current_script_ctx();
            if ctx != 0 {
                SHOP_CTX.store(ctx, Ordering::Release);
            }
        }
        let mut budget = 64usize;
        let _ = scan_script_list(root_hash, list_obj, 0, &mut budget, true);
    }

    extern "C" fn on_ui_event_cb(rdx: usize, r8: usize) {
        if IN_OUR_UI_REFRESH.load(Ordering::Acquire) {
            return;
        }
        let Some(root_hash) = read_safe::<u32>(rdx) else {
            return;
        };
        if root_hash == 0 {
            return;
        }
        let in_w = IN_WARDROBE.load(Ordering::Relaxed);
        if in_w && scan_and_capture(false, root_hash, r8, true, 0, u32::MAX) {
            return;
        }
        if root_hash != SHOP_ROOT {
            return;
        }
        // Verbatim `VICBBE` `StartCategoryIndex / CategoryListVisible / CategoryList` capture:
        // reads live `vis_count` from `[cat_list + 0x10]` and computes exact visible tab indices
        // for `Body Studio`, `Mandy and Vicki`, and `Appearance Menu` (fixing Bugs 1, 2, AND 3!).
        if let Some(w) = read_safe::<[u32; 4]>(r8) {
            let tab_idx = w[0];
            let vis = (w[1] & 0xFF) as u8;
            let en = ((w[1] >> 8) & 0xFF) as u8;
            let cat_list = (w[2] as usize) | ((w[3] as usize) << 32);
            if tab_idx < 32 && vis <= 1 && en <= 1 && (0x1_0000_0000..0x7FFF_FFFF_FFFF).contains(&cat_list) {
                if let Some(cl) = read_safe::<[u64; 4]>(cat_list) {
                    let vis_count = (cl[2] & 0xFFFF_FFFF) as u32;
                    if vis_count == 0 {
                        if in_w && !ON_AM_TAB.load(Ordering::Relaxed) {
                            IN_WARDROBE.store(false, Ordering::Release);
                            LAST_VIS_COUNT.store(0, Ordering::Release);
                        }
                        return;
                    }
                    if (1..=16).contains(&vis_count) && in_w {
                        LAST_VIS_COUNT.store(vis_count, Ordering::Release);
                        refresh_live_tab_indices();
                        let bs_i = BS_TAB_IDX.load(Ordering::Acquire);
                        let mv_i = MV_TAB_IDX.load(Ordering::Acquire);
                        let am_i = AM_TAB_IDX.load(Ordering::Acquire);
                        let sig = ((vis_count as u64) << 48)
                            | ((bs_i as u64 & 0xFF) << 32)
                            | ((mv_i as u64 & 0xFF) << 16)
                            | (am_i as u64 & 0xFF);
                        if LAST_CATLIST_SIG.swap(sig, Ordering::AcqRel) != sig {
                            viper::log!(
                                "wardrobe_native: live CategoryList vis_count={vis_count} -> BS={bs_i} MV={mv_i} AM={am_i} (raw_total={})",
                                RAW_TOTAL_TABS.load(Ordering::Relaxed),
                            );
                        }
                        if !ON_AM_TAB.load(Ordering::Acquire) && tab_idx < vis_count {
                            CUR_TAB.store(tab_idx, Ordering::Release);
                        }
                    }
                }
                if !in_w {
                    return;
                }
                let ctx = current_script_ctx();
                if ctx != 0 {
                    SHOP_CTX.store(ctx, Ordering::Release);
                }
                crate::wardrobe_naked::set_tab_bar_visible(vis != 0);
                if tab_idx == 0 && vis == 1 {
                    crate::wardrobe_naked::on_outfits_visible(sys::now_ms());
                }
                let mut budget = 48usize;
                let mut found = scan_script_list(root_hash, cat_list, 0, &mut budget, true);
                if found == 0 {
                    if let Some(win) = read_safe::<[usize; 16]>(r8.saturating_sub(0x20)) {
                        for &p in &win {
                            if budget == 0 {
                                break;
                            }
                            if p != cat_list && (0x1_0000_0000..0x7FFF_FFFF_FFFF).contains(&p) {
                                found += scan_script_list(root_hash, p, 0, &mut budget, true);
                            }
                        }
                    }
                }
                let _ = found;
                return;
            }
        }
        if !in_w {
            return;
        }
        let ctx = current_script_ctx();
        if ctx != 0 {
            SHOP_CTX.store(ctx, Ordering::Release);
        }
        if let Some(ptr) = read_safe::<usize>(r8) {
            if (0x1_0000_0000..0x7FFF_FFFF_FFFF).contains(&ptr) {
                let mut budget = 16usize;
                if scan_and_capture(true, root_hash, ptr, true, 0, u32::MAX)
                    || scan_script_list(root_hash, ptr, 0, &mut budget, true) > 0
                {
                    return;
                }
            }
        }
    }

    extern "C" fn on_ui_reply_cb(rdx: usize, r8: usize) {
        if IN_OUR_UI_REFRESH.load(Ordering::Acquire) || !IN_WARDROBE.load(Ordering::Relaxed) {
            return;
        }
        let Some(root_hash) = read_safe::<u32>(rdx) else {
            return;
        };
        if root_hash == 0 {
            return;
        }
        let _ = scan_and_capture(true, root_hash, r8, true, 0, u32::MAX);
    }

    /// Runs directly inside `on_script_tick` (`rage::scrThread::UpdateAll`) under `RVA_NATIVES_LOCK`
    /// to patch each dirty Body Studio `shop_item`'s ping-pong `LabelText` hash (`+0x28`) and push
    /// live Scaleform updates via `RVA_UI_REFRESH_FIELD` + `RVA_UI_REFRESH_OBJECT` + `RVA_UI_LIST_CHANGED`.
    pub(super) fn flush_live_shop_redraw() {
        if IN_FLUSH_REDRAW.load(Ordering::Acquire) || !NEED_SHOP_REDRAW.load(Ordering::Acquire) {
            return;
        }
        let cur_ctx = current_script_ctx();
        if cur_ctx == 0 {
            return;
        }
        let b = hooks::game_base();
        if b == 0 || !HAVE_NATIVES_UNLOCK.load(Ordering::Relaxed) {
            return;
        }
        let can_field = HAVE_REFRESH_FIELD.load(Ordering::Relaxed);
        let can_obj = HAVE_REFRESH_OBJECT.load(Ordering::Relaxed);
        let can_list = HAVE_LIST_CHANGED.load(Ordering::Relaxed);
        if !can_field && !can_obj && !can_list {
            NEED_SHOP_REDRAW.store(false, Ordering::Release);
            return;
        }

        let Some(items_copy) = LIVE_ITEMS.try_lock().map(|g| *g) else {
            return;
        };
        let latest_texts = BS_LAST_ROW_TEXT.try_lock().map(|g| *g);
        NEED_SHOP_REDRAW.store(false, Ordering::Release);
        if !IN_WARDROBE.load(Ordering::Relaxed) {
            return;
        }

        let mut refreshed = 0usize;
        let mut list_notified = 0usize;
        let mut any_unwritten = false;
        IN_FLUSH_REDRAW.store(true, Ordering::Release);
        IN_OUR_UI_REFRESH.store(true, Ordering::Release);
        unsafe {
            let lock: extern "win64" fn(usize) = core::mem::transmute(b + RVA_NATIVES_LOCK_FN);
            let unlock: extern "win64" fn(usize) = core::mem::transmute(b + RVA_NATIVES_UNLOCK_FN);
            lock(b + RVA_NATIVES_LOCK_OBJ);

            let list_stale = !has_valid_live_list_for_ctx(cur_ctx);
            let need_fresh_scan = list_stale
                || (0..MAX_FLAT_TAB_LEAVES).any(|i| {
                    if !BS_ROW_DIRTY[i].load(Ordering::Acquire) {
                        return false;
                    }
                    let item = items_copy[i];
                    item.addr == 0
                        || !valid_ptr(item.list_obj)
                        || item.list_index == u32::MAX
                        || (item.is_object
                            && (read_safe::<u64>(item.addr) != Some(item.expected_hdr)
                                || !(0..64).any(|wi| {
                                    (item.word_mask & (1u64 << wi)) != 0
                                        && read_safe::<u32>(item.addr + wi * 4)
                                            .and_then(decode_bs_row_hash)
                                            == Some(i)
                                })))
                        || (!item.is_object
                            && read_safe::<u32>(item.addr).and_then(decode_bs_row_hash) != Some(i))
                });
            let active_items = if need_fresh_scan {
                let now = sys::now_ms();
                let prev_ms = LAST_RESCAN_MS.load(Ordering::Relaxed);
                if now.saturating_sub(prev_ms) >= 60 {
                    LAST_RESCAN_MS.store(now, Ordering::Relaxed);
                    let _ = rescan_shop_root_for_rows(cur_ctx, false);
                }
                LIVE_ITEMS.try_lock().map(|g| *g).unwrap_or(items_copy)
            } else {
                items_copy
            };

            let read_row_str = |idx: usize| -> Option<&str> {
                let arr = latest_texts.as_ref()?;
                let raw = &arr[idx];
                let len = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
                if len == 0 {
                    return None;
                }
                core::str::from_utf8(&raw[..len]).ok()
            };

            for i in 0..MAX_FLAT_TAB_LEAVES {
                if !BS_ROW_DIRTY[i].load(Ordering::Acquire) {
                    continue;
                }
                let item = active_items[i];
                if item.addr == 0 || item.word_mask == 0 || item.root_hash == 0 {
                    any_unwritten = true;
                    continue;
                }
                let ha = bs_row_hash(i, false);
                let hb = bs_row_hash(i, true);
                let mut wrote_any = false;
                if item.is_object {
                    if read_safe::<u64>(item.addr) != Some(item.expected_hdr) {
                        any_unwritten = true;
                        continue;
                    }
                    let mut cur_field_h = None;
                    for wi in 0..64 {
                        if (item.word_mask & (1u64 << wi)) == 0 {
                            continue;
                        }
                        if let Some(h) = read_safe::<u32>(item.addr + wi * 4) {
                            if decode_bs_row_hash(h) == Some(i) {
                                cur_field_h = Some(h);
                                break;
                            }
                        }
                    }
                    let Some(cur_h) = cur_field_h else {
                        any_unwritten = true;
                        continue;
                    };
                    let new_h = if cur_h == ha { hb } else { ha };
                    if let Some(lbl) = read_row_str(i) {
                        set_label(new_h, lbl);
                        if new_h != ha {
                            set_label(ha, lbl);
                        }
                    }
                    BS_ROW_HASH[i].store(new_h, Ordering::Release);

                    for wi in 0..64 {
                        if (item.word_mask & (1u64 << wi)) == 0 {
                            continue;
                        }
                        let field_addr = item.addr + wi * 4;
                        if read_safe::<u32>(field_addr).and_then(decode_bs_row_hash) == Some(i) {
                            (field_addr as *mut u32).write_unaligned(new_h);
                            if can_field {
                                let f: extern "win64" fn(u32, usize) =
                                    core::mem::transmute(b + RVA_UI_REFRESH_FIELD);
                                f(item.root_hash, field_addr);
                            }
                            wrote_any = true;
                        }
                    }
                    if wrote_any && can_obj {
                        let f: extern "win64" fn(u32, usize) =
                            core::mem::transmute(b + RVA_UI_REFRESH_OBJECT);
                        f(item.root_hash, item.addr);
                    }
                } else {
                    let cur_h = read_safe::<u32>(item.addr);
                    let ok_hash = cur_h.and_then(decode_bs_row_hash) == Some(i);
                    let ok_nbr = read_safe::<u32>(item.addr + 4) == Some(item.expected_hdr as u32);
                    if ok_hash && ok_nbr {
                        let new_h = if cur_h == Some(ha) { hb } else { ha };
                        if let Some(lbl) = read_row_str(i) {
                            set_label(new_h, lbl);
                            if new_h != ha {
                                set_label(ha, lbl);
                            }
                        }
                        BS_ROW_HASH[i].store(new_h, Ordering::Release);
                        (item.addr as *mut u32).write_unaligned(new_h);
                        if can_field {
                            let f: extern "win64" fn(u32, usize) =
                                core::mem::transmute(b + RVA_UI_REFRESH_FIELD);
                            f(item.root_hash, item.addr);
                        }
                        wrote_any = true;
                    }
                }
                if wrote_any {
                    BS_ROW_DIRTY[i].store(false, Ordering::Release);
                    refreshed += 1;
                    if can_list && valid_ptr(item.list_obj) && item.list_index != u32::MAX {
                        let f: extern "win64" fn(u32, usize, u32) =
                            core::mem::transmute(b + RVA_UI_LIST_CHANGED as usize);
                        f(item.root_hash, item.list_obj, item.list_index);
                        list_notified += 1;
                    }
                } else {
                    any_unwritten = true;
                }
            }
            unlock(b + RVA_NATIVES_LOCK_OBJ);
        }
        IN_OUR_UI_REFRESH.store(false, Ordering::Release);
        IN_FLUSH_REDRAW.store(false, Ordering::Release);

        if any_unwritten && IN_WARDROBE.load(Ordering::Relaxed) {
            NEED_SHOP_REDRAW.store(true, Ordering::Release);
        }
        if refreshed > 0 && !LOGGED_LIVE_REDRAW.swap(true, Ordering::AcqRel) {
            viper::log!(
                "wardrobe_native: live-refreshed {refreshed} Body Studio row label(s) in-place (list_changed={list_notified})"
            );
        }
    }

    // Relay/trampoline bump allocator within `±2 GiB` of the game image (zero Windows imports!).
    const PAGE_LEN: usize = 0x1000;
    const SLOT_LEN: usize = 64;
    static RELAY_PAGE: AtomicUsize = AtomicUsize::new(0);
    static RELAY_USED: AtomicUsize = AtomicUsize::new(0);

    #[inline]
    fn valid_ptr(p: usize) -> bool {
        (0x1_0000..=0x7FFF_FFFF_FFFF).contains(&p)
    }

    #[inline]
    fn rd<T: Copy>(addr: usize) -> Option<T> {
        if !valid_ptr(addr) {
            return None;
        }
        // SAFETY: `addr` is a canonical user-mode pointer inside a live GTA VI 1.0.2.1 struct.
        Some(unsafe { viper_rt::engine::rd::<T>(addr) })
    }

    fn alloc_near_page(target: usize) -> Result<usize, String> {
        let api = win32::api().ok_or_else(|| String::from("host Win32 APIs unavailable"))?;
        const GRANULE: usize = 0x1_0000;
        let above = (target.saturating_add(GRANULE - 1)) & !(GRANULE - 1);
        for k in 0..(1usize << 14) {
            for hint in [
                target.checked_sub(GRANULE + k * GRANULE),
                above.checked_add(k * GRANULE),
            ] {
                let Some(addr) = hint.filter(|&a| a >= 0x1_0000) else { continue };
                if addr.abs_diff(target) > 0x7000_0000 {
                    continue;
                }
                // SAFETY: probing unmapped VA space near `target` with hint address.
                let p = unsafe {
                    (api.virtual_alloc)(
                        addr as *const c_void,
                        PAGE_LEN,
                        MEM_RESERVE | MEM_COMMIT,
                        PAGE_READWRITE,
                    )
                };
                if !p.is_null() {
                    return Ok(p as usize);
                }
            }
        }
        Err(format!("no free relay page within 2 GiB of {target:#x}"))
    }

    fn alloc_relay_slot(target: usize) -> Result<(usize, usize), String> {
        let mut page = RELAY_PAGE.load(Ordering::Acquire);
        let used = RELAY_USED.load(Ordering::Acquire);
        if page == 0 || page.abs_diff(target) > 0x6000_0000 || used + SLOT_LEN > PAGE_LEN {
            page = alloc_near_page(target)?;
            RELAY_PAGE.store(page, Ordering::Release);
            RELAY_USED.store(SLOT_LEN, Ordering::Release);
            return Ok((page, page));
        }
        RELAY_USED.store(used + SLOT_LEN, Ordering::Release);
        Ok((page, page + used))
    }

    /// Places a 5-byte `E9 rel32` detour at `target` (pristine GTA VI prologue) OR safely chains
    /// in front of an existing `E9 rel32` / `FF 25 abs64` detour (e.g. `bbc-mods` / `vi_body` /
    /// `undress-wardrobe` / `Extended Shops`), publishing the previous target in `orig_out` BEFORE
    /// patching `target`.
    unsafe fn detour_or_chain(
        image_base: usize,
        image_size: usize,
        rva: u32,
        expected: &[u8],
        replacement: usize,
        orig_out: &AtomicUsize,
    ) -> Result<&'static str, String> {
        let api = win32::api().ok_or_else(|| String::from("host Win32 APIs unavailable"))?;
        let end = (rva as usize)
            .checked_add(expected.len().max(14))
            .ok_or_else(|| String::from("RVA overflow"))?;
        if end > image_size {
            return Err(format!("RVA {rva:#x} outside image"));
        }
        let target = image_base + rva as usize;
        let read_len = expected.len().max(14);
        let cur = core::slice::from_raw_parts(target as *const u8, read_len);
        let kind = classify_entry_bytes(cur, expected, target);

        match kind {
            EntryKind::ChainedE9(prev_dest) => {
                let (page, relay) = alloc_relay_slot(target)?;
                let relay_stub = encode_ff25(replacement);
                let new_e9 = encode_e9(target, relay)
                    .ok_or_else(|| format!("relay {relay:#x} out of rel32 reach of {target:#x}"))?;
                let mut old_p = 0u32;
                if (api.virtual_protect)(
                    page as *const c_void,
                    PAGE_LEN,
                    PAGE_EXECUTE_READWRITE,
                    &mut old_p,
                ) == 0
                {
                    return Err(format!("VirtualProtect(RWX relay {page:#x}) failed"));
                }
                core::ptr::copy_nonoverlapping(relay_stub.as_ptr(), relay as *mut u8, relay_stub.len());
                let mut unused = 0u32;
                (api.virtual_protect)(page as *const c_void, PAGE_LEN, PAGE_EXECUTE_READ, &mut unused);
                (api.flush_instruction_cache)((api.get_current_process)(), relay as *const c_void, relay_stub.len());

                orig_out.store(prev_dest, Ordering::Release);

                let mut old_t = 0u32;
                if (api.virtual_protect)(
                    target as *const c_void,
                    5,
                    PAGE_EXECUTE_READWRITE,
                    &mut old_t,
                ) == 0
                {
                    return Err(format!("VirtualProtect(RWX chain-e9 {target:#x}) failed"));
                }
                core::ptr::copy_nonoverlapping(new_e9[1..5].as_ptr(), (target + 1) as *mut u8, 4);
                (api.virtual_protect)(target as *const c_void, 5, old_t, &mut unused);
                (api.flush_instruction_cache)((api.get_current_process)(), target as *const c_void, 5);
                Ok("chained-e9")
            }
            EntryKind::ChainedFf25(prev_dest) => {
                orig_out.store(prev_dest, Ordering::Release);
                let mut old_t = 0u32;
                if (api.virtual_protect)(
                    (target + 6) as *const c_void,
                    8,
                    PAGE_EXECUTE_READWRITE,
                    &mut old_t,
                ) == 0
                {
                    return Err(format!("VirtualProtect(RWX chain-ff25 {target:#x}) failed"));
                }
                let bytes = (replacement as u64).to_le_bytes();
                core::ptr::copy_nonoverlapping(bytes.as_ptr(), (target + 6) as *mut u8, 8);
                let mut unused = 0u32;
                (api.virtual_protect)((target + 6) as *const c_void, 8, old_t, &mut unused);
                (api.flush_instruction_cache)((api.get_current_process)(), target as *const c_void, 14);
                Ok("chained-ff25")
            }
            EntryKind::Fresh => {
                let (page, relay) = alloc_relay_slot(target)?;
                let relay_stub = encode_ff25(replacement);
                let tramp = relay + 16;
                let back_jmp = encode_ff25(target + expected.len());
                if 16 + expected.len() + back_jmp.len() > SLOT_LEN {
                    return Err(format!("prologue too long ({}) for relay slot", expected.len()));
                }
                let entry_e9 = encode_e9(target, relay)
                    .ok_or_else(|| format!("relay {relay:#x} out of rel32 reach of {target:#x}"))?;

                let mut old_p = 0u32;
                if (api.virtual_protect)(
                    page as *const c_void,
                    PAGE_LEN,
                    PAGE_EXECUTE_READWRITE,
                    &mut old_p,
                ) == 0
                {
                    return Err(format!("VirtualProtect(RWX relay {page:#x}) failed"));
                }
                core::ptr::copy_nonoverlapping(relay_stub.as_ptr(), relay as *mut u8, relay_stub.len());
                core::ptr::copy_nonoverlapping(expected.as_ptr(), tramp as *mut u8, expected.len());
                core::ptr::copy_nonoverlapping(
                    back_jmp.as_ptr(),
                    (tramp + expected.len()) as *mut u8,
                    back_jmp.len(),
                );
                let mut unused = 0u32;
                (api.virtual_protect)(page as *const c_void, PAGE_LEN, PAGE_EXECUTE_READ, &mut unused);
                (api.flush_instruction_cache)((api.get_current_process)(), relay as *const c_void, SLOT_LEN);

                orig_out.store(tramp, Ordering::Release);

                let mut old_t = 0u32;
                if (api.virtual_protect)(
                    target as *const c_void,
                    expected.len(),
                    PAGE_EXECUTE_READWRITE,
                    &mut old_t,
                ) == 0
                {
                    return Err(format!("VirtualProtect(RWX fresh {target:#x}) failed"));
                }
                let entry = core::slice::from_raw_parts_mut(target as *mut u8, expected.len());
                entry[0..5].copy_from_slice(&entry_e9);
                entry[5..].fill(0x90);
                (api.virtual_protect)(target as *const c_void, expected.len(), old_t, &mut unused);
                (api.flush_instruction_cache)((api.get_current_process)(), target as *const c_void, expected.len());
                Ok("fresh")
            }
            EntryKind::Mismatch => Err(format!(
                "entry bytes mismatch at {rva:#x} (got {:02X?})",
                &cur[..cur.len().min(8)]
            )),
        }
    }

    /// Chained outfit-composer `req_add` hook (`0x01D8_E120`): cleanly skips adding Lucia's default
    /// pubic hair (`0x1058_A252`) when the player has persisted shaved body/genital hair, preventing
    /// GTA VI's Wardrobe mirror builder and external mods (`bbc-mods` `wardrobe_naked` / `undress` /
    /// `intimacy`) from re-adding it and fighting Appearance Menu.
    unsafe extern "win64" fn hook_req_add(
        pair: *const [u32; 2],
        req_id: u32,
        flag1: u32,
        flag2: u32,
    ) -> u8 {
        if valid_ptr(pair as usize) {
            if let Some(piece_hash) = rd::<u32>(pair as usize) {
                if should_block_req_add(piece_hash) {
                    let n = REQ_ADD_BLOCKED_COUNT.fetch_add(1, Ordering::Relaxed);
                    if n == 0 {
                        viper::log!(
                            "body_hair: blocked re-add of shaved piece 0x{piece_hash:08X} at req_add (shave persisted cleanly)"
                        );
                    }
                    return 0;
                }
            }
        }
        let orig = ORIG_REQ_ADD.load(Ordering::Acquire);
        if orig != 0 {
            let f: unsafe extern "win64" fn(*const [u32; 2], u32, u32, u32) -> u8 =
                core::mem::transmute(orig);
            return f(pair, req_id, flag1, flag2);
        }
        0
    }

    /// Chained `CTheText` lookup hook (`0x0375_D280`): resolves our disjoint `0xA99E_3xxx`
    /// labels lock-free, self-heals `ON_AM_TAB`/`ACTIVE_CAT` from Scaleform's live rendered rows,
    /// and forwards all other hashes (including `bbc-mods`'s `0xBEBE_xxxx` and stock GTA VI strings)
    /// to the previous hook or stock trampoline.
    unsafe extern "win64" fn hook_text_lookup(ctx: usize, hash: u32, flag: u32) -> *const u8 {
        if let Some(p) = crate::pause_mod_settings::lookup_text(hash) {
            return p as *const u8;
        }
        if let Some(p) = crate::obody_gdl::lookup_text(hash) {
            return p as *const u8;
        }
        if (hash & TXT_NAMESPACE_MASK) == TXT_TAB_AM {
            observe_text_lookup(hash, sys::now_ms());
            let p = lookup_local_label(hash);
            if !p.is_null() {
                return p;
            }
        }
        let orig = ORIG_TEXT_LOOKUP.load(Ordering::Acquire);
        if orig != 0 {
            let f: unsafe extern "win64" fn(usize, u32, u32) -> *const u8 =
                core::mem::transmute(orig);
            return f(ctx, hash, flag);
        }
        core::ptr::null()
    }

    // Use module-level `MAX_POOL` (64) & `PER_TAB_BUDGET` (12) so every leaf stays strictly bounded.

    fn collect_worn_and_fallback_refs(
        node_ptr: usize,
        depth: usize,
        worn_items: &[u32],
        tab_cap: usize,
        prioritized: &mut Vec<[u8; 0x18]>,
        fallback: &mut Vec<[u8; 0x18]>,
    ) {
        if !valid_ptr(node_ptr) || depth > 5 {
            return;
        }
        let node_hash = rd::<u32>(node_ptr).unwrap_or(0);
        if (node_hash & TXT_NAMESPACE_MASK) == TXT_TAB_AM || (node_hash & 0xFFFF_0000) == 0xBEBE_0000 {
            return;
        }
        if let Some(items_ptr) = rd::<usize>(node_ptr + 0x28).filter(|&p| valid_ptr(p)) {
            let num_items = rd::<u16>(node_ptr + 0x30).unwrap_or(0) as usize;
            if num_items > 0 {
                // 1. Scan ALL items in this leaf for currently-worn matches (guaranteed owned!).
                if (!worn_items.is_empty() || WORN_HASH_COUNT.load(Ordering::Acquire) > 0)
                    && prioritized.len() < 32
                {
                    for i in 0..num_items.min(2048) {
                        if let Some(raw) = rd::<[u8; 0x18]>(items_ptr + i * 0x18) {
                            let h0 = u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]);
                            let h1 = u32::from_le_bytes([raw[4], raw[5], raw[6], raw[7]]);
                            if worn_items.contains(&h0)
                                || worn_items.contains(&h1)
                                || is_worn_hash(h0)
                                || is_worn_hash(h1)
                            {
                                if !prioritized.contains(&raw) {
                                    prioritized.push(raw);
                                    if prioritized.len() >= 32 {
                                        break;
                                    }
                                }
                            }
                        }
                    }
                }
                // 2. Sample start, middle, and end into fallback pool (exact `VICBBE` distribution!).
                if fallback.len() < tab_cap {
                    let mut push_idx = |i: usize| {
                        if fallback.len() >= tab_cap {
                            return;
                        }
                        if let Some(raw) = rd::<[u8; 0x18]>(items_ptr + i * 0x18) {
                            if !fallback.contains(&raw) {
                                fallback.push(raw);
                            }
                        }
                    };
                    if num_items <= 12 {
                        for i in 0..num_items {
                            push_idx(i);
                        }
                    } else {
                        for i in 0..4 {
                            push_idx(i);
                        }
                        let mid = num_items / 2;
                        for i in mid.saturating_sub(2)..(mid + 2).min(num_items) {
                            push_idx(i);
                        }
                        for i in num_items.saturating_sub(4)..num_items {
                            push_idx(i);
                        }
                    }
                }
            }
        }
        if let Some(kids_ptr) = rd::<usize>(node_ptr + 0x18).filter(|&p| valid_ptr(p)) {
            let num_kids = rd::<u16>(node_ptr + 0x20).unwrap_or(0) as usize;
            for i in 0..num_kids.min(64) {
                if let Some(child) = rd::<usize>(kids_ptr + i * 8) {
                    collect_worn_and_fallback_refs(
                        child,
                        depth + 1,
                        worn_items,
                        tab_cap,
                        prioritized,
                        fallback,
                    );
                }
            }
        }
    }

    fn build_pool_for_wardrobe(
        wardrobe_ptr: usize,
        w_kids: usize,
        w_num: usize,
        outfits_ptr: usize,
    ) -> (Vec<[u8; 0x18]>, usize, usize) {
        let worn_items = crate::upstream_rva::local_player_ped()
            .map(crate::wardrobe_naked::worn_item_hashes)
            .unwrap_or_default();
        let mut prioritized: Vec<[u8; 0x18]> = Vec::new();
        let mut fallback: Vec<[u8; 0x18]> = Vec::new();
        for i in 0..w_num.min(64) {
            if let Some(child) = rd::<usize>(w_kids + i * 8).filter(|&p| valid_ptr(p)) {
                let ch = rd::<u32>(child).unwrap_or(0);
                if ch != NODE_OUTFITS
                    && ch != NODE_ONE_PIECES
                    && (ch & TXT_NAMESPACE_MASK) != TXT_TAB_AM
                    && (ch & 0xFFFF_0000) != 0xBEBE_0000
                {
                    let tab_cap = (fallback.len() + PER_TAB_BUDGET).min(MAX_POOL);
                    collect_worn_and_fallback_refs(
                        child,
                        1,
                        &worn_items,
                        tab_cap,
                        &mut prioritized,
                        &mut fallback,
                    );
                }
            }
        }
        if valid_ptr(outfits_ptr) {
            let tab_cap = (fallback.len() + PER_TAB_BUDGET).min(MAX_POOL);
            collect_worn_and_fallback_refs(
                outfits_ptr,
                1,
                &worn_items,
                tab_cap,
                &mut prioritized,
                &mut fallback,
            );
        }
        if prioritized.is_empty() && fallback.is_empty() {
            collect_worn_and_fallback_refs(
                wardrobe_ptr,
                0,
                &worn_items,
                MAX_POOL,
                &mut prioritized,
                &mut fallback,
            );
        }
        let worn_hits = prioritized.len();
        let mut pool = prioritized;
        for r in fallback {
            if pool.len() >= MAX_POOL {
                break;
            }
            if !pool.contains(&r) {
                pool.push(r);
            }
        }
        (pool, worn_items.len(), worn_hits)
    }

    fn find_subcat_meta(donor_tab: usize) -> Option<[u8; 13]> {
        if !valid_ptr(donor_tab) {
            return None;
        }
        let kids_ptr = rd::<usize>(donor_tab + 0x18).filter(|&p| valid_ptr(p))?;
        let num_kids = rd::<u16>(donor_tab + 0x20).unwrap_or(0) as usize;
        for i in 0..num_kids.min(32) {
            if let Some(child) = rd::<usize>(kids_ptr + i * 8).filter(|&p| valid_ptr(p)) {
                let ck = rd::<u16>(child + 0x20).unwrap_or(0);
                let ci = rd::<u16>(child + 0x30).unwrap_or(0);
                if ck > 0 && ci == 0 {
                    return rd::<[u8; 13]>(child + 4);
                }
            }
        }
        None
    }

    fn find_leaf_meta(node_ptr: usize, depth: usize) -> Option<[u8; 13]> {
        if !valid_ptr(node_ptr) || depth > 4 {
            return None;
        }
        if rd::<u16>(node_ptr + 0x30).unwrap_or(0) > 0 {
            return rd::<[u8; 13]>(node_ptr + 4);
        }
        let kids_ptr = rd::<usize>(node_ptr + 0x18).filter(|&p| valid_ptr(p))?;
        let num_kids = rd::<u16>(node_ptr + 0x20).unwrap_or(0) as usize;
        for i in 0..num_kids.min(32) {
            if let Some(child) = rd::<usize>(kids_ptr + i * 8) {
                if let Some(m) = find_leaf_meta(child, depth + 1) {
                    return Some(m);
                }
            }
        }
        None
    }

    fn sync_wardrobe_tree_for(catalog: u32, show_tab: bool) {
        let slot = if catalog == CAT_WARDROBE_JASON { 1usize } else { 0usize };
        if CAT_SLOT_INJECTED[slot].load(Ordering::Acquire) {
            // Already injected this catalog once — point active pointers at its slot, refresh
            // its pool if it previously had 0 worn hits (e.g. Jason catalog preloaded while playing Lucia),
            // and keep visibility spliced cleanly!
            let wn_ptr = CAT_SLOT_WN[slot].load(Ordering::Acquire);
            let outfits_ptr = CAT_SLOT_OUTFITS[slot].load(Ordering::Acquire);
            let is_male_root = slot == 1;
            let active_is_male = crate::upstream_rva::local_player_is_male().unwrap_or(false);
            if active_is_male == is_male_root
                && CAT_SLOT_POOL_WORN_HITS[slot].load(Ordering::Acquire) == 0
                && valid_ptr(wn_ptr)
            {
                let cur_worn_len = crate::upstream_rva::local_player_ped()
                    .map(|p| crate::wardrobe_naked::worn_item_hashes(p).len())
                    .unwrap_or(0);
                if cur_worn_len > 0 && cur_worn_len != CAT_SLOT_POOL_RETRY_WORN_LEN[slot].load(Ordering::Acquire) {
                    if let (Some(w_kids), Some(w_num)) = (
                        rd::<usize>(wn_ptr + 0x18).filter(|&p| valid_ptr(p)),
                        rd::<u16>(wn_ptr + 0x20),
                    ) {
                        let (pool, worn_total, worn_hits) =
                            build_pool_for_wardrobe(wn_ptr, w_kids, w_num as usize, outfits_ptr);
                        CAT_SLOT_POOL_RETRY_WORN_LEN[slot].store(worn_total, Ordering::Release);
                        if !pool.is_empty() && worn_hits > 0 {
                            let pool_len = pool.len() as u16;
                            let pool_leaked: &'static mut [[u8; 0x18]] = Box::leak(pool.into_boxed_slice());
                            let pool_ptr = pool_leaked.as_mut_ptr() as *mut u8;
                            unsafe {
                                for li in 0..MAX_FLAT_TAB_LEAVES {
                                    let p = BS_LEAF_NODE_PTRS[slot][li].load(Ordering::Acquire);
                                    if valid_ptr(p) {
                                        let cn = &mut *(p as *mut CatalogNode);
                                        cn.items = pool_ptr;
                                        cn.num_items = pool_len;
                                        cn.cap_items = pool_len;
                                    }
                                    let mp = MV_LEAF_NODE_PTRS[slot][li].load(Ordering::Acquire);
                                    if valid_ptr(mp) {
                                        let mn = &mut *(mp as *mut CatalogNode);
                                        mn.items = pool_ptr;
                                        mn.num_items = pool_len;
                                        mn.cap_items = pool_len;
                                    }
                                }
                                let np = CAT_SLOT_NAKED[slot].load(Ordering::Acquire);
                                if valid_ptr(np) {
                                    let nn = &mut *(np as *mut CatalogNode);
                                    nn.items = pool_ptr;
                                    nn.num_items = pool_len;
                                    nn.cap_items = pool_len;
                                }
                            }
                            CAT_SLOT_POOL_WORN_HITS[slot].store(worn_hits, Ordering::Release);
                            viper::log!(
                                "wardrobe_native: refreshed catalog 0x{catalog:08X} item pool (pool={pool_len}, worn={worn_hits}/{worn_total})"
                            );
                        }
                    }
                }
            }
            LAST_WARDROBE_CAT.store(catalog, Ordering::Release);
            WARDROBE_NODE_PTR.store(wn_ptr, Ordering::Release);
            AM_TAB_NODE_PTR.store(CAT_SLOT_AM[slot].load(Ordering::Acquire), Ordering::Release);
            BS_TAB_NODE_PTR.store(CAT_SLOT_BS[slot].load(Ordering::Acquire), Ordering::Release);
            MV_TAB_NODE_PTR.store(CAT_SLOT_MV[slot].load(Ordering::Acquire), Ordering::Release);
            OUTFITS_NODE_PTR.store(outfits_ptr, Ordering::Release);
            NAKED_NODE_PTR.store(CAT_SLOT_NAKED[slot].load(Ordering::Acquire), Ordering::Release);
            TREE_INJECTED.store(true, Ordering::Release);
            set_tab_visibility(show_tab);
            return;
        }
        let base = hooks::game_base();
        if base == 0 {
            return;
        }
        let Some(cat_tree) = rd::<usize>(base + RVA_CATALOG_TREE).filter(|&p| valid_ptr(p)) else {
            return;
        };
        let (Some(arr), Some(count)) = (
            rd::<usize>(cat_tree + 0x10).filter(|&p| valid_ptr(p)),
            rd::<u16>(cat_tree + 0x18),
        ) else {
            return;
        };
        // SAFETY: `RVA_CAT_FIND_ROOT` is GTA VI's read-only catalog root lookup.
        let root = unsafe {
            let f: extern "win64" fn(usize, u32, u32) -> usize =
                core::mem::transmute(base + RVA_CAT_FIND_ROOT);
            f(arr, u32::from(count), catalog)
        };
        LAST_WARDROBE_CAT.store(catalog, Ordering::Release);
        if !valid_ptr(root) {
            return;
        }
        let (Some(root_kids), Some(root_num)) = (
            rd::<usize>(root + 0x08).filter(|&p| valid_ptr(p)),
            rd::<u16>(root + 0x10),
        ) else {
            return;
        };
        let mut wardrobe_ptr = 0usize;
        for i in 0..(root_num as usize).min(64) {
            if let Some(child) = rd::<usize>(root_kids + i * 8).filter(|&p| valid_ptr(p)) {
                if rd::<u32>(child) == Some(NODE_WARDROBE) {
                    wardrobe_ptr = child;
                    break;
                }
            }
        }
        if !valid_ptr(wardrobe_ptr) {
            return;
        }
        let (Some(w_kids), Some(w_num)) = (
            rd::<usize>(wardrobe_ptr + 0x18).filter(|&p| valid_ptr(p)),
            rd::<u16>(wardrobe_ptr + 0x20),
        ) else {
            return;
        };
        if w_num == 0 || w_num > 64 {
            return;
        }

        // Borrow authentic metadata bytes from sibling `Tops` (`tab_meta = 0xBAEE_5C24`,
        // `subcat_meta = 0xB9FD_E434` for folder categories with `kids > 0, items == 0`,
        // and `leaf_meta = 0x89BA_4F9A` for selectable leaf rows with `kids == 0, items > 0`).
        let mut tab_meta = FALLBACK_TAB_META;
        let mut subcat_meta = FALLBACK_SUBCAT_META;
        let mut leaf_meta = FALLBACK_LEAF_META;
        let mut donor_tab = 0usize;
        let mut outfits_ptr = 0usize;
        let mut existing_am = 0usize;
        let mut existing_bs = 0usize;
        let mut existing_mv = 0usize;
        for i in 0..w_num as usize {
            if let Some(c) = rd::<usize>(w_kids + i * 8).filter(|&p| valid_ptr(p)) {
                let h = rd::<u32>(c).unwrap_or(0);
                if h == NODE_OUTFITS {
                    outfits_ptr = c;
                } else if h == TXT_TAB_AM {
                    existing_am = c;
                } else if h == TXT_TAB_BS {
                    existing_bs = c;
                } else if h == TXT_TAB_MV {
                    existing_mv = c;
                } else if h == NODE_TOPS {
                    donor_tab = c;
                } else if donor_tab == 0 && rd::<u16>(c + 0x20).unwrap_or(0) > 0 {
                    donor_tab = c;
                }
            }
        }
        if existing_bs != 0 {
            WARDROBE_NODE_PTR.store(wardrobe_ptr, Ordering::Release);
            BS_TAB_NODE_PTR.store(existing_bs, Ordering::Release);
            if existing_am != 0 {
                AM_TAB_NODE_PTR.store(existing_am, Ordering::Release);
            }
            if existing_mv != 0 {
                MV_TAB_NODE_PTR.store(existing_mv, Ordering::Release);
            }
            if outfits_ptr != 0 {
                OUTFITS_NODE_PTR.store(outfits_ptr, Ordering::Release);
            }
            TREE_INJECTED.store(true, Ordering::Release);
            set_tab_visibility(show_tab);
            return;
        }
        if valid_ptr(donor_tab) {
            tab_meta = rd::<[u8; 13]>(donor_tab + 4).unwrap_or(FALLBACK_TAB_META);
            leaf_meta = find_leaf_meta(donor_tab, 0).unwrap_or(FALLBACK_LEAF_META);
        }

        // Exact 1:1 `VICBBE` + `bbc-mods` pool construction (capped at `MAX_POOL = 64`):
        // 1) Prioritize live currently-worn items (100% guaranteed owned so GTA VI's SHOP_MENU NEVER
        //    hides our tabs or `Outfits -> Naked`!),
        // 2) Sample start/middle/end evenly across ALL vanilla tabs (skipping `NODE_ONE_PIECES`) up
        //    to `MAX_POOL = 64` so total synthetic `ItemRef`s stays <= 4,864 (66x below `beta.39`!).
        let (pool, worn_total, worn_hits) =
            build_pool_for_wardrobe(wardrobe_ptr, w_kids, w_num as usize, outfits_ptr);
        if pool.is_empty() {
            return;
        }
        CAT_SLOT_POOL_WORN_HITS[slot].store(worn_hits, Ordering::Release);
        CAT_SLOT_POOL_RETRY_WORN_LEN[slot].store(worn_total, Ordering::Release);
        CAT_SLOT_LEAF_META.lock()[slot] = leaf_meta;
        let pool_len = pool.len() as u16;
        let pool_leaked: &'static mut [[u8; 0x18]] = Box::leak(pool.into_boxed_slice());
        let pool_ptr = pool_leaked.as_mut_ptr() as *mut u8;

        // 1. Build flat 1-level top-level `Body Studio` tab (`TXT_TAB_BS`, `CAT_IDX_BS`) using
        //    1:1 `VICBBE` ping-pong label hashes (`TXT_BS_ROW_A + i` <-> `TXT_BS_ROW_B + i`) so
        //    Left/Right slider adjustments redraw `[====----] +50%` live on screen at 60 FPS!
        let mut bs_leaves: Vec<CatalogNode> = Vec::with_capacity(MAX_FLAT_TAB_LEAVES);
        for li in 0..MAX_FLAT_TAB_LEAVES {
            bs_leaves.push(CatalogNode {
                hash: bs_row_hash(li, false),
                meta: leaf_meta,
                _pad0: [0; 7],
                kids: core::ptr::null_mut(),
                num_kids: 0,
                cap_kids: 0,
                _pad1: 0,
                items: pool_ptr,
                num_items: pool_len,
                cap_items: pool_len,
                _pad2: 0,
            });
        }
        let bs_leaves_leaked: &'static mut [CatalogNode] = Box::leak(bs_leaves.into_boxed_slice());
        let mut bs_leaf_ptrs_vec: Vec<*mut CatalogNode> = Vec::with_capacity(MAX_FLAT_TAB_LEAVES);
        for (li, node) in bs_leaves_leaked.iter_mut().enumerate() {
            let p = node as *mut CatalogNode;
            BS_LEAF_NODE_PTRS[slot][li].store(p as usize, Ordering::Release);
            bs_leaf_ptrs_vec.push(p);
        }
        let bs_leaf_ptrs = Box::leak(bs_leaf_ptrs_vec.into_boxed_slice()).as_mut_ptr();
        let bs_count = (CAT_LEAF_COUNTS[CAT_IDX_BS].load(Ordering::Acquire) as usize)
            .min(MAX_FLAT_TAB_LEAVES) as u16;
        let bs_tab_node: &'static mut CatalogNode = Box::leak(Box::new(CatalogNode {
            hash: TXT_TAB_BS,
            meta: tab_meta,
            _pad0: [0; 7],
            kids: bs_leaf_ptrs,
            num_kids: bs_count,
            cap_kids: MAX_FLAT_TAB_LEAVES as u16,
            _pad1: 0,
            items: core::ptr::null_mut(),
            num_items: 0,
            cap_items: 0,
            _pad2: 0,
        }));
        let bs_tab_ptr = bs_tab_node as *mut CatalogNode;

        // 2. Build flat 1-level top-level `Mandy and Vicki` tab (`TXT_TAB_MV`, `CAT_IDX_MV`, Lucia only).
        let (mv_tab_ptr, mv_count) = if catalog == CAT_WARDROBE {
            let mut mv_leaves: Vec<CatalogNode> = Vec::with_capacity(MAX_FLAT_TAB_LEAVES);
            for li in 0..MAX_FLAT_TAB_LEAVES {
                mv_leaves.push(CatalogNode {
                    hash: leaf_hash(CAT_IDX_MV, li),
                    meta: leaf_meta,
                    _pad0: [0; 7],
                    kids: core::ptr::null_mut(),
                    num_kids: 0,
                    cap_kids: 0,
                    _pad1: 0,
                    items: pool_ptr,
                    num_items: pool_len,
                    cap_items: pool_len,
                    _pad2: 0,
                });
            }
            let mv_leaves_leaked: &'static mut [CatalogNode] =
                Box::leak(mv_leaves.into_boxed_slice());
            let mut mv_leaf_ptrs_vec: Vec<*mut CatalogNode> =
                Vec::with_capacity(MAX_FLAT_TAB_LEAVES);
            for (li, node) in mv_leaves_leaked.iter_mut().enumerate() {
                let p = node as *mut CatalogNode;
                MV_LEAF_NODE_PTRS[slot][li].store(p as usize, Ordering::Release);
                mv_leaf_ptrs_vec.push(p);
            }
            let mv_leaf_ptrs = Box::leak(mv_leaf_ptrs_vec.into_boxed_slice()).as_mut_ptr();
            let mv_c = (CAT_LEAF_COUNTS[CAT_IDX_MV].load(Ordering::Acquire) as usize)
                .min(MAX_FLAT_TAB_LEAVES) as u16;
            let mv_tab_node: &'static mut CatalogNode = Box::leak(Box::new(CatalogNode {
                hash: TXT_TAB_MV,
                meta: tab_meta,
                _pad0: [0; 7],
                kids: mv_leaf_ptrs,
                num_kids: mv_c,
                cap_kids: MAX_FLAT_TAB_LEAVES as u16,
                _pad1: 0,
                items: core::ptr::null_mut(),
                num_items: 0,
                cap_items: 0,
                _pad2: 0,
            }));
            (mv_tab_node as *mut CatalogNode as usize, mv_c)
        } else {
            (0usize, 0u16)
        };

        // 3. Build native `Outfits -> Naked` leaf node (`TXT_OUTFIT_NAKED`).
        //    CRITICAL (`VICBBE/wardrobe_studio.rs:3334`): ALWAYS keep `leaf_meta` from `NODE_TOPS`
        //    (`[0x9A, 0x4F, 0xBA, 0x89, ...]`), NEVER overwrite it with `find_leaf_meta(outfits_ptr, 0)` —
        //    overwriting with `NODE_OUTFITS` meta hides `Outfits -> Naked` from `SHOP_MENU`!
        let naked_node: &'static mut CatalogNode = Box::leak(Box::new(CatalogNode {
            hash: TXT_OUTFIT_NAKED,
            meta: leaf_meta,
            _pad0: [0; 7],
            kids: core::ptr::null_mut(),
            num_kids: 0,
            cap_kids: 0,
            _pad1: 0,
            items: pool_ptr,
            num_items: pool_len,
            cap_items: pool_len,
            _pad2: 0,
        }));
        let naked_node_ptr = naked_node as *mut CatalogNode;

        WARDROBE_NODE_PTR.store(wardrobe_ptr, Ordering::Release);
        AM_TAB_NODE_PTR.store(0, Ordering::Release);
        BS_TAB_NODE_PTR.store(bs_tab_ptr as usize, Ordering::Release);
        MV_TAB_NODE_PTR.store(mv_tab_ptr, Ordering::Release);
        OUTFITS_NODE_PTR.store(outfits_ptr, Ordering::Release);
        NAKED_NODE_PTR.store(naked_node_ptr as usize, Ordering::Release);
        CAT_SLOT_WN[slot].store(wardrobe_ptr, Ordering::Release);
        CAT_SLOT_AM[slot].store(0, Ordering::Release);
        CAT_SLOT_BS[slot].store(bs_tab_ptr as usize, Ordering::Release);
        CAT_SLOT_MV[slot].store(mv_tab_ptr, Ordering::Release);
        CAT_SLOT_OUTFITS[slot].store(outfits_ptr, Ordering::Release);
        CAT_SLOT_NAKED[slot].store(naked_node_ptr as usize, Ordering::Release);
        CAT_SLOT_INJECTED[slot].store(true, Ordering::Release);
        TREE_INJECTED.store(true, Ordering::Release);

        set_tab_visibility(show_tab);
        let bs_i = BS_TAB_IDX.load(Ordering::Relaxed);
        let mv_i = MV_TAB_IDX.load(Ordering::Relaxed);
        let nk_i = NAKED_OUTFIT_IDX.load(Ordering::Relaxed);
        let tot = TOTAL_TABS.load(Ordering::Relaxed);
        let total_leaves = usize::from(bs_count) + usize::from(mv_count) + 1;
        let total_refs = total_leaves * usize::from(pool_len);
        let sig = (u64::from(catalog) << 32)
            ^ (u64::from(bs_i & 0xFF) << 24)
            ^ (u64::from(mv_i & 0xFF) << 16)
            ^ (u64::from(nk_i & 0xFF) << 8)
            ^ u64::from(tot & 0xFF);
        if LAST_LOGGED_INJECT_SIG.swap(sig, Ordering::AcqRel) != sig {
            viper::log!(
                "wardrobe_native: injected Wardrobe tabs (catalog=0x{catalog:08X}, BodyStudio_tab={bs_i}, MandyVicki_tab={mv_i}, OutfitsNaked_idx={nk_i}, total_tabs={tot}, bs_entries={bs_count}, mv_entries={mv_count}, pool={pool_len}, total_refs={total_refs}, worn_hits={worn_hits}, chained={})",
                CHAINED.load(Ordering::Relaxed),
            );
        }
    }

    fn read_path(path_arr: usize) -> (u32, [u32; 3]) {
        if !valid_ptr(path_arr) {
            return (0, [0; 3]);
        }
        let count = rd::<u32>(path_arr + 0x08).unwrap_or(0);
        let stride = rd::<u32>(path_arr + 0x10).unwrap_or(4) as usize;
        let mut elems = [0u32; 3];
        for (i, slot) in elems.iter_mut().enumerate() {
            if (i as u32) < count {
                *slot = rd::<u32>(path_arr + 0x28 + i * stride).unwrap_or(0);
            }
        }
        (count, elems)
    }

    unsafe extern "win64" fn hook_cat_subcats(catalog: u32, path_arr: usize, flags: u32) -> usize {
        let show = ENABLED.load(Ordering::Acquire);
        let (count, elems) = if is_wardrobe_catalog(catalog) {
            sync_wardrobe_tree_for(catalog, show);
            read_path(path_arr)
        } else {
            (0, [0; 3])
        };
        let now = sys::now_ms();
        let resync_tabs = handle_cat_subcats(catalog, count, elems, now, show);

        let orig: extern "win64" fn(u32, usize, u32) -> usize =
            core::mem::transmute(ORIG_CAT_SUBCATS.load(Ordering::Acquire));
        let ret = orig(catalog, path_arr, flags);
        if resync_tabs {
            // Re-ensure our tabs & `Outfits -> Naked` stay spliced cleanly even if a downstream
            // chained mod rewrote `NODE_WARDROBE.num_kids`, then refresh live tab indices.
            if show {
                set_tab_visibility(true);
            }
            refresh_live_tab_indices();
        }
        ret
    }

    unsafe extern "win64" fn hook_ui_push_event(
        mgr: usize,
        channel: u32,
        ev_ptr: *const [u32; 6],
    ) {
        if (channel == crate::obody_gdl::GENERIC_DYNAMIC_LIST_APP_HASH
            || channel == crate::obody_gdl::GDL_ALT_CHANNEL_HASH)
            && valid_ptr(ev_ptr as usize)
        {
            if let Some(ev) = rd::<[u32; 6]>(ev_ptr as usize) {
                if crate::obody_gdl::on_gdl_push_event(ev) {
                    return;
                }
            }
        }
        if channel == CHAN_SHOP_MENU && valid_ptr(ev_ptr as usize) {
            if let Some(ev) = rd::<[u32; 6]>(ev_ptr as usize) {
                if handle_shop_menu_event(ev, sys::now_ms(), refresh_live_tab_indices) {
                    return;
                }
            }
        }

        let orig: extern "win64" fn(usize, u32, *const [u32; 6]) =
            core::mem::transmute(ORIG_UI_PUSH_EVENT.load(Ordering::Acquire));
        orig(mgr, channel, ev_ptr);
    }

    /// Shared safe detour/chainer for other modules (e.g. `height.rs` `CPedMetaPedScale::ApplyScale`).
    pub(crate) unsafe fn detour_or_chain_rva(
        rva: u32,
        expected: &[u8],
        replacement: usize,
        orig_out: &AtomicUsize,
    ) -> Result<&'static str, String> {
        let base = hooks::game_base();
        let size = hooks::game_size();
        if base == 0 {
            return Err(String::from("game image base unavailable"));
        }
        detour_or_chain(base, size, rva, expected, replacement, orig_out)
    }

    pub fn install(enabled: bool) {
        ENABLED.store(enabled, Ordering::Release);
        set_label(TXT_TAB_AM, "Appearance Menu");
        set_label(TXT_TAB_BS, "Body Studio");
        set_label(TXT_TAB_MV, "Mandy and Vicki");
        set_label(TXT_OUTFIT_NAKED, "Naked");
        let base = hooks::game_base();
        let size = hooks::game_size();
        if base == 0 {
            return;
        }

        let check_site = |rva: u32, expected: &[u8]| -> EntryKind {
            let need = expected.len().max(14);
            if (rva as usize).saturating_add(need) > size {
                return EntryKind::Mismatch;
            }
            let target = base + rva as usize;
            // SAFETY: checked within `[base..base + size]`.
            let cur = unsafe { core::slice::from_raw_parts(target as *const u8, need) };
            classify_entry_bytes(cur, expected, target)
        };

        let k_text = check_site(RVA_TEXT_LOOKUP, PROLOGUE_TEXT_LOOKUP);
        let k_push = check_site(RVA_UI_PUSH_EVENT, PROLOGUE_UI_PUSH_EVENT);
        let k_sub = check_site(RVA_CAT_SUBCATS, PROLOGUE_CAT_SUBCATS);

        let any_external = matches!(k_text, EntryKind::ChainedE9(_) | EntryKind::ChainedFf25(_))
            || matches!(k_push, EntryKind::ChainedE9(_) | EntryKind::ChainedFf25(_))
            || matches!(k_sub, EntryKind::ChainedE9(_) | EntryKind::ChainedFf25(_));
        if any_external {
            EXTERNAL_MOD.store(true, Ordering::Release);
        }

        if matches!(k_text, EntryKind::Mismatch)
            || matches!(k_push, EntryKind::Mismatch)
            || matches!(k_sub, EntryKind::Mismatch)
        {
            viper::log!(
                "wardrobe_native: unsupported entry bytes (text={k_text:?}, push={k_push:?}, subcats={k_sub:?}) — skipping safely"
            );
            return;
        }

        // SAFETY: all 3 sites passed strict prologue / `E9` / `FF 25` verification above.
        let m_text = match unsafe {
            detour_or_chain(
                base,
                size,
                RVA_TEXT_LOOKUP,
                PROLOGUE_TEXT_LOOKUP,
                hook_text_lookup as *const () as usize,
                &ORIG_TEXT_LOOKUP,
            )
        } {
            Ok(m) => m,
            Err(e) => {
                viper::log!("wardrobe_native: text_lookup hook failed: {e}");
                return;
            }
        };

        let m_push = match unsafe {
            detour_or_chain(
                base,
                size,
                RVA_UI_PUSH_EVENT,
                PROLOGUE_UI_PUSH_EVENT,
                hook_ui_push_event as *const () as usize,
                &ORIG_UI_PUSH_EVENT,
            )
        } {
            Ok(m) => m,
            Err(e) => {
                viper::log!("wardrobe_native: ui_push_event hook failed: {e}");
                return;
            }
        };

        let m_sub = match unsafe {
            detour_or_chain(
                base,
                size,
                RVA_CAT_SUBCATS,
                PROLOGUE_CAT_SUBCATS,
                hook_cat_subcats as *const () as usize,
                &ORIG_CAT_SUBCATS,
            )
        } {
            Ok(m) => m,
            Err(e) => {
                viper::log!("wardrobe_native: cat_subcats hook failed: {e}");
                return;
            }
        };

        CHAINED.store(any_external, Ordering::Release);
        INSTALLED.store(true, Ordering::Release);

        // Also hook `RVA_REQ_ADD` (`0x01D8_E120`) cleanly so persisted shaved pubic hair (`0x1058_A252`)
        // cannot be re-added by GTA VI's Wardrobe mirror builder or external mods (`bbc-mods`).
        let m_req = match unsafe {
            detour_or_chain(
                base,
                size,
                RVA_REQ_ADD,
                PROLOGUE_REQ_ADD,
                hook_req_add as *const () as usize,
                &ORIG_REQ_ADD,
            )
        } {
            Ok(m) => {
                REQ_ADD_INSTALLED.store(true, Ordering::Release);
                m
            }
            Err(e) => {
                viper::log!("wardrobe_native: req_add shave guard skipped: {e}");
                "off"
            }
        };

        let check_entry_or_hooked = |rva: usize, expected: &[u8]| -> bool {
            if rva.saturating_add(expected.len().max(6)) > size {
                return false;
            }
            let bytes = unsafe { core::slice::from_raw_parts((base + rva) as *const u8, expected.len().max(6)) };
            &bytes[..expected.len()] == expected
                || bytes[0] == 0xE9
                || bytes[0..6] == [0xFF, 0x25, 0, 0, 0, 0]
        };
        HAVE_REFRESH_FIELD.store(
            check_entry_or_hooked(RVA_UI_REFRESH_FIELD, PROLOGUE_UI_REFRESH),
            Ordering::Release,
        );
        HAVE_REFRESH_OBJECT.store(
            check_entry_or_hooked(RVA_UI_REFRESH_OBJECT, PROLOGUE_UI_REFRESH),
            Ordering::Release,
        );
        HAVE_LIST_CHANGED.store(
            check_entry_or_hooked(RVA_UI_LIST_CHANGED as usize, PROLOGUE_UI_LIST_CHANGED),
            Ordering::Release,
        );
        HAVE_NATIVES_UNLOCK.store(
            check_entry_or_hooked(RVA_NATIVES_UNLOCK_FN, PROLOGUE_NATIVES_UNLOCK),
            Ordering::Release,
        );

        let m_ui_ev = match unsafe {
            detour_or_chain(
                base,
                size,
                RVA_UI_EVENT,
                PROLOGUE_UI_EVENT,
                viper_am_ui_event_stub as *const () as usize,
                &VIPER_AM_ORIG_UI_EVENT,
            )
        } {
            Ok(m) => m,
            Err(_) => "off",
        };
        let m_ui_rep = match unsafe {
            detour_or_chain(
                base,
                size,
                RVA_UI_REPLY,
                PROLOGUE_UI_REPLY,
                viper_am_ui_reply_stub as *const () as usize,
                &VIPER_AM_ORIG_UI_REPLY,
            )
        } {
            Ok(m) => m,
            Err(_) => "off",
        };
        let m_list_chg = match unsafe {
            detour_or_chain(
                base,
                size,
                RVA_UI_LIST_CHANGED,
                PROLOGUE_UI_LIST_CHANGED,
                viper_am_list_changed_stub as *const () as usize,
                &VIPER_AM_ORIG_LIST_CHANGED,
            )
        } {
            Ok(m) => m,
            Err(_) => "off",
        };
        let m_list_add = match unsafe {
            detour_or_chain(
                base,
                size,
                RVA_UI_LIST_ADD,
                PROLOGUE_UI_LIST_OP,
                viper_am_list_add_stub as *const () as usize,
                &VIPER_AM_ORIG_LIST_ADD,
            )
        } {
            Ok(m) => m,
            Err(_) => "off",
        };
        let m_list_ref = match unsafe {
            detour_or_chain(
                base,
                size,
                RVA_UI_LIST_REFRESH,
                PROLOGUE_UI_LIST_OP,
                viper_am_list_refresh_stub as *const () as usize,
                &VIPER_AM_ORIG_LIST_REFRESH,
            )
        } {
            Ok(m) => m,
            Err(_) => "off",
        };

        crate::wardrobe_naked::init_labels();

        viper::log!(
            "wardrobe_native: safehouse Wardrobe integration active (tab=0x{TXT_TAB_AM:08X}, text={m_text}, push={m_push}, subcats={m_sub}, req_add={m_req}, ui_ev={m_ui_ev}, ui_rep={m_ui_rep}, list_chg={m_list_chg}, list_add={m_list_add}, list_ref={m_list_ref}, prim=[f={},o={},l={},u={}], external_coexist={any_external}, enabled={enabled})",
            HAVE_REFRESH_FIELD.load(Ordering::Relaxed),
            HAVE_REFRESH_OBJECT.load(Ordering::Relaxed),
            HAVE_LIST_CHANGED.load(Ordering::Relaxed),
            HAVE_NATIVES_UNLOCK.load(Ordering::Relaxed),
        );
    }
}

#[cfg(not(all(not(test), target_os = "windows", target_arch = "x86_64")))]
mod runtime {
    use super::*;

    pub(super) fn have_refresh_field() -> bool {
        false
    }
    pub(super) fn have_refresh_object() -> bool {
        false
    }
    pub(super) fn have_list_changed() -> bool {
        false
    }
    pub(super) fn have_natives_unlock() -> bool {
        false
    }
    pub(super) fn set_in_our_refresh(_v: bool) {}
    pub(super) fn resolve_live_shop_root(_ctx_hint: usize) -> Option<(usize, usize, u32)> {
        None
    }

    pub fn install(enabled: bool) {
        ENABLED.store(enabled, Ordering::Release);
        set_label(TXT_TAB_AM, "Appearance Menu");
        set_label(TXT_TAB_BS, "Body Studio");
        set_label(TXT_TAB_MV, "Mandy and Vicki");
        crate::wardrobe_naked::init_labels();
    }
}

pub(crate) fn current_script_ctx() -> usize {
    crate::upstream_rva::current_script_ctx()
}

pub(crate) fn resolve_live_shop_root(ctx_hint: usize) -> Option<(usize, usize, u32)> {
    runtime::resolve_live_shop_root(ctx_hint)
}

pub(crate) fn have_refresh_field() -> bool {
    runtime::have_refresh_field()
}

pub(crate) fn have_refresh_object() -> bool {
    runtime::have_refresh_object()
}

pub(crate) fn have_list_changed() -> bool {
    runtime::have_list_changed()
}

pub(crate) fn have_natives_unlock() -> bool {
    runtime::have_natives_unlock()
}

pub(crate) fn set_in_our_refresh(v: bool) {
    runtime::set_in_our_refresh(v);
}

/// Shared cross-DLL `E9`/`FF 25` detour/chainer exposed for `height.rs` (Windows runtime only).
#[cfg(all(not(test), target_os = "windows", target_arch = "x86_64"))]
pub(crate) unsafe fn detour_or_chain_rva(
    rva: u32,
    expected: &[u8],
    replacement: usize,
    orig_out: &AtomicUsize,
) -> Result<&'static str, String> {
    runtime::detour_or_chain_rva(rva, expected, replacement, orig_out)
}

/// Installs (or cleanly chains alongside `bbc-mods` / Extended Shops) the native safehouse wardrobe hooks.
pub fn install(enabled: bool) {
    runtime::install(enabled);
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    #[test]
    fn catalog_node_size_and_disjoint_hash_namespace() {
        assert_eq!(core::mem::size_of::<CatalogNode>(), 0x38);
        // Must never overlap `bbc-mods` (`0xBEBE_xxxx`).
        assert_ne!(TXT_TAB_AM & 0xFFFF_0000, 0xBEBE_0000);
        assert_eq!(TXT_TAB_AM & TXT_NAMESPACE_MASK, TXT_TAB_AM);
        assert_eq!(cat_hash(MAX_CATS - 1) & TXT_NAMESPACE_MASK, TXT_TAB_AM);
        assert_eq!(
            leaf_hash(MAX_CATS - 1, MAX_LEAVES_PER_CAT - 1) & TXT_NAMESPACE_MASK,
            TXT_TAB_AM
        );
        for c in 0..MAX_CATS {
            assert_eq!(decode_cat_hash(cat_hash(c)), Some(c));
        }
        assert_eq!(decode_cat_hash(TXT_TAB_AM), None);
        assert_eq!(decode_cat_hash(leaf_hash(0, 0)), None);
    }

    #[test]
    fn classify_entry_bytes_handles_fresh_e9_ff25_and_mismatch() {
        let target: usize = 0x1_4375_D280;
        let expected: [u8; 12] = [0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x40, 0x45, 0x31, 0xC9, 0x31, 0xF6];

        let mut buf = [0u8; 16];
        buf[..12].copy_from_slice(&expected);
        assert_eq!(classify_entry_bytes(&buf, &expected, target), EntryKind::Fresh);

        let prev_dest: usize = target + 0x12_3450;
        let e9 = encode_e9(target, prev_dest).expect("in rel32 range");
        let mut e9_buf = [0xCCu8; 16];
        e9_buf[..5].copy_from_slice(&e9);
        assert_eq!(
            classify_entry_bytes(&e9_buf, &expected, target),
            EntryKind::ChainedE9(prev_dest)
        );

        let prev_lo: usize = target - 0x40_0000;
        let e9_lo = encode_e9(target, prev_lo).expect("negative rel32 in range");
        e9_buf[..5].copy_from_slice(&e9_lo);
        assert_eq!(
            classify_entry_bytes(&e9_buf, &expected, target),
            EntryKind::ChainedE9(prev_lo)
        );

        let abs_dest: usize = 0x7FF8_1234_5678;
        let ff25 = encode_ff25(abs_dest);
        let mut ff_buf = [0x90u8; 16];
        ff_buf[..14].copy_from_slice(&ff25);
        assert_eq!(
            classify_entry_bytes(&ff_buf, &expected, target),
            EntryKind::ChainedFf25(abs_dest)
        );

        let garbage = [0x48u8; 16];
        assert_eq!(
            classify_entry_bytes(&garbage, &expected, target),
            EntryKind::Mismatch
        );
    }

    #[test]
    fn category_tree_labels_and_lifecycle_commands_round_trip() {
        assert_eq!(format_row_label("Hair", "<Body> & Style"), "Hair: Body & Style");
        let cats = vec![
            NativeCategory {
                label: String::from("Body & Genital Hair"),
                entries: vec![
                    NativeEntry::ShaveBodyHair {
                        label: String::from("Shave / Remove All"),
                    },
                    NativeEntry::Piece {
                        label: String::from("Genitals hair 1"),
                        piece_idx: 42,
                        variant: 0x44E2_1C90,
                    },
                ],
            },
            NativeCategory {
                label: String::from("Saved Presets"),
                entries: vec![NativeEntry::Preset {
                    label: String::from("Beach Look"),
                    path: String::from("Beach Look"),
                    launcher_idx: None,
                }],
            },
        ];
        assert!(!cats[0].entries[0].preview_on_hover());
        assert!(cats[0].entries[1].preview_on_hover());
        assert!(cats[1].entries[0].preview_on_hover());

        sync_categories(&cats);

        assert!(!lookup_local_label(TXT_TAB_AM).is_null());
        assert!(!lookup_local_label(cat_hash(0)).is_null());
        assert!(!lookup_local_label(cat_hash(1)).is_null());
        assert!(!lookup_local_label(leaf_hash(0, 0)).is_null());
        assert!(!lookup_local_label(leaf_hash(0, 1)).is_null());
        assert!(!lookup_local_label(leaf_hash(1, 0)).is_null());
        assert!(lookup_local_label(0xBEBE_3000).is_null());
        assert!(lookup_local_label(0xBEBE_6000).is_null());

        // Lifecycle open/exit events drain immediately and never get dropped by a hover preview.
        post_preview(pack_idx(1, 0), 500);
        WARDROBE_OPENED_PENDING.store(true, Ordering::Release);
        assert!(has_pending());
        assert_eq!(poll_command(400), Some(PendingCommand::WardrobeOpened));
        assert_eq!(poll_command(400), None);
        assert_eq!(poll_command(500), Some(PendingCommand::Preview { cat: 1, idx: 0 }));
        assert!(!has_pending());

        // Commit can NEVER be overwritten or dropped by a trailing hover preview or Back restore!
        post_commit(pack_idx(0, 1));
        post_preview(pack_idx(0, 0), 505);
        post_restore(505);
        assert_eq!(poll_command(505), Some(PendingCommand::Commit { cat: 0, idx: 1 }));
        assert_eq!(poll_command(505), Some(PendingCommand::RestorePreview));
        assert!(!has_pending());

        WARDROBE_EXITED_PENDING.store(true, Ordering::Release);
        assert_eq!(poll_command(510), Some(PendingCommand::WardrobeExited));
        assert!(!has_pending());

        // Verify `req_add` shave guard blocks ONLY `ITEM_FR1_PUBIC_HAIR` (`0x1058_A252`) when armed
        // and playing as Lucia (never while playing as Jason).
        set_player_is_lucia(true);
        set_shave_block_fr1_pubic(false);
        assert!(!should_block_req_add(ITEM_FR1_PUBIC_HAIR));
        set_shave_block_fr1_pubic(true);
        assert!(should_block_req_add(ITEM_FR1_PUBIC_HAIR));
        assert!(!should_block_req_add(0x5BA5_864B)); // genitals never blocked!
        assert!(!should_block_req_add(0xC4A5_0FF5)); // nipples never blocked!
        set_player_is_lucia(false);
        assert!(!should_block_req_add(ITEM_FR1_PUBIC_HAIR)); // Jason never blocked!
        set_player_is_lucia(true);
        set_shave_block_fr1_pubic(false);
    }

    #[test]
    fn leaf_hash_decode_and_wardrobe_state_machine_prevent_store_hijack_and_recover_across_reloads() {
        for c in 0..MAX_CATS {
            for li in [0usize, 1, 17, MAX_LEAVES_PER_CAT - 1] {
                assert_eq!(decode_leaf_hash(leaf_hash(c, li)), Some((c, li)));
            }
        }
        assert_eq!(decode_leaf_hash(TXT_TAB_AM), None);
        assert_eq!(decode_leaf_hash(cat_hash(0)), None);
        assert_eq!(decode_leaf_hash(0xBEBE_4000), None);

        // Set up 3 categories (0=Body Hair, 1=Height Scale, 2=Tops).
        ENABLED.store(true, Ordering::Release);
        reset_session_state();
        AM_TAB_IDX.store(6, Ordering::Release);
        TOTAL_TABS.store(8, Ordering::Release); // 0..5 vanilla, 6=Appearance Menu, 7=Mandy & Vicki
        CAT_COUNT.store(3, Ordering::Release);
        CAT_LEAF_COUNTS[0].store(4, Ordering::Release);
        CAT_LEAF_COUNTS[1].store(22, Ordering::Release);
        CAT_LEAF_COUNTS[2].store(12, Ordering::Release);

        // 1. Open Wardrobe (`count == 1`).
        assert!(handle_cat_subcats(CAT_WARDROBE, 1, [NODE_WARDROBE, 0, 0], 1000, true));
        assert!(is_in_wardrobe());
        assert_eq!(poll_command(1000), Some(PendingCommand::WardrobeOpened));

        // 2. Simulate putting on an item in Body Studio (tab 7) / Mandy & Vicki (tab 8):
        //    background Scaleform lookups of cached `Height Scale` (`leaf_hash(1, 5)`) or
        //    `cat_hash(0..2)` while on tab 7/8 MUST NEVER hijack `ON_AM_TAB` or `ACTIVE_CAT`!
        TOTAL_TABS.store(9, Ordering::Release); // 0..5 vanilla, 6=Appearance Menu, 7=Body Studio, 8=Mandy & Vicki
        assert!(!handle_shop_menu_event([EV_ITEM_SELECTED, 7, TAB_GROUP_ID, 0, 0, 0], 1200, || {}));
        assert!(!ON_AM_TAB.load(Ordering::Acquire));
        observe_text_lookup(leaf_hash(1, 5), 1250);
        observe_text_lookup(cat_hash(0), 1251);
        observe_text_lookup(cat_hash(1), 1252);
        assert!(!ON_AM_TAB.load(Ordering::Acquire));
        assert_eq!(ACTIVE_CAT.load(Ordering::Acquire), u32::MAX);
        // Clicking row 4 in Body Studio MUST pass through (never swallowed as Height Scale!)
        // AND flag `EXTERNAL_WARDROBE_COMMIT` so AM clears any stale exit-preserve snapshot!
        assert!(!take_external_commit());
        assert!(!handle_shop_menu_event([EV_ITEM_SELECTED, 4, 0, 0, 0, 0], 1300, || {}));
        assert!(take_external_commit());
        assert!(!take_external_commit());
        assert_eq!(poll_command(1300), None);

        // 3. Switch via LB from Body Studio (tab 7) to Appearance Menu (tab 6):
        assert!(!handle_shop_menu_event([EV_TAB_PREV, 0, 0, 0, 0, 0], 1500, || {}));
        assert!(ON_AM_TAB.load(Ordering::Acquire));
        assert_eq!(ACTIVE_CAT.load(Ordering::Acquire), u32::MAX);
        // Entering AM tab fires `EnteredAmTab` so `Worn Pieces (Remove)` refreshes from live ped!
        assert_eq!(poll_command(1500), Some(PendingCommand::EnteredAmTab));
        // Stale background `leaf_hash(1, 5)` while sitting on Category list MUST NOT hijack `ACTIVE_CAT`!
        observe_text_lookup(leaf_hash(1, 5), 1520);
        assert_eq!(ACTIVE_CAT.load(Ordering::Acquire), u32::MAX);

        // Select category 2 (Tops) -> passed through so GTA VI opens Tops submenu.
        assert!(!handle_shop_menu_event([EV_ITEM_SELECTED, 2, 0, 0, 0, 0], 1600, || {}));
        handle_cat_subcats(CAT_WARDROBE, 3, [NODE_WARDROBE, TXT_TAB_AM, cat_hash(2)], 1620, true);
        assert_eq!(ACTIVE_CAT.load(Ordering::Acquire), 2);

        // Stray duplicate Select hotkey 10 ms after entering category 2 MUST be swallowed WITHOUT committing!
        assert!(handle_shop_menu_event(
            [EV_SCREEN_HOTKEY, HK_SELECT_LO, 0, 0, 0, 0],
            1630,
            || {},
        ));
        assert_eq!(poll_command(1630), None);

        // Real click on leaf 5 in Tops at t=2000 -> SWALLOWED and posts Commit(2, 5).
        assert!(handle_shop_menu_event([EV_ITEM_SELECTED, 5, 0, 0, 0, 0], 2000, || {}));
        assert_eq!(poll_command(2000), Some(PendingCommand::Commit { cat: 2, idx: 5 }));

        // 4. REGRESSION TEST FOR BUG 1: equipping a clothing item triggers a background
        //    `count == 2` (`[NODE_WARDROBE, TXT_TAB_AM]`) catalog refresh WITHOUT pressing Back!
        //    `ACTIVE_CAT` MUST NOT be wiped to `u32::MAX`!
        handle_cat_subcats(CAT_WARDROBE, 2, [NODE_WARDROBE, TXT_TAB_AM, 0], 2100, true);
        assert_eq!(ACTIVE_CAT.load(Ordering::Acquire), 2);
        // Next click inside Tops MUST still be swallowed (never leaks to native store screen)!
        assert!(handle_shop_menu_event([EV_ITEM_SELECTED, 6, 0, 0, 0, 0], 2300, || {}));
        assert_eq!(poll_command(2300), Some(PendingCommand::Commit { cat: 2, idx: 6 }));

        // 5. Press Back -> cleanly returns to Category list (and schedules `EnteredAmTab` refresh).
        assert!(!handle_shop_menu_event([EV_SCREEN_HOTKEY, HK_BACK_LO, 0, 0, 0, 0], 2500, || {}));
        assert_eq!(ACTIVE_CAT.load(Ordering::Acquire), u32::MAX);
        assert!(TAB_BAR_VISIBLE.load(Ordering::Acquire));
        assert_eq!(poll_command(2500), Some(PendingCommand::EnteredAmTab));

        // 5b. REGRESSION TEST FOR C_PREV CATEGORY STEAL (proven in beta.14 live log!):
        //     User just backed out of Tops (cat 2) and clicks Height Scale (cat 1) at t=3000.
        //     Scaleform flushes cached leaves from Tops (`leaf_hash(2, 0)` + `leaf_hash(2, 1)`)
        //     at t=3010 BEFORE drawing Height Scale (`leaf_hash(1, 0)` at t=3020)!
        //     `C_prev` (cat 2) MUST NEVER steal `ACTIVE_CAT` from `PENDING_DRILL_CAT` (cat 1)!
        assert!(!handle_shop_menu_event([EV_ITEM_SELECTED, 1, 0, 0, 0, 0], 3000, || {}));
        // Catalog prefetches can report the same stale path before the new leaves appear.
        handle_cat_subcats(CAT_WARDROBE, 3, [NODE_WARDROBE, TXT_TAB_AM, cat_hash(2)], 3005, true);
        assert_eq!(PENDING_DRILL_CAT.load(Ordering::Acquire), 1);
        assert_eq!(ACTIVE_CAT.load(Ordering::Acquire), u32::MAX);
        observe_text_lookup(leaf_hash(2, 0), 3010);
        observe_text_lookup(leaf_hash(2, 1), 3011);
        assert_eq!(ACTIVE_CAT.load(Ordering::Acquire), u32::MAX);
        assert_eq!(PENDING_DRILL_CAT.load(Ordering::Acquire), 1);
        observe_text_lookup(leaf_hash(1, 0), 3020);
        observe_text_lookup(leaf_hash(1, 1), 3021);
        // A late prefetch must not replace the category confirmed by the rendered leaves.
        handle_cat_subcats(CAT_WARDROBE, 3, [NODE_WARDROBE, TXT_TAB_AM, cat_hash(2)], 3025, true);
        assert!(ON_AM_TAB.load(Ordering::Acquire));
        assert_eq!(ACTIVE_CAT.load(Ordering::Acquire), 1);

        // Selecting Height Scale option 17 (1.50x) MUST be swallowed and commit (1, 17) even if
        // Back is pressed immediately afterward before the next script-thread poll!
        assert!(handle_shop_menu_event([EV_ITEM_SELECTED, 17, 0, 0, 0, 0], 3400, || {}));
        // Trailing `EV_ITEM_FOCUSED` 20 ms after commit MUST NOT overwrite the commit with a stale preview!
        assert!(!handle_shop_menu_event([EV_ITEM_FOCUSED, 4, 0, 0, 0, 0], 3420, || {}));
        assert_eq!(poll_command(3600), Some(PendingCommand::Commit { cat: 1, idx: 17 }));

        // 7. REGRESSION TEST FOR BACK-PRESS SCALEFORM RACE:
        //    Inside Height Scale (cat 1), press Back at t=4000; Scaleform repaints one outgoing
        //    frame of Height Scale leaves (`leaf_hash(1, 5)`) at t=4033, then renders the Category
        //    list burst (`cat_hash(0)`, `cat_hash(1)`) at t=4050. `ACTIVE_CAT` MUST stay cleared
        //    so clicking Category 2 (Tops) at t=4300 passes through and opens Tops!
        assert!(!handle_shop_menu_event([EV_ITEM_SELECTED, 0, HK_BACK_LO, 0, 0, 0], 4000, || {}));
        assert_eq!(ACTIVE_CAT.load(Ordering::Acquire), u32::MAX);
        assert_eq!(poll_command(4000), Some(PendingCommand::EnteredAmTab));
        // A stale catalog path after Back cannot reopen the category using the last leaf click.
        handle_cat_subcats(CAT_WARDROBE, 3, [NODE_WARDROBE, TXT_TAB_AM, cat_hash(1)], 4020, true);
        assert_eq!(ACTIVE_CAT.load(Ordering::Acquire), u32::MAX);
        // Outgoing Scaleform leaf frame 33ms after Back MUST be ignored!
        observe_text_lookup(leaf_hash(1, 5), 4033);
        assert_eq!(ACTIVE_CAT.load(Ordering::Acquire), u32::MAX);
        // Category list burst at t=4050 keeps us cleanly on Category list.
        observe_text_lookup(cat_hash(0), 4050);
        observe_text_lookup(cat_hash(1), 4051);
        assert!(ON_AM_TAB.load(Ordering::Acquire));
        assert_eq!(ACTIVE_CAT.load(Ordering::Acquire), u32::MAX);
        // Even if `ACTIVE_CAT` was still set from before Back, 2 distinct `cat_hash`es when
        // `LAST_BACK_MS > LAST_CAT_SELECT_MS` clear `ACTIVE_CAT` immediately (no 300ms delay!).
        ACTIVE_CAT.store(1, Ordering::Release);
        observe_text_lookup(cat_hash(0), 4060);
        observe_text_lookup(cat_hash(2), 4061);
        assert_eq!(ACTIVE_CAT.load(Ordering::Acquire), u32::MAX);
        assert_eq!(poll_command(4061), Some(PendingCommand::EnteredAmTab));
        // Clicking Category 2 (Tops) at t=4300 passes through (returns false) and drills into Tops!
        assert!(!handle_shop_menu_event([EV_ITEM_SELECTED, 2, 0, 0, 0, 0], 4300, || {}));
        // Even within 500ms of Back, `matches_pending` lets the newly clicked category enter!
        observe_text_lookup(leaf_hash(2, 0), 4320);
        assert_eq!(ACTIVE_CAT.load(Ordering::Acquire), 2);
        // Clicking leaf 3 in Tops at t=4600 is swallowed and commits (2, 3)!
        assert!(handle_shop_menu_event([EV_ITEM_SELECTED, 3, 0, 0, 0, 0], 4600, || {}));
        assert_eq!(poll_command(4600), Some(PendingCommand::Commit { cat: 2, idx: 3 }));

        // 8. REGRESSION TEST FOR "BLACK HALTERNECK MINI DRESS" BORROWED-REF REDIRECT:
        //    User equips `Naked` inside `Outfits` (tab 0 -> `count == 3` sets `TAB_BAR_VISIBLE=false`),
        //    and GTA VI auto-returns to the top-level tab bar WITHOUT sending Back. Pressing LB/RB
        //    MUST still switch tabs cleanly (and a 3-category burst self-heals even if `CUR_TAB` drifted!),
        //    so clicking a category and selecting a leaf is 100% swallowed (never leaks to borrowed refs!).
        assert!(!handle_shop_menu_event([EV_ITEM_SELECTED, 0, TAB_GROUP_ID, 0, 0, 0], 5000, || {}));
        assert!(!handle_shop_menu_event([EV_ITEM_SELECTED, 2, 0, 0, 0, 0], 5050, || {})); // Select Naked
        handle_cat_subcats(CAT_WARDROBE, 3, [NODE_WARDROBE, 0x0EBA_FD9B, 0xBEBE_1234], 5060, true);
        assert!(!TAB_BAR_VISIBLE.load(Ordering::Acquire)); // Native drill hid tab bar, no Back sent!
        // Now press LB 3 times from tab 0 -> 8 -> 7 -> 6 (Appearance Menu) across 9 tabs!
        assert!(!handle_shop_menu_event([EV_TAB_PREV, 0, 0, 0, 0, 0], 5200, || {}));
        assert!(!handle_shop_menu_event([EV_TAB_PREV, 0, 0, 0, 0, 0], 5300, || {}));
        assert!(!handle_shop_menu_event([EV_TAB_PREV, 0, 0, 0, 0, 0], 5400, || {}));
        assert!(ON_AM_TAB.load(Ordering::Acquire));
        assert_eq!(CUR_TAB.load(Ordering::Acquire), 6);
        assert_eq!(poll_command(5400), Some(PendingCommand::EnteredAmTab));
        // Even if `CUR_TAB` had drifted to 5, a 3-category burst right after tab switch self-heals it!
        CUR_TAB.store(5, Ordering::Release);
        ON_AM_TAB.store(false, Ordering::Release);
        observe_text_lookup(cat_hash(0), 5420);
        observe_text_lookup(cat_hash(1), 5425);
        observe_text_lookup(cat_hash(2), 5430);
        assert!(ON_AM_TAB.load(Ordering::Acquire));
        assert_eq!(CUR_TAB.load(Ordering::Acquire), 6);
        assert_eq!(poll_command(5430), Some(PendingCommand::EnteredAmTab));
        // Click category 1 via explicit `EV_ITEM_SELECTED(1)` -> enters cat 1!
        assert!(!handle_shop_menu_event([EV_ITEM_SELECTED, 1, 0, 0, 0, 0], 5500, || {}));
        observe_text_lookup(leaf_hash(1, 0), 5530);
        observe_text_lookup(leaf_hash(1, 1), 5535);
        assert_eq!(ACTIVE_CAT.load(Ordering::Acquire), 1);
        // Select inside cat 1 MUST be swallowed (returns true, NEVER leaks to borrowed_refs[0]!).
        assert!(handle_shop_menu_event([EV_ITEM_SELECTED, 2, 0, 0, 0, 0], 5800, || {}));
        assert_eq!(poll_command(5800), Some(PendingCommand::Commit { cat: 1, idx: 2 }));

        // 9. Save reload calls `reset_session_state()` -> zero stale state leaks across saves.
        reset_session_state();
        assert!(!is_in_wardrobe());
        assert!(!ON_AM_TAB.load(Ordering::Acquire));
        assert_eq!(ACTIVE_CAT.load(Ordering::Acquire), u32::MAX);
        assert!(TAB_BAR_VISIBLE.load(Ordering::Acquire));
    }

    #[test]
    fn standalone_top_level_tabs_and_outfits_naked_dispatch_cleanly() {
        ENABLED.store(true, Ordering::Release);
        reset_session_state();
        let bs = vec![NativeEntry::BodyPreset {
            label: String::from("Preset: Curvy"),
            preset_idx: 1,
        }];
        let mv = vec![
            NativeEntry::CharacterSwap {
                label: String::from("Play as Mandy"),
                target: 1,
            },
            NativeEntry::MandyVicki {
                label: String::from("Mandy — Default"),
                idx: 0,
            },
        ];
        sync_standalone_tabs(&bs, &mv, true);
        assert!(!lookup_local_label(TXT_TAB_BS).is_null());
        assert!(!lookup_local_label(TXT_TAB_MV).is_null());
        assert!(!lookup_local_label(TXT_OUTFIT_NAKED).is_null());

        // Tabs: 0=Outfits (with Naked at idx 3), 6=Body Studio, 7=Mandy and Vicki, 8=Appearance Menu
        OUTFITS_TAB_IDX.store(0, Ordering::Release);
        NAKED_OUTFIT_IDX.store(3, Ordering::Release);
        BS_TAB_IDX.store(6, Ordering::Release);
        MV_TAB_IDX.store(7, Ordering::Release);
        AM_TAB_IDX.store(8, Ordering::Release);
        TOTAL_TABS.store(9, Ordering::Release);

        // Open Wardrobe -> on Outfits tab (0).
        assert!(handle_cat_subcats(CAT_WARDROBE, 1, [NODE_WARDROBE, 0, 0], 1000, true));
        assert_eq!(poll_command(1000), Some(PendingCommand::WardrobeOpened));

        // Focus & Select Naked (idx 3) in Outfits -> swallowed and emits EquipNaked!
        assert!(!handle_shop_menu_event([EV_ITEM_FOCUSED, 3, 0, 0, 0, 0], 1100, || {}));
        assert!(handle_shop_menu_event([EV_ITEM_SELECTED, 3, 0, 0, 0, 0], 1200, || {}));
        assert_eq!(poll_command(1200), Some(PendingCommand::EquipNaked));
        assert!(!take_external_commit());

        // Direct-click Body Studio top-level tab (6) -> flat 1-level tab active immediately!
        assert!(!handle_shop_menu_event([EV_ITEM_SELECTED, 6, TAB_GROUP_ID, 0, 0, 0], 1400, || {}));
        assert!(ON_AM_TAB.load(Ordering::Acquire));
        assert_eq!(ACTIVE_CAT.load(Ordering::Acquire), CAT_IDX_BS as u32);
        // Select row 0 in Body Studio at t=1700 -> swallowed and commits (CAT_IDX_BS, 0)!
        assert!(handle_shop_menu_event([EV_ITEM_SELECTED, 0, 0, 0, 0, 0], 1700, || {}));
        assert_eq!(
            poll_command(1700),
            Some(PendingCommand::Commit {
                cat: CAT_IDX_BS,
                idx: 0
            })
        );

        // RB from flat Body Studio tab (6) -> Mandy and Vicki tab (7) works cleanly!
        assert!(!handle_shop_menu_event([EV_TAB_NEXT, 0, 0, 0, 0, 0], 1900, || {}));
        assert_eq!(CUR_TAB.load(Ordering::Acquire), 7);
        assert_eq!(ACTIVE_CAT.load(Ordering::Acquire), CAT_IDX_MV as u32);
        // Select row 1 in Mandy & Vicki at t=2200 -> swallowed and commits (CAT_IDX_MV, 1)!
        assert!(handle_shop_menu_event([EV_ITEM_SELECTED, 1, 0, 0, 0, 0], 2200, || {}));
        assert_eq!(
            poll_command(2200),
            Some(PendingCommand::Commit {
                cat: CAT_IDX_MV,
                idx: 1
            })
        );

        // Clean up global standalone flags for subsequent tests.
        sync_standalone_tabs(&[], &[], false);
        BS_TAB_IDX.store(u32::MAX, Ordering::Release);
        MV_TAB_IDX.store(u32::MAX, Ordering::Release);
        NAKED_OUTFIT_IDX.store(u32::MAX, Ordering::Release);
        reset_session_state();
    }

    #[test]
    fn visible_tab_index_prevents_jewelry_and_mandy_vicki_and_body_studio_off_by_one_bugs() {
        // REGRESSION TEST FOR BUGS 1, 2, AND 3:
        // On Lucia when `One Pieces` is hidden:
        //   Raw `wn.kids` has 6 vanilla + 3 custom tabs = 9 raw tabs (`BS=6, MV=7, AM=8`).
        //   Visible `CategoryList` has `vis_count = 8`:
        //     0=Outfits, 1=Tops, 2=Bottoms, 3=Shoes, 4=Jewelry, 5=Body Studio, 6=Mandy & Vicki, 7=Appearance Menu!
        assert_eq!(compute_visible_tab_idx(8, 6, 9), 5); // Body Studio = 5 (NEVER collides with Jewelry=4 or MV=6!)
        assert_eq!(compute_visible_tab_idx(8, 7, 9), 6); // Mandy & Vicki = 6 (NEVER falls through to borrowed tank top!)
        assert_eq!(compute_visible_tab_idx(8, 8, 9), 7); // Appearance Menu = 7

        // On Lucia when `One Pieces` IS visible (`vis_count = 9`, `raw_total = 9`):
        assert_eq!(compute_visible_tab_idx(9, 6, 9), 6);
        assert_eq!(compute_visible_tab_idx(9, 7, 9), 7);
        assert_eq!(compute_visible_tab_idx(9, 8, 9), 8);

        // On Jason (5 visible vanilla tabs out of 6 raw; MV hidden; BS=6, AM=7, raw_total=8, vis_count=7):
        assert_eq!(compute_visible_tab_idx(7, 6, 8), 5); // Body Studio = 5
        assert_eq!(compute_visible_tab_idx(7, 7, 8), 6); // Appearance Menu = 6

        // Verify live state machine with `vis_count = 8` (Lucia with One Pieces hidden):
        ENABLED.store(true, Ordering::Release);
        reset_session_state();
        let bs = vec![
            NativeEntry::BodyPresetCycle { label: String::from("Preset: Vanilla Stock (L/R)") },
            NativeEntry::BodySlider { label: String::from("Breasts: [====----] +0%"), channel_idx: 0 },
        ];
        let mv = vec![
            NativeEntry::MandyVicki { label: String::from("Mandy's Bikini"), idx: 0 },
        ];
        sync_standalone_tabs(&bs, &mv, true);
        BS_TAB_IDX.store(5, Ordering::Release);
        MV_TAB_IDX.store(6, Ordering::Release);
        AM_TAB_IDX.store(7, Ordering::Release);
        TOTAL_TABS.store(8, Ordering::Release);

        assert!(handle_cat_subcats(CAT_WARDROBE, 1, [NODE_WARDROBE, 0, 0], 1000, true));
        let _ = poll_command(1000);

        // Bug 3 proof: Tab 4 (Jewelry) MUST pass Select through (NEVER swallowed)!
        assert!(!handle_shop_menu_event([EV_ITEM_SELECTED, 4, TAB_GROUP_ID, 0, 0, 0], 1100, || {}));
        assert!(!ON_AM_TAB.load(Ordering::Acquire));
        assert!(!handle_shop_menu_event([EV_ITEM_SELECTED, 0, 0, 0, 0, 0], 1200, || {}));

        // Bug 1 proof: Tab 5 (Body Studio) activates `CAT_IDX_BS`, handles `HK_ADJUST_STEPPER` right/left,
        // `HK_OPTION` quick-save, and `HK_EXTRA_OPT` reset row!
        assert!(!handle_shop_menu_event([EV_ITEM_SELECTED, 5, TAB_GROUP_ID, 0, 0, 0], 1300, || {}));
        assert!(is_on_body_studio_tab());
        assert!(!handle_shop_menu_event([EV_ITEM_FOCUSED, 1, 0, 0, 0, 0], 1310, || {}));
        assert!(handle_shop_menu_event([EV_SCREEN_HOTKEY, HK_ADJUST_STEPPER_LO, 0, 1, 0, 0], 1400, || {}));
        assert_eq!(
            poll_command(1400),
            Some(PendingCommand::BodyStudioStep { row: 1, right: true, fine: false })
        );
        assert!(handle_shop_menu_event([EV_SCREEN_HOTKEY, HK_OPTION_LO, 0, 0, 0, 0], 1500, || {}));
        assert_eq!(poll_command(1500), Some(PendingCommand::BodyStudioQuickSave));
        assert!(handle_shop_menu_event([EV_SCREEN_HOTKEY, HK_EXTRA_OPT_LO, 0, 0, 0, 0], 1600, || {}));
        assert_eq!(poll_command(1600), Some(PendingCommand::BodyStudioResetRow { row: 1 }));

        // Bug 2 proof: Tab 6 (Mandy and Vicki) activates `CAT_IDX_MV` and ALWAYS swallows Select
        // (never falling through to `SHOP_MENU`'s `thin strapped crop tank` color picker)!
        assert!(!handle_shop_menu_event([EV_ITEM_SELECTED, 6, TAB_GROUP_ID, 0, 0, 0], 1700, || {}));
        assert!(ON_AM_TAB.load(Ordering::Acquire));
        assert_eq!(ACTIVE_CAT.load(Ordering::Acquire), CAT_IDX_MV as u32);
        assert!(handle_shop_menu_event([EV_ITEM_SELECTED, 0, 0, 0, 0, 0], 2000, || {}));
        assert_eq!(poll_command(2000), Some(PendingCommand::Commit { cat: CAT_IDX_MV, idx: 0 }));

        // Clean up global state
        sync_standalone_tabs(&[], &[], false);
        BS_TAB_IDX.store(u32::MAX, Ordering::Release);
        MV_TAB_IDX.store(u32::MAX, Ordering::Release);
        reset_session_state();
    }

    #[test]
    fn wardrobe_synthetic_budget_stays_far_below_shop_menu_overflow_trap() {
        // P0 CRASH REGRESSION TEST (`beta.39` `0x80000003` at `+0x690555 <- +0x51a437c`, `rbx=0x2038`):
        // 1. NEVER inject the redundant 848-entry `Appearance Menu` tab into Safehouse Wardrobe —
        //    keep ONLY exact 1:1 `VICBBE` (`Body Studio` + `Outfits -> Naked`) & `bbc-mods` (`Mandy and Vicki`).
        assert!(!INJECT_APPEARANCE_MENU_TAB);
        // 2. Pool per leaf capped at `<= 64` (matching `bbc-mods/wardrobe.rs:1730`), with balanced
        //    per-tab fallback sampling (`PER_TAB_BUDGET = 12`) so both Lucia & Jason get owned starter refs.
        assert!(MAX_POOL <= 64);
        assert!(PER_TAB_BUDGET >= 8 && PER_TAB_BUDGET <= 16);
        // 3. Total synthetic leaves per catalog stays strictly under 120 (max `56*2 + 1 = 113`, actual
        //    Lucia active = `42 + 33 + 1 = 76` leaves, keeping total Wardrobe leaves ~190 << 1024 so
        //    GTA VI's `0x2038` flat-node buffer can NEVER overflow!).
        assert!(MAX_SYNTHETIC_LEAVES_PER_CATALOG <= 120);
        // 4. Total synthetic `ItemRef`s per catalog stays <= 8,000 worst-case (`<= 4,864` active on Lucia —
        //    10x below `beta.32`'s 46,608 crash and 66x below `beta.39`'s 320,628 overflow!).
        assert!(MAX_SYNTHETIC_ITEM_REFS_PER_CATALOG <= 8_000);
        assert!((42 + 33 + 1) * MAX_POOL <= 5_000);
        // 5. Verify exact visible tab indices for 2 custom tabs on Lucia (`One Pieces` hidden -> `vis_count=7`, `raw_total=8`)
        //    and 1 custom tab on Jason (`vis_count=6`, `raw_total=7`): ZERO collision with `Jewelry = 4`!
        assert_eq!(compute_visible_tab_idx(7, 6, 8), 5); // Lucia Body Studio = 5 (Jewelry = 4!)
        assert_eq!(compute_visible_tab_idx(7, 7, 8), 6); // Lucia Mandy & Vicki = 6
        assert_eq!(compute_visible_tab_idx(6, 6, 7), 5); // Jason Body Studio = 5 (Jewelry = 4!)
    }
}
