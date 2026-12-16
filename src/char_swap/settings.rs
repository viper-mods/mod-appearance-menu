//! 1:1 `no_std` port of `fxceless/bbc-mods` (`mods/undress-wardrobe/src/swap/settings.rs`, GPL-3.0-or-later).

use alloc::format;
use alloc::string::String;
use core::sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering::Relaxed};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Wardrobe {
    Off,
    On,
    Auto,
}

pub struct Character {
    pub id: &'static str,
    pub name: &'static str,
    pub key: u64,
}

/// The leads: 0 Lucia, 1 Jason.
pub const LEADS: usize = 2;

const LUCIA_AS: &[Character] = &[
    Character { id: "lucia", name: "Lucia (herself)", key: 0 },
    Character { id: "mandy", name: "Mandy", key: 0x9546_0bfd_b390_7738 },
    Character { id: "vicki", name: "Vicki", key: 0x6307_3d1e_e4a0_783a },
];

const JASON_AS: &[Character] = &[
    Character { id: "jason", name: "Jason (himself)", key: 0 },
    Character { id: "cal", name: "Cal", key: 0x78b2_6fde_4636_0cd8 },
    Character { id: "boobie", name: "Boobie Ike", key: 0x1ac3_3233_2a7e_7c3f },
    Character { id: "drequan", name: "Dre'Quan", key: 0x7bec_e054_2858_499b },
    Character { id: "raul", name: "Raul", key: 0x0520_920f_df95_1443 },
    Character { id: "brian", name: "Brian Heder", key: 0xb691_2a80_ed6c_91a8 },
];

pub fn roster(lead: usize) -> &'static [Character] {
    if lead == 0 { LUCIA_AS } else { JASON_AS }
}

static CHARACTER: [AtomicUsize; LEADS] = [AtomicUsize::new(0), AtomicUsize::new(0)];
static LOOK: [AtomicUsize; LEADS] = [AtomicUsize::new(0), AtomicUsize::new(0)];
static WARDROBE: [AtomicU8; LEADS] = [AtomicU8::new(2), AtomicU8::new(1)];
static PICKED: [AtomicBool; LEADS] = [AtomicBool::new(false), AtomicBool::new(false)];
static RESTORE: AtomicBool = AtomicBool::new(false);
static PLACES: AtomicBool = AtomicBool::new(false);
static SWAPPED: [AtomicBool; LEADS] = [AtomicBool::new(false), AtomicBool::new(false)];
static SESSION_LOOK: [AtomicUsize; LEADS] = [AtomicUsize::new(usize::MAX), AtomicUsize::new(usize::MAX)];
static DIRTY_SAVE: AtomicBool = AtomicBool::new(false);

pub fn character_index(lead: usize) -> usize {
    CHARACTER[lead].load(Relaxed).min(roster(lead).len() - 1)
}

pub fn character(lead: usize) -> &'static Character {
    &roster(lead)[character_index(lead)]
}

pub fn look(lead: usize) -> usize {
    match SESSION_LOOK[lead].load(Relaxed) {
        usize::MAX => LOOK[lead].load(Relaxed),
        n => n,
    }
}

pub fn wardrobe(lead: usize) -> Wardrobe {
    // Verbatim bbc-mods 12-07: always the game's clothes — Lucia's AUTO (her wardrobe & shops
    // dress the character; an outfit made for Lucia's own body is not laid over them), Jason's ON.
    if lead == 0 { Wardrobe::Auto } else { Wardrobe::On }
}

pub fn restore() -> bool {
    RESTORE.load(Relaxed)
}

pub fn swapped(lead: usize) -> bool {
    SWAPPED[lead].load(Relaxed)
}

pub fn swap_places() -> bool {
    PLACES.load(Relaxed)
}

pub fn look_picked(lead: usize) -> bool {
    PICKED[lead].load(Relaxed)
}

pub fn set_look_session(lead: usize, n: usize) {
    SESSION_LOOK[lead].store(n.min(63), Relaxed);
}

pub fn set_character(lead: usize, index: usize) {
    let clamped = index.min(roster(lead).len() - 1);
    CHARACTER[lead].store(clamped, Relaxed);
    LOOK[lead].store(0, Relaxed);
    SESSION_LOOK[lead].store(usize::MAX, Relaxed);
    PICKED[lead].store(false, Relaxed);
    if character(lead).key != 0 {
        SWAPPED[lead].store(true, Relaxed);
    }
    DIRTY_SAVE.store(true, Relaxed);
}

pub fn set_swap_places(on: bool) {
    PLACES.store(on, Relaxed);
    DIRTY_SAVE.store(true, Relaxed);
}

pub fn take_dirty_save() -> bool {
    DIRTY_SAVE.swap(false, Relaxed)
}

pub fn serialize_ini() -> String {
    format!(
        "mod = {}\nlucia = {}\nlucia_look = {}\nwardrobe = {}\njason = {}\njason_look = {}\njason_wardrobe = {}\nswap_places = {}\nlucia_was_swapped = {}\njason_was_swapped = {}\nlucia_look_picked = {}\njason_look_picked = {}\n",
        if restore() { "off" } else { "on" },
        character(0).id,
        LOOK[0].load(Relaxed),
        if wardrobe(0) == Wardrobe::Off { "off" } else { "on" },
        character(1).id,
        LOOK[1].load(Relaxed),
        if wardrobe(1) == Wardrobe::Off { "off" } else { "on" },
        if swap_places() { "on" } else { "off" },
        if swapped(0) { "yes" } else { "no" },
        if swapped(1) { "yes" } else { "no" },
        if look_picked(0) { "yes" } else { "no" },
        if look_picked(1) { "yes" } else { "no" },
    )
}

pub fn parse_ini(text: &str) {
    for line in text.lines() {
        let line = line.split(';').next().unwrap_or("").trim();
        let Some((k, v)) = line.split_once('=') else { continue };
        let k = k.trim();
        let v = v.trim();
        let number = v.parse::<usize>().ok().filter(|n| *n < 64);
        let named = |lead: usize| roster(lead).iter().position(|c| c.id.eq_ignore_ascii_case(v));
        if k.eq_ignore_ascii_case("mod") {
            RESTORE.store(v.eq_ignore_ascii_case("off") || v == "0", Relaxed);
        } else if k.eq_ignore_ascii_case("wardrobe") || k.eq_ignore_ascii_case("lucia_wardrobe") {
            let w = if v.eq_ignore_ascii_case("on") || v == "1" || v.eq_ignore_ascii_case("auto") {
                2
            } else {
                0
            };
            WARDROBE[0].store(w, Relaxed);
        } else if k.eq_ignore_ascii_case("jason_wardrobe") {
            let w = if v.eq_ignore_ascii_case("off") || v == "0" { 0 } else { 1 };
            WARDROBE[1].store(w, Relaxed);
        } else if k.eq_ignore_ascii_case("swap_places") {
            PLACES.store(v.eq_ignore_ascii_case("on") || v == "1", Relaxed);
        } else if k.eq_ignore_ascii_case("lucia_was_swapped") {
            if v.eq_ignore_ascii_case("yes") || v.eq_ignore_ascii_case("on") || v == "1" {
                SWAPPED[0].store(true, Relaxed);
            }
        } else if k.eq_ignore_ascii_case("jason_was_swapped") {
            if v.eq_ignore_ascii_case("yes") || v.eq_ignore_ascii_case("on") || v == "1" {
                SWAPPED[1].store(true, Relaxed);
            }
        } else if k.eq_ignore_ascii_case("look") || k.eq_ignore_ascii_case("lucia_look") {
            if let Some(n) = number {
                LOOK[0].store(n, Relaxed);
            }
        } else if k.eq_ignore_ascii_case("jason_look") {
            if let Some(n) = number {
                LOOK[1].store(n, Relaxed);
            }
        } else if k.eq_ignore_ascii_case("lucia_look_picked") {
            PICKED[0].store(v.eq_ignore_ascii_case("yes") || v.eq_ignore_ascii_case("on") || v == "1", Relaxed);
        } else if k.eq_ignore_ascii_case("jason_look_picked") {
            PICKED[1].store(v.eq_ignore_ascii_case("yes") || v.eq_ignore_ascii_case("on") || v == "1", Relaxed);
        } else if k.eq_ignore_ascii_case("lucia") {
            if let Some(i) = named(0) {
                CHARACTER[0].store(i, Relaxed);
            }
        } else if k.eq_ignore_ascii_case("jason") {
            if let Some(i) = named(1) {
                CHARACTER[1].store(i, Relaxed);
            }
        }
    }
    for lead in 0..LEADS {
        if character(lead).key != 0 {
            SWAPPED[lead].store(true, Relaxed);
        }
    }
}
