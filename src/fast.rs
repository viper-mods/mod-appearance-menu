//! Dressing in separate steps, so that clothes can be streamed in before they are needed.
//!
//! VIper's own `Outfit::apply` streams and dresses in one go, and answers only once the ped wears
//! exactly the outfit, which some pieces never do.

use alloc::vec::Vec;

use viper::appearance::{Item, Outfit};
use viper::{Error, Game, Ped, Result, ScriptHandle};
use viper_rt::command::{self as raw, Args};
use viper_rt::engine;
use viper_rt::layout::game as cmd;
use viper_rt::link::game_addr;

use crate::catalog;

/// An outfit the game is streaming in, or has.
#[derive(Clone)]
pub struct Ready {
    /// What was asked for, and what the game took.
    pub want: Vec<Item>,
    pub items: Vec<Item>,
    pub outfit: Outfit,
}

/// `bool (u32 table, u32 piece, u32 style)`: whether a piece has a style.
const HAS_STYLE: (u32, [u8; 16]) =
    (0x03E4_7940, [0x56, 0x53, 0x48, 0x83, 0xec, 0x28, 0x44, 0x89, 0xc6, 0x89, 0xcb, 0xe8, 0x60, 0xe6, 0x21, 0xfc]);
/// `Tag* (u32 piece, u32 style, u32 table)`: what a style needs to be allowed, if anything.
const NEEDS: (u32, [u8; 16]) =
    (0x03E4_9960, [0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x20, 0x89, 0xd6, 0x89, 0xca, 0x44, 0x89, 0xc3, 0x44, 0x89]);
const NEEDED_ID: usize = 8;
/// `(u64 id)`: puts an id on the game's list of what is allowed, once. Adding a piece checks the
/// list, and so does loading an outfit.
const ALLOW: (u32, [u8; 16]) =
    (0x0277_6A40, [0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x20, 0x48, 0x8b, 0x05, 0x8e, 0x2a]);
/// The outfits' lock (recursive), and how to take it and let go of it.
const ENTER: (u32, [u8; 16]) =
    (0x0000_4B40, [0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x28, 0x8b, 0x69, 0x1c, 0x48]);
const LEAVE: (u32, [u8; 16]) =
    (0x04D9_DAB0, [0x48, 0x8b, 0x01, 0xff, 0x49, 0x10, 0x75, 0x2a, 0x49, 0xb8, 0x00, 0x00, 0x00, 0x00, 0xff, 0xff]);

fn supported() -> bool {
    [HAS_STYLE, NEEDS, ALLOW, ENTER, LEAVE].iter().all(|(rva, want)| catalog::code_is(*rva, want))
}

fn has_style(i: Item) -> bool {
    // SAFETY: the function's first bytes were checked; it only looks in the piece table.
    let f: extern "C" fn(u32, u32, u32) -> bool = unsafe { core::mem::transmute(game_addr(HAS_STYLE.0)) };
    f(0, i.hash, i.variant)
}

/// Allows a style the game keeps out unless the story needs it.
fn allow(i: Item) {
    // SAFETY: the first bytes of all four functions were checked; this runs in the hook, under the
    // lock the game itself holds when it changes the list.
    unsafe {
        let needs: extern "C" fn(u32, u32, u32) -> usize = core::mem::transmute(game_addr(NEEDS.0));
        let allow: extern "C" fn(u64) = core::mem::transmute(game_addr(ALLOW.0));
        let enter: extern "C" fn(usize) = core::mem::transmute(game_addr(ENTER.0));
        let leave: extern "C" fn(usize) = core::mem::transmute(game_addr(LEAVE.0));
        let lock = game_addr(cmd::OUTFIT_LOCK);
        enter(lock);
        let tag = needs(i.hash, i.variant, 0);
        let id = if tag == 0 { 0 } else { (tag as *const u8).add(NEEDED_ID).cast::<u64>().read_unaligned() };
        if id != 0 {
            allow(id);
        }
        leave(lock);
    }
}

/// Starts streaming an outfit.
pub fn prepare(g: &Game<'_>, want: &[Item]) -> Result<Ready> {
    prepare_with_fallbacks(g, want, &[], |_| None)
}

/// Starts streaming an outfit, preserving the ped's live critical anatomical body parts
/// (head, eyeballs, eye caps, teeth, upper/lower body) whenever GTA VI refuses a preset's
/// replacement piece for that slot so a partial/unloaded preset never leaves eyes or teeth missing.
pub fn prepare_with_fallbacks<K: Fn(u32) -> Option<u32>>(
    g: &Game<'_>,
    want: &[Item],
    live_current: &[Item],
    kind_of: K,
) -> Result<Ready> {
    if supported() {
        for &i in want.iter().filter(|&&i| has_style(i)) {
            allow(i);
        }
    }
    let outfit = Outfit::new(g)?;
    let mut items: Vec<Item> = want.iter().copied().filter(|&i| outfit.add(g, i).is_ok()).collect();
    for i in want.iter().filter(|i| !items.contains(i)) {
        viper::log!("appearance: refused piece {:08X} style {:08X}", i.hash, i.variant);
    }
    if items.len() < want.len() && !live_current.is_empty() {
        for fb in crate::critical_body_fallbacks(live_current, &items, kind_of) {
            if outfit.add(g, fb).is_ok() {
                viper::log!(
                    "appearance: preserved live critical body part {:08X} style {:08X} after preset piece refused",
                    fb.hash,
                    fb.variant
                );
                items.push(fb);
            }
        }
    }
    // SAFETY: inside VIper's hook, where actions and timers run; a handle of our own.
    if items.is_empty() || !unsafe { engine::outfit_request(outfit.handle()) } {
        outfit.release(g);
        return Err(Error::Refused("the game won't load these clothes"));
    }
    Ok(Ready { want: want.to_vec(), items, outfit })
}

/// Writes to the log what the ped wears differently from `items`.
pub fn log_difference(g: &Game<'_>, ped: &Ped<'_>, items: &[Item]) {
    let Ok(now) = Outfit::of(g, ped) else { return };
    let have = now.items(g);
    now.release(g);
    for i in items.iter().filter(|i| !have.contains(i)) {
        viper::log!("appearance: not worn: {:08X} style {:08X}", i.hash, i.variant);
    }
    for i in have.iter().filter(|i| !items.contains(i)) {
        viper::log!("appearance: worn instead: {:08X} style {:08X}", i.hash, i.variant);
    }
}

fn request_id(o: Outfit) -> [u64; 2] {
    let mut a = Args::new();
    a.u32(o.handle());
    // SAFETY: (u32 outfit) -> 12-byte request id in two slots.
    let r = unsafe { raw::call(&cmd::OUTFIT_REQUEST_ID, &a, 2) };
    [r.0[0], r.0[1] & 0xFFFF_FFFF]
}

pub fn is_loaded(o: Outfit) -> bool {
    let id = request_id(o);
    let mut a = Args::new();
    a.u64(id[0]).u64(id[1]);
    // SAFETY: (12-byte request id in two slots) -> bool.
    unsafe { raw::call(&cmd::OUTFIT_REQUEST_IS_LOADED, &a, 1) }.bool()
}

/// Called at delivery time, including retries and auxiliary two-step redresses.
pub(crate) fn apply_checked(
    g: &Game<'_>, wardrobe: &crate::Wardrobe, outfit: Outfit, who: ScriptHandle, items: &[Item], reason: &str,
) -> bool {
    let Some(ped) = g.ped_from_handle(who) else { return false };
    let Ok(model) = ped.model() else { return false };
    if wardrobe.wardrobe_holds.blocks(model.hash(), items) {
        viper::log!("appearance: cancelled stale {reason} after wardrobe fix");
        return false;
    }
    let before = crate::Wardrobe::snapshot_outfit_items(g, &ped);
    if !apply(outfit, who) { return false; }
    for item in items.iter().filter(|i| !before.as_ref().is_some_and(|b| b.contains(i))) {
        viper::log!("appearance: applied {:08X}:{:08X} model={:016X} reason={reason}", item.hash, item.variant, model.hash());
    }
    true
}

pub(crate) fn apply_pending(
    g: &Game<'_>, owner: &crate::WardrobeRef, outfit: Outfit, who: ScriptHandle, items: &[Item], reason: &str,
) -> bool {
    owner.upgrade().is_some_and(|rc| rc.try_borrow().is_ok_and(|w| apply_checked(g, &w, outfit, who, items, reason)))
}

/// Dresses the ped in a loaded outfit; it changes over the next frames.
pub fn apply(o: Outfit, ped: ScriptHandle) -> bool {
    let _own = crate::fallback_guard::OwnApplyGuard::enter();
    let id = request_id(o);
    let mut a = Args::new();
    a.handle(ped).u64(id[0]).u64(id[1]).bool(false);
    // SAFETY: (Handle ped, 12-byte request id in two slots, bool) -> bool.
    unsafe { raw::call(&cmd::PED_APPLY_OUTFIT_REQUEST, &a, 1) }.bool()
}

/// Whether the ped wears exactly these.
pub fn wears(g: &Game<'_>, ped: &Ped<'_>, items: &[Item]) -> bool {
    let Ok(now) = Outfit::of(g, ped) else { return false };
    let mut have = now.items(g);
    now.release(g);
    let mut want = items.to_vec();
    have.sort_unstable_by_key(|i| i.hash);
    want.sort_unstable_by_key(|i| i.hash);
    have == want
}
