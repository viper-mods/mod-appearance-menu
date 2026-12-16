//! Native GTA VI Start / Pause Menu -> **Mod Settings** integration.
//!
//! 1:1 `no_std` port of `fxceless/bbc-mods` (`pause_entries.rs`, `native_screen.rs`,
//! `switches.rs`, GPL-3.0-or-later). Auto-yields cleanly if `bbc_mods.dll` is loaded.

pub(crate) mod native_screen;
pub(crate) mod pause_entries;
pub(crate) mod switches;

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::ffi::c_char;
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use viper_rt::sys::Mutex;

/// Actions triggered from Pause Menu -> Mod Settings, drained safely on the script thread.
#[derive(Clone, Debug, PartialEq)]
pub enum PauseModAction {
    /// 0 = Lucia, 1 = Mandy, 2 = Vicki
    SwapCharacter(usize),
    ApplyBodyPreset(usize),
    SetNormalTier(usize),
    SetUncapped(bool),
    SetKeepNaked(bool),
    SetObodyEnabled(bool),
    SetObodyRangeMeters(f32),
    SetObodyHoldStill(bool),
    SetObodyWorldAuto(bool),
    SetObodyKbVk(i32),
    /// `(pad_modifier_mask, pad_button_mask)`
    SetObodyPadCombo(u16, u16),
    ClearSavedObodyModels,
}

static ACTION_QUEUE: Mutex<Vec<PauseModAction>> = Mutex::new(Vec::new());
static REGISTERED: AtomicBool = AtomicBool::new(false);

// Cached UI state mirrored from script thread for instant lock-free reads inside Pause Menu callbacks.
static CHAR_SWAP_IDX: AtomicUsize = AtomicUsize::new(0); // 0=Lucia, 1=Mandy, 2=Vicki
static BODY_PRESET_IDX: AtomicUsize = AtomicUsize::new(0);
static BODY_PRESET_NAMES: Mutex<Vec<String>> = Mutex::new(Vec::new());
static NORMAL_TIER_IDX: AtomicUsize = AtomicUsize::new(0);
static UNCAPPED_ON: AtomicBool = AtomicBool::new(false);
static KEEP_NAKED_ON: AtomicBool = AtomicBool::new(true);

static OBODY_ENABLED: AtomicBool = AtomicBool::new(true);
static OBODY_RANGE_IDX: AtomicUsize = AtomicUsize::new(3); // 12 m default
static OBODY_HOLD_STILL: AtomicBool = AtomicBool::new(true);
static OBODY_WORLD_AUTO: AtomicBool = AtomicBool::new(false);
static OBODY_KB_IDX: AtomicUsize = AtomicUsize::new(0); // 'O'
static OBODY_PAD_IDX: AtomicUsize = AtomicUsize::new(0); // LB + D-Pad Down

const STARE_RANGES_M: [f32; 8] = [6.0, 8.0, 10.0, 12.0, 14.0, 16.0, 18.0, 20.0];
const STARE_RANGE_LABELS: [&str; 8] = ["6 m", "8 m", "10 m", "12 m", "14 m", "16 m", "18 m", "20 m"];

const KB_VKS: [i32; 8] = [0x4F, 0x50, 0x4B, 0x4C, 0x78, 0x79, 0x2D, 0];
const KB_LABELS: [&str; 8] = ["O", "P", "K", "L", "F9", "F10", "Insert", "Disabled"];

// XInput bitmasks: LB=0x0100, RB=0x0200, D-Pad Down=0x0002, D-Pad Right=0x0008
const PAD_COMBOS: [(u16, u16); 5] = [
    (0x0100, 0x0002), // LB + D-Pad Down (VICBBE v1.2.0 default)
    (0x0100, 0x0008), // LB + D-Pad Right
    (0x0200, 0x0002), // RB + D-Pad Down
    (0x0200, 0x0008), // RB + D-Pad Right
    (0, 0),           // Disabled
];
const PAD_LABELS: [&str; 5] = [
    "LB + D-Pad Down",
    "LB + D-Pad Right",
    "RB + D-Pad Down",
    "RB + D-Pad Right",
    "Disabled",
];

fn push_action(a: PauseModAction) {
    let mut q = ACTION_QUEUE.lock();
    if q.len() < 32 {
        q.push(a);
    }
}

pub fn drain_actions() -> Vec<PauseModAction> {
    let mut q = ACTION_QUEUE.lock();
    core::mem::take(&mut *q)
}

pub fn sync_character_swap_idx(idx: usize) {
    CHAR_SWAP_IDX.store(idx.min(2), Ordering::Release);
}

pub fn sync_body_studio_state(
    preset_names: Vec<String>,
    preset_idx: usize,
    normal_tier_idx: usize,
    uncapped: bool,
    keep_naked: bool,
) {
    *BODY_PRESET_NAMES.lock() = preset_names;
    BODY_PRESET_IDX.store(preset_idx, Ordering::Release);
    NORMAL_TIER_IDX.store(normal_tier_idx.min(4), Ordering::Release);
    UNCAPPED_ON.store(uncapped, Ordering::Release);
    KEEP_NAKED_ON.store(keep_naked, Ordering::Release);
}

pub fn sync_obody_state(
    enabled: bool,
    stare_range_m: f32,
    hold_still: bool,
    world_auto: bool,
    kb_vk: i32,
    pad_mod: u16,
    pad_btn: u16,
) {
    OBODY_ENABLED.store(enabled, Ordering::Release);
    let r_idx = STARE_RANGES_M
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| {
            let da = (*a - stare_range_m).abs();
            let db = (*b - stare_range_m).abs();
            da.partial_cmp(&db).unwrap_or(core::cmp::Ordering::Equal)
        })
        .map(|(i, _)| i)
        .unwrap_or(3);
    OBODY_RANGE_IDX.store(r_idx, Ordering::Release);
    OBODY_HOLD_STILL.store(hold_still, Ordering::Release);
    OBODY_WORLD_AUTO.store(world_auto, Ordering::Release);
    let kb_idx = KB_VKS.iter().position(|&v| v == kb_vk).unwrap_or(0);
    OBODY_KB_IDX.store(kb_idx, Ordering::Release);
    let pad_idx = PAD_COMBOS
        .iter()
        .position(|&(m, b)| m == pad_mod && b == pad_btn)
        .unwrap_or(0);
    OBODY_PAD_IDX.store(pad_idx, Ordering::Release);
}

fn register_all_tabs() {
    if REGISTERED.swap(true, Ordering::AcqRel) {
        return;
    }

    // 1. Character Swap tab (1:1 bbc-mods: Lucia plays as Lucia / Mandy / Vicki)
    fn char_values() -> Vec<String> {
        vec![
            String::from("Lucia"),
            String::from("Mandy"),
            String::from("Vicki"),
        ]
    }
    fn char_get() -> usize {
        CHAR_SWAP_IDX.load(Ordering::Acquire).min(2)
    }
    fn char_set(idx: usize) {
        let idx = idx.min(2);
        CHAR_SWAP_IDX.store(idx, Ordering::Release);
        push_action(PauseModAction::SwapCharacter(idx));
    }
    switches::register_choice(
        "Character Swap",
        "swap.lucia_as",
        "Lucia plays as",
        "Swap Lucia between Lucia, Mandy, and Vicki with full body, skin, and wardrobe support.",
        char_values,
        char_get,
        char_set,
    );

    // 2. Body Studio tab (1:1 VICBBE)
    fn preset_values() -> Vec<String> {
        let g = BODY_PRESET_NAMES.lock();
        if g.is_empty() {
            vec![String::from("Vanilla Stock")]
        } else {
            g.clone()
        }
    }
    fn preset_get() -> usize {
        BODY_PRESET_IDX.load(Ordering::Acquire)
    }
    fn preset_set(idx: usize) {
        BODY_PRESET_IDX.store(idx, Ordering::Release);
        push_action(PauseModAction::ApplyBodyPreset(idx));
    }
    switches::register_choice(
        "Body Studio",
        "body.preset",
        "CBBE / HIMBO Preset",
        "Apply a gender-matched CBBE, VICBBE, or HIMBO body preset immediately.",
        preset_values,
        preset_get,
        preset_set,
    );

    fn normal_values() -> Vec<String> {
        vec![
            String::from("Auto"),
            String::from("Smooth"),
            String::from("Athletic"),
            String::from("Six-Pack"),
            String::from("Heavy"),
        ]
    }
    fn normal_get() -> usize {
        NORMAL_TIER_IDX.load(Ordering::Acquire).min(4)
    }
    fn normal_set(idx: usize) {
        let idx = idx.min(4);
        NORMAL_TIER_IDX.store(idx, Ordering::Release);
        push_action(PauseModAction::SetNormalTier(idx));
    }
    switches::register_choice(
        "Body Studio",
        "body.normal_tier",
        "Skin Normal / Abs Tier",
        "Select native skin normal map definition (Auto follows active body sliders).",
        normal_values,
        normal_get,
        normal_set,
    );

    fn uncapped_get() -> bool {
        UNCAPPED_ON.load(Ordering::Acquire)
    }
    fn uncapped_set(on: bool) {
        UNCAPPED_ON.store(on, Ordering::Release);
        push_action(PauseModAction::SetUncapped(on));
    }
    switches::register(
        "Body Studio",
        "body.uncapped",
        "Uncapped Slider Range (-200% to +400%)",
        "Unlock extended body slider limits beyond standard 0%-100% bounds.",
        uncapped_get,
        uncapped_set,
    );

    fn keep_naked_get() -> bool {
        KEEP_NAKED_ON.load(Ordering::Acquire)
    }
    fn keep_naked_set(on: bool) {
        KEEP_NAKED_ON.store(on, Ordering::Release);
        push_action(PauseModAction::SetKeepNaked(on));
    }
    switches::register(
        "Body Studio",
        "body.keep_naked",
        "Keep Naked on Wardrobe Exit",
        "Prevents GTA VI from restoring default tank top & jeans when exiting Wardrobe naked.",
        keep_naked_get,
        keep_naked_set,
    );

    // 3. OBody: NPC Switcher tab (1:1 VICBBE v1.2.0)
    fn obody_en_get() -> bool {
        OBODY_ENABLED.load(Ordering::Acquire)
    }
    fn obody_en_set(on: bool) {
        OBODY_ENABLED.store(on, Ordering::Release);
        push_action(PauseModAction::SetObodyEnabled(on));
    }
    switches::register(
        "OBody: NPC Switcher",
        "obody.enabled",
        "Enable VI OBody Live Switcher",
        "Press O or LB + D-Pad Down while looking at an NPC to preview & apply CBBE presets live.",
        obody_en_get,
        obody_en_set,
    );

    fn range_values() -> Vec<String> {
        STARE_RANGE_LABELS.iter().map(|&s| String::from(s)).collect()
    }
    fn range_get() -> usize {
        OBODY_RANGE_IDX.load(Ordering::Acquire).min(STARE_RANGES_M.len() - 1)
    }
    fn range_set(idx: usize) {
        let idx = idx.min(STARE_RANGES_M.len() - 1);
        OBODY_RANGE_IDX.store(idx, Ordering::Release);
        push_action(PauseModAction::SetObodyRangeMeters(STARE_RANGES_M[idx]));
    }
    switches::register_choice(
        "OBody: NPC Switcher",
        "obody.stare_range",
        "Max Stare Range",
        "Maximum distance (6 m to 20 m) to target an NPC you are looking directly at.",
        range_values,
        range_get,
        range_set,
    );

    fn hold_get() -> bool {
        OBODY_HOLD_STILL.load(Ordering::Acquire)
    }
    fn hold_set(on: bool) {
        OBODY_HOLD_STILL.store(on, Ordering::Release);
        push_action(PauseModAction::SetObodyHoldStill(on));
    }
    switches::register(
        "OBody: NPC Switcher",
        "obody.hold_still",
        "Hold Targeted NPC Still",
        "Gently pauses the targeted NPC's walking task while the OBody floating list is open.",
        hold_get,
        hold_set,
    );

    fn world_auto_get() -> bool {
        OBODY_WORLD_AUTO.load(Ordering::Acquire)
    }
    fn world_auto_set(on: bool) {
        OBODY_WORLD_AUTO.store(on, Ordering::Release);
        push_action(PauseModAction::SetObodyWorldAuto(on));
    }
    switches::register(
        "OBody: NPC Switcher",
        "obody.world_auto",
        "World Auto-Distribution (Female NPCs)",
        "Automatically assigns gender-matched CBBE presets to ambient female NPCs.",
        world_auto_get,
        world_auto_set,
    );

    fn kb_values() -> Vec<String> {
        KB_LABELS.iter().map(|&s| String::from(s)).collect()
    }
    fn kb_get() -> usize {
        OBODY_KB_IDX.load(Ordering::Acquire).min(KB_VKS.len() - 1)
    }
    fn kb_set(idx: usize) {
        let idx = idx.min(KB_VKS.len() - 1);
        OBODY_KB_IDX.store(idx, Ordering::Release);
        push_action(PauseModAction::SetObodyKbVk(KB_VKS[idx]));
    }
    switches::register_choice(
        "OBody: NPC Switcher",
        "obody.key_open",
        "Open OBody (Keyboard)",
        "Keyboard shortcut to open the native floating OBody preset list.",
        kb_values,
        kb_get,
        kb_set,
    );

    fn pad_values() -> Vec<String> {
        PAD_LABELS.iter().map(|&s| String::from(s)).collect()
    }
    fn pad_get() -> usize {
        OBODY_PAD_IDX.load(Ordering::Acquire).min(PAD_COMBOS.len() - 1)
    }
    fn pad_set(idx: usize) {
        let idx = idx.min(PAD_COMBOS.len() - 1);
        OBODY_PAD_IDX.store(idx, Ordering::Release);
        let (m, b) = PAD_COMBOS[idx];
        push_action(PauseModAction::SetObodyPadCombo(m, b));
    }
    switches::register_choice(
        "OBody: NPC Switcher",
        "obody.pad_open",
        "Open OBody (Controller)",
        "Controller button combo to open the native floating OBody preset list.",
        pad_values,
        pad_get,
        pad_set,
    );

    fn clear_get() -> bool {
        false
    }
    fn clear_set(on: bool) {
        if on {
            push_action(PauseModAction::ClearSavedObodyModels);
        }
    }
    switches::register(
        "OBody: NPC Switcher",
        "obody.clear_saved",
        "Clear Saved NPC Models",
        "Toggle On to clear all saved per-NPC-model OBody preset assignments in obody.json.",
        clear_get,
        clear_set,
    );
}

/// Text lookup callback invoked by `wardrobe_native::hook_text_lookup`.
#[inline]
pub(crate) fn lookup_text(hash: u32) -> Option<*const c_char> {
    if !pause_entries::is_installed() {
        return None;
    }
    native_screen::text_for(hash)
}

/// Registers tabs and installs native Pause Menu -> **Mod Settings** hooks.
/// Auto-yields cleanly if `bbc_mods.dll` already owns the Pause Menu slots.
pub fn install(base: usize) -> bool {
    register_all_tabs();
    pause_entries::install(base)
}
