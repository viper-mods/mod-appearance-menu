//! 1:1 `no_std` port of `fxceless/bbc-mods` (`mods/undress-wardrobe/src/swap/mod.rs`, GPL-3.0-or-later).
//!
//! TRUE in-place character swap for Lucia (`Lucia (herself)` / `Mandy` / `Vicki`).
//! Lucia keeps her own model (`0x6b13_b6b4_3f95_9856`), moves, phone, missions, cutscenes, AND
//! **100% native Safehouse Wardrobe access** while wearing Mandy's or Vicki's full body, face,
//! hair, and outfits!
//!
//! Auto-yields cleanly if `bbc_mods.dll` already owns any of the 5 swap hook sites.

mod hook;
mod mem;
pub mod settings;
mod wears;

use core::sync::atomic::{AtomicBool, Ordering};

static INSTALLED: AtomicBool = AtomicBool::new(false);

pub fn is_installed() -> bool {
    INSTALLED.load(Ordering::Acquire)
}

/// Model key of the character Lucia plays as (`0` = Lucia herself).
pub fn lucia_plays_as() -> u64 {
    settings::character(0).key
}

/// Active choice index for Lucia (`0` = Lucia, `1` = Mandy, `2` = Vicki).
pub fn lucia_choice() -> usize {
    settings::character_index(0)
}

/// Switches Lucia in-place to `0` (Lucia), `1` (Mandy), or `2` (Vicki).
pub fn set_lucia_choice(idx: usize) {
    settings::set_character(0, idx.min(2));
}

pub fn load_mandy_nipple_files() {
    wears::load_mandy_nipple_files(0);
}

pub fn load_vicki_genital_files() {
    wears::load_vicki_genital_files(0);
}

pub fn load_own_look_files(lead: usize) {
    wears::load_own_look_files(lead);
}

pub fn load_wardrobe_pack(pack: u8) {
    wears::load_wardrobe_pack(pack);
}

pub fn wear_vicki_nude_base() {
    wears::wear_outfit(0);
}

/// Installs the 5 in-place character-swap hooks if pristine (auto-yields to `bbc_mods.dll`).
pub fn install(base: usize) -> bool {
    if base == 0 || INSTALLED.load(Ordering::Acquire) {
        return INSTALLED.load(Ordering::Acquire);
    }
    #[cfg(all(not(test), target_os = "windows", target_arch = "x86_64"))]
    {
        if !wears::code_ready(base) {
            viper::log!("char_swap: yielding — swap hook sites already patched (e.g. bbc_mods.dll)");
            return false;
        }
        if let Err(e) = wears::install(base) {
            viper::log!("char_swap: hooks NOT placed: {e}");
            return false;
        }
        // Keep Jason as himself (matching bbc-mods 12-07).
        settings::set_character(1, 0);
        INSTALLED.store(true, Ordering::Release);
        return true;
    }
    #[cfg(not(all(not(test), target_os = "windows", target_arch = "x86_64")))]
    {
        let _ = base;
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_ini_roundtrip_and_roster() {
        assert_eq!(settings::roster(0).len(), 3);
        assert_eq!(settings::roster(0)[0].id, "lucia");
        assert_eq!(settings::roster(0)[1].id, "mandy");
        assert_eq!(settings::roster(0)[2].id, "vicki");
        set_lucia_choice(1);
        assert_eq!(lucia_choice(), 1);
        assert_eq!(lucia_plays_as(), 0x9546_0bfd_b390_7738);
        let ini = settings::serialize_ini();
        assert!(ini.contains("lucia = mandy"));
        assert!(ini.contains("lucia_was_swapped = yes"));
        settings::parse_ini("lucia = vicki\nswap_places = on\n");
        assert_eq!(lucia_choice(), 2);
        assert!(settings::swap_places());
        // Reset for other tests
        set_lucia_choice(0);
        settings::set_swap_places(false);
    }
}
