//! Native GTA VI Start / Pause Menu -> **Mod Settings** integration.
//!
//! 1:1 `no_std` port of `fxceless/bbc-mods` (`pause_entries.rs`, `native_screen.rs`,
//! `switches.rs`, GPL-3.0-or-later) + `fxceless/VICBBE` (`mod_settings.rs`).
//! Auto-yields cleanly if `bbc_mods.dll` is loaded.

pub(crate) mod native_screen;
pub(crate) mod pause_entries;
pub(crate) mod switches;

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::ffi::c_char;
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use crate::upstream_rva::SyncMutex as Mutex;

/// Actions triggered from Pause Menu -> Mod Settings, drained on BOTH `scrThread::UpdateAll`
/// and VIper's script tick so preset / swap / jiggle edits apply live immediately!
#[derive(Clone, Debug, PartialEq)]
pub enum PauseModAction {
    /// 0 = Lucia, 1 = Mandy, 2 = Vicki (true in-place `char_swap` replacement).
    SwapCharacter(usize),
    /// Strictly gender-isolated female preset (`slot = 1`: Lucia / Mandy / Vicki).
    ApplyFemalePreset(usize),
    /// Strictly gender-isolated male preset (`slot = 0`: Jason).
    ApplyMalePreset(usize),
    SetNormalTier(usize),
    SetUncapped(bool),
    SetKeepNaked(bool),
    SetJiggleMirrorAll(bool),
    /// Master jiggle percentage (`0..=250`, `100` = Vanilla).
    SetMasterJiggleX100(u16),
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

// Strictly gender-separated preset lists & indices so Lucia NEVER sees Jason's preset
// and Jason NEVER sees Lucia's preset!
static FEMALE_PRESET_IDX: AtomicUsize = AtomicUsize::new(0);
static FEMALE_PRESET_NAMES: Mutex<Vec<String>> = Mutex::new(Vec::new());
static MALE_PRESET_IDX: AtomicUsize = AtomicUsize::new(0);
static MALE_PRESET_NAMES: Mutex<Vec<String>> = Mutex::new(Vec::new());

static NORMAL_TIER_IDX: AtomicUsize = AtomicUsize::new(0);
static UNCAPPED_ON: AtomicBool = AtomicBool::new(false);
static KEEP_NAKED_ON: AtomicBool = AtomicBool::new(true);
static JIGGLE_MIRROR_ALL: AtomicBool = AtomicBool::new(true);
static JIGGLE_IDX: AtomicUsize = AtomicUsize::new(4); // index 4 = 100% (Vanilla)

static OBODY_ENABLED: AtomicBool = AtomicBool::new(true);
static OBODY_RANGE_IDX: AtomicUsize = AtomicUsize::new(3); // 12 m default
static OBODY_HOLD_STILL: AtomicBool = AtomicBool::new(true);
static OBODY_WORLD_AUTO: AtomicBool = AtomicBool::new(false);
static OBODY_KB_IDX: AtomicUsize = AtomicUsize::new(0); // 'O'
static OBODY_PAD_IDX: AtomicUsize = AtomicUsize::new(0); // LB + D-Pad Down

const JIGGLE_STEPS_X100: [u16; 11] = [0, 25, 50, 75, 100, 125, 150, 175, 200, 225, 250];
const JIGGLE_STEP_LABELS: [&str; 11] = [
    "0% (Off / Frozen)",
    "25% (Very Firm)",
    "50% (Firm)",
    "75% (Subtle)",
    "100% (Vanilla)",
    "125% (Soft)",
    "150% (Bouncy)",
    "175% (Very Bouncy)",
    "200% (High)",
    "225% (Very High)",
    "250% (Maximum)",
];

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
    crate::char_swap::set_lucia_choice(idx.min(2));
}

/// Syncs BOTH female (`Lucia / Mandy / Vicki`) and male (`Jason`) preset lists and indices
/// independently so Pause Menu -> Mod Settings NEVER mixes genders!
pub fn sync_body_studio_state(
    female_preset_names: Vec<String>,
    female_preset_idx: usize,
    male_preset_names: Vec<String>,
    male_preset_idx: usize,
    normal_tier_idx: usize,
    uncapped: bool,
    keep_naked: bool,
    jiggle_mirror_all: bool,
    master_jiggle_x100: u16,
) {
    *FEMALE_PRESET_NAMES.lock() = female_preset_names;
    FEMALE_PRESET_IDX.store(female_preset_idx, Ordering::Release);
    *MALE_PRESET_NAMES.lock() = male_preset_names;
    MALE_PRESET_IDX.store(male_preset_idx, Ordering::Release);
    NORMAL_TIER_IDX.store(normal_tier_idx.min(4), Ordering::Release);
    UNCAPPED_ON.store(uncapped, Ordering::Release);
    KEEP_NAKED_ON.store(keep_naked, Ordering::Release);
    crate::wardrobe_naked::set_keep_naked_on_exit(keep_naked);
    JIGGLE_MIRROR_ALL.store(jiggle_mirror_all, Ordering::Release);
    let j_idx = JIGGLE_STEPS_X100
        .iter()
        .enumerate()
        .min_by_key(|(_, v)| v.abs_diff(master_jiggle_x100))
        .map(|(i, _)| i)
        .unwrap_or(4);
    JIGGLE_IDX.store(j_idx, Ordering::Release);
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

    // 1. Character Swap tab (1:1 `bbc-mods`: true in-place replacement keeping Safehouse Wardrobe!)
    fn char_values() -> Vec<String> {
        vec![
            String::from("Lucia (herself)"),
            String::from("Mandy"),
            String::from("Vicki"),
        ]
    }
    fn char_get() -> usize {
        crate::char_swap::lucia_choice().min(2)
    }
    fn char_set(idx: usize) {
        let idx = idx.min(2);
        // Apply immediately via verbatim `bbc-mods` in-place `char_swap` hooks (NO `set_player_model`!)
        crate::char_swap::set_lucia_choice(idx);
        push_action(PauseModAction::SwapCharacter(idx));
    }
    switches::register_choice(
        "Character Swap",
        "swap.lucia_as",
        "Lucia plays as",
        "True in-place character replacement for Lucia (Lucia / Mandy / Vicki) with full Safehouse Wardrobe support.",
        char_values,
        char_get,
        char_set,
    );

    fn swap_places_get() -> bool {
        crate::char_swap::settings::swap_places()
    }
    fn swap_places_set(on: bool) {
        crate::char_swap::settings::set_swap_places(on);
    }
    switches::register(
        "Character Swap",
        "swap.swap_places",
        "Swap Places (NPC wears Lucia)",
        "When playing as Mandy or Vicki, the swapped NPC takes Lucia's appearance in the world.",
        swap_places_get,
        swap_places_set,
    );

    // 2. Body Studio tab (1:1 `VICBBE`: strictly gender-isolated per-character preset pickers!)
    fn fem_preset_values() -> Vec<String> {
        let g = FEMALE_PRESET_NAMES.lock();
        if g.is_empty() {
            vec![String::from("Vanilla Stock")]
        } else {
            g.clone()
        }
    }
    fn fem_preset_get() -> usize {
        FEMALE_PRESET_IDX.load(Ordering::Acquire)
    }
    fn fem_preset_set(idx: usize) {
        FEMALE_PRESET_IDX.store(idx, Ordering::Release);
        push_action(PauseModAction::ApplyFemalePreset(idx));
    }
    switches::register_choice(
        "Body Studio",
        "body.preset_female",
        "Lucia / Mandy / Vicki Preset",
        "Apply a female CBBE / VICBBE body preset immediately to Lucia, Mandy, and Vicki.",
        fem_preset_values,
        fem_preset_get,
        fem_preset_set,
    );

    fn male_preset_values() -> Vec<String> {
        let g = MALE_PRESET_NAMES.lock();
        if g.is_empty() {
            vec![String::from("Vanilla Stock")]
        } else {
            g.clone()
        }
    }
    fn male_preset_get() -> usize {
        MALE_PRESET_IDX.load(Ordering::Acquire)
    }
    fn male_preset_set(idx: usize) {
        MALE_PRESET_IDX.store(idx, Ordering::Release);
        push_action(PauseModAction::ApplyMalePreset(idx));
    }
    switches::register_choice(
        "Body Studio",
        "body.preset_male",
        "Jason Preset",
        "Apply a male HIMBO / VICBBE body preset immediately to Jason.",
        male_preset_values,
        male_preset_get,
        male_preset_set,
    );

    fn jiggle_values() -> Vec<String> {
        JIGGLE_STEP_LABELS.iter().map(|&s| String::from(s)).collect()
    }
    fn jiggle_get() -> usize {
        JIGGLE_IDX.load(Ordering::Acquire).min(JIGGLE_STEPS_X100.len() - 1)
    }
    fn jiggle_set(idx: usize) {
        let idx = idx.min(JIGGLE_STEPS_X100.len() - 1);
        JIGGLE_IDX.store(idx, Ordering::Release);
        push_action(PauseModAction::SetMasterJiggleX100(JIGGLE_STEPS_X100[idx]));
    }
    switches::register_choice(
        "Body Studio",
        "body.jiggle_master",
        "Jiggle Physics (All Parts)",
        "Adjust jiggle physics (0%-250%) mirrored across Breasts, Butt/Glutes, Thighs, Belly & Genitals.",
        jiggle_values,
        jiggle_get,
        jiggle_set,
    );

    fn jiggle_mirror_get() -> bool {
        JIGGLE_MIRROR_ALL.load(Ordering::Acquire)
    }
    fn jiggle_mirror_set(on: bool) {
        JIGGLE_MIRROR_ALL.store(on, Ordering::Release);
        push_action(PauseModAction::SetJiggleMirrorAll(on));
    }
    switches::register(
        "Body Studio",
        "body.jiggle_mirror_all",
        "Mirror Jiggle to All Body Parts",
        "When On, Master Jiggle mirrors to Breasts, Butt/Glutes, Thighs, Belly, and Male Genitals.",
        jiggle_mirror_get,
        jiggle_mirror_set,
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
        crate::wardrobe_naked::set_keep_naked_on_exit(on);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pause_mod_settings_strictly_isolates_female_and_male_presets() {
        sync_body_studio_state(
            vec![String::from("Vanilla Stock"), String::from("CBBE Curvy Hourglass")],
            1,
            vec![String::from("Vanilla Stock"), String::from("HIMBO Muscular")],
            0,
            2,
            true,
            true,
            true,
            175,
        );
        assert_eq!(FEMALE_PRESET_NAMES.lock().as_slice(), &["Vanilla Stock", "CBBE Curvy Hourglass"]);
        assert_eq!(MALE_PRESET_NAMES.lock().as_slice(), &["Vanilla Stock", "HIMBO Muscular"]);
        assert_eq!(FEMALE_PRESET_IDX.load(Ordering::Acquire), 1);
        assert_eq!(MALE_PRESET_IDX.load(Ordering::Acquire), 0);
        assert_eq!(JIGGLE_IDX.load(Ordering::Acquire), 7); // 175%
        assert!(JIGGLE_MIRROR_ALL.load(Ordering::Acquire));
    }
}
