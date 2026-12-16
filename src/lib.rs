//! Appearance Menu: wear any clothing item the game has, listed by name. **F8** opens it
//! (arrows / Enter / Backspace; on a list, type to search).

#![cfg_attr(not(test), no_std)]
#![cfg_attr(test, allow(dead_code))]

extern crate alloc;

mod about;
mod anchor;
mod animal;
mod body_hair;
mod camera;
mod catalog;
mod char_swap;
mod copy;
mod current;
mod details;
mod face_sculpt;
mod guard;
mod height;
mod holster;
mod trace;
mod custom;
mod fast;
mod favorites;
mod geo;
mod kinds;
mod mandy_vicki;
mod npcs;
mod obody;
mod obody_gdl;
mod obody_target;
mod pause_mod_settings;
mod mesh;
mod other;
mod presets;
mod profile;
mod screen;
mod sets;
mod sliders;
mod upstream_rva;
mod wardrobe_naked;
mod wardrobe_native;
mod window;
mod words;

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::rc::{Rc, Weak};
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::cell::RefCell;
use core::sync::atomic::{AtomicBool, Ordering};

use viper::appearance::{Item, Outfit};
use viper::menu::{Event, Input, Menu, MenuHandler, Page, Row, RowKind};
use viper::{Args, Error, Flow, Game, Key, Mod, Model, Result, ScriptHandle};

use profile::{PresetMode, ProfileStore, TargetCharacter};

#[cfg(not(test))]
viper::register!(register);

/// 60 Hz script-thread callback invoked directly inside `rage::scrThread::UpdateAll` (`0x03DE_C110`).
/// Drives ALL native `SHOP_MENU` / `UIDataModel` / `generic_dynamic_list` / atomic clothing
/// composer work (`wardrobe_native`, `wardrobe_naked`, `mandy_vicki`, `obody_gdl`) strictly on
/// GTA VI's real script thread with RAGE's script TLS allocator active (verbatim `VICBBE` architecture!).
#[cfg(all(not(test), target_os = "windows", target_arch = "x86_64"))]
fn on_scr_update_all_tick(now_ms: u64) {
    wardrobe_native::on_script_tick(now_ms);
    obody_gdl::on_script_tick(now_ms);
}

fn register(m: &mut Mod) {
    // Before any save is loaded: saves may name custom pieces.
    guard::start();
    // Settings: mods/viper_appearance_menu.toml, [keys] and [mod] (see viper_appearance_menu.ui.html).
    NOTIFY.store(m.setting_bool("notifications").unwrap_or(false), Ordering::Relaxed);
    let presets = (1..=20)
        .filter_map(|i| m.setting(&format!("preset_{i}")).and_then(|v| parse_preset(v, true)))
        .collect();
    let seconds = m.setting_u64("preview_seconds").unwrap_or(20).clamp(5, 120);
    let preset_mode_toml = m
        .setting("preset_mode")
        .and_then(PresetMode::parse_key)
        .or_else(|| {
            m.setting_bool("preset_clothing_only")
                .map(|on| if on { PresetMode::ClothingOnly } else { PresetMode::Full })
        });
    let keep_lower_toml = m.setting_bool("keep_lower_details");
    let no_tights_cull_toml = m.setting_bool("no_tights_cull");
    let details_state = details::State::new(keep_lower_toml, no_tights_cull_toml);
    let cbbe_toml = m.setting("cbbe_compat").and_then(sliders::CbbeCompatMode::parse_key);
    let native_wardrobe_toml = m.setting_bool("native_wardrobe");
    let sliders_uncapped_toml = m.setting_bool("sliders_uncapped");
    let keep_anchor_toml = m.setting_bool("keep_anchor_accessory");
    let persist_bh_toml = m.setting_bool("persist_body_hair");
    let yield_intimacy_toml = m.setting_bool("yield_scale_in_intimacy");
    let auto_align_toml = m.setting_bool("auto_align_intimacy");
    let auto_reset_align_toml = m.setting_bool("auto_reset_align_on_exit");
    let align_mode_toml = m.setting("align_contact_mode").and_then(height::AlignContactMode::parse_key);
    let height_jason_toml = m.setting("height_jason").and_then(height::parse_value);
    let height_lucia_toml = m.setting("height_lucia").and_then(height::parse_value);
    let head_jason_toml = m.setting("head_jason").and_then(height::parse_head_value);
    let head_lucia_toml = m.setting("head_lucia").and_then(height::parse_head_value);
    let jiggle_jason_toml = m.setting("jiggle_jason").and_then(height::parse_jiggle_value);
    let jiggle_lucia_toml = m.setting("jiggle_lucia").and_then(height::parse_jiggle_value);
    let sliders_store = sliders::SliderStore::new(
        cbbe_toml,
        native_wardrobe_toml,
        sliders_uncapped_toml,
        keep_anchor_toml,
        persist_bh_toml,
        yield_intimacy_toml,
        auto_align_toml,
        auto_reset_align_toml,
        align_mode_toml,
        [height_jason_toml, height_lucia_toml],
        [head_jason_toml, head_lucia_toml],
        [jiggle_jason_toml, jiggle_lucia_toml],
    );
    sliders::install(sliders_store.cbbe_compat);
    wardrobe_native::install(sliders_store.native_wardrobe);
    #[cfg(all(not(test), target_os = "windows", target_arch = "x86_64"))]
    {
        let base = viper::hooks::game_base();
        if base != 0 {
            upstream_rva::resolve_title_tls_index(base);
            upstream_rva::set_script_tick_callback(on_scr_update_all_tick);
            upstream_rva::install_scr_update_hook(base);
            char_swap::install(base);
            if !sliders::external_body_mod_detected() {
                obody_target::install(base);
                obody_gdl::install(base);
            }
            pause_mod_settings::install(base);
        }
    }
    height::install();
    let obody_pad_hold_name = String::from(m.setting("obody_pad_hold").unwrap_or("LB"));
    let obody_pad_press_name = String::from(m.setting("obody_pad_press").unwrap_or("DPAD_DOWN"));
    let obody_max_range = m
        .setting("obody_max_range")
        .and_then(|s| s.trim().parse::<f32>().ok())
        .map(|v| v.clamp(6.0, 20.0))
        .unwrap_or(12.0);
    let obody_hold_still = m.setting_bool("obody_hold_still").unwrap_or(true);
    let obody_pad_hold = obody::parse_pad_button(&obody_pad_hold_name);
    let obody_pad_press = obody::parse_pad_button(&obody_pad_press_name);
    let obody_cfg = obody::ObodyConfig {
        hold_npc_still: obody_hold_still,
        max_target_dist_m: obody_max_range,
        auto_distribute: sliders_store.obody_world_auto,
        pad_hold: obody_pad_hold_name,
        pad_press: obody_pad_press_name,
        npc_model_assignments: BTreeMap::new(),
    };
    let wardrobe = Wardrobe {
        mine_only: m.setting_bool("only_my_character").unwrap_or(true),
        replace: m.setting_bool("replace_same_place").unwrap_or(true),
        show_codes: m.setting_bool("show_codes").unwrap_or(true),
        show_unsorted: m.setting_bool("show_unsorted").unwrap_or(true),
        preview_on: m.setting_bool("preview").unwrap_or(true),
        camera_on: m.setting_bool("menu_camera").unwrap_or(true),
        shop_on: m.setting_bool("wardrobe_screen").unwrap_or(true),
        preset_mode: preset_mode_toml.unwrap_or(PresetMode::Full),
        preset_mode_toml,
        details: details_state,
        sliders: sliders_store,
        slider_cat: sliders::SliderCategory::BreastsChest,
        preview_ms: seconds * 1000,
        presets,
        obody_cfg,
        obody_pad_hold,
        obody_pad_press,
        ..Wardrobe::default()
    };
    let wardrobe = Rc::new_cyclic(|this| RefCell::new(Wardrobe { this: this.clone(), ..wardrobe }));
    m.menu(Key::F8, SharedMenu(wardrobe.clone()));
    for i in 0..5 {
        let w = wardrobe.clone();
        m.unbound_action(&format!("preset_{}", i + 1), move |g| w.borrow_mut().wear_key(g, i));
    }
    let slot = wardrobe.borrow().scan.clone();
    let window = wardrobe.borrow().window.clone();
    m.unbound_action("rescan", move |g| {
        if slot.borrow().is_some() {
            return sets::toggle(&slot, &window, g);
        }
        let slot = slot.clone();
        let bar = window.clone();
        window::confirm(g, &window, "Rescan", RESCAN_TEXT, move |g, yes| if yes { sets::toggle(&slot, &bar, g) } else { Ok(()) })
    });
    let leg = Rc::new(RefCell::new(holster::LegHolster::default()));
    holster::AUTO.store(m.setting_bool("leg_holster_first").unwrap_or(true), Ordering::Relaxed);
    {
        let leg = leg.clone();
        let w = wardrobe.clone();
        m.on_start(move |g| {
            let leg = leg.clone();
            let w = w.clone();
            g.every(1000, move |g| {
                if !holster::AUTO.load(Ordering::Relaxed) {
                    return Ok(Flow::Continue);
                }
                // Not while the menu is open or a change of its own is loading.
                if w.try_borrow().map_or(true, |w| w.menu_open || w.busy.is_some() || w.preview.is_some()) {
                    return Ok(Flow::Continue);
                }
                let plan = leg.borrow_mut().tick(g);
                if let Some(plan) = plan {
                    holster::run(g, leg.clone(), plan);
                }
                Ok(Flow::Continue)
            });
            Ok(())
        });
    }
    // Attacking as an animal (see animal.rs): the attack button, or the `animal_attack` key.
    if m.setting_bool("animals_attack").unwrap_or(true) {
        let attacks = Rc::new(RefCell::new(animal::Attacks::default()));
        let queue = attacks.clone();
        m.unbound_action("animal_attack", move |_| {
            queue.borrow_mut().queued = true;
            Ok(())
        });
        let w = wardrobe.clone();
        m.on_start(move |g| {
            let attacks = attacks.clone();
            let w = w.clone();
            g.every(0, move |g| {
                let blocked = w.try_borrow().map_or(true, |w| w.menu_open);
                if let Err(e) = attacks.borrow_mut().tick(g, blocked) {
                    viper::log!("animal attack: {e:?}");
                }
                Ok(Flow::Continue)
            });
            Ok(())
        });
    }
    let w_pin = wardrobe.clone();
    m.on_start(move |g| {
        if let Ok(mut w) = w_pin.try_borrow_mut() {
            w.read_presets(g);
            w.read_favorites(g);
            w.read_body_details(g);
            w.read_body_hair(g);
            w.read_profiles(g);
            w.read_sliders(g);
            w.read_obody_config(g);
            w.sync_pin_redirects(g);
            w.sync_native_wardrobe(g);
            w.sync_pause_mod_settings_state(g);
        }
        let w_nw = w_pin.clone();
        g.every(100, move |g| {
            if let Ok(mut w) = w_nw.try_borrow_mut() {
                if wardrobe_native::take_external_commit() {
                    w.native_committed = None;
                    w.native_preview_base = None;
                }
                if wardrobe_native::has_pending() {
                    w.tick_native_wardrobe(g);
                }
            }
            Ok(Flow::Continue)
        });
        let w_ht = w_pin.clone();
        g.every(0, move |g| {
            if let Ok(mut w) = w_ht.try_borrow_mut() {
                w.tick_live_heights(g);
                w.tick_obody_pad(g);
                w.tick_obody_gdl(g);
                w.tick_pause_mod_settings(g);
                wardrobe_native::poll_body_studio_lr(g.now_ms());
                if wardrobe_native::has_pending() {
                    w.tick_native_wardrobe(g);
                }
            }
            Ok(Flow::Continue)
        });
        let w = w_pin.clone();
        g.every(1500, move |g| {
            if let Ok(mut w) = w.try_borrow_mut() {
                if w.details.needs_sweep() {
                    w.step_details_sweep(g, &[]);
                }
                w.persist_tick(g);
                w.sync_native_wardrobe_if_model_changed(g);
            }
            Ok(Flow::Continue)
        });
        Ok(())
    });
    let w = wardrobe.clone();
    m.on_unload(move |g| {
        let mut w = w.borrow_mut();
        sliders::shutdown();
        wardrobe_native::shutdown();
        height::shutdown();
        w.restore_all_heights_to_vanilla(g);
        w.details.restore_all();
        w.clear_lead_redirects(g);
        w.screen.hide(g);
        w.camera.off(g);
        w.show_originals(g);
        mesh::undo(&w.mesh);
        Ok(())
    });
    {
        let w = wardrobe.clone();
        m.unbound_action("restore", move |g| w.borrow_mut().put_back(g));
    }
    for &(key_name, axis, delta_mm) in &[
        ("align_up", 2usize, 20i32),
        ("align_down", 2, -20),
        ("align_fwd", 1, 20),
        ("align_back", 1, -20),
        ("align_left", 0, -20),
        ("align_right", 0, 20),
    ] {
        let w = wardrobe.clone();
        m.unbound_action(key_name, move |g| {
            w.borrow_mut().nudge_scene_align(g, axis, delta_mm);
            Ok(())
        });
    }
    {
        let w = wardrobe.clone();
        m.unbound_action("align_reset", move |g| {
            w.borrow_mut().reset_scene_align(g);
            Ok(())
        });
    }
    {
        let w = wardrobe.clone();
        m.action("obody_live", Key::O, move |g| {
            w.borrow_mut().trigger_obody_live_popup(g);
            Ok(())
        });
    }
    {
        let w = wardrobe.clone();
        m.unbound_action("obody_undress", move |g| {
            w.borrow_mut().toggle_undress_closest_npc(g);
            Ok(())
        });
    }
}

/// `no_std` Newton-Raphson `sqrtf` for short NPC distances.
fn sqrtf_approx(x: f32) -> f32 {
    if x <= 0.0 || !x.is_finite() {
        return 0.0;
    }
    let mut y = f32::from_bits((x.to_bits() >> 1) + 0x1FC0_0000);
    for _ in 0..4 {
        y = 0.5 * (y + x / y);
    }
    y
}

/// What the player reads before a rescan.
const RESCAN_TEXT: &str = "You don't need this to play: the list is built in. Use it only if a game update added new clothes.

WHAT HAPPENS
- You are moved high into the air and can't be hurt. Traffic is turned off.
- The game loads the clothes of every NPC, one set after another. This takes about 50 minutes.
- A progress bar stays on screen. What is found is saved all the time.
- At the end you are put back where you were.

BEFORE YOU START
- Save your game and finish any mission.
- Get out of your vehicle and stand in a quiet place.
- Don't pause or minimise the game while it runs.

TO STOP
- Choose this row in the menu again. Next time it goes on from there.";

/// Whether to show messages on screen (they always go to the log).
static NOTIFY: AtomicBool = AtomicBool::new(false);

/// The menu, sharing the wardrobe with the hotkey action.
struct SharedMenu(Rc<RefCell<Wardrobe>>);

impl MenuHandler for SharedMenu {
    fn open(&mut self, g: &Game<'_>) -> Result<Page> {
        let mut w = self.0.borrow_mut();
        w.menu_open = true;
        if w.obody_popup_requested {
            w.obody_popup_requested = false;
            w.opened_on_phone = false;
            let _ = w.load(g);
            w.load_vicbbe_presets(g);
            w.start_obody_session(g);
            return Ok(w.obody_live_page(g));
        }
        w.opened_on_phone = height::is_cellphone_active();
        if w.opened_on_phone {
            viper::log!(
                "appearance: opened while native cellphone / Phone OS is active — using main-screen Wardrobe UI for clothing categories and piece browsers"
            );
        }
        let reopen = w.reopen.take();
        match &reopen {
            Some((_, who)) => w.other = *who,
            None => {
                w.pick(g)?;
                if w.other.is_some() {
                    w.target = TargetCharacter::CurrentPlayer;
                    w.offline_slot = None;
                }
            }
        }
        let page = w.open(g)?;
        w.hold_other(g);
        w.rest_camera(g);
        Ok(match reopen {
            Some((path, _)) => w.folder_page(g, &path, 0),
            None => page,
        })
    }

    fn event(&mut self, g: &Game<'_>, menu: &mut Menu, event: Event) -> Result<()> {
        let mut w = self.0.borrow_mut();
        let was_clothes = w.opened_on_phone && menu.page().is_some_and(|p| clothes_page(p.id, w.group));
        let left_clothes = matches!(&event, Event::Left { page } if clothes_page(*page, w.group));
        let result = w.event(g, menu, event);
        if w.opened_on_phone && w.shop.is_none() {
            let mut shown = false;
            if let Some(p) = menu.page_mut().filter(|p| clothes_page(p.id, w.group) && w.use_shop_screen()) {
                w.screen.show(g, clothes_view(p));
                if !w.screen.failed() {
                    claim_clothes_page(p);
                    if w.camera_on {
                        let focus = if matches!(p.id, HEAD_SCALE_EDIT | FACE_SCULPT | FACE_SCULPT_EDIT) {
                            camera::Focus(0.64, 0.95, false)
                        } else {
                            camera::WHOLE
                        };
                        w.camera.look(g, focus);
                    }
                    shown = true;
                }
            }
            if !shown && (was_clothes || left_clothes) {
                let returning_to_main = menu.page().is_some_and(|p| p.id == MAIN);
                w.screen.hide(g);
                w.camera.off(g);
                if returning_to_main && height::is_cellphone_active() {
                    // Entering a `drawn_by_mod()` wardrobe page invokes `root.viper_hide`, which ends
                    // VIper Phone OS's Scaleform mirror session. Leaving `MAIN` open here would invoke
                    // `root.viper_set` un-intercepted and pop up the legacy overlay menu! Close cleanly
                    // and ask Phone OS to re-arm mirroring and reopen Appearance Menu on the handset.
                    menu.close();
                    g.after(50, |g| {
                        if height::is_cellphone_active() {
                            let _ = g.call_export(
                                "viper-phone-os",
                                "os_open_mod",
                                &Args::new().with("viper_appearance_menu"),
                            );
                        }
                        Ok(())
                    });
                } else if let Some(p) = menu.page_mut().filter(|p| clothes_page(p.id, w.group)) {
                    restore_phone_page(p);
                }
            }
        }
        result
    }

    fn closed(&mut self, g: &Game<'_>) {
        let mut w = self.0.borrow_mut();
        w.menu_open = false;
        if w.opened_on_phone {
            w.screen.hide(g);
        }
        w.opened_on_phone = false;
        w.leave_shop(g);
        w.camera.off(g);
        w.free_other(g);
        w.close_obody_session(g);
        w.offline_slot = None;
    }
}

const LEAD_MAN: Model = Model::from_hash(0xFBF1_DAE4_1545_B75D);
const LEAD_WOMAN: Model = Model::from_hash(0x6B13_B6B4_3F95_9856);
const LEAD_MANDY: Model = Model::from_hash(0x9546_0BFD_B390_7738);
const LEAD_VICKI: Model = Model::from_hash(0x6307_3D1E_E4A0_783A);

/// Body places. A new piece replaces what is worn in the same place.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Slot {
    Top,
    Jacket,
    BaseTop,
    Armor,
    Bottom,
    BaseBottom,
    Full,
    Bra,
    Undies,
    Socks,
    Feet,
    Head,
    Eyes,
    Mask,
    Ears,
    Hands,
    Wrist,
    Watch,
    Neck,
    Rings,
    Piercing,
    Nails,
    Other,
    /// Not clothing (hair, body parts) or of an unknown kind: never replaced or stripped.
    Body,
}

/// `(name prefix, kind shown, place)`; the longest matching prefix wins.
const KINDS: &[(&str, &str, Slot)] = &[
    ("TSHIRT", "T-shirts", Slot::Top),
    ("TANKTOP", "Tank tops", Slot::Top),
    ("SHIRT", "Shirts", Slot::Top),
    ("SWEATSHIRT", "Sweatshirts", Slot::Top),
    ("HOODIE", "Hoodies", Slot::Top),
    ("BODICE", "Bodices", Slot::Top),
    ("JACKET", "Jackets", Slot::Jacket),
    ("GILET", "Gilets", Slot::Jacket),
    ("BASETOP", "Base layer tops", Slot::BaseTop),
    ("BASETOPS", "Base layer tops", Slot::BaseTop),
    ("ARMOR", "Body armor", Slot::Armor),
    ("ARMORTORSO", "Torso", Slot::Armor),
    ("ARMORARM", "Arms", Slot::Armor),
    ("ARMORLEG", "Legs", Slot::Armor),
    ("PANTS", "Pants", Slot::Bottom),
    ("SHORTS", "Shorts", Slot::Bottom),
    ("SKIRT", "Skirts", Slot::Bottom),
    ("BASEBOTTOM", "Leggings & tights", Slot::BaseBottom),
    ("BASEBOTTOMS", "Leggings & tights", Slot::BaseBottom),
    ("DRESS", "Dresses", Slot::Full),
    ("FULLBODY", "Full body", Slot::Full),
    ("COSTUME", "Costumes", Slot::Full),
    ("SWIMSUIT", "Swimsuits", Slot::Full),
    ("LINGERIE", "Lingerie", Slot::Bra),
    ("BRA", "Bras", Slot::Bra),
    ("UNDIES", "Underwear", Slot::Undies),
    ("SOCKS", "Socks", Slot::Socks),
    ("SHOES", "Shoes", Slot::Feet),
    ("BOOTS", "Boots", Slot::Feet),
    ("HAT", "Hats", Slot::Head),
    ("HELMET", "Helmets", Slot::Head),
    ("BANDANA", "Bandanas", Slot::Head),
    ("SHADES", "Sunglasses", Slot::Eyes),
    ("SPECS", "Glasses", Slot::Eyes),
    ("GOGGLES", "Goggles", Slot::Eyes),
    ("MASKS", "Masks", Slot::Mask),
    ("WRAP", "Face wraps", Slot::Mask),
    ("HEADPHONES", "Headphones", Slot::Ears),
    ("GLOVES", "Gloves", Slot::Hands),
    ("WATCH", "Watches", Slot::Watch),
    ("BRACELET", "Bracelets", Slot::Wrist),
    ("BRACELETLEFT", "Left bracelets", Slot::Wrist),
    ("NECKLACE", "Necklaces", Slot::Neck),
    ("RINGS", "Rings", Slot::Rings),
    ("PIERCING", "Piercings", Slot::Piercing),
    ("FINGERNAILS", "Fingernails", Slot::Nails),
    ("TOENAILS", "Toenails", Slot::Nails),
    ("PIERCINGINVEARLOBES", "Piercings / Earlobes", Slot::Piercing),
    ("TOWEL", "Towels", Slot::Other),
    ("TEETHACCS", "Grills", Slot::Other),
];
const OTHER: &str = "Other";
const BODY: &str = "Unsorted body";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Who {
    Man,
    Woman,
    Anyone,
}

impl Who {
    fn text(self) -> &'static str {
        match self {
            Who::Man => "Male lead",
            Who::Woman => "Female lead",
            Who::Anyone => "",
        }
    }
}

struct Piece {
    hash: u32,
    label: String,
    raw: String,
    /// What a search looks through, lower case.
    haystack: String,
    kind: &'static str,
    /// The game's kind of piece (a hash: the game has no names for kinds).
    kind_hash: u32,
    slot: Slot,
    /// The exact type (e.g. PIERCINGSHOOP), for places that hold several things.
    ty: String,
    who: Who,
    variants: Vec<u32>,
    /// What the game says about its color, material and style.
    look: Vec<u32>,
    /// Hair, skin, body parts: never listed as worn, never taken off by a change.
    body: bool,
    /// The NPC clothing set it comes from (an index in the cache), if known.
    source: Option<usize>,
}

struct Set {
    hash: u32,
    who: Who,
    label: String,
    raw: String,
    haystack: String,
    items: Vec<(u32, u32)>,
}

fn say(g: &Game<'_>, msg: &str) {
    viper::log!("{msg}");
    if NOTIFY.load(Ordering::Relaxed) {
        let _ = g.notify(msg);
    }
}

/// The menu font only has Latin letters.
fn drawable(s: &str) -> bool {
    !s.trim().is_empty() && s.chars().all(|c| matches!(c, '\u{20}'..='\u{7E}' | '\u{A0}'..='\u{FF}' | '\u{2026}' | '\u{203A}'))
}

/// How many letters of the large title font fit in the menu.
const TITLE: usize = 15;

fn title(t: &str) -> String {
    if t.chars().count() <= TITLE {
        return t.to_string();
    }
    let mut out: String = t.chars().take(TITLE - 1).collect::<String>().trim_end().to_string();
    out.push('\u{2026}');
    out
}

// Phone OS mirrors ordinary menu pages on the handset. Once the player enters Clothes or
// Body editor from Phone OS, every clothing & body subpage stays on the wardrobe screen
// (`drawn_by_mod`) so the legacy VIper overlay menu never pops up alongside or instead of it.
fn clothes_page(id: u32, group: Group) -> bool {
    matches!(
        id,
        CLOTHES
            | WORN
            | SETS
            | IDS
            | STYLES
            | PREVIEW
            | BODY_MENU
            | BODY_EDITOR
            | BODY_PIECE
            | BODY_SLIDERS
            | SLIDER_PRESETS
            | SLIDER_CAT
            | SLIDER_EDIT
            | MOVED_FROM_BODY
            | HEIGHT_EDIT
            | HEAD_SCALE_EDIT
            | JIGGLE_EDIT
            | ALIGN_EDIT
            | FACE_SCULPT
            | FACE_SCULPT_EDIT
    ) || ((TREE..TREE_END).contains(&id)
        && matches!(
            group,
            Group::OwnClothes | Group::Components | Group::Props | Group::OwnBody | Group::Body | Group::BodyShape
        ))
        || (id == LIST
            && matches!(
                group,
                Group::OwnClothes
                    | Group::Components
                    | Group::Props
                    | Group::All
                    | Group::Ids
                    | Group::OwnBody
                    | Group::Body
                    | Group::BodyShape
            ))
}

fn restore_phone_page(p: &mut Page) {
    let selected = p.selected();
    let mut plain = Page::new(p.id, core::mem::take(&mut p.title), core::mem::take(&mut p.rows));
    plain.search = p.search.take();
    plain.select(selected);
    *p = plain;
}

fn claim_clothes_page(p: &mut Page) {
    let page = core::mem::replace(p, Page::new(0, "", Vec::new()));
    *p = page.drawn_by_mod();
}

fn clothes_view(p: &Page) -> screen::View {
    let n = p.rows.len();
    let at = p.selected();
    let top = at.saturating_sub(screen::ROWS / 2).min(n.saturating_sub(screen::ROWS));
    let clean = |s: &str| s.replace(['\t', '\n', '\r'], " ");
    let rows = p.rows.iter().skip(top).take(screen::ROWS)
        .map(|r| {
            let detail = if !r.detail.is_empty() {
                clean(&r.detail)
            } else if let RowKind::Toggle(on) = r.kind {
                if on { String::from("ON") } else { String::from("OFF") }
            } else {
                String::new()
            };
            format!("{}\t{detail}\t0", clean(&r.label))
        })
        .collect::<Vec<_>>();
    let hints = if p.search.is_some() {
        "Type to search  Enter/A select  B back"
    } else {
        "Enter/A select  B back"
    };
    screen::View {
        title: p.title.to_uppercase(),
        search: p.search.clone().unwrap_or_default(),
        counter: format!("{}/{n}", if n == 0 { 0 } else { at + 1 }),
        rows: rows.join("\n"),
        highlighted: if n == 0 { -1 } else { (at - top) as i32 },
        about: p.rows.get(at).map_or_else(String::new, |r| r.description.clone()),
        hints: hints.into(),
        ..Default::default()
    }
}

/// A page whose title fits.
fn page(id: u32, name: impl AsRef<str>, rows: Vec<Row>) -> Page {
    Page::new(id, title(name.as_ref()), rows)
}

fn capital(s: &str) -> String {
    let s = s.to_lowercase();
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

/// `JACKETBOMBER` -> (kind, place, "Bomber").
fn classify(ty: &str) -> (&'static str, Slot, String) {
    match KINDS.iter().filter(|k| ty.starts_with(k.0)).max_by_key(|k| k.0.len()) {
        Some(&(p, kind, slot)) => (kind, slot, capital(&ty[p.len()..])),
        None => (OTHER, Slot::Other, capital(ty)),
    }
}

/// The name the game shows for `hash`, if it has one the menu can draw.
fn game_name(g: &Game<'_>, hash: u32) -> Option<String> {
    let info = g.item_info(viper::items::Item::from_hash(hash));
    info.and_then(|i| i.name).or_else(|| g.text(hash)).filter(|s| drawable(s))
}

fn piece(g: &Game<'_>, r: catalog::Raw, kind_name: Option<&String>) -> Piece {
    let body = r.name.strip_prefix("GARMENT_").unwrap_or(&r.name);
    let body = body.strip_prefix("S01_").unwrap_or(body);
    let parts: Vec<&str> = body.split('_').collect();
    let ty = parts.first().copied().unwrap_or("").to_string();
    let who = if parts.contains(&"MR1") {
        Who::Man
    } else if parts.contains(&"FR1") {
        Who::Woman
    } else {
        Who::Anyone
    };
    let (kind, slot, what) = if r.name.starts_with("GARMENT_") {
        classify(&ty)
    } else {
        // Other characters' pieces are named differently: look for a kind anywhere in the name.
        // Other characters' pieces are named differently: look for a kind in the name, then in the
        // name of the piece's kind.
        let kind_words = kind_name.map(|k| k.split('_').collect::<Vec<_>>()).unwrap_or_default();
        match parts.iter().chain(kind_words.iter()).map(|p| classify(p)).find(|c| c.0 != OTHER) {
            Some((kind, slot, _)) => (kind, slot, String::new()),
            None if r.body => (BODY, Slot::Body, String::new()),
            None => (OTHER, Slot::Other, String::new()),
        }
    };
    let rest: Vec<String> =
        parts.iter().skip(usize::from(r.name.starts_with("GARMENT_"))).filter(|p| !matches!(**p, "MR1" | "FR1")).map(|p| capital(p)).collect();
    let code = format!("{kind} {what} {}", rest.join(" "));
    let code = code.split_whitespace().collect::<Vec<_>>().join(" ");
    let label = game_name(g, r.hash).unwrap_or_else(|| code.clone());
    let haystack = format!("{label} {code} {} {:08x}", r.name, r.hash).to_lowercase();
    let (kind, slot) = if r.body { (BODY, Slot::Body) } else { (kind, slot) };
    Piece { hash: r.hash, label, raw: r.name, haystack, kind, kind_hash: r.kind, slot, ty, who, variants: r.variants, look: r.look, body: r.body, source: None }
}

/// Words in a body piece's name that say what it is, without the game's markers.
fn body_words(raw: &str) -> Vec<&str> {
    raw.split('_')
        .filter(|w| w.len() > 1 && w.chars().all(|c| c.is_ascii_alphabetic()))
        .filter(|w| !matches!(*w, "S01" | "MR1" | "FR1" | "GARMENT" | "COSMETIC" | "GROOM" | "GROOMCOLOR"))
        .collect()
}

/// Places on the body: a name with one of them says where the piece goes.
const PLACES: &[&str] = &[
    "ARM", "BACK", "CHEST", "ELBOW", "FACE", "FEET", "FOOT", "HAND", "HEAD", "LEG", "NECK", "STOMACH", "TORSO", "WRIST",
];

/// A section name for a kind of body piece, from the names of its pieces: the words most of them
/// share (`TATTOO_HAND_LT_KNUC_...` -> "Tattoo Hand Left Knuckles"). Names that say a place on the
/// body win over the others (a tattoo design's name doesn't say where it goes).
fn section_name(names: &[&str]) -> Option<String> {
    let all: Vec<Vec<&str>> = names.iter().map(|n| body_words(n)).filter(|w| !w.is_empty()).collect();
    let placed: Vec<&Vec<&str>> = all.iter().filter(|w| w.iter().any(|x| PLACES.contains(x))).collect();
    let pick: Vec<&Vec<&str>> = if placed.is_empty() { all.iter().collect() } else { placed };
    let first = pick.first()?;
    let need = (pick.len() * 6).div_ceil(10).max(1);
    let common: Vec<&str> = first.iter().copied().filter(|w| pick.iter().filter(|p| p.contains(w)).count() >= need).collect();
    let words = if common.is_empty() { first.iter().copied().take(2).collect() } else { common };
    let nice = |w: &str| match w {
        "LT" => "Left".to_string(),
        "RT" => "Right".to_string(),
        "UPR" => "Upper".to_string(),
        "LWR" => "Lower".to_string(),
        "BCK" => "Back".to_string(),
        "CTR" => "Center".to_string(),
        "KNUC" => "Knuckles".to_string(),
        w => capital(w),
    };
    let mut out: Vec<String> = Vec::new();
    for w in words.iter().map(|w| nice(w)) {
        if !out.contains(&w) {
            out.push(w);
        }
    }
    Some(out.join(" "))
}

fn matches(haystack: &str, query: &str) -> bool {
    let q = query.to_lowercase();
    q.split_whitespace().all(|w| haystack.contains(w))
}

/// Something that can be put on.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Choice {
    /// Piece index, style index.
    Piece(usize, usize),
    Set(usize),
}

/// A try-on: undone unless the player keeps it.
struct Preview {
    who: ScriptHandle,
    base: Vec<Item>,
    list: Vec<Choice>,
    pos: usize,
    /// Tells an old timer from the current one.
    id: u64,
}

/// The wardrobe screen: the choices are `Preview::list`.
struct Shop {
    title: String,
    sub: String,
    /// The choices the search leaves.
    shown: Vec<usize>,
    /// Currently highlighted row index inside `shown`.
    at: usize,
    search: String,
    /// The section to look at, when the choices themselves don't say.
    place: String,
    /// What the choices are called, if not as the game's pieces (custom models).
    names: Vec<String>,
}

/// What a row of the top-level Favorites page opens.
enum FavRow {
    All,
    Section(String),
    List(String),
    Worn,
    Remove,
    Clear,
    None,
}

/// A change of clothes to send to the game.
#[derive(Clone)]
struct Job {
    who: ScriptHandle,
    items: Vec<Item>,
    what: String,
    /// The preset being put on (its path), noted as the character's current preset once on.
    preset: Option<String>,
    /// Background auto-reapply jobs (e.g. body/genital hair or anchor maintenance) log cleanly
    /// without spamming repeated HUD banners.
    silent: bool,
}

#[derive(Clone)]
struct Preset {
    name: String,
    /// The model it was saved on (0: any; only clothes are changed).
    model: u64,
    items: Vec<Item>,
    /// Explicit body & genital hair state (chosen pieces/styles and removed/shaved kinds).
    body_hair: body_hair::BodyHairMap,
    /// Made in the launcher: read-only in the game.
    launcher: bool,
    /// Also the NPC: wearing it turns the player into that model.
    npc: bool,
    /// Where it is (`folder/sub/name`, or `From the launcher/name`); empty when not known.
    path: String,
}

/// How long Test pieces waits for the copies of the models to load.
const TEST_COPY_MS: u64 = 15_000;

#[derive(Default)]
struct Wardrobe {
    this: Weak<RefCell<Wardrobe>>,
    pieces: Vec<Piece>,
    by_hash: BTreeMap<u32, usize>,
    sets: Vec<Set>,
    variant_names: BTreeMap<u32, String>,
    /// What each character (also an NPC the player has become) wore before the first change here.
    before: Vec<(ScriptHandle, Vec<Item>)>,
    mine_only: bool,
    replace: bool,
    /// Show the game's internal names under the list.
    show_codes: bool,
    /// List hair, body parts and pieces of an unknown kind.
    show_unsorted: bool,
    preview_on: bool,
    /// Choose on the wardrobe screen instead of the menu's lists.
    shop_on: bool,
    /// The camera in front of the character is on while the menu is open.
    camera_on: bool,
    shop: Option<Shop>,
    screen: screen::Shared,
    camera: camera::Shared,
    preview_ms: u64,
    preview: Option<Preview>,
    next_id: u64,
    /// The change that is being loaded, and its number: a newer change takes its place.
    busy: Option<Job>,
    job: u64,
    /// When each set was last needed, to let go of the oldest.
    used: BTreeMap<usize, u64>,
    uses: u64,
    near: Vec<Item>,
    read_at: u64,
    /// Made in the launcher.
    presets: Vec<Preset>,
    presets_read: bool,
    preset_open: String,
    /// The open folders of presets, and the folders a preset can be moved to.
    levels: Vec<presets::Level>,
    move_to: Vec<String>,
    /// The preset of each hotkey.
    preset_keys: Vec<String>,
    /// Persistent preset per lead character: `[Jason, Lucia]`.
    preset_pins: [String; 2],
    /// How presets & persistence apply clothing vs body parts/morphs/hair:
    /// `Full`, `ClothingOnly`, or `BodyOnly`.
    preset_mode: PresetMode,
    /// Startup TOML `preset_mode` (or legacy `preset_clothing_only`) from `mods/viper_appearance_menu.toml`.
    preset_mode_toml: Option<PresetMode>,
    menu_open: bool,
    last_pin_apply: u64,
    /// `true` while an asynchronous player model swap (`become_npc` / `wear`) is in flight.
    npc_swapping: bool,
    /// Last live player ped handle observed by `persist_tick`, and when it became settled.
    pin_seen_who: Option<ScriptHandle>,
    pin_seen_since: u64,
    /// Protagonist handle already auto-swapped to a custom NPC preset (avoids loops / fighting restore).
    pin_swapped_from: Option<ScriptHandle>,
    /// Active archetype-map redirects installed for `[Jason, Lucia]` so the game natively
    /// spawns that protagonist using the target NPC's 3D model while preserving full protagonist identity.
    lead_redirects: [Option<Model>; 2],
    /// Last observed protagonist slot (`0` = Jason, `1` = Lucia).
    last_lead_slot: usize,
    /// Set when the user explicitly chooses "Back to my character" so `persist_tick` does not
    /// immediately re-install archetype redirects until they wear or re-pin a preset.
    redirects_suppressed: bool,
    /// The folder to open the menu at.
    reopen: Option<(String, Option<ScriptHandle>)>,
    delete_asked: bool,
    /// The open sections, one for each level of the menu.
    tree: Vec<Node>,
    /// The open folders of custom models: each level's path and what its rows open.
    custom: Vec<(String, Vec<Option<String>>)>,
    group: Group,
    /// The kind of the open list (`None`: the whole group).
    kind: Option<String>,
    /// Only pieces right in the section, not in those under it.
    exact: bool,
    shown: Vec<usize>,
    sets_shown: Vec<usize>,
    styles_of: usize,
    worn: Vec<Item>,
    /// How many pieces the game listed when the list was read.
    listed: usize,
    /// What the player called a kind of piece, and whether they said it is clothes.
    labels: BTreeMap<u32, (String, bool)>,
    /// Everything on the character that is not in "Wearing now".
    body_items: Vec<Item>,
    body_open: usize,
    cache: Option<sets::Cache>,
    /// Requests for the sets that worn pieces come from.
    holds: BTreeMap<usize, u16>,
    /// When each request in `holds` was made. The game can let go of a request (a save loads, the
    /// character changes): the word then never reads as loaded, so one that is still not loaded
    /// after [`SET_STALE_MS`] is made again.
    held_at: BTreeMap<usize, u64>,
    /// The pieces the game refused the last time each ped was dressed.
    refused: Vec<(ScriptHandle, Vec<Item>)>,
    /// Outfits streamed in for what the player may choose next, and those still waiting for a set.
    prepared: Vec<fast::Ready>,
    expecting: Vec<Vec<Item>>,
    scan: sets::Slot,
    window: window::Shared,
    mesh: mesh::Shared,
    /// The shapes of the custom models on the wardrobe screen: name and file.
    custom_files: Vec<Option<custom::Model>>,
    /// NPC models: what to show, the group and section they are in.
    npcs: Vec<(Model, String, u8, &'static str)>,
    npc_group: u8,
    npc_sections: Vec<&'static str>,
    npc_section: &'static str,
    npcs_shown: Vec<usize>,
    random: u64,
    /// Counts NPC choices: a newer one takes the place of one still loading.
    npc_job: u64,
    /// The request for the set the player's NPC wears, and which of its model's sets it is.
    npc_hold: Option<u16>,
    /// The character the menu is for, if it isn't the player.
    other: Option<ScriptHandle>,
    /// Requests for the own sets of others, and what everyone dressed here wears.
    other_sets: Vec<u16>,
    worn_by: Vec<(ScriptHandle, Vec<Item>)>,
    /// Per-protagonist handle (`[Jason, Lucia]`) whose pinned preset waits while wearing a manual
    /// Wear/edit choice, until the ped changes (character switch or save load).
    pin_paused_for: [Option<ScriptHandle>; 2],
    /// Everyone else who was dressed: what they wore before, and now.
    others: Vec<other::Dressed>,
    other_job: u64,
    other_watch: bool,
    /// Copies of base models made for custom pieces, and the character Test pieces made.
    copies: Vec<copy::Copy>,
    test_clone: Option<ScriptHandle>,
    npc_set: usize,
    /// The kinds of parts the current body has, and whether it is a woman's (`None`: unknown).
    own: BTreeSet<u32>,
    female: Option<bool>,
    /// The last change sent: the game takes a moment to show it.
    last: Option<(Job, u64)>,
    /// Presets put on, for "Current preset" (see `current.rs`), and whether the file was read.
    applied: Vec<current::Applied>,
    applied_read: bool,
    /// The preset "Current preset" opens.
    current_path: Option<String>,
    /// Per-character starred parts (`mods/viper_appearance_menu/favorites.txt`).
    favorites: favorites::Favorites,
    favorites_read: bool,
    /// Subject model hash used to scope favorites for the currently open menu.
    fav_model: u64,
    /// Row actions on the `FAVORITES` page.
    fav_rows: Vec<FavRow>,
    /// Currently worn items listed on `FAV_WORN`.
    fav_worn_items: Vec<Item>,
    /// Favorite piece hashes listed on `FAV_REMOVE` (filtered by search).
    fav_remove_shown: Vec<u32>,
    /// Double-press confirmation state for "Clear all favorites".
    fav_clear_asked: bool,
    /// Edge-triggered `Tab` / `Y` (Triangle) favorite toggle watcher on the wardrobe screen.
    fav_input: favorites::FavInput,
    fav_watching: bool,
    /// Reversible lower-body detail preservation & tights/socks body-cull override state.
    details: details::State,
    details_sweeping: bool,
    /// Per-character persisted body & genital hair choices (`mods/viper_appearance_menu/body_hair.txt`).
    body_hair: body_hair::Store,
    body_hair_read: bool,
    /// Who the Appearance Menu edits & applies presets to (`Current Player`, `Jason`, or `Lucia`).
    target: TargetCharacter,
    /// Set to `Some(0)` (Jason) or `Some(1)` (Lucia) when targeting an unspawned/offline protagonist.
    offline_slot: Option<usize>,
    /// Persisted protagonist profiles (`mods/viper_appearance_menu/profiles.txt`): offline staged
    /// edits + `Body Only` saved body/morph/hair profiles for Jason & Lucia.
    profiles: ProfileStore,
    profiles_read: bool,
    /// Continuous 36-channel native Body Sliders + CBBE compatibility + Native Wardrobe setting.
    sliders: sliders::SliderStore,
    /// Open category inside `Body sliders`.
    slider_cat: sliders::SliderCategory,
    /// Channel indices shown on the open `SLIDER_CAT` page.
    slider_channels: Vec<usize>,
    /// Standalone VICBBE `.json` / BodySlide `.xml` presets discovered in `cbbe_presets/` or `body_studio/presets/`.
    vicbbe_presets: Vec<sliders::VicbbePreset>,
    /// Channel index currently open in `SLIDER_EDIT`.
    slider_open_idx: usize,
    /// One-shot log guard per protagonist slot (`[Jason, Lucia]`) once live sliders apply.
    slider_apply_logged: [bool; 2],
    /// Per-character memory of tiny unobtrusive anchor accessories (anti-outfit-reset guard).
    anchors: anchor::AnchorMemory,
    /// Dynamic browsable category submenus published to the native safehouse wardrobe `"Appearance Menu"` tab.
    native_categories: Vec<wardrobe_native::NativeCategory>,
    /// Standalone top-level `"Body Studio"` tab rows (`CAT_IDX_BS`, auto-yields to `vi_body.dll`).
    native_bs_entries: Vec<wardrobe_native::NativeEntry>,
    /// Standalone top-level `"Mandy and Vicki"` tab rows (`CAT_IDX_MV`, auto-yields to `bbc_mods.dll`).
    native_mv_entries: Vec<wardrobe_native::NativeEntry>,
    /// Outfit snapshot taken before hovering uncommitted native wardrobe previews.
    native_preview_base: Option<(ScriptHandle, Vec<Item>)>,
    /// Active uncommitted hover height preview inside the native Safehouse Wardrobe `(slot, mult)`.
    native_height_preview: Option<(usize, f32)>,
    /// Active uncommitted hover head-size preview inside the native Safehouse Wardrobe `(slot, mult)`.
    native_head_preview: Option<(usize, f32)>,
    /// Active uncommitted hover breast-jiggle preview inside the native Safehouse Wardrobe `(slot, mult)`.
    native_jiggle_preview: Option<(usize, f32)>,
    /// Active uncommitted hover Face Sculptor preset preview inside the native Safehouse Wardrobe `(slot, face)`.
    native_face_preview: Option<(usize, face_sculpt::CharacterFace)>,
    /// Channel index currently open inside `FACE_SCULPT_EDIT`.
    face_open_idx: usize,
    /// `true` when Appearance Menu was opened while GTA VI's native 3D cellphone (e.g. VIper Phone OS)
    /// is active. Clothing categories and piece browsers use the main screen instead of the phone glass.
    opened_on_phone: bool,
    /// World position recorded when the player manually nudged Scene/Intimacy alignment per slot,
    /// used by `auto_reset_align_on_exit` to clear manual offsets once they walk away / enter a vehicle.
    align_anchor_pos: [Option<[f32; 3]>; 2],
    /// World position recorded when `wardrobe_native::is_in_wardrobe()` became true, used to clear
    /// stale `IN_WARDROBE` state if the player left Wardrobe without firing an exit hotkey event.
    wardrobe_open_pos: Option<[f32; 3]>,
    /// Throttled timestamp (ms) per slot for auto-align diagnostic logs when a partner is nearby.
    auto_align_diag_ms: [u64; 2],
    /// When `true`, displays a live Auto-Align Targeting & Diagnostic HUD on screen.
    align_hud: bool,
    /// Last timestamp (ms) the targeting HUD was refreshed.
    align_hud_last_ms: u64,
    /// Last `(mtime, size)` observed on `bbc-mods.log` for zero-cost animation-name polling.
    bbc_log_stamp: (u64, u64),
    /// Last `(mtime, size)` observed on `plugins\hotcofvie\hotcofvie.log` for Hot CofVIe scenes.
    hotcofvie_log_stamp: (u64, u64),
    /// Last timestamp (ms) intimacy logs were polled for active stage names.
    bbc_log_poll_ms: u64,
    /// Latest parsed intimacy animation-name hints per protagonist slot (`[Jason, Lucia]`).
    bbc_anim_hints: [Option<height::AnimSceneHint>; 2],
    /// Persistent OBody configuration (compatible with VICBBE `mods/body_studio/obody.json`).
    obody_cfg: obody::ObodyConfig,
    /// When `true`, `SharedMenu::open` opens the OBody Live Nearest-NPC popup directly as root page.
    obody_popup_requested: bool,
    /// Candidate targets (stared NPCs sorted by gaze score, closest fallback, plus self) for `Switch Target`.
    obody_candidates: Vec<ObodyNpcTarget>,
    /// Index of active target inside `obody_candidates`.
    obody_candidate_idx: usize,
    /// Currently targeted ped for OBody Live.
    obody_target: Option<ObodyNpcTarget>,
    /// Handle of NPC currently held still via `ped.stand_still(None)` while OBody Live is open.
    obody_held_npc: Option<ScriptHandle>,
    /// Currently highlighted/active preset slug in `OBODY_LIVE` (used by `Save Preset For This NPC Model`).
    obody_active_slug: String,
    /// Simple xorshift64 RNG state for `Random Installed CBBE Preset`.
    obody_rng: u64,
    /// Selected slider channel index inside `OBODY_SLIDER_EDIT`.
    obody_slider_idx: usize,
    /// Active slider channel indices for the targeted NPC's gender inside `OBODY_SLIDERS`.
    obody_slider_channels: Vec<usize>,
    /// Saved original outfits for NPCs undressed via OBody Live (so Redress restores cleanly).
    obody_saved_outfits: Vec<(ScriptHandle, Vec<Item>)>,
    /// Persistent per-NPC body slider overrides edited in OBody Live (`ped_addr -> (is_male, sliders)`).
    obody_npc_sliders: BTreeMap<usize, (bool, sliders::CharacterSliders)>,
    /// Pre-preview body snapshot when browsing `OBODY_LIVE` (reverted if closed without committing).
    obody_preview_base: Option<(usize, bool, sliders::CharacterSliders)>,
    /// Controller combo bitmasks (`hold`, `press`) for triggering OBody Live in-game.
    obody_pad_hold: u16,
    obody_pad_press: u16,
    /// Previous controller button bitmask for clean rising-edge combo detection.
    obody_pad_prev: u16,
    /// Timestamp (ms) of last periodic OBody NPC morph re-application.
    obody_reapply_ms: u64,
    /// Recently observed live NPC bodies keyed by `model_hash`, used for Hot-CofVIe VIP booth
    /// cloned double inheritance within 15 m (`hotcofvie_club.luau`).
    obody_recent_models: BTreeMap<u64, Vec<obody::RecentModelBody<(bool, sliders::CharacterSliders)>>>,
    /// Official Hot-CofVIe v1.3.0 scene + bed cuddle + 500 ms grace tracker.
    hc_tracker: height::HotCofvieTracker,
    /// Active rows shown in Rockstar's native `generic_dynamic_list` (`0x2848_F83F`) OBody window.
    obody_gdl_rows: Vec<ObodyGdlRowKind>,
    /// Currently focused row index in `obody_gdl`.
    obody_gdl_focused: usize,
    /// `true` once we have scanned `mods\body_studio\presets\` (including `.viper-rt-*` parent and
    /// sibling runtime folders like `vodka-BBC`) to non-destructively import BBC/VICBBE presets.
    bbc_presets_migrated: bool,
    /// One-shot log guard per protagonist slot (`[Jason, Lucia]`) when custom height applies live.
    height_apply_logged: [bool; 2],
    /// Per-protagonist external matrix-lock yield guard (detects VISF/intimacy `anchor_ped_matrix`
    /// clamping `+0x5C/+0x6C` to `0.0`, yields cleanly during the scene, and restores on exit).
    height_lock_guards: [height::ExternalLockGuard; 2],
    /// Last outfit explicitly committed from inside the native safehouse wardrobe `"Appearance Menu"` tab,
    /// verified once right after Wardrobe exit so GTA VI's exit script cannot overwrite committed edits.
    native_committed: Option<(u64, Vec<Item>)>,
    /// Last active player model hash synced to `wardrobe_native`.
    native_last_model: u64,
    /// Moved-from-body kind hashes listed on the open `MOVED_FROM_BODY` page.
    moved_kinds: Vec<u32>,
    /// Last time a background body/genital hair or anchor toast was shown on the HUD (ms),
    /// preventing repeated banner spam when external mods / wardrobe touch outfits.
    last_bg_toast_ms: u64,
    /// Backoff & tug-of-war circuit breaker for background `try_restore_body_hair`.
    hair_guard: body_hair::RestoreGuard,
    /// Tracks native Safehouse Wardrobe transitions so `persist_tick` pauses inside the Wardrobe
    /// and resets `hair_guard` cleanly once the player exits.
    was_in_native_wardrobe: bool,
}

/// A section of the lists that is open in the menu.
struct Node {
    group: Group,
    rows: Vec<Branching>,
}

/// What a row of a section opens.
enum Branching {
    Section(String),
    List(String, bool),
}

/// Which pieces a list shows.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Group {
    #[default]
    All,
    Components,
    Props,
    /// Hair, skin and body parts (excluding body shape morphs, which have their own menu).
    Body,
    /// Body shape morph presets (13 regions, 40 categories, 539 presets).
    BodyShape,
    /// What the sets of the current body have.
    OwnClothes,
    OwnBody,
    /// Everything, also pieces without a name, by ID.
    Ids,
    /// Starred parts (clothes, accessories, body parts, hair, tattoos, morphs) for this character.
    Favorites,
}

const MAIN: u32 = 0;
const LIST: u32 = 2;
const STYLES: u32 = 3;
const SETS: u32 = 4;
const WORN: u32 = 5;
const PREVIEW: u32 = 6;
const IDS: u32 = 7;
const PRESET_MOVE: u32 = 8;
const PRESET: u32 = 9;
const BODY_EDITOR: u32 = 10;
const BODY_PIECE: u32 = 11;

const CLOTHES: u32 = 13;
const BODY_MENU: u32 = 14;
const NPC: u32 = 15;
const SETTINGS: u32 = 16;
const NPC_SECTIONS: u32 = 17;
const NPC_LIST: u32 = 18;
/// Sections of pieces: this page, and one more for each level down.
const TREE: u32 = 100;
/// Folders of custom models, the same way.
const CUSTOM: u32 = 200;
const CUSTOM_END: u32 = 220;
/// The wardrobe screen.
const SHOP: u32 = 20;
const FAVORITES: u32 = 21;
const FAV_WORN: u32 = 22;
const FAV_REMOVE: u32 = 23;
const BODY_SLIDERS: u32 = 24;
const SLIDER_PRESETS: u32 = 25;
const SLIDER_CAT: u32 = 26;
const SLIDER_EDIT: u32 = 27;
const MOVED_FROM_BODY: u32 = 28;
const HEIGHT_EDIT: u32 = 29;
const HEAD_SCALE_EDIT: u32 = 30;
const JIGGLE_EDIT: u32 = 31;
const ALIGN_EDIT: u32 = 32;
const FACE_SCULPT: u32 = 33;
const FACE_SCULPT_EDIT: u32 = 34;
const OBODY_LIVE: u32 = 35;
const OBODY_PRESETS: u32 = 36;
const OBODY_SLIDERS: u32 = 37;
const OBODY_SLIDER_EDIT: u32 = 38;
const OBODY_SETTINGS: u32 = 39;
const TREE_END: u32 = 120;

/// Ped targeted by OBody Live (stared NPC in view cone, closest fallback, or self).
#[derive(Clone, Debug, PartialEq, Eq)]
enum ObodyGdlRowKind {
    Header,
    Preset { slug: String, name: String },
    UndressToggle,
    RandomPreset,
    SaveForModel,
    SwitchTarget,
    VanillaStock,
}

#[derive(Clone)]
struct ObodyNpcTarget {
    handle: ScriptHandle,
    addr: usize,
    dist_m: f32,
    is_male: bool,
    is_player: bool,
    model_hash: u64,
    display_name: String,
}

/// What a row of the menu tree does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Go {
    Target,
    Current,
    Presets,
    Favorites,
    Npc,
    Clothes,
    Body,
    Settings,
    Custom,
    Back,
    Worn,
    OwnClothes,
    Components,
    Props,
    Sets,
    OwnSet,
    All,
    Ids,
    BodyWorn,
    OwnBody,
    BodyAll,
    BodyShape,
    BodySliders,
    HeightScale,
    HeadScale,
    FaceSculpt,
    BreastJiggle,
    SceneAlign,
    ClearBodyShapeMorphs,
    ShaveBodyHair,
    ClearBodyHair,
    MovedFromBody,
    Random,
    People,
    Animals,
    Others,
    Me,
    Rescan,
    TogglePreview,
    ToggleShop,
    ToggleCamera,
    ToggleMine,
    ToggleReplace,
    CyclePresetMode,
    ToggleKeepLowerDetails,
    ToggleNoTightsCull,
    ToggleNativeWardrobe,
    CycleCbbeCompat,
    ToggleKeepAnchor,
    TogglePersistBodyHair,
    ToggleYieldScaleInIntimacy,
    Test,
}

type Branch = &'static [(Go, &'static str, &'static str)];

const MAIN_ROWS: Branch = &[
    (Go::Target, "Target character", "Choose who edits and presets apply to: Current Player, Jason, or Lucia. Live when spawned nearby; staged and auto-applied on spawn/switch when offline."),
    (Go::Current, "Current preset", "The preset this character wears now, with its folder path."),
    (Go::Presets, "Presets", "Save your whole look under a name, in folders, and put it on again later."),
    (Go::Favorites, "Favorites", "Your starred clothes, hair, makeup, tattoos and body morphs for this character. Press Tab (KB) or Y/Triangle (controller) while browsing to star any part."),
    (Go::Npc, "NPC", "Become any person or animal in the game, or go back to your own character."),
    (Go::Clothes, "Clothes", "See what you wear, take it off, and try on any clothes or accessories."),
    (Go::Body, "Body editor", "Change the body itself: head, shape, hair, makeup, skin, tattoos."),
    (Go::Custom, "Custom models", "Your own models from the custom_models folder, sorted as the clothes and body parts are."),
    (Go::Back, "Put everything back", "Gives this character the clothes and body from before the first change you made here."),
    (Go::Settings, "Settings", "How trying on works, what the lists show, and a tool for debugging."),
    (Go::Test, "Test pieces", "Takes off all clothes and puts on the custom models that have test = yes in their model.txt."),
];
const CLOTHES_ROWS: Branch = &[
    (Go::Worn, "Wearing now", "Everything this character wears. Choose a piece to take it off."),
    (Go::OwnClothes, "Clothes that fit", "All clothes and accessories made for a man or a woman, whichever you are now."),
    (Go::OwnSet, "Next outfit of this body", "Puts on the next complete outfit the game has for this character. Choose again for another."),
    (Go::Components, "All clothing", "All clothes in the game by kind. Those made for another body may look wrong."),
    (Go::Props, "All accessories", "Hats, glasses, masks, jewelry, bags and gear, by kind."),
    (Go::Sets, "Ready-made outfits", "Complete outfits from the game. One replaces everything you wear."),
    (Go::All, "Search everything", "One long list of all clothes. Type a part of a name, color or ID."),
    (Go::Ids, "By ID", "For people who know the ID of a piece: type it, or browse every piece by ID."),
];
const BODY_ROWS: Branch = &[
    (Go::BodyWorn, "On this body now", "Every part this body is made of. Choose one to swap, restyle, hide or name it."),
    (Go::BodyShape, "Body shape", "All 13 body regions and 539 game morph presets. Camera: Right Stick turns & moves up/down, LT/RT (L2/R2) zooms (KB: Ins/Del, Home/End, Num9/Num3)."),
    (Go::BodySliders, "Body sliders (Beta)", "36 real-time continuous native body sliders + CBBE-compatible starter presets. Smooth Left/Right adjustment with zero outfit rebuild; automatically yields if vi_body / CBBE is installed."),
    (Go::HeightScale, "Height scale", "Scale character height cleanly from 0.50x to 2.00x (or restore to exact Vanilla 1.00x) with zero frame flicker — locks CPed::SetMatrix, ApplyScale, and crSkeleton::m_Parent together so body & head stay in lockstep alongside CBBE / bbc-mods."),
    (Go::HeadScale, "Head size scale", "Scale head size independently from 25% (Pinhead) to 300% (Donkey Kong Mode), or restore to Vanilla (100%). Scales SKEL_Head and all face/eye/hair descendants cleanly after CBBE / vi_body."),
    (Go::FaceSculpt, "Face sculptor", "Sculpt live FACIAL/FB face bones (jaw, chin, cheekbones, eyes, brows, lips, mouth width, face width/length) + starter presets. Works alongside CBBE / vi_body, Head Size Scale, and live facial expressions!"),
    (Go::BreastJiggle, "Breast jiggle physics", "Tune live dynamic breast jiggle motion from 0% (Frozen/Off) to 250% (Maximum), with 100% = Vanilla. Uses EMA rest-pose tracking so static CBBE/Wardrobe breast shapes NEVER stretch while dynamic bounce scales cleanly."),
    (Go::SceneAlign, "Scene / intimacy alignment", "Auto-align scaled characters cleanly during bbc-mods intimacy (Pelvis / Oral / Hand contact detection) + manual X/Y/Z fine-tune (±50 cm in 2 cm steps, plus bindable align_* hotkeys)."),
    (Go::ClearBodyShapeMorphs, "Clear Body Shape morphs (for CBBE)", "Removes any old MetaPed Body Shape morph pieces (e.g. Overall override, Breast/Butt/Hip morphs from prior presets) currently worn on this character and in saved Body Only profiles so CBBE / vi_body presets never flash or fight them. Keeps all clothes, hair, face, tattoos, and piercings."),
    (Go::OwnBody, "Parts that fit", "Only the kinds of body parts this body has now, and only those made for a man or a woman, whichever you are."),
    (Go::BodyAll, "All body parts", "Every body part in the game (head, hair, skin, makeup, tattoos, marks). Parts made for another body may look wrong or not show."),
    (Go::ShaveBodyHair, "Shave / remove genital & body hair", "Removes genital & body hair immediately and persists shaved state across clothing edits, native Wardrobe, bbc-mods Naked, saves, and character switches."),
    (Go::ClearBodyHair, "Reset saved body & genital hair", "Clears this character's auto-persisted body/genital hair overrides (re-applied across startup, save loads, and character switches) so game defaults take over again."),
    (Go::MovedFromBody, "Moved from the body", "View and revert any body parts previously moved to Clothes via 'This is clothes' (stored in custom_names.txt), either one by one or all at once."),
];
const NPC_ROWS: Branch = &[
    (Go::Random, "Random", "Become anyone: a random person, animal or other model."),
    (Go::People, "People", "All people: story characters, people in the streets, workers, gangs."),
    (Go::Animals, "Animals", "All animals. Not all of them can move well on land."),
    (Go::Others, "Other", "Models that are neither sorted people nor animals."),
    (Go::OwnSet, "Next outfit", "Puts on the next complete outfit the game has for this character."),
    (Go::Me, "Back to my character", "Turns you back into your own character."),
];
const SETTINGS_ROWS: Branch = &[
    (Go::TogglePreview, "Preview before wearing", "On: you try things on first, and they go away unless you keep them. Off: a choice is worn at once."),
    (Go::ToggleShop, "Wardrobe screen", "On: pieces are chosen on a screen like the game's wardrobe, with a camera. Off: in plain lists."),
    (Go::ToggleCamera, "Camera in the menu", "On: while the menu is open, the camera frames the character. Controller: Right Stick turns & moves up/down, LT/RT (L2/R2) zooms. KB: Ins/Del turn, Home/End zoom, Num9/Num3 or Shift+Home/End up/down."),
    (Go::ToggleMine, "Only this character's clothes", "On: the lists leave out clothes made for the other main character. Off: they show both."),
    (Go::ToggleReplace, "Replace the same place", "On: a new hat takes the old hat off. Off: pieces are worn on top of each other and may overlap."),
    (Go::CyclePresetMode, "Preset & persist mode", "Cycles Full / Clothing Only / Body Only. Full: clothes + body. Clothing Only: clothes/accessories only (keeps hair/skin/body/tattoos). Body Only: persists body parts, morphs & body/genital hair while leaving clothes free for the regular wardrobe."),
    (Go::ToggleKeepLowerDetails, "Keep lower-body details under clothes", "On: stops tights, stockings, underwear, and bottoms from hiding lower-body details (genitals, genital hair, body hair, and female pelvis region 251). Off: game default."),
    (Go::ToggleNoTightsCull, "No body culling under tights & socks", "On: clears lower-body and toenail hide masks on tights, leggings, socks, underwear, and lingerie so bare legs/skin stay full underneath (may clip on thick opaque leggings/socks). Off: game default."),
    (Go::ToggleNativeWardrobe, "Native Wardrobe integration (Beta)", "On: adds an 'Appearance Menu' tab inside Jason & Lucia's safehouse Wardrobe with body/genital hair controls, non-conflicting body parts & variants, saved presets, Favorites, and NPC outfits. Chains safely alongside bbc-mods (Body Studio / Mandy & Vicki / Naked)."),
    (Go::CycleCbbeCompat, "CBBE / External Body Mod compat", "Auto: detects vi_body / CBBE / VISF and yields body morphs & base body meshes cleanly with zero hook conflicts. On: always protect external body meshes/morphs. Off: Appearance Menu owns Body Sliders."),
    (Go::ClearBodyShapeMorphs, "Clear Body Shape morphs (for CBBE)", "Removes worn MetaPed Body Shape morph pieces from this character (and saved Body Only profile) so external CBBE / vi_body presets never flash between morphs."),
    (Go::ToggleKeepAnchor, "Keep anchor accessory (anti-reset)", "On: whenever an outfit or bbc-mods Naked wardrobe option leaves 0 wearable items, keeps 1 tiny unobtrusive accessory (preferring bbc-mods-safe ear/body studs & anklets when bbc-mods is active) so GTA VI never forces blue jeans + tank top."),
    (Go::TogglePersistBodyHair, "Persist body & genital hair", "On: automatically keeps your chosen body & genital hair (all 10 kinds, including shaved/removed) across startup, save loads, character switches, wardrobe edits, cutscenes, and bbc-mods Naked — without touching clothes or CBBE meshes."),
    (Go::ToggleYieldScaleInIntimacy, "Reset scale during intimacy", "On (default): temporarily yields custom Height & Head Scale to 1.00x during bbc-mods / VISF intimacy scenes so props/watches stay aligned, then restores your scale when the scene ends. Off: keep your custom Body & Head Scale even during intimacy scenes."),
    (Go::MovedFromBody, "Revert moved-from-body pieces", "View and move any 'Moved from the body' pieces (from custom_names.txt) back into the Body editor."),
    (Go::Rescan, "Debug: rescan NPC clothes", "Not needed to play. Looks for NPC clothes again after a game update. It explains itself and asks first; choose it again to stop."),
];

fn branch(page: u32) -> Option<Branch> {
    Some(match page {
        MAIN => MAIN_ROWS,
        CLOTHES => CLOTHES_ROWS,
        BODY_MENU => BODY_ROWS,
        NPC => NPC_ROWS,
        SETTINGS => SETTINGS_ROWS,
        _ => return None,
    })
}

/// Between the steps of where a piece is listed ("Tattoos / Arms / Lower / Left").
const SEP: &str = " / ";
/// What comes last in a list.
const LAST: &[&str] = &["Special", "Other", "Unnamed"];
/// Top sections that are accessories.
const ACCESSORIES: &[&str] = &["Headwear", "Eyewear", "Face wear", "Hands", "Jewelry", "Bags", "Belts", "Gear", "Extras"];

/// The top section for a kind of clothes.
fn top_section(slot: Slot) -> &'static str {
    use Slot::*;
    match slot {
        Top | BaseTop => "Tops",
        Jacket => "Outerwear",
        Armor => "Armor",
        Bottom | BaseBottom => "Bottoms",
        Full => "Full outfits",
        Bra | Undies | Socks => "Underwear",
        Feet => "Footwear",
        Head | Ears => "Headwear",
        Eyes => "Eyewear",
        Mask => "Face wear",
        Hands | Nails => "Hands",
        Wrist | Watch | Neck | Rings | Piercing => "Jewelry",
        Other | Body => "Extras",
    }
}

/// The last step of a place.
fn leaf(place: &str) -> &str {
    place.rsplit(SEP).next().unwrap_or(place)
}

/// What a piece without a name is called: its place without the top section.
fn place_name(place: &str) -> String {
    let words: Vec<String> = place
        .split(SEP)
        .enumerate()
        .filter(|(i, _)| *i > 0 || !place.contains(SEP))
        .map(|(i, w)| if i > 1 { w.to_lowercase() } else { w.to_string() })
        .collect();
    words.join(" ")
}

/// The rank of a style among the words for a piece (see `words.rs`).
const STYLE: u8 = 4;

fn capital_first(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str())
}

/// One of a kind: "T-shirts" -> "T-shirt".
fn single(s: &str) -> String {
    const PAIRS: &[&str] = &[
        "Pants", "Shorts", "Glasses", "Sunglasses", "Goggles", "Headphones", "Leggings & tights", "Shoes", "Boots", "Gloves",
        "Socks", "Base layer tops", "Suspenders", "Grills", "Eyes", "Teeth", "Nails", "Fingernails", "Toenails",
    ];
    if PAIRS.contains(&s) {
        return s.to_string();
    }
    match s {
        "Dresses" => "Dress".into(),
        "Watches" => "Watch".into(),
        "Patches" => "Patch".into(),
        "Eyelashes" => "Eyelashes".into(),
        s => s.strip_suffix('s').filter(|t| !t.ends_with('s') && !t.ends_with('u')).unwrap_or(s).to_string(),
    }
}

/// What a piece without a name is called: what the game says about it, and what it is.
fn look_name(look: &[u32], place: &str) -> String {
    let mut w: Vec<(u8, &str)> = look.iter().filter_map(|h| words::find(*h)).collect();
    w.sort_by_key(|w| w.0);
    w.dedup();
    // The style is a step of the place already.
    let steps: Vec<&str> = place.split(SEP).collect();
    let style = w.iter().find(|w| w.0 == STYLE).map(|w| capital_first(w.1));
    let what = match style {
        Some(s) if steps.len() > 2 && steps[steps.len() - 1] == s => {
            format!("{} {}", s.to_lowercase(), low(&single(steps[steps.len() - 2])))
        }
        _ if steps.len() == 2 => low(&single(steps[1])),
        _ => low(&place_name(place)),
    };
    let mut out = String::new();
    for (_, t) in w.iter().filter(|w| w.0 < STYLE) {
        out += t;
        out.push(' ');
    }
    capital_first(&(out + &what))
}

/// A label with its number apart, to sort 2 before 10.
fn numbered(label: &str) -> (&str, usize) {
    label.rsplit_once(' ').and_then(|(l, n)| Some((l, n.parse().ok()?))).unwrap_or((label, 0))
}

/// Lower case, but "T-shirt" and the like keep their first letter.
fn low(s: &str) -> String {
    if s.chars().nth(1) == Some('-') {
        s.to_string()
    } else {
        s.to_lowercase()
    }
}

/// Whether a piece listed at `at` is under `place`.
fn under(at: &str, place: &str) -> bool {
    place.is_empty() || at.strip_prefix(place).is_some_and(|r| r.is_empty() || r.starts_with(SEP))
}

/// How long a piece's clothing set may take to load.
const SET_LOAD_MS: u64 = 12_000;
/// A set request not loaded after this long is asked for again: the game may have dropped it.
const SET_STALE_MS: u64 = 2_500;
/// How long an NPC's model may take to load.
const NPC_LOAD_MS: u64 = 12_000;
/// How long an outfit may take to stream in.
const STREAM_MS: u64 = 10_000;
/// The longest wait for a change to show before the next one.
const SHOW_MS: u64 = 500;
/// How long the game may use an outfit after it was put on.
/// The list is read again at most this often.
const READ_MS: u64 = 300_000;
/// Own sets kept for characters other than the player.
const OTHER_SETS: usize = 24;
/// Sets kept although nothing worn needs them.
const SPARE_SETS: usize = 24;
const FREE_MS: u64 = 2_000;
/// Kinds of naked body parts, by the game's names: bodygenitals, bodygenitals2, bodynipples,
/// bodynipples2, genitalhair, genitalhaircolor, and the skin of nipples.
const NAKED: [u32; 7] = [0x2A7A_13A4, 0xC8BC_4E01, 0x560B_FB65, 0xDC6B_933B, 0x8C8F_5410, 0xCEAA_17C8, 0x0458_B227];
const SETTLE_MS: u64 = 4_000;
const CATALOG_FILE: &str = "catalog.txt";
const LABEL_FILE: &str = "custom_names.txt";
/// How long "Show me where it is" hides a piece.
const FLASH_MS: u64 = 2500;
const UNNAMED: &str = "Unnamed";
const UNNAMED_BODY: &str = "Unnamed";
/// The section of the game's body shape presets: one kind per region and setting ("Hips / Weight width").
const BODY_SHAPE: &str = "Body shape";

/// Whether `kind_hash` is one of the 40 built-in `Body shape / ...` morph kinds.
fn is_body_shape_kind(kind_hash: u32) -> bool {
    kinds::find(kind_hash).is_some_and(|(_, at)| under(at, BODY_SHAPE))
}

/// Not part of a change of clothes: hair, body, nails, piercings.
fn is_body(s: Slot) -> bool {
    matches!(s, Slot::Body | Slot::Nails | Slot::Piercing)
}

/// Top-level sections that belong to character identity/body rather than wearable clothing.
const IDENTITY_SECTIONS: &[&str] = &[
    "Body parts",
    "Body shape",
    "Hair",
    "Makeup",
    "Skin",
    "Marks",
    "Tattoos",
    "Piercings",
];

/// Returns `true` if a section path (from `Piece::kind` or `kinds::KINDS`) represents a
/// character identity/appearance slot (hair, head/face, skin, facial hair, eyebrows/makeup,
/// body/shape, wounds/marks, piercings, or tattoos) rather than wearable clothing/accessories.
fn is_identity_section(place: &str) -> bool {
    let top = place.split(SEP).next().unwrap_or("");
    if IDENTITY_SECTIONS.contains(&top) {
        return true;
    }
    if top == "Special" {
        return place.starts_with("Special / Wounds")
            || place.starts_with("Special / Mannequin")
            || matches!(
                place,
                "Special / Presets / Old body presets"
                    | "Special / Presets / Character presets"
                    | "Special / Presets / Face damage presets"
                    | "Special / Presets / Personality presets"
                    | "Special / Presets / Spine stretch presets"
            );
    }
    false
}

/// Returns `true` if a piece is an identity/appearance slot that should be preserved (not
/// overwritten by a preset) when `Presets: Clothing Only` is enabled.
fn is_identity_piece(body: bool, slot: Slot, place: &str) -> bool {
    body || is_body(slot) || is_identity_section(place)
}

/// Merges `preset` onto `current` in Clothing-Only mode:
/// - Keeps all identity/appearance items currently on the ped (Hair, Head/Face, Skin, Facial Hair,
///   Eyebrows/Makeup, Body/Shape, Marks, Piercings, Nails, Tattoos).
/// - Replaces wearable clothing/wardrobe/footwear/headwear/accessory items with those from `preset`.
fn merge_clothing_only<F: Fn(u32) -> bool>(current: &[Item], preset: &[Item], is_identity: F) -> Vec<Item> {
    let mut out: Vec<Item> = current.iter().copied().filter(|i| is_identity(i.hash)).collect();
    for &item in preset {
        if !is_identity(item.hash) && !out.iter().any(|existing| existing.hash == item.hash) {
            out.push(item);
        }
    }
    out
}

/// Merges `preset` (or a persisted body profile) onto `current` in Body-Only mode:
/// - Keeps ALL wearable clothing/wardrobe/footwear/headwear/accessory items currently on the ped
///   (so the player can freely change clothes in the regular in-game wardrobe).
/// - Replaces identity/body items (Body parts, Body shape morphs, Hair, all 10 body/genital hair
///   kinds, Face, Skin, Makeup, Marks, Piercings, Nails, Tattoos) with those from `preset`.
fn merge_body_only<F: Fn(u32) -> bool>(current: &[Item], preset: &[Item], is_identity: F) -> Vec<Item> {
    let mut out: Vec<Item> = current.iter().copied().filter(|i| !is_identity(i.hash)).collect();
    for &item in preset {
        if is_identity(item.hash) && !out.iter().any(|existing| existing.hash == item.hash) {
            out.push(item);
        }
    }
    out
}

/// Preserves `current`'s CBBE-protected body-mesh and body-shape morph pieces while taking all
/// other items from `target`. Used when CBBE / `vi_body.dll` compatibility is yielding.
fn merge_cbbe_compat<K: Fn(u32) -> Option<u32>>(
    current: &[Item],
    target: &[Item],
    kind_of: K,
) -> Vec<Item> {
    let is_protected = |hash: u32| {
        kind_of(hash).is_some_and(|k| sliders::is_cbbe_protected_kind(k, is_body_shape_kind(k)))
    };
    let mut out: Vec<Item> = current.iter().copied().filter(|i| is_protected(i.hash)).collect();
    for &item in target {
        if !is_protected(item.hash) && !out.iter().any(|existing| existing.hash == item.hash) {
            out.push(item);
        }
    }
    out
}

fn who_of(name: &str) -> Who {
    if name.split('_').any(|p| p == "MR1") {
        Who::Man
    } else if name.split('_').any(|p| p == "FR1") {
        Who::Woman
    } else {
        Who::Anyone
    }
}

fn clean_name(s: &str) -> String {
    let s: String = s.chars().filter(|c| !c.is_control() && !matches!(c, '|' | '"' | '\\')).collect();
    s.trim().chars().take(40).collect()
}

fn hex(s: &str) -> Option<u32> {
    let s = s.trim();
    u32::from_str_radix(s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")).unwrap_or(s), 16).ok()
}

/// `name|model|HASH:STYLE,HASH:STYLE[,NPC][,BH=KIND=HASH=VARIANT][,BH-KIND]`.
fn parse_preset(line: &str, launcher: bool) -> Option<Preset> {
    let mut p = line.trim().splitn(3, '|');
    let (name, model, list) = (clean_name(p.next()?), p.next()?, p.next()?);
    let model = u64::from_str_radix(model.trim(), 16).ok()?;
    let mut items: Vec<Item> = Vec::new();
    let mut body_hair = body_hair::BodyHairMap::new();
    let mut npc = false;
    for raw_tok in list.split(',') {
        let tok = raw_tok.trim();
        if tok == "NPC" {
            npc = true;
            continue;
        }
        if let Some((kind, maybe_item)) = body_hair::parse_preset_token(tok) {
            match maybe_item {
                None => {
                    body_hair.entry(kind).or_insert(body_hair::HairSlot::Removed);
                }
                Some(it) => {
                    if !items.iter().any(|existing| existing.hash == it.hash && existing.variant == it.variant) {
                        items.push(it);
                    }
                    match body_hair.entry(kind) {
                        alloc::collections::btree_map::Entry::Vacant(e) => {
                            e.insert(body_hair::HairSlot::Items(alloc::vec![it]));
                        }
                        alloc::collections::btree_map::Entry::Occupied(mut e) => match e.get_mut() {
                            body_hair::HairSlot::Items(v) => {
                                if !v.contains(&it) {
                                    v.push(it);
                                }
                            }
                            slot => *slot = body_hair::HairSlot::Items(alloc::vec![it]),
                        },
                    }
                }
            }
            continue;
        }
        if let Some((h, v)) = tok.split_once(':') {
            if let (Some(hash), Some(variant)) = (hex(h), hex(v)) {
                let it = Item { hash, variant };
                if !items.iter().any(|existing| existing.hash == it.hash && existing.variant == it.variant) {
                    items.push(it);
                }
            }
        }
    }
    (!name.is_empty() && (npc || !items.is_empty() || !body_hair.is_empty())).then_some(Preset {
        name,
        model,
        items,
        body_hair,
        launcher,
        npc,
        path: String::new(),
    })
}

fn parse_labels(text: &str) -> BTreeMap<u32, (String, bool)> {
    text.lines()
        .filter_map(|l| {
            let mut p = l.trim().splitn(3, '|');
            let (kind, name, what) = (hex(p.next()?)?, clean_name(p.next()?), p.next()?);
            Some((kind, (name, what == "clothes")))
        })
        .collect()
}

/// Auto-cleans legacy/stale `|clothes` flags on protected built-in `BODY_SHAPE` and
/// `BODY_HAIR_KINDS` (e.g. `A228CC57||clothes` that trapped Lucia's pubic hair in
/// `"Moved from the body"`), returning how many entries were cleaned.
fn sanitize_labels(labels: &mut BTreeMap<u32, (String, bool)>) -> usize {
    let protected: Vec<u32> = labels
        .iter()
        .filter(|(&kind, (_, clothes))| {
            *clothes && (is_body_shape_kind(kind) || body_hair::is_body_hair_kind(kind))
        })
        .map(|(&kind, _)| kind)
        .collect();
    for kind in &protected {
        if let Some(entry) = labels.get_mut(kind) {
            entry.1 = false;
            if entry.0.is_empty() {
                labels.remove(kind);
            }
        }
    }
    protected.len()
}

fn format_preset(p: &Preset) -> String {
    let mut tokens: Vec<String> = p.items.iter().map(|i| format!("{:08X}:{:08X}", i.hash, i.variant)).collect();
    if p.npc {
        tokens.push(String::from("NPC"));
    }
    tokens.extend(body_hair::format_preset_tokens(&p.body_hair));
    format!("{}|{:016X}|{}", p.name, p.model, tokens.join(","))
}

impl Wardrobe {
    /// Reads the list again if the game's has changed (pieces come and go with characters) or
    /// `force`. Not during a preview, which refers to the list.
    fn refresh(&mut self, g: &Game<'_>, force: bool) {
        if self.preview.is_some() || self.pieces.is_empty() {
            if force {
                // Read it when the menu opens next.
                self.listed = 0;
            }
            return;
        }
        // Sets that were loaded or let go change the count: that alone is no reason to read it all.
        if !force && (g.now_ms() < self.read_at + READ_MS || catalog::count().is_none_or(|n| n == self.listed)) {
            return;
        }
        self.read_at = g.now_ms();
        let old = core::mem::take(&mut self.pieces);
        if let Err(why) = self.load(g) {
            viper::log!("appearance: list not read again: {why}");
            self.pieces = old;
        }
    }

    /// `KIND|name|clothes or body` lines.
    fn read_labels(&mut self, g: &Game<'_>) {
        self.labels.clear();
        let Ok(text) = g.read_mod_text(LABEL_FILE) else { return };
        self.labels = parse_labels(&text);
        let cleaned = sanitize_labels(&mut self.labels);
        if cleaned > 0 {
            let _ = self.write_labels(g);
            viper::log!(
                "appearance: auto-restored {cleaned} protected body-shape/body-hair kind(s) in {LABEL_FILE} back to Body"
            );
        }
    }

    fn write_labels(&self, g: &Game<'_>) -> Result<()> {
        let mut out = String::new();
        for (k, (name, clothes)) in &self.labels {
            out += &format!("{k:08X}|{name}|{}\n", if *clothes { "clothes" } else { "body" });
        }
        g.write_mod_file(LABEL_FILE, out.as_bytes())
    }

    /// Reads the game's clothing list once. `Err` is a message for the player.
    fn load(&mut self, g: &Game<'_>) -> Result<(), &'static str> {
        if !self.pieces.is_empty() {
            return Ok(());
        }
        self.read_labels(g);
        let listed = catalog::count().unwrap_or(0);
        let mut found = catalog::read()?;
        if found.pieces.is_empty() {
            return Err("no clothing names are loaded yet");
        }
        // Pieces the game doesn't list now, but a set it can load has.
        let cache = self.cache.take().unwrap_or_else(|| sets::Cache::read(g));
        let live: BTreeSet<u32> = found.pieces.iter().chain(&found.unnamed).map(|p| p.hash).collect();
        let more: Vec<catalog::Raw> =
            cache.pieces.values().filter(|c| !live.contains(&c.1.hash)).map(|c| c.1.clone().own_styles()).collect();
        let from_cache = more.len();
        found.unnamed.extend(more);
        found.unnamed.retain(catalog::Raw::shows);
        let kind_names = found.kind_names;
        self.pieces = found.pieces.into_iter().map(|r| { let k = kind_names.get(&r.kind); piece(g, r, k) }).collect();
        let named = self.pieces.len();
        self.pieces.extend(found.unnamed.into_iter().map(|r| {
            let kind_name = kind_names.get(&r.kind);
            let words: Vec<&str> = kind_name.map(|k| k.split('_').collect()).unwrap_or_default();
            let (kind, slot) = match words.iter().map(|w| classify(w)).find(|c| c.0 != OTHER) {
                _ if r.body => (UNNAMED_BODY, Slot::Body),
                Some((kind, slot, _)) => (kind, slot),
                None => (UNNAMED, Slot::Other),
            };
            let what = words.iter().map(|w| capital(w)).collect::<Vec<_>>().join(" ");
            let label = if what.is_empty() { format!("Unnamed {:08X}", r.hash) } else { format!("{what} {:08X}", r.hash) };
            Piece {
                hash: r.hash,
                haystack: format!("{label} {kind} {:08x}", r.hash).to_lowercase(),
                label,
                raw: String::new(),
                kind,
                kind_hash: r.kind,
                slot,
                ty: format!("{:08X}", r.kind),
                who: Who::Anyone,
                variants: r.variants,
                look: r.look,
                body: r.body,
                source: None,
            }
        }));
        for p in self.pieces.iter_mut() {
            p.source = cache.pieces.get(&p.hash).map(|c| c.0);
        }
        viper::log!("appearance: {from_cache} more pieces from {} collected sets", cache.sources.len());
        self.cache = Some(cache);
        let body = self.pieces.iter().filter(|p| p.body).count();
        viper::log!("appearance: {body} pieces are hair, skin or body parts; {} kinds", kind_names.len());
        self.name_unnamed();
        self.log_body_shape_summary();
        self.pieces.sort_by(|a, b| (a.kind, numbered(&a.label), &a.raw).cmp(&(b.kind, numbered(&b.label), &b.raw)));
        self.by_hash = self.pieces.iter().enumerate().map(|(i, p)| (p.hash, i)).collect();
        self.variant_names = found.variant_names;
        self.sets = found
            .outfits
            .into_iter()
            .map(|o| {
                let label = if o.name.is_empty() {
                    format!("~ Outfit {:08X}", o.hash)
                } else {
                    let words: Vec<String> = o.name.split('_').map(capital).collect();
                    game_name(g, o.hash).unwrap_or_else(|| words.join(" "))
                };
                let haystack = format!("{label} {} {:08x}", o.name, o.hash).to_lowercase();
                Set { hash: o.hash, who: who_of(&o.name), label, raw: o.name, haystack, items: o.items }
            })
            .collect();
        self.sets.sort_by(|a, b| a.label.cmp(&b.label));
        viper::log!("appearance: {named} named pieces, {} without a name, {} outfits", self.pieces.len() - named, self.sets.len());
        self.listed = listed;
        self.export(g);
        self.make_custom_tree(g);
        self.sync_native_wardrobe(g);
        Ok(())
    }

    /// Sorts pieces without a name by what the named pieces of the same kind are: the game keeps a
    /// kind for each piece but no name for it. Body parts get a section each ("Body: Hair").
    fn name_unnamed(&mut self) {
        // Per kind: how often each section and each name word appears among named pieces.
        let mut sections: BTreeMap<u32, BTreeMap<(&'static str, u8), usize>> = BTreeMap::new();
        let mut names_of: BTreeMap<u32, Vec<String>> = BTreeMap::new();
        for p in self.pieces.iter().filter(|p| !p.raw.is_empty()) {
            if !p.body && p.kind != OTHER && p.kind != BODY {
                *sections.entry(p.kind_hash).or_default().entry((p.kind, p.slot as u8)).or_default() += 1;
            }
            if p.body {
                names_of.entry(p.kind_hash).or_default().push(p.raw.clone());
            }
        }
        let slots: BTreeMap<u8, Slot> = KINDS.iter().map(|k| (k.2 as u8, k.2)).collect();
        // Section names live as long as the mod (a few dozen); kinds with the same name share one.
        let mut sections_made: BTreeMap<String, &'static str> = BTreeMap::new();
        let mut unknown: BTreeSet<u32> = BTreeSet::new();
        for p in self.pieces.iter_mut() {
            let found = kinds::find(p.kind_hash);
            let is_body_shape = found.is_some_and(|(_, at)| under(at, BODY_SHAPE));
            let is_body_hair = body_hair::is_body_hair_kind(p.kind_hash);
            // Built-in Body shape morph kinds and all 10 body/genital hair kinds are immune to
            // legacy/stale custom_names.txt `|clothes` overrides so they can never be hidden from
            // Body shape or trapped as "Extras / Moved from the body" (`body = false`).
            let label = (!is_body_shape).then(|| self.labels.get(&p.kind_hash)).flatten();
            let custom = label.map(|l| l.0.as_str()).filter(|n| !n.is_empty());
            let mut place = String::new();
            if is_body_shape {
                p.body = true;
                p.slot = Slot::Body;
                place = found.map_or(String::new(), |f| f.1.to_string());
            } else if is_body_hair {
                p.body = true;
                p.slot = Slot::Body;
                place = found.map_or(String::new(), |f| f.1.to_string());
            } else if p.body && label.is_some_and(|l| l.1) {
                p.body = false;
                p.slot = Slot::Other;
                p.ty = format!("{:08X}", p.kind_hash);
                place = format!("Extras{SEP}{}", custom.unwrap_or("Moved from the body"));
            } else if p.body {
                if let Some((_, at)) = found.filter(|f| !f.1.is_empty()) {
                    place = at.to_string();
                } else if let Some(words) =
                    names_of.get(&p.kind_hash).and_then(|n| section_name(&n.iter().map(String::as_str).collect::<Vec<_>>()))
                {
                    place = match words.split_once(' ') {
                        Some(("Tattoo", rest)) => format!("Tattoos{SEP}Other places{SEP}{rest}"),
                        Some(("Makeup", rest)) => format!("Makeup{SEP}Other{SEP}{rest}"),
                        _ => format!("Other{SEP}{words}"),
                    };
                }
            } else {
                if p.raw.is_empty() {
                    if let Some((game, at)) = found {
                        let (kind, slot, _) = classify(&game.to_uppercase());
                        if at.starts_with("Special") {
                            p.slot = Slot::Other;
                        } else if kind != OTHER {
                            (p.kind, p.slot) = (kind, slot);
                        } else {
                            p.slot = match at.split(SEP).next() {
                                Some("Outerwear") => Slot::Jacket,
                                Some("Full outfits") => Slot::Full,
                                _ => Slot::Other,
                            };
                        }
                        place = at.to_string();
                    } else if let Some((&(kind, slot), _)) =
                        sections.get(&p.kind_hash).and_then(|m| m.iter().max_by_key(|(_, n)| **n))
                    {
                        p.kind = kind;
                        p.slot = slots.get(&slot).copied().unwrap_or(Slot::Other);
                    }
                } else if p.kind == OTHER {
                    if let Some((_, at)) = found {
                        place = at.to_string();
                    }
                }
                if place.is_empty() && p.kind == OTHER {
                    let what = capital(&p.ty);
                    place = if what.is_empty() { OTHER.to_string() } else { format!("{OTHER}{SEP}{what}") };
                } else if place.is_empty() && p.kind != UNNAMED {
                    place = format!("{}{SEP}{}", top_section(p.slot), p.kind);
                    // "JACKETBOMBER": the game says what kind of jacket it is.
                    let more = if p.raw.starts_with("GARMENT_") {
                        let t = classify(&p.ty).2;
                        words::find(catalog::name_hash(&t)).map_or(t, |w| capital_first(w.1))
                    } else {
                        p.look.iter().filter_map(|h| words::find(*h)).find(|w| w.0 == STYLE).map_or(String::new(), |w| capital_first(w.1))
                    };
                    if more.len() > 1 {
                        place += SEP;
                        place += &more;
                    }
                }
            }
            if place.is_empty() {
                unknown.insert(p.kind_hash);
                place = format!("{UNNAMED}{SEP}Kind {:08X}", p.kind_hash);
            }
            if let Some(c) = custom.filter(|_| p.body || p.raw.is_empty()) {
                // The player's own name, in the same section.
                let top = place.rsplit_once(SEP).map_or(String::new(), |x| x.0.to_string());
                place = if top.is_empty() || top == UNNAMED { format!("Custom{SEP}{c}") } else { format!("{top}{SEP}{c}") };
            }
            p.kind = *sections_made
                .entry(place.clone())
                .or_insert_with(|| alloc::boxed::Box::leak(place.into_boxed_str()));
            if p.raw.is_empty() {
                p.label = look_name(&p.look, p.kind);
                p.haystack = format!("{} {} {} {:08x}", p.label, p.kind, found.map_or("", |f| f.0), p.hash).to_lowercase();
            } else {
                p.haystack = format!("{} {}", p.haystack, p.kind.to_lowercase());
            }
        }
        // Pieces that would be called the same are numbered.
        let mut order: Vec<usize> = (0..self.pieces.len()).filter(|&i| self.pieces[i].raw.is_empty()).collect();
        order.sort_by(|&a, &b| {
            let (a, b) = (&self.pieces[a], &self.pieces[b]);
            (a.kind, &a.label, a.hash).cmp(&(b.kind, &b.label, b.hash))
        });
        let mut last: (&str, String, usize) = ("", String::new(), 0);
        for i in order {
            let p = &mut self.pieces[i];
            if (last.0, &last.1) != (p.kind, &p.label) {
                last = (p.kind, p.label.clone(), 0);
            }
            last.2 += 1;
            p.label = format!("{} {}", p.label, last.2);
            p.haystack = format!("{} {}", p.haystack, last.2);
        }
        let unknown = unknown.len();
        #[cfg(not(test))]
        viper::log!("appearance: {} sections; {unknown} kinds without a name", sections_made.len());
        #[cfg(test)]
        let _ = unknown;
    }

    /// Formats a 1-line startup summary of Body shape preset/category/region coverage.
    fn body_shape_summary(&self) -> String {
        let expected: BTreeSet<u32> = kinds::KINDS
            .iter()
            .filter(|&&(_, _, place)| under(place, BODY_SHAPE))
            .map(|&(hash, _, _)| hash)
            .collect();
        let mut present_kinds: BTreeSet<u32> = BTreeSet::new();
        let mut regions: BTreeSet<&str> = BTreeSet::new();
        let mut presets = 0usize;
        for p in &self.pieces {
            if p.body && under(p.kind, BODY_SHAPE) {
                presets += 1;
                present_kinds.insert(p.kind_hash);
                if let Some(region) = p.kind.split(SEP).nth(1) {
                    regions.insert(region);
                }
            }
        }
        let ignored_overrides = self.labels.keys().filter(|&&k| expected.contains(&k)).count();
        let missing: Vec<String> = expected
            .iter()
            .filter(|k| !present_kinds.contains(k))
            .map(|k| format!("{k:08X}"))
            .collect();
        if ignored_overrides > 0 {
            format!(
                "appearance: body shape: {presets} presets across {}/{} categories in {} regions; missing=[{}] (ignored {ignored_overrides} stale custom_names.txt overrides)",
                present_kinds.len(),
                expected.len(),
                regions.len(),
                missing.join(",")
            )
        } else {
            format!(
                "appearance: body shape: {presets} presets across {}/{} categories in {} regions; missing=[{}]",
                present_kinds.len(),
                expected.len(),
                regions.len(),
                missing.join(",")
            )
        }
    }

    /// Logs a 1-line startup summary of Body shape preset/category/region coverage.
    fn log_body_shape_summary(&self) {
        viper::log!("{}", self.body_shape_summary());
    }

    /// Writes the named pieces for the editor page in the launcher.
    fn export(&self, g: &Game<'_>) {
        let mut out = String::new();
        for p in self.pieces.iter().filter(|p| !p.body) {
            let styles: Vec<String> = p.variants.iter().map(|v| format!("{v:08X}")).collect();
            let label: String = p.label.chars().filter(|c| *c != '|').collect();
            out += &format!("{:08X}|{}|{}|{label}|{}\n", p.hash, p.kind, p.who.text(), styles.join(","));
        }
        if let Err(e) = g.write_mod_file(CATALOG_FILE, out.as_bytes()) {
            viper::log!("appearance: can't write {CATALOG_FILE}: {e}");
        }
    }

    fn me(&self, g: &Game<'_>) -> Who {
        let m = self.target_model(g);
        if m == LEAD_MAN || self.offline_slot == Some(0) {
            Who::Man
        } else if m == LEAD_WOMAN || self.offline_slot == Some(1) {
            Who::Woman
        } else {
            Who::Anyone
        }
    }

    fn mine(&self, who: Who, me: Who) -> bool {
        !self.mine_only || me == Who::Anyone || who == Who::Anyone || who == me
    }

    fn fits(&self, p: &Piece, me: Who) -> bool {
        let accessory = p.kind.split(SEP).next().is_some_and(|t| ACCESSORIES.contains(&t));
        let group = match self.group {
            Group::Ids => return true,
            Group::Favorites => return self.favorites.is_favorite(self.fav_model, p.hash),
            Group::Body => return p.body && !under(p.kind, BODY_SHAPE),
            Group::BodyShape => return p.body && under(p.kind, BODY_SHAPE),
            Group::OwnClothes => return !p.body && self.same_sex(p),
            Group::OwnBody => return p.body && !under(p.kind, BODY_SHAPE) && self.own.contains(&p.kind_hash) && self.same_sex(p),
            Group::All => !p.body,
            Group::Components => !p.body && !accessory,
            Group::Props => !p.body && accessory,
        };
        group && (self.show_unsorted || p.slot != Slot::Body) && self.mine(p.who, me)
    }

    /// Whether a piece is made for the player's sex, or doesn't say.
    fn same_sex(&self, p: &Piece) -> bool {
        let Some(female) = self.female else { return true };
        match p.who {
            Who::Man => return !female,
            Who::Woman => return female,
            Who::Anyone => {}
        }
        let (m, f) = (p.look.contains(&words::MALE), p.look.contains(&words::FEMALE));
        m == f || f == female
    }

    fn code(&self, hash: u32, raw: &str) -> String {
        if self.show_codes && !raw.is_empty() {
            format!("ID {hash:08X}  {raw}")
        } else {
            format!("ID {hash:08X}")
        }
    }

    // --- Pages -------------------------------------------------------------------------------

    fn branch_page(&self, id: u32, name: &str) -> Page {
        let rows = branch(id)
            .unwrap_or_default()
            .iter()
            .map(|&(go, label, what)| {
                let row = match go {
                    Go::TogglePreview => Row::toggle(label, self.preview_on),
                    Go::ToggleShop => Row::toggle(label, self.shop_on),
                    Go::ToggleCamera => Row::toggle(label, self.camera_on),
                    Go::ToggleMine => Row::toggle(label, self.mine_only),
                    Go::ToggleReplace => Row::toggle(label, self.replace),
                    Go::CyclePresetMode => Row::action(label).detail(self.preset_mode.label()),
                    Go::ToggleKeepLowerDetails => Row::toggle(label, self.details.keep_lower_details),
                    Go::ToggleNoTightsCull => Row::toggle(label, self.details.no_tights_cull),
                    Go::ToggleNativeWardrobe => {
                        let row = Row::toggle(label, self.sliders.native_wardrobe);
                        if wardrobe_native::is_installed() && wardrobe_native::is_chained() {
                            row.detail("Active (chained)")
                        } else if wardrobe_native::external_wardrobe_detected()
                            && !wardrobe_native::is_installed()
                        {
                            row.detail("External mod")
                        } else {
                            row
                        }
                    }
                    Go::CycleCbbeCompat => Row::action(label)
                        .detail(self.sliders.cbbe_compat.label(sliders::external_body_mod_detected())),
                    Go::ToggleKeepAnchor => {
                        let row = Row::toggle(label, self.sliders.keep_anchor_accessory);
                        if self.bbc_safe_anchor_mode() && self.sliders.keep_anchor_accessory {
                            row.detail("bbc-mods safe")
                        } else {
                            row
                        }
                    }
                    Go::TogglePersistBodyHair => {
                        let row = Row::toggle(label, self.sliders.persist_body_hair);
                        let total = self.body_hair.count(LEAD_MAN.hash()) + self.body_hair.count(LEAD_WOMAN.hash());
                        if total > 0 && self.sliders.persist_body_hair {
                            row.detail(format!("{total} saved"))
                        } else {
                            row
                        }
                    }
                    Go::ToggleYieldScaleInIntimacy => Row::toggle(label, self.sliders.yield_scale_in_intimacy),
                    Go::Target | Go::Back | Go::OwnSet | Go::Me | Go::Random | Go::Rescan | Go::ShaveBodyHair | Go::ClearBodyShapeMorphs => Row::action(label),
                    Go::ClearBodyHair => {
                        let n = self.body_hair.count(self.fav_model);
                        Row::action(label).detail(if n == 0 { String::from("none") } else { format!("{n} saved") })
                    }
                    Go::MovedFromBody => {
                        let n = self.moved_from_body_count();
                        Row::submenu(label).detail(if n == 0 {
                            String::from("none")
                        } else if n == 1 {
                            String::from("1 kind")
                        } else {
                            format!("{n} kinds")
                        })
                    }
                    Go::Sets => Row::submenu(label).detail(format!("{}", self.sets.len())),
                    Go::HeightScale => {
                        let slot = self.offline_slot.or_else(|| self.target.lead_slot()).unwrap_or(self.last_lead_slot.min(1));
                        Row::submenu(label).detail(height::format_scale(self.sliders.leads[slot].height()))
                    }
                    Go::HeadScale => {
                        let slot = self.offline_slot.or_else(|| self.target.lead_slot()).unwrap_or(self.last_lead_slot.min(1));
                        Row::submenu(label).detail(height::format_head_scale(self.sliders.leads[slot].head_scale()))
                    }
                    Go::FaceSculpt => {
                        let slot = self.offline_slot.or_else(|| self.target.lead_slot()).unwrap_or(self.last_lead_slot.min(1));
                        let n = self.sliders.leads[slot].face.active_count();
                        Row::submenu(label).detail(if n == 0 {
                            String::from("Vanilla")
                        } else {
                            format!("{n} active")
                        })
                    }
                    Go::BreastJiggle => {
                        let slot = self.offline_slot.or_else(|| self.target.lead_slot()).unwrap_or(self.last_lead_slot.min(1));
                        Row::submenu(label).detail(height::format_jiggle_scale(self.sliders.leads[slot].breast_jiggle()))
                    }
                    Go::SceneAlign => {
                        let slot = self.offline_slot.or_else(|| self.target.lead_slot()).unwrap_or(self.last_lead_slot.min(1));
                        let manual = height::get_align_mm(slot);
                        let detail = if manual != [0, 0, 0] {
                            height::format_align_cm(manual)
                        } else if self.sliders.auto_align_intimacy {
                            String::from("Auto ON")
                        } else {
                            String::from("0 cm (Auto OFF)")
                        };
                        Row::submenu(label).detail(detail)
                    }
                    _ => Row::submenu(label),
                };
                match go {
                    Go::Me if self.other.is_some() => {
                        Row::action("Bring them back").description("Undoes a replacement: this person is who they were before.")
                    }
                    Go::Npc if self.other.is_some() => row.description("Replace this person with any person or animal in the game."),
                    _ => row.description(what),
                }
            })
            .collect();
        page(id, name, rows)
    }

    fn go(&mut self, g: &Game<'_>, menu: &mut Menu, go: Go, on: bool) -> Result<()> {
        match go {
            Go::Target => {
                self.cycle_target(g);
                let main = self.build_main_page(g);
                if let Some(p) = menu.page_mut() {
                    p.title = main.title;
                    p.set_rows(main.rows);
                }
            }
            Go::Current => match self.current_path.clone() {
                Some(at) => self.open_preset(g, menu, &at),
                None => {
                    let p = self.folder_page(g, "", 0);
                    menu.push(p);
                }
            },
            Go::Presets => {
                let p = self.folder_page(g, "", 0);
                menu.push(p);
            }
            Go::Favorites => {
                let p = self.favorites_page(g);
                menu.push(p);
            }
            Go::Npc => menu.push(self.branch_page(NPC, "NPC")),
            Go::Clothes => menu.push(self.branch_page(CLOTHES, "Clothes")),
            Go::Body => menu.push(self.branch_page(BODY_MENU, "Body editor")),
            Go::Settings => menu.push(self.branch_page(SETTINGS, "Settings")),
            Go::Test => self.test_pieces(g)?,
            Go::Custom => {
                let p = self.custom_page(g, "", 0);
                menu.push(p);
            }
            Go::Back => self.put_back(g)?,
            Go::Worn => menu.push(page(WORN, "Wearing now", self.worn_rows(g)?)),
            Go::BodyWorn => {
                self.worn_rows(g)?;
                menu.push(page(BODY_EDITOR, "This body", self.body_rows()));
            }
            Go::OwnClothes | Go::OwnBody => {
                self.find_own(g)?;
                let group = if go == Go::OwnClothes { Group::OwnClothes } else { Group::OwnBody };
                let name = if go == Go::OwnClothes { "Clothes" } else { "Parts" };
                menu.push(self.tree_page(g, group, "", 0, name));
            }
            Go::Components => menu.push(self.tree_page(g, Group::Components, "", 0, "Clothing")),
            Go::Props => menu.push(self.tree_page(g, Group::Props, "", 0, "Accessories")),
            Go::Sets => menu.push(page(SETS, "Outfits", self.set_rows(g, "")).with_search()),
            Go::OwnSet => {
                self.npc_set += 1;
                self.wear_own_set(g)?;
            }
            Go::All => {
                (self.kind, self.group) = (None, Group::All);
                menu.push(page(LIST, "Everything", self.list_rows(g, "")).with_search());
            }
            Go::Ids => {
                let rows = alloc::vec![
                    Row::action("Type an ID...").description("Closes the menu and asks for an ID (8 letters and digits), an ID and a style, or a name from the game's files."),
                    Row::submenu("Browse all IDs").detail(format!("{}", self.pieces.len())).description("Every piece of clothing and every body part, sorted by ID."),
                ];
                menu.push(page(IDS, "By ID", rows));
            }
            Go::BodyAll => menu.push(self.tree_page(g, Group::Body, "", 0, "Body parts")),
            Go::BodyShape => menu.push(self.tree_page(g, Group::BodyShape, BODY_SHAPE, 0, BODY_SHAPE)),
            Go::BodySliders => menu.push(self.body_sliders_page(g)),
            Go::HeightScale => menu.push(self.height_edit_page(g)),
            Go::HeadScale => menu.push(self.head_scale_edit_page(g)),
            Go::FaceSculpt => menu.push(self.face_sculpt_page(g)),
            Go::BreastJiggle => menu.push(self.jiggle_edit_page(g)),
            Go::SceneAlign => menu.push(self.align_edit_page(g)),
            Go::ClearBodyShapeMorphs => {
                self.clear_body_shape_morphs(g);
            }
            Go::ShaveBodyHair => {
                self.shave_body_and_genital_hair(g);
                if let Some(p) = menu.page_mut() {
                    p.set_rows(self.branch_page(BODY_MENU, "Body editor").rows);
                }
            }
            Go::ClearBodyHair => {
                self.clear_saved_body_hair(g);
                if let Some(p) = menu.page_mut() {
                    p.set_rows(self.branch_page(BODY_MENU, "Body editor").rows);
                }
            }
            Go::MovedFromBody => {
                let p = self.moved_from_body_page();
                menu.push(p);
            }
            Go::Random => {
                self.list_npcs(g);
                let all = (0..self.npcs.len()).collect();
                self.become_random(g, all)?;
            }
            Go::People | Go::Animals | Go::Others => {
                self.npc_group = match go {
                    Go::People => 0,
                    Go::Animals => 1,
                    _ => 2,
                };
                self.list_npcs(g);
                let mut count: BTreeMap<&'static str, usize> = BTreeMap::new();
                for n in self.npcs.iter().filter(|n| n.2 == self.npc_group) {
                    *count.entry(n.3).or_default() += 1;
                }
                self.npc_sections = count.keys().copied().collect();
                let random = Row::action("Random").description("Become a random one from all the sections below.");
                let rows = core::iter::once(random)
                    .chain(count.iter().map(|(k, n)| Row::submenu(*k).detail(format!("{n}")).description(about::npcs(k))))
                    .collect();
                menu.push(page(NPC_SECTIONS, "NPC", rows));
            }
            Go::Me if self.offline_slot.is_some() => {
                if let Some(slot) = self.offline_slot {
                    self.set_lead_redirect(g, slot, None);
                    let who_name = if slot == 0 { "Jason" } else { "Lucia" };
                    say(g, &format!("Cleared custom model redirect for {who_name}"));
                }
            }
            Go::Me if self.other.is_some() => self.bring_back(g)?,
            Go::Me => {
                self.npc_job += 1;
                self.npc_swapping = false;
                self.leave_previews(g);
                let had_redirect = self.clear_lead_redirects(g);
                self.redirects_suppressed = true;
                self.pin_swapped_from = None;
                if g.player_model_changed() {
                    g.restore_player_model()?;
                    self.release_npc();
                    say(g, "You are yourself again");
                } else if had_redirect {
                    self.release_npc();
                    say(g, "Character redirect cleared — switch character or reload save to restore original look");
                } else {
                    g.restore_player_model()?;
                    self.release_npc();
                    say(g, "You are yourself again");
                }
            }
            Go::Rescan => {
                let slot = self.scan.clone();
                menu.close();
                if slot.borrow().is_some() {
                    // Stopping needs no go-ahead.
                    sets::toggle(&slot, &self.window, g)?;
                } else {
                    let window = self.window.clone();
                    window::confirm(g, &self.window, "Rescan", RESCAN_TEXT, move |g, yes| {
                        if yes { sets::toggle(&slot, &window, g) } else { Ok(()) }
                    })?;
                }
            }
            Go::TogglePreview => self.preview_on = on,
            Go::ToggleShop => self.shop_on = on,
            Go::ToggleCamera => {
                self.camera_on = on;
                self.rest_camera(g);
            }
            Go::ToggleMine => self.mine_only = on,
            Go::ToggleReplace => self.replace = on,
            Go::CyclePresetMode => {
                self.cycle_preset_mode(g);
                if let Some(p) = menu.page_mut() {
                    p.set_rows(self.branch_page(SETTINGS, "Settings").rows);
                }
            }
            Go::ToggleKeepLowerDetails => self.set_keep_lower_details(g, on),
            Go::ToggleNoTightsCull => self.set_no_tights_cull(g, on),
            Go::ToggleNativeWardrobe => {
                self.sliders.native_wardrobe = on;
                wardrobe_native::set_enabled(on);
                self.write_sliders(g);
                if on {
                    self.sync_native_wardrobe(g);
                }
                if let Some(p) = menu.page_mut() {
                    p.set_rows(self.branch_page(SETTINGS, "Settings").rows);
                }
            }
            Go::CycleCbbeCompat => {
                self.sliders.cbbe_compat = self.sliders.cbbe_compat.next();
                self.sliders.sync_atomics();
                self.write_sliders(g);
                if let Some(p) = menu.page_mut() {
                    p.set_rows(self.branch_page(SETTINGS, "Settings").rows);
                }
            }
            Go::ToggleKeepAnchor => {
                self.sliders.keep_anchor_accessory = on;
                self.write_sliders(g);
                if let Some(p) = menu.page_mut() {
                    p.set_rows(self.branch_page(SETTINGS, "Settings").rows);
                }
            }
            Go::TogglePersistBodyHair => {
                self.sliders.persist_body_hair = on;
                self.sync_shave_block();
                self.write_sliders(g);
                if let Some(p) = menu.page_mut() {
                    p.set_rows(self.branch_page(SETTINGS, "Settings").rows);
                }
            }
            Go::ToggleYieldScaleInIntimacy => {
                self.sliders.yield_scale_in_intimacy = on;
                self.sliders.sync_atomics();
                if !on {
                    for sl in 0..2 {
                        self.height_lock_guards[sl].reset();
                        height::set_slot_yielding(sl, false);
                    }
                }
                self.write_sliders(g);
                self.sync_native_wardrobe(g);
                if let Some(p) = menu.page_mut() {
                    p.set_rows(self.branch_page(SETTINGS, "Settings").rows);
                }
            }
        }
        Ok(())
    }

    // --- NPCs --------------------------------------------------------------------------------

    /// Every NPC model, once: those with a known name, then the rest by how many sets they have.
    fn list_npcs(&mut self, g: &Game<'_>) {
        if !self.npcs.is_empty() {
            return;
        }
        let names: BTreeMap<u64, usize> = npcs::NPCS.iter().enumerate().map(|(i, n)| (n.0, i)).collect();
        for m in g.ped_models() {
            let entry = match names.get(&m.hash()) {
                Some(&i) => {
                    let (_, name, group, section, label) = npcs::NPCS[i];
                    (m, format!("{label}|{name}"), group, section)
                }
                None => (m, format!("Model {:016X}|", m.hash()), 2, "Unnamed: other"),
            };
            self.npcs.push(entry);
        }
        self.npcs.sort_by(|a, b| (a.3, &a.1).cmp(&(b.3, &b.1)));
    }

    fn npc_rows(&mut self, query: &str) -> Vec<Row> {
        self.npcs_shown = (0..self.npcs.len())
            .filter(|&i| {
                let n = &self.npcs[i];
                n.2 == self.npc_group && n.3 == self.npc_section && matches(&n.1.to_lowercase(), query)
            })
            .collect();
        let random = Row::action("Random").description("Become a random one from this list. With a search: from what it found.");
        (!self.npcs_shown.is_empty())
            .then_some(random)
            .into_iter()
            .chain(self.npcs_shown.iter().map(|&i| {
                let (m, text, ..) = &self.npcs[i];
                let (label, name) = text.split_once('|').unwrap_or((text.as_str(), ""));
                Row::action(label).description(format!("Become this character. Game name: {}  ID {:016X}", if name.is_empty() { "unknown" } else { name }, m.hash()))
            }))
            .collect()
    }

    fn leave_previews(&mut self, g: &Game<'_>) {
        if self.shop.take().is_some() {
            self.screen.hide(g);
            self.rest_camera(g);
        }
        self.forget_next(g);
        self.preview = None;
    }

    fn release_npc(&mut self) {
        if let Some(w) = self.npc_hold.take() {
            sets::stop(w);
        }
    }

    /// Turns the player into one of these NPCs, not the one they are now.
    fn become_random(&mut self, g: &Game<'_>, from: Vec<usize>) -> Result<()> {
        let now = self.subject(g)?.model()?;
        let from: Vec<Model> = from.into_iter().map(|i| self.npcs[i].0).filter(|m| m.hash() != now.hash()).collect();
        if from.is_empty() {
            say(g, "There is nobody else to choose");
            return Ok(());
        }
        // SplitMix64, stirred with the time of the press.
        self.random = self.random.wrapping_add(0x9E37_79B9_7F4A_7C15) ^ g.now_ms();
        let mut x = self.random;
        x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        x ^= x >> 31;
        self.become_npc(g, from[(x % from.len() as u64) as usize], None)
    }

    /// Turns the player (or targeted protagonist) into `model`, then wears `then`, or the model's own clothes.
    fn become_npc(&mut self, g: &Game<'_>, model: Model, then: Option<Preset>) -> Result<()> {
        if let Some(slot) = self.offline_slot {
            self.redirects_suppressed = false;
            self.set_lead_redirect(g, slot, Some(model));
            let who_name = if slot == 0 { "Jason" } else { "Lucia" };
            if let Some(p) = then {
                self.stage_preset_for_offline(g, slot, p);
            } else {
                say(g, &format!("Staged model for {who_name} (applies on spawn/switch)"));
            }
            return Ok(());
        }
        if self.other.is_some() {
            return self.become_other(g, model, then.map_or(Vec::new(), |p| p.items));
        }
        if g.player()?.vehicle()?.is_some() {
            say(g, "Get out of the vehicle first");
            return Ok(());
        }
        // Install an archetype redirect for the active protagonist so future save loads,
        // character switches, showers, and respawns natively spawn this protagonist with
        // `model`'s mesh while keeping full protagonist identity (switch wheel, trunk, garages, weapons).
        if model != LEAD_MAN && model != LEAD_WOMAN {
            self.redirects_suppressed = false;
            if let Ok(cur_model) = g.player().and_then(|p| p.model()) {
                if let Some(slot) = self.active_lead_slot(cur_model) {
                    self.set_lead_redirect(g, slot, Some(model));
                }
            }
        }
        self.leave_previews(g);
        say(g, "Loading the NPC...");
        let this = self.this.clone();
        let until = g.now_ms() + NPC_LOAD_MS;
        let mut then = Some(then);
        self.npc_job += 1;
        self.npc_swapping = true;
        let id = self.npc_job;
        g.every(150, move |g| {
            if this.upgrade().is_none_or(|w| w.try_borrow().is_ok_and(|w| w.npc_job != id)) {
                return Ok(Flow::Stop);
            }
            match g.set_player_model(model) {
                Ok(()) => {}
                Err(Error::ModelStreaming) if g.now_ms() < until => return Ok(Flow::Continue),
                Err(e) => {
                    if let Some(this) = this.upgrade() {
                        if let Ok(mut w) = this.try_borrow_mut() {
                            if w.npc_job == id {
                                w.npc_swapping = false;
                            }
                        }
                    }
                    say(g, &format!("Can't become this NPC: {e}"));
                    return Ok(Flow::Stop);
                }
            }
            let (this, then) = (this.clone(), then.take().flatten());
            let mut then = Some(then);
            g.after(500, move |g| {
                let Some(this) = this.upgrade() else { return Ok(()) };
                let Ok(mut w) = this.try_borrow_mut() else { return Ok(()) };
                if w.npc_job != id {
                    return Ok(());
                }
                w.npc_swapping = false;
                w.npc_arrived(g, then.take().flatten())
            });
            Ok(Flow::Stop)
        });
        Ok(())
    }

    /// The player is an NPC now, whoever the menu is open for.
    fn npc_arrived(&mut self, g: &Game<'_>, then: Option<Preset>) -> Result<()> {
        let other = self.other.take();
        let r = self.arrived(g, then);
        self.other = other;
        r
    }

    fn arrived(&mut self, g: &Game<'_>, then: Option<Preset>) -> Result<()> {
        (self.last, self.npc_set) = (None, 0);
        let (who, now) = self.current(g)?;
        if let Some(p) = then.filter(|p| !p.items.is_empty() || !p.body_hair.is_empty()) {
            let _ = self.load(g);
            let target = body_hair::apply_to_items(&p.items, &p.body_hair, |h| self.piece_kind_of(h), &[])
                .unwrap_or_else(|| p.items.clone());
            if p.model != 0 {
                self.sync_body_hair_from_preset(g, p.model, &p);
            }
            self.change_from_restore(g, who, &now, target, format!("Wearing preset: {}", p.name), Some(p.path));
            return Ok(());
        }
        // NPCs made by VIper come without clothes.
        if now.is_empty() {
            self.wear_own_set(g)?;
        }
        say(g, "You are this NPC now");
        Ok(())
    }

    /// Wears a whole set of the current model.
    fn wear_own_set(&mut self, g: &Game<'_>) -> Result<()> {
        let me = self.subject(g)?;
        let (model, who) = (me.model()?, me.entity().handle()?);
        let list = sets::sets_of(model);
        if list.is_empty() {
            say(g, "This model has no clothing sets");
            return Ok(());
        }
        self.leave_previews(g);
        let (_, old) = self.current(g)?;
        if !old.is_empty() {
            self.remember(who, &old);
        }
        let i = self.npc_set % list.len();
        let source = sets::Source { model, set: list[i] };
        let Some(word) = sets::start(source) else {
            say(g, "The game refused this set");
            return Ok(());
        };
        let before = if self.other.is_some() {
            self.other_sets.push(word);
            (self.other_sets.len() > OTHER_SETS).then(|| self.other_sets.remove(0))
        } else {
            self.npc_hold.replace(word)
        };
        let n = list.len();
        let this = self.this.clone();
        g.when(SET_LOAD_MS, move |_| sets::ready(word), move |g, ok| {
            if ok && sets::dress(who, source) {
                say(g, &format!("Outfit {} of {n}", i + 1));
            } else {
                say(g, "This outfit didn't load");
            }
            if let Some(w) = this.upgrade() {
                if let Ok(mut w) = w.try_borrow_mut() {
                    w.last = None;
                }
            }
            // The old set may still be in use while the character changes.
            if let Some(old) = before {
                g.after(SETTLE_MS, move |_| {
                    sets::stop(old);
                    Ok(())
                });
            }
            Ok(())
        });
        Ok(())
    }

    /// The kinds of parts the current body has, and whether it is a woman's.
    fn find_own(&mut self, g: &Game<'_>) -> Result<()> {
        let items = self.target_items(g)?;
        self.own = items.iter().filter_map(|i| self.by_hash.get(&i.hash)).map(|&k| self.pieces[k].kind_hash).collect();
        let m = self.target_model(g);
        self.female = catalog::is_female(sets::archetype_of(m)).or_else(|| match self.offline_slot {
            Some(0) => Some(false),
            Some(1) => Some(true),
            _ => None,
        });
        Ok(())
    }

    /// The sections right under `place`.
    fn tree_page(&mut self, g: &Game<'_>, group: Group, place: &str, level: usize, name: &str) -> Page {
        self.group = group;
        let me = self.me(g);
        let mut count: BTreeMap<(bool, &'static str), (usize, bool)> = BTreeMap::new();
        let (mut all, mut own) = (0, 0);
        for p in self.pieces.iter().filter(|p| under(p.kind, place) && self.fits(p, me)) {
            all += 1;
            let rest = if place.is_empty() { p.kind } else { p.kind[place.len()..].trim_start_matches(SEP) };
            if rest.is_empty() {
                own += 1;
                continue;
            }
            let (step, deeper) = rest.split_once(SEP).map_or((rest, false), |x| (x.0, true));
            let c = count.entry((LAST.contains(&step), step)).or_default();
            c.0 += 1;
            c.1 |= deeper;
        }
        let mut rows = Vec::new();
        let mut to = Vec::new();
        if all > 0 && count.len() + usize::from(own > 0) > 1 {
            rows.push(Row::submenu("All").detail(format!("{all}")).description("Everything in this section in one list. Type to search by name, color or ID."));
            to.push(Branching::List(place.to_string(), false));
        }
        for ((_, step), (n, deeper)) in count {
            let next = if place.is_empty() { step.to_string() } else { format!("{place}{SEP}{step}") };
            rows.push(Row::submenu(step).detail(format!("{n}")).description(about::section(&next)));
            to.push(if deeper { Branching::Section(next) } else { Branching::List(next, false) });
        }
        if own > 0 {
            rows.push(Row::submenu("No type").detail(format!("{own}")).description("Pieces of this kind whose type the game doesn't say."));
            to.push(Branching::List(place.to_string(), true));
        }
        if rows.is_empty() {
            rows.push(Row::action("Nothing here").description("No piece matches. Settings may hide some."));
        }
        self.tree.truncate(level);
        self.tree.push(Node { group, rows: to });
        page(TREE + level as u32, name, rows)
    }

    fn tree_event(&mut self, g: &Game<'_>, menu: &mut Menu, level: usize, row: usize) {
        let Some(node) = self.tree.get(level) else { return };
        let group = node.group;
        match node.rows.get(row) {
            Some(Branching::Section(place)) => {
                let place = place.clone();
                let p = self.tree_page(g, group, &place, level + 1, leaf(&place));
                menu.push(p);
            }
            Some(Branching::List(place, exact)) => {
                (self.group, self.exact) = (group, *exact);
                let name = if place.is_empty() { "All".to_string() } else { leaf(place).to_string() };
                let place = place.clone();
                self.kind = Some(place.clone());
                let rows = self.list_rows(g, "");
                if self.use_shop_screen() && self.preview_on && !self.shown.is_empty() {
                    let list: Vec<Choice> = self.shown.iter().map(|&i| Choice::Piece(i, 0)).collect();
                    if let Err(e) = self.open_shop(g, menu, list, None, &place, Vec::new()) {
                        say(g, &format!("Can't do this: {e}"));
                    }
                } else {
                    menu.push(page(LIST, name, rows).with_search());
                }
            }
            None => {}
        }
    }

    fn list_rows(&mut self, g: &Game<'_>, query: &str) -> Vec<Row> {
        let me = self.me(g);
        let on: BTreeSet<u32> = self.current(g).map(|(_, items)| items.iter().map(|i| i.hash).collect()).unwrap_or_default();
        self.shown = (0..self.pieces.len())
            .filter(|&i| {
                let p = &self.pieces[i];
                self.kind.as_ref().is_none_or(|k| if self.exact { k == p.kind } else { under(p.kind, k) })
                    && self.fits(p, me) && matches(&p.haystack, query)
            })
            .collect();
        if self.group == Group::Ids {
            let pieces = &self.pieces;
            self.shown.sort_by_key(|&i| pieces[i].hash);
        }
        self.shown
            .iter()
            .map(|&i| {
                let p = &self.pieces[i];
                let n = p.variants.len();
                let fav = self.favorites.is_favorite(self.fav_model, p.hash);
                let base_label = if self.group == Group::Ids { format!("{:08X}  {}", p.hash, p.label) } else { p.label.clone() };
                let label = if fav { format!("* {base_label}") } else { base_label };
                let row = if n > 1 && self.group != Group::Favorites { Row::submenu(label) } else { Row::action(label) };
                let row = if p.body && !under(p.kind, BODY_SHAPE) {
                    row.description("Part of the body: taking it off removes part of the character.")
                } else {
                    row
                };
                let mut detail = if self.group == Group::Favorites {
                    leaf(p.kind).to_string()
                } else if n > 1 {
                    format!("{} {n} styles", p.who.text())
                } else {
                    p.who.text().to_string()
                };
                if on.contains(&p.hash) {
                    detail = format!("on now {detail}");
                }
                let code = self.code(p.hash, &p.raw);
                let row = row.detail(detail.trim());
                if row.description.is_empty() { row.description(code) } else { row }
            })
            .collect()
    }

    fn style_name(&self, g: &Game<'_>, p: &Piece, i: usize) -> String {
        let v = p.variants[i];
        g.text(v)
            .filter(|s| drawable(s))
            .or_else(|| self.variant_names.get(&v).map(|s| capital(&s.replace('_', " "))))
            .unwrap_or_else(|| format!("Style {}", i + 1))
    }

    fn styles_page(&self, g: &Game<'_>) -> Page {
        let p = &self.pieces[self.styles_of];
        let mut rows: Vec<Row> = (0..p.variants.len())
            .map(|i| {
                let row = Row::action(self.style_name(g, p, i)).description(format!("ID {:08X} {:08X}", p.hash, p.variants[i]));
                if i == 0 {
                    row.detail("default")
                } else {
                    row
                }
            })
            .collect();
        let fav = self.favorites.is_favorite(self.fav_model, p.hash);
        rows.push(
            Row::action(if fav { "Remove from Favorites" } else { "Add to Favorites" })
                .description("Star or unstar this part for the current character."),
        );
        page(STYLES, p.label.clone(), rows)
    }

    fn set_rows(&mut self, g: &Game<'_>, query: &str) -> Vec<Row> {
        let me = self.me(g);
        self.sets_shown = (0..self.sets.len())
            .filter(|&i| matches(&self.sets[i].haystack, query) && self.mine(self.sets[i].who, me))
            .collect();
        self.sets_shown
            .iter()
            .map(|&i| {
                let s = &self.sets[i];
                Row::action(s.label.clone())
                    .detail(format!("{} pieces", s.items.len()))
                    .description(self.code(s.hash, &s.raw))
            })
            .collect()
    }

    fn worn_rows(&mut self, g: &Game<'_>) -> Result<Vec<Row>> {
        let mut worn = self.target_items(g)?;
        if worn.iter().any(|i| !self.by_hash.contains_key(&i.hash)) {
            self.refresh(g, true);
        }
        for i in &worn {
            match self.by_hash.get(&i.hash).map(|&k| &self.pieces[k]) {
                Some(p) => viper::log!("worn: {:08X} kind {:08X} body={} {} {}", i.hash, p.kind_hash, p.body, p.kind, p.label),
                None => viper::log!("worn: {:08X} is not in the game's list", i.hash),
            }
        }
        // Clothes here; hair, skin, body parts and anything unknown go to the body editor.
        let by_hash = &self.by_hash;
        let pieces = &self.pieces;
        let is_clothes = |i: &Item| by_hash.get(&i.hash).is_some_and(|&k| !pieces[k].body);
        self.body_items = worn.iter().copied().filter(|i| !is_clothes(i)).collect();
        worn.retain(is_clothes);
        self.worn = worn;
        let mut rows: Vec<Row> = self
            .worn
            .iter()
            .map(|i| {
                let p = &self.pieces[self.by_hash[&i.hash]];
                Row::action(p.label.clone())
                    .detail(leaf(p.kind))
                    .description(format!("Take it off. ID {:08X} {:08X}", i.hash, i.variant))
            })
            .collect();
        rows.push(
            Row::submenu("Body editor")
                .detail(format!("{} parts", self.body_items.len()))
                .description("Opens the body editor, the same one as in the main menu: hair, skin, shape and the rest."),
        );
        let moved_n = self.moved_from_body_count();
        if moved_n > 0 {
            rows.push(
                Row::submenu("Revert moved-from-body pieces")
                    .detail(if moved_n == 1 { String::from("1 kind") } else { format!("{moved_n} kinds") })
                    .description("Restore pieces previously moved from Body to Clothes (custom_names.txt) back to their original Body categories."),
            );
        }
        Ok(rows)
    }

    fn body_label(&self, i: &Item) -> String {
        match self.by_hash.get(&i.hash) {
            Some(&k) => self.pieces[k].label.clone(),
            None => format!("Unknown {:08X}", i.hash),
        }
    }

    fn body_rows(&self) -> Vec<Row> {
        self.body_items
            .iter()
            .map(|i| {
                let kind = self.by_hash.get(&i.hash).map_or("not in the list", |&k| leaf(self.pieces[k].kind));
                let fav = self.favorites.is_favorite(self.fav_model, i.hash);
                let label = self.body_label(i);
                let label = if fav { format!("* {label}") } else { label };
                Row::submenu(label)
                    .detail(kind)
                    .description(format!("ID {:08X} {:08X}", i.hash, i.variant))
            })
            .collect()
    }

    /// Pieces of the same kind as the open one, and where it is among them.
    fn same_kind(&self, item: &Item) -> (Vec<Choice>, usize) {
        let Some(&k) = self.by_hash.get(&item.hash) else { return (Vec::new(), 0) };
        let kind = self.pieces[k].kind_hash;
        let list: Vec<usize> = (0..self.pieces.len()).filter(|&j| self.pieces[j].kind_hash == kind).collect();
        let at = list.iter().position(|&j| j == k).unwrap_or(0);
        (list.into_iter().map(|j| Choice::Piece(j, 0)).collect(), at)
    }

    fn body_piece_page(&self) -> Option<Page> {
        let i = self.body_items.get(self.body_open)?;
        let known = self.by_hash.get(&i.hash).map(|&k| &self.pieces[k]);
        let is_shape = known.is_some_and(|p| is_body_shape_kind(p.kind_hash));
        let is_hair = known.is_some_and(|p| body_hair::is_body_hair_kind(p.kind_hash));
        let fav = self.favorites.is_favorite(self.fav_model, i.hash);
        let others = self.same_kind(i).0.len();
        let styles = known.map_or(0, |p| p.variants.len());
        let mut rows = alloc::vec![
            Row::action("Show me where it is").description("Hides this part for a moment, so you see which one it is."),
            Row::action("Swap for another").detail(format!("{others} of this kind")).description("Goes through all parts of the same kind one by one. Undone unless you keep one."),
            Row::action("Change its style").detail(format!("{styles} styles")).description("Goes through the colors and variants of this same part."),
            Row::action("Hide it").description("Takes this part off for good. It can leave a hole in the body. Put everything back undoes it."),
            Row::action(if fav { "Remove from Favorites" } else { "Add to Favorites" })
                .description("Star or unstar this body part or morph for the current character."),
        ];
        if !is_shape {
            rows.push(Row::action("Set custom name...").description("Your own name for this kind of part, used in all lists. Leave it empty to get the usual name back."));
            if !is_hair {
                rows.push(Row::action("This is clothes").description("If this is really clothing: moves every piece of this kind from the body to the clothes."));
            }
        }
        Some(page(BODY_PIECE, self.body_label(i), rows))
    }

    /// Takes the piece off for a moment.
    fn flash(&mut self, g: &Game<'_>, item: Item) -> Result<()> {
        let (who, base) = self.current(g)?;
        self.remember(who, &base);
        self.next_id += 1;
        let id = self.next_id;
        let items = base.iter().copied().filter(|i| i.hash != item.hash).collect();
        self.preview = Some(Preview { who, base, list: Vec::new(), pos: 0, id });
        if let Err(e) = self.dress(g, Job { who, items, what: "Hidden for a moment".into(), preset: None, silent: false }) {
            self.preview = None;
            return Err(e);
        }
        let this = self.this.clone();
        g.after(FLASH_MS, move |g| {
            let Some(this) = this.upgrade() else { return Ok(()) };
            let Ok(mut w) = this.try_borrow_mut() else { return Ok(()) };
            if w.preview.as_ref().is_some_and(|p| p.id == id) {
                w.end_preview(g, "Shown again");
            }
            Ok(())
        });
        Ok(())
    }

    /// Asks the player what a kind of body part is.
    fn ask_kind_name(&mut self, g: &Game<'_>, kind: u32) -> Result<()> {
        let old = self.labels.get(&kind).map(|l| l.0.clone()).unwrap_or_default();
        let this = self.this.clone();
        g.ask_text("Custom name", &old, move |g, answer| {
            let (Some(text), Some(this)) = (answer, this.upgrade()) else { return Ok(()) };
            let mut w = this.borrow_mut();
            let name = clean_name(&text);
            w.labels.entry(kind).or_default().0 = name.clone();
            w.write_labels(g)?;
            w.refresh(g, true);
            say(g, if name.is_empty() { "Custom name removed".into() } else { format!("Custom name: {name}") }.as_str());
            Ok(())
        })
    }

    fn body_event(&mut self, g: &Game<'_>, menu: &mut Menu, row: usize) -> Result<()> {
        let Some(&item) = self.body_items.get(self.body_open) else { return Err(Error::NotFound) };
        let known = self.by_hash.get(&item.hash).copied();
        match (row, known) {
            (0, _) => self.flash(g, item)?,
            (3, _) => {
                if let Some(slot) = self.offline_slot {
                    self.stage_remove_for_offline(g, slot, item.hash, &self.body_label(&item));
                    self.body_items.remove(self.body_open);
                    menu.input(Input::Back);
                    let rows = self.body_rows();
                    if let Some(p) = menu.page_mut() {
                        p.set_rows(rows);
                    }
                    return Ok(());
                }
                let what = format!("Hidden: {}", self.body_label(&item));
                let (who, now) = self.current(g)?;
                let items = now.iter().copied().filter(|i| i.hash != item.hash).collect();
                if self.change(g, who, &now, items, what) {
                    self.body_items.remove(self.body_open);
                    menu.input(Input::Back);
                    let rows = self.body_rows();
                    if let Some(p) = menu.page_mut() {
                        p.set_rows(rows);
                    }
                }
            }
            (4, _) => {
                self.toggle_favorite(g, item.hash, item.variant);
                if let Some(updated) = self.body_piece_page() {
                    if let Some(p) = menu.page_mut() {
                        p.set_rows(updated.rows);
                    }
                }
            }
            (_, None) => say(g, "The game's list doesn't have this piece"),
            (1 | 2, Some(k)) => {
                let (list, pos) = if row == 1 {
                    self.same_kind(&item)
                } else {
                    let n = self.pieces[k].variants.len();
                    let at = self.pieces[k].variants.iter().position(|v| *v == item.variant).unwrap_or(0);
                    ((0..n).map(|v| Choice::Piece(k, v)).collect(), at)
                };
                if list.len() < 2 {
                    say(g, "There is nothing else to choose");
                    return Ok(());
                }
                let next = (pos + 1) % list.len();
                let on = core::mem::replace(&mut self.preview_on, true);
                let r = self.choose(g, menu, list, next);
                self.preview_on = on;
                r?;
            }
            (5, Some(k)) => {
                let kind = self.pieces[k].kind_hash;
                if is_body_shape_kind(kind) {
                    return Ok(());
                }
                menu.close();
                self.ask_kind_name(g, kind)?;
            }
            (_, Some(k)) => {
                let kind = self.pieces[k].kind_hash;
                if is_body_shape_kind(kind) || body_hair::is_body_hair_kind(kind) {
                    return Ok(());
                }
                self.labels.entry(kind).or_default().1 = true;
                self.write_labels(g)?;
                // Indices in the open pages are out of date after this.
                menu.close();
                self.refresh(g, true);
                say(g, "Moved to the clothes");
            }
        }
        Ok(())
    }

    // --- Dressing ----------------------------------------------------------------------------

    /// Who the player is now and what they wear, counting changes on their way and leaving out a
    /// preview.
    fn current(&self, g: &Game<'_>) -> Result<(ScriptHandle, Vec<Item>)> {
        let me = self.subject(g)?;
        let who = me.entity().handle()?;
        if let Some(p) = self.preview.as_ref().filter(|p| p.who == who) {
            return Ok((who, p.base.clone()));
        }
        if let Some(j) = self.busy.as_ref().filter(|j| j.who == who) {
            return Ok((who, j.items.clone()));
        }
        if let Some((j, _)) = self.last.as_ref().filter(|(j, until)| j.who == who && g.now_ms() < *until) {
            return Ok((who, j.items.clone()));
        }
        let o = Outfit::of(g, &me)?;
        let items = o.items(g);
        o.release(g);
        Ok((who, items))
    }

    /// Takes out naked body parts unless the player is surely a grown person: never on children or
    /// on models the mod can't judge.
    fn decent(&self, g: &Game<'_>, who: ScriptHandle, items: &mut Vec<Item>) {
        let model = g.ped_from_handle(who).and_then(|p| p.model().ok());
        self.decent_for(model.unwrap_or(Model::from_hash(0)), items);
    }

    fn decent_for(&self, model: Model, items: &mut Vec<Item>) {
        let naked = |i: &Item| {
            self.by_hash.get(&i.hash).is_some_and(|&k| NAKED.contains(&self.pieces[k].kind_hash))
        };
        if items.iter().any(naked) && !catalog::is_adult(sets::archetype_of(model)) {
            items.retain(|i| !naked(i));
        }
    }

    /// Sends a change of clothes. One that is still loading is dropped: the newest wins.
    fn dress(&mut self, g: &Game<'_>, mut job: Job) -> Result<()> {
        self.decent(g, job.who, &mut job.items);
        self.job += 1;
        self.busy = None;
        let id = self.job;
        let wait = self.hold_sets(g.now_ms(), &job.items);
        let hashes: Vec<u32> =
            job.items.iter().filter(|i| self.source_of(i.hash).is_some()).map(|i| i.hash).collect();
        if wait.is_empty() && (hashes.is_empty() || catalog::lists(&hashes)) {
            return self.put_on(g, job);
        }
        viper::log!("appearance: waiting for {} sets for {}", wait.len(), job.what);
        self.busy = Some(job.clone());
        let this = self.this.clone();
        let all_in = move |_: &Game<'_>| wait.iter().all(|w| sets::ready(*w)) && catalog::lists(&hashes);
        g.when(SET_LOAD_MS, all_in, move |g, loaded| {
            let Some(this) = this.upgrade() else { return Ok(()) };
            let Ok(mut w) = this.try_borrow_mut() else { return Ok(()) };
            if w.job != id {
                return Ok(());
            }
            w.busy = None;
            if !loaded {
                viper::log!("appearance: not every set loaded in time");
            }
            if let Err(e) = w.put_on(g, job) {
                say(g, &format!("Can't do this: {e}"));
            }
            Ok(())
        });
        Ok(())
    }

    fn source_of(&self, hash: u32) -> Option<usize> {
        self.by_hash.get(&hash).and_then(|&k| self.pieces[k].source)
    }

    /// Asks for the sets these pieces come from. Returns the requests to wait for.
    pub(crate) fn hold_sets(&mut self, now: u64, items: &[Item]) -> Vec<u16> {
        let sources: BTreeSet<usize> = items.iter().filter_map(|i| self.source_of(i.hash)).collect();
        let mut wait = Vec::new();
        for s in sources {
            self.uses += 1;
            self.used.insert(s, self.uses);
            // A request the game let go of never loads, or reads as loaded while its pieces are
            // gone from the list: ask again. The old one goes first: asked again while it is still
            // held, the game hands back the same request, which letting go of the old one ends.
            if let Some(&old) = self.holds.get(&s) {
                let since = self.held_at.get(&s).copied().unwrap_or(0);
                let mine: Vec<u32> = items.iter().filter(|i| self.source_of(i.hash) == Some(s)).map(|i| i.hash).collect();
                if now.saturating_sub(since) >= SET_STALE_MS && !(sets::ready(old) && catalog::lists(&mine)) {
                    viper::log!("appearance: set {s} is not in after {} ms; asking again", now.saturating_sub(since));
                    sets::stop(old);
                    self.holds.remove(&s);
                    self.held_at.remove(&s);
                }
            }
            if !self.holds.contains_key(&s) {
                let Some(word) = self.cache.as_ref().and_then(|c| c.sources.get(s)).and_then(|s| sets::start(*s)) else {
                    viper::log!("appearance: the game refused set {s}");
                    continue;
                };
                self.holds.insert(s, word);
                self.held_at.insert(s, now);
            }
            // Also a request made earlier that isn't done yet.
            wait.extend(self.holds.get(&s).copied().filter(|w| !sets::ready(*w)));
        }
        wait
    }

    /// Lets go of the sets nothing needs any more.
    fn drop_sets(&mut self, worn: &[Item]) {
        let mut keep: BTreeSet<usize> = BTreeSet::new();
        let base = self.preview.iter().flat_map(|p| p.base.iter());
        let before = self.before.iter().flat_map(|b| b.1.iter());
        let next = self.near.iter();
        let soon = self.expecting.iter().flatten();
        let last = self.last.iter().flat_map(|l| l.0.items.iter());
        let now = self.busy.iter().flat_map(|j| j.items.iter());
        let others = self.others.iter().flat_map(|o| o.now.iter().chain(o.before.iter()));
        let all = self.worn_by.iter().flat_map(|w| w.1.iter());
        for i in worn.iter().chain(others).chain(all).chain(base).chain(before).chain(next).chain(soon).chain(last).chain(now) {
            keep.extend(self.source_of(i.hash));
        }
        // The sets used last stay: the player may come back to them.
        let mut spare: Vec<(u64, usize)> = self
            .holds
            .keys()
            .filter(|s| !keep.contains(s))
            .map(|&s| (self.used.get(&s).copied().unwrap_or(0), s))
            .collect();
        spare.sort_unstable_by(|a, b| b.cmp(a));
        keep.extend(spare.iter().take(SPARE_SETS).map(|s| s.1));
        self.holds.retain(|s, word| {
            let kept = keep.contains(s);
            if !kept {
                sets::stop(*word);
            }
            kept
        });
        let holds = &self.holds;
        self.held_at.retain(|s, _| holds.contains_key(s));
    }

    /// Asks early for the sets of the pieces around the previewed one.
    fn wide_hold(&mut self, now: u64) {
        let Some(p) = self.preview.as_ref() else { return };
        let n = p.list.len();
        let hash = |c: Choice| match c {
            Choice::Piece(i, v) => Some(Item { hash: self.pieces[i].hash, variant: self.pieces[i].variants[v] }),
            Choice::Set(_) => None,
        };
        let near: Vec<Item> =
            (1..=10).chain((n.saturating_sub(4))..n).filter_map(|s| hash(p.list[(p.pos + s) % n])).collect();
        self.hold_sets(now, &near);
        self.near = near;
    }

    /// Dresses the player; every set needed is loaded.
    fn put_on(&mut self, g: &Game<'_>, job: Job) -> Result<()> {
        if g.ped_from_handle(job.who).is_none() {
            return Err(Error::EntityGone);
        }
        if self.details.any_active() {
            self.details.patch_items(&job.items);
        }
        let asked = g.now_ms();
        let ready = match self.prepared.iter().position(|r| r.want == job.items) {
            Some(i) => self.prepared.remove(i),
            None => fast::prepare(g, &job.items)?,
        };
        let skipped = ready.want.len() - ready.items.len();
        if skipped > 0 {
            viper::log!("appearance: {skipped} of {} pieces refused", ready.want.len());
        }
        self.refused.retain(|r| r.0 != job.who && g.ped_from_handle(r.0).is_some());
        let refused: Vec<Item> = ready.want.iter().copied().filter(|i| !ready.items.contains(i)).collect();
        if !refused.is_empty() {
            self.refused.push((job.who, refused));
        }
        if fast::is_loaded(ready.outfit) {
            return self.show(g, job, ready, asked);
        }
        self.busy = Some(Job { who: job.who, items: ready.items.clone(), what: job.what.clone(), preset: job.preset.clone(), silent: job.silent });
        let id = self.job;
        let this = self.this.clone();
        let o = ready.outfit;
        g.when(STREAM_MS, move |_| fast::is_loaded(o), move |g, loaded| {
            let Some(this) = this.upgrade() else { return Ok(()) };
            let Ok(mut w) = this.try_borrow_mut() else { return Ok(()) };
            if w.job != id {
                // Something newer was chosen meanwhile.
                o.release(g);
                return Ok(());
            }
            w.busy = None;
            let r = if !loaded {
                o.release(g);
                Err(Error::Refused("the clothes didn't load in time"))
            } else {
                w.show(g, job, ready, asked)
            };
            if let Err(e) = r {
                say(g, &format!("Can't do this: {e}"));
            }
            Ok(())
        });
        Ok(())
    }

    /// Puts a loaded outfit on. If it doesn't show within [`SHOW_MS`] and nothing newer was chosen,
    /// puts it on once more: the game can miss a change that comes during another.
    ///
    /// Inside GTA VI's native Safehouse Wardrobe, the character rendered in front of the mirror
    /// camera is a separate same-model preview/clone ped, so we also mirror `ready.outfit` onto
    /// every live Wardrobe clone ped (plus one 140 ms follow-up pass after `SHOP_MENU`'s borrowed
    /// `ItemRef` hover settles).
    fn show(&mut self, g: &Game<'_>, job: Job, ready: fast::Ready, asked: u64) -> Result<()> {
        let skipped = ready.want.len() - ready.items.len();
        if !fast::apply(ready.outfit, job.who) {
            ready.outfit.release(g);
            return Err(Error::EntityGone);
        }
        let in_wardrobe = wardrobe_native::is_in_wardrobe();
        let clones = if in_wardrobe {
            self.wardrobe_clone_peds(g, job.who)
        } else {
            Vec::new()
        };
        for &clone in &clones {
            let _ = fast::apply(ready.outfit, clone);
        }
        let what = job.what.clone();
        if in_wardrobe {
            viper::log!(
                "appearance: {what} sent after {} ms (+{} wardrobe preview ped(s))",
                g.now_ms() - asked,
                clones.len()
            );
        } else {
            viper::log!("appearance: {what} sent after {} ms", g.now_ms() - asked);
        }
        let _ = skipped;
        self.worn_by.retain(|w| w.0 != job.who && g.ped_from_handle(w.0).is_some());
        self.worn_by.push((job.who, ready.items.clone()));
        if let Some(path) = job.preset.as_deref() {
            self.note_applied(g, job.who, path, &ready.items);
        }
        let silent = job.silent;
        let sent = Job { who: job.who, items: ready.items.clone(), what: job.what, preset: None, silent };
        let early = self.last.as_ref().is_some_and(|(_, until)| g.now_ms() + SETTLE_MS < until + SHOW_MS);
        self.busy = None;
        let id = self.job;
        self.last = Some((sent, g.now_ms() + SETTLE_MS));
        let (this, items, who) = (self.this.clone(), ready.items, job.who);
        let check = items.clone();
        let check_log = items.clone();
        let shown = move |g: &Game<'_>| g.ped_from_handle(who).is_some_and(|p| fast::wears(g, &p, &check));
        let outfit = ready.outfit;
        if in_wardrobe {
            let this_re = self.this.clone();
            g.after(140, move |g| {
                let Some(this) = this_re.upgrade() else { return Ok(()) };
                let Ok(w) = this.try_borrow() else { return Ok(()) };
                if w.job != id || !wardrobe_native::is_in_wardrobe() {
                    return Ok(());
                }
                for clone in w.wardrobe_clone_peds(g, who) {
                    let _ = fast::apply(outfit, clone);
                }
                Ok(())
            });
        }
        g.when(SHOW_MS, shown, move |g, ok| {
            let Some(this) = this.upgrade() else { return Ok(()) };
            let Ok(mut w) = this.try_borrow_mut() else { return Ok(()) };
            if w.job != id {
                return Ok(());
            }
            if !silent {
                if skipped == 0 {
                    say(g, &what);
                } else {
                    say(g, &format!("{what} ({skipped} pieces don't fit)"));
                }
            }
            if !ok {
                viper::log!("appearance: {what}: not shown yet");
                if let Some(p) = g.ped_from_handle(who) {
                    fast::log_difference(g, &p, &check_log);
                    // Record pieces that `outfit.add` accepted yet GTA VI silently dropped during
                    // apply so pinned presets never infinite-loop every 6 seconds trying to re-apply them!
                    if let Ok(live_o) = Outfit::of(g, &p) {
                        let live_items = live_o.items(g);
                        live_o.release(g);
                        let dropped: Vec<Item> = check_log
                            .iter()
                            .copied()
                            .filter(|want| !live_items.contains(want))
                            .collect();
                        if !dropped.is_empty() {
                            if let Some(entry) = w.refused.iter_mut().find(|r| r.0 == who) {
                                for it in dropped {
                                    if !entry.1.contains(&it) {
                                        entry.1.push(it);
                                    }
                                }
                            } else {
                                w.refused.push((who, dropped));
                            }
                        }
                    }
                }
                if early {
                    fast::apply(outfit, who);
                }
            }
            Ok(())
        });
        if self.preview.is_some() {
            self.expect_next(g);
        }
        // The game still uses the outfit while the ped changes.
        let this = self.this.clone();
        g.after(FREE_MS, move |g| {
            outfit.release(g);
            let Some(this) = this.upgrade() else { return Ok(()) };
            if let Ok(mut w) = this.try_borrow_mut() {
                w.drop_sets(&items);
            }
            Ok(())
        });
        Ok(())
    }

    /// Streams in what the player may choose next, so that it shows at once.
    fn expect_next(&mut self, g: &Game<'_>) {
        let Some(p) = self.preview.as_ref() else { return };
        let (id, n) = (p.id, p.list.len());
        let mut next: Vec<Choice> = Vec::new();
        for step in [1, n - 1, 2, 3, n.saturating_sub(2)] {
            let c = p.list[(p.pos + step) % n];
            if c != p.list[p.pos] && !next.contains(&c) {
                next.push(c);
            }
        }
        if let Choice::Piece(i, v) = p.list[p.pos] {
            let styles = self.pieces[i].variants.len();
            if styles > 1 {
                next.push(Choice::Piece(i, (v + 1) % styles));
            }
        }
        let wants: Vec<Vec<Item>> = next
            .into_iter()
            .map(|c| {
                let mut w = self.with(&p.base, c);
                self.decent(g, p.who, &mut w);
                w
            })
            .collect();
        // What is no longer near.
        let old = core::mem::take(&mut self.prepared);
        for r in old {
            if wants.contains(&r.want) {
                self.prepared.push(r);
            } else {
                r.outfit.release(g);
            }
        }
        self.expecting = wants.clone();
        for want in wants {
            if self.prepared.iter().any(|r| r.want == want) {
                continue;
            }
            self.hold_sets(g.now_ms(), &want);
            let sources: BTreeSet<usize> = want.iter().filter_map(|i| self.source_of(i.hash)).collect();
            let words: Vec<u16> = sources.iter().filter_map(|s| self.holds.get(s).copied()).collect();
            let hashes: Vec<u32> =
                want.iter().filter(|i| self.source_of(i.hash).is_some()).map(|i| i.hash).collect();
            let this = self.this.clone();
            let all_in = move |_: &Game<'_>| words.iter().all(|w| sets::ready(*w)) && catalog::lists(&hashes);
            g.when(SET_LOAD_MS, all_in, move |g, loaded| {
                let Some(this) = this.upgrade() else { return Ok(()) };
                let Ok(mut w) = this.try_borrow_mut() else { return Ok(()) };
                let wanted = w.preview.as_ref().is_some_and(|p| p.id == id);
                if loaded && wanted && !w.prepared.iter().any(|r| r.want == want) {
                    if w.details.any_active() {
                        w.details.patch_items(&want);
                    }
                    match fast::prepare(g, &want) {
                        Ok(r) => w.prepared.push(r),
                        Err(e) => viper::log!("appearance: not prepared: {e}"),
                    }
                }
                Ok(())
            });
        }
    }

    /// Lets go of what was prepared for a preview.
    fn forget_next(&mut self, g: &Game<'_>) {
        self.expecting.clear();
        self.near.clear();
        for r in core::mem::take(&mut self.prepared) {
            r.outfit.release(g);
        }
    }

    /// Dresses the player for good (ends a preview) after a player edit. Says so if it can't.
    fn change(&mut self, g: &Game<'_>, who: ScriptHandle, old: &[Item], items: Vec<Item>, what: String) -> bool {
        self.change_to_with_record(g, who, old, items, what, None, true, false)
    }

    /// [`Self::change`] that puts on a preset (`path`): noted as the current preset once on.
    fn change_to(&mut self, g: &Game<'_>, who: ScriptHandle, old: &[Item], items: Vec<Item>, what: String, preset: Option<String>) -> bool {
        self.change_to_with_record(g, who, old, items, what, preset, false, false)
    }

    /// Background/preset restore path: dresses `who` without treating the diff as a manual body-hair edit.
    pub(crate) fn change_from_restore(
        &mut self,
        g: &Game<'_>,
        who: ScriptHandle,
        old: &[Item],
        items: Vec<Item>,
        what: String,
        preset: Option<String>,
    ) -> bool {
        self.change_to_with_record(g, who, old, items, what, preset, false, false)
    }

    /// Silent background maintenance restore (e.g. body/genital hair or anchor enforcement):
    /// logs cleanly without spamming repeated HUD banners.
    pub(crate) fn change_from_restore_silent(
        &mut self,
        g: &Game<'_>,
        who: ScriptHandle,
        old: &[Item],
        items: Vec<Item>,
        what: String,
        preset: Option<String>,
    ) -> bool {
        self.change_to_with_record(g, who, old, items, what, preset, false, true)
    }

    fn change_to_with_record(
        &mut self,
        g: &Game<'_>,
        who: ScriptHandle,
        old: &[Item],
        mut items: Vec<Item>,
        what: String,
        preset: Option<String>,
        record_hair: bool,
        silent: bool,
    ) -> bool {
        if record_hair {
            self.record_body_hair_edit(g, who, old, &items);
            self.record_live_profile_edit(g, who, &items);
        }
        self.remember(who, old);
        self.observe_anchor_for_handle(g, who, old);
        let _ = self.ensure_anchor_on_target(g, who, old, &mut items);
        self.forget_next(g);
        self.preview = None;
        let preset = preset.filter(|p| !p.is_empty());
        match self.dress(g, Job { who, items, what, preset, silent }) {
            Ok(()) => true,
            Err(e) => {
                if !silent {
                    say(g, &format!("Can't do this: {e}"));
                }
                false
            }
        }
    }

    fn remember(&mut self, who: ScriptHandle, items: &[Item]) {
        if !self.before.iter().any(|b| b.0 == who) {
            self.before.push((who, items.to_vec()));
        }
    }

    /// Whether putting `new` on takes `old` off.
    fn replaces(new: &Piece, old: &Piece) -> bool {
        use Slot::*;
        if new.body || old.body {
            return new.body && old.body && new.kind_hash == old.kind_hash;
        }
        match new.slot {
            Body => false,
            Piercing | Other | Nails => new.ty == old.ty,
            Full => matches!(old.slot, Full | Top | Jacket | Bottom | BaseTop | BaseBottom),
            Top | Bottom => old.slot == new.slot || old.slot == Full,
            s => old.slot == s,
        }
    }

    fn slot_of(&self, hash: u32) -> Slot {
        self.by_hash.get(&hash).map_or(Slot::Body, |&k| self.pieces[k].slot)
    }

    /// Returns `true` if `hash` belongs to an identity/appearance slot (Hair, Head/Face, Skin,
    /// Facial Hair, Eyebrows/Makeup, Body/Shape, Marks, Piercings, Nails, Tattoos) or is unknown.
    fn is_identity_hash(&self, hash: u32) -> bool {
        self.by_hash.get(&hash).map_or(true, |&k| {
            let p = &self.pieces[k];
            is_identity_piece(p.body, p.slot, p.kind)
        })
    }

    /// Returns `true` if `items` already includes at least one identity/body piece (false for a
    /// freshly spawned bare redirected NPC ped that still needs its full preset applied).
    fn has_identity_items(&self, items: &[Item]) -> bool {
        items.iter().any(|i| self.is_identity_hash(i.hash))
    }

    /// Applies only the clothing/wardrobe/accessory items from `preset` onto `current`,
    /// preserving all current Hair/Head/Face/Skin/Makeup/Body/Tattoo items.
    fn merge_preset_clothing_only(&self, current: &[Item], preset: &[Item]) -> Vec<Item> {
        merge_clothing_only(current, preset, |h| self.is_identity_hash(h))
    }

    /// Applies only identity/body/morph/hair items from `preset` (or saved body profile) onto
    /// `current`, preserving all current wearable clothing & accessory items.
    fn merge_preset_body_only(&self, current: &[Item], preset: &[Item]) -> Vec<Item> {
        merge_body_only(current, preset, |h| self.is_identity_hash(h))
    }

    /// When CBBE / external body mod compatibility (`vi_body.dll` / CBBE / VISF) is active,
    /// preserves the live ped's CBBE-protected body-mesh and body-shape slots (`bodyuppers`,
    /// `bodylowers`, `bodygenitals`, `bodynipples`, and `Body shape` morphs) so applying presets
    /// never fights or overwrites external CBBE meshes or sliders.
    pub(crate) fn apply_cbbe_compat_filter(&self, current: &[Item], target: Vec<Item>) -> Vec<Item> {
        if !self.sliders.cbbe_yielding() {
            return target;
        }
        merge_cbbe_compat(current, &target, |h| self.piece_kind_of(h))
    }

    /// `base` with clothes taken off and `extra` put on.
    fn redress(&self, base: &[Item], extra: &[Item]) -> Vec<Item> {
        // A hair or make-up set leaves the clothes on.
        let clothes = extra.iter().any(|i| !is_body(self.slot_of(i.hash)));
        // A body part of `extra` replaces the body's part of the same kind (one hips width, one
        // chest volume...), as choosing it from a list does.
        let body_kind = |hash: u32| self.by_hash.get(&hash).map(|&k| &self.pieces[k]).filter(|p| p.body).map(|p| p.kind_hash);
        let taken: BTreeSet<u32> = extra.iter().filter_map(|e| body_kind(e.hash)).collect();
        let mut out: Vec<Item> = base
            .iter()
            .copied()
            .filter(|i| {
                !(clothes && !is_body(self.slot_of(i.hash)))
                    && !extra.iter().any(|e| e.hash == i.hash)
                    && !body_kind(i.hash).is_some_and(|k| taken.contains(&k))
            })
            .collect();
        out.extend_from_slice(extra);
        out
    }

    fn label(&self, c: Choice) -> &str {
        match c {
            Choice::Piece(i, _) => &self.pieces[i].label,
            Choice::Set(i) => &self.sets[i].label,
        }
    }

    /// `base` wearing the choice.
    fn with(&self, base: &[Item], c: Choice) -> Vec<Item> {
        match c {
            Choice::Piece(i, v) => {
                let p = &self.pieces[i];
                let mut out: Vec<Item> = base
                    .iter()
                    .copied()
                    .filter(|it| {
                        it.hash != p.hash
                            && !((self.replace || p.body)
                                && self.by_hash.get(&it.hash).is_some_and(|&k| Self::replaces(p, &self.pieces[k])))
                    })
                    .collect();
                out.push(Item { hash: p.hash, variant: p.variants[v] });
                out
            }
            Choice::Set(i) => {
                let items: Vec<Item> = self.sets[i].items.iter().map(|&(hash, variant)| Item { hash, variant }).collect();
                self.redress(base, &items)
            }
        }
    }

    /// Wears `list[pos]`, opens a preview of it, or stages it when targeting an offline protagonist.
    fn choose(&mut self, g: &Game<'_>, menu: &mut Menu, list: Vec<Choice>, pos: usize) -> Result<()> {
        let c = list[pos];
        if let Some(slot) = self.offline_slot {
            self.stage_choice_for_offline(g, slot, c);
            return Ok(());
        }
        let (who, base) = self.current(g)?;
        if !self.preview_on {
            let (items, what) = (self.with(&base, c), format!("Wearing: {}", self.label(c)));
            self.change(g, who, &base, items, what);
            return Ok(());
        }
        if self.use_shop_screen() {
            return self.open_shop(g, menu, list, Some(pos), "", Vec::new());
        }
        self.remember(who, &base);
        self.preview = Some(Preview { who, base, list, pos, id: 0 });
        if self.show_preview(g) {
            menu.push(page(PREVIEW, "", Vec::new()));
            self.preview_page(g, menu);
        }
        Ok(())
    }

    /// Puts the previewed choice on and starts its time.
    fn show_preview(&mut self, g: &Game<'_>) -> bool {
        self.next_id += 1;
        let id = self.next_id;
        let Some(p) = self.preview.as_mut() else { return false };
        p.id = id;
        let (who, base, c) = (p.who, p.base.clone(), p.list[p.pos]);
        let job = Job { who, items: self.with(&base, c), what: format!("Preview: {}", self.label(c)), preset: None, silent: false };
        if let Err(e) = self.dress(g, job) {
            self.preview = None;
            say(g, &format!("Can't do this: {e}"));
            return false;
        }
        self.custom_shape(g);
        self.wide_hold(g.now_ms());
        if self.shop.is_some() {
            // No hurry on the wardrobe screen.
            return true;
        }
        let this = self.this.clone();
        g.after(self.preview_ms, move |g| {
            let Some(this) = this.upgrade() else { return Ok(()) };
            let Ok(mut w) = this.try_borrow_mut() else { return Ok(()) };
            if w.preview.as_ref().is_some_and(|p| p.id == id) {
                w.end_preview(g, "Preview ended");
            }
            Ok(())
        });
        true
    }

    // --- Custom models -----------------------------------------------------------------------

    /// The folders and models in `path` (under the custom models' folder).
    fn custom_page(&mut self, g: &Game<'_>, path: &str, level: usize) -> Page {
        let full = if path.is_empty() { custom::ROOT.to_string() } else { format!("{}/{path}", custom::ROOT) };
        let (folders, models) = custom::list(g, &full);
        let (mut rows, mut to) = (Vec::new(), Vec::new());
        if !models.is_empty() {
            rows.push(Row::submenu("Models").detail(format!("{}", models.len())).description("Your models in this section, on the wardrobe screen."));
            to.push(None);
        }
        for f in folders.into_iter().filter(|f| custom::filled(g, &format!("{full}/{f}"))) {
            let next = if path.is_empty() { f.clone() } else { format!("{path}/{f}") };
            let place = next.split_once('/').map_or(String::new(), |x| x.1.replace('/', SEP));
            rows.push(Row::submenu(f).description(about::section(&place)));
            to.push(Some(next));
        }
        if rows.is_empty() {
            rows.push(Row::action("No models here").description(format!("Put yours in mods/viper_appearance_menu/{full}. The file _read_me.txt there says how.")));
            to.clear();
        }
        self.custom.truncate(level);
        self.custom.push((path.to_string(), to));
        let name = path.rsplit('/').next().filter(|n| !n.is_empty()).unwrap_or("Custom models");
        page(CUSTOM + level as u32, name, rows)
    }

    fn custom_event(&mut self, g: &Game<'_>, menu: &mut Menu, level: usize, row: usize) -> Result<()> {
        let Some((path, rows)) = self.custom.get(level) else { return Ok(()) };
        let path = path.clone();
        match rows.get(row).cloned() {
            Some(Some(next)) => {
                let p = self.custom_page(g, &next, level + 1);
                menu.push(p);
            }
            Some(None) => {
                let (_, models) = custom::list(g, &format!("{}/{path}", custom::ROOT));
                let (mut list, mut names) = (Vec::new(), Vec::new());
                let mut files = Vec::new();
                for m in models {
                    let base = if m.base != 0 { m.base } else { self.custom_base(g, &path, m.picture.is_some()).unwrap_or(0) };
                    let Some(&i) = self.by_hash.get(&base) else {
                        viper::log!("custom: {}: no piece {base:08X}", m.name);
                        continue;
                    };
                    if m.base == 0 {
                        // Written down, so that the player can choose another.
                        let text = format!("name = {}\r\nbase = {base:08X}\r\n", m.name);
                        let _ = g.write_mod_file(&format!("{}/{path}/{}/{}", custom::ROOT, m.folder, custom::MODEL), text.as_bytes());
                    }
                    files.push(m.changes().then(|| m.clone()));
                    let v = m.style.and_then(|s| self.pieces[i].variants.iter().position(|x| *x == s)).unwrap_or(0);
                    list.push(Choice::Piece(i, v));
                    names.push(m.name);
                }
                if list.is_empty() {
                    say(g, "No model here has a base the game knows");
                    return Ok(());
                }
                let place = path.split_once('/').map_or(String::new(), |x| x.1.replace('/', SEP));
                self.custom_files = files;
                if self.use_shop_screen() {
                    self.open_shop(g, menu, list, Some(0), &place, names)?;
                } else {
                    self.choose(g, menu, list, 0)?;
                }
            }
            None => {}
        }
        Ok(())
    }

    /// A piece of the section to stand a model on: one made for this body.
    fn custom_base(&self, g: &Game<'_>, path: &str, picture: bool) -> Option<u32> {
        let female = self.subject(g).ok().and_then(|p| p.model().ok()).and_then(|m| catalog::is_female(sets::archetype_of(m)));
        let mark = if female == Some(true) { "_FR1_" } else { "_MR1_" };
        let place = path.split_once('/').map_or("", |x| x.1);
        let here = |p: &&Piece| {
            let steps: Vec<String> = p.kind.split(SEP).map(custom::folder_name).collect();
            let at = steps.join("/");
            at == place || at.strip_prefix(place).is_some_and(|r| r.starts_with('/'))
        };
        let mut all = self.pieces.iter().filter(here);
        let first = all.clone().next()?.hash;
        if picture {
            // One that shows it, if there is one.
            let shows = |p: &&Piece| catalog::model_of(p.hash, p.variants[0]).is_some_and(mesh::has_picture);
            if let Some(p) = all.clone().take(400).find(shows) {
                return Some(p.hash);
            }
        }
        Some(all.find(|p| p.raw.contains(mark)).map_or(first, |p| p.hash))
    }

    /// Puts the shape of the chosen custom model on its piece, or takes an earlier one off.
    fn custom_shape(&mut self, g: &Game<'_>) {
        let Some(p) = self.preview.as_ref() else { return };
        let (pos, who, c) = (p.pos, p.who, p.list[p.pos]);
        let Choice::Piece(i, v) = c else { return };
        let (hash, variant) = (self.pieces[i].hash, self.pieces[i].variants[v]);
        match self.custom_files.get(pos) {
            Some(Some(m)) => {
                let model = mesh::Model {
                    label: &m.name,
                    file: m.file.as_deref(),
                    picture: m.picture.as_deref(),
                    normal: m.normal.as_deref(),
                    shine: m.shine.as_deref(),
                    palette: m.palette.as_deref(),
                    hide: &m.hide,
                    numbers: &m.numbers,
                    keep_maps: m.keep_maps,
                    copy: None,
                };
                if let Err(e) = mesh::wear(g, &self.mesh, &model, hash, variant, who) {
                    let _ = g.notify(&mesh::why(&m.name, e));
                    viper::log!("custom: {}: {e}", m.name);
                }
            }
            _ => mesh::take_off(&self.mesh, hash),
        }
    }

    /// Takes off all clothes and puts on the custom models marked for tests, each on a copy of its
    /// base's model; a new character next to the player wears the bases themselves.
    fn test_pieces(&mut self, g: &Game<'_>) -> Result<()> {
        let mut found = Vec::new();
        custom::tests(g, custom::ROOT, &mut found);
        if found.is_empty() {
            say(g, "No custom model has test = yes in its model.txt");
            return Ok(());
        }
        self.leave_previews(g);
        self.test_trace(g);
        let (who, base) = self.current(g)?;
        // The body stays; pieces the lists don't know stay too.
        let mut items: Vec<Item> =
            base.iter().copied().filter(|it| self.by_hash.get(&it.hash).map_or(true, |&k| self.pieces[k].body)).collect();
        let mut wear = Vec::new();
        // The player wears pieces of their own (copies of the bases' models); others the bases.
        let mut others = items.clone();
        for m in found {
            let Some(&i) = self.by_hash.get(&m.base) else {
                viper::log!("custom: {}: no piece {:08X}", m.name, m.base);
                continue;
            };
            let p = &self.pieces[i];
            let Some(&first) = p.variants.first() else { continue };
            let variant = m.style.filter(|s| p.variants.contains(s)).unwrap_or(first);
            items.retain(|it| it.hash != p.hash);
            others.retain(|it| it.hash != p.hash);
            others.push(Item { hash: p.hash, variant });
            let (mut hash, label) = (p.hash, p.label.clone());
            let mut made = None;
            if let Some(id) = catalog::model_of(hash, variant) {
                let have = self.copies.iter().find(|c| c.original == id).copied();
                match have.map_or_else(|| copy::make(id), Ok) {
                    Ok(c) => {
                        if have.is_none() {
                            self.copies.push(c);
                        }
                        let own = copy::piece_hash(&m.name);
                        match copy::add_piece(hash, variant, own, c.id) {
                            Ok(()) => {
                                guard::know(own, hash);
                                guard::made(own);
                                let _ = g.write_mod_file(guard::FILE, guard::text().as_bytes());
                                hash = own;
                                made = Some(c);
                            }
                            Err(e) => viper::log!("copy: {label}: {e}"),
                        }
                    }
                    Err(e) => viper::log!("copy: {label}: {e}"),
                }
            }
            items.push(Item { hash, variant });
            wear.push((hash, variant, m, made));
        }
        let names: Vec<&str> = wear.iter().map(|w| w.2.name.as_str()).collect();
        let what = format!("Test pieces: {}", names.join(", "));
        for (hash, variant, m, made) in &wear {
            let model = mesh::Model {
                label: &m.name,
                file: m.file.as_deref(),
                picture: m.picture.as_deref(),
                normal: m.normal.as_deref(),
                shine: m.shine.as_deref(),
                palette: m.palette.as_deref(),
                hide: &m.hide,
                numbers: &m.numbers,
                keep_maps: m.keep_maps,
                copy: *made,
            };
            if let Err(e) = mesh::wear(g, &self.mesh, &model, *hash, *variant, who) {
                let _ = g.notify(&mesh::why(&m.name, e));
                viper::log!("custom: {}: {e}", m.name);
            }
        }
        // The copies are loaded first and changed before anyone wears them (the graphics card keeps
        // what it saw first); then the player is dressed, and a new character in the bases stands
        // next to them.
        let copies: Vec<copy::Copy> = wear.iter().filter_map(|w| w.3).collect();
        let pieces: Vec<u32> = wear.iter().filter(|w| w.3.is_some()).map(|w| w.0).collect();
        let early = fast::prepare(g, &items).ok().map(|r| r.outfit);
        let started = g.now_ms();
        let this = self.this.clone();
        let shapes = self.mesh.clone();
        g.every(1, move |g| {
            let ready = copies.iter().all(|c| c.object() != 0) && mesh::shaped(&shapes, &pieces);
            if !ready && g.now_ms() < started + TEST_COPY_MS {
                return Ok(Flow::Continue);
            }
            for c in &copies {
                viper::log!("copy: {:016X} {}", c.id, if c.object() != 0 { "loaded" } else { "not loaded" });
            }
            if let Some(this) = this.upgrade() {
                if let Ok(mut w) = this.try_borrow_mut() {
                    w.change(g, who, &base, items.clone(), what.clone());
                    w.test_twin(g, others.clone());
                }
            }
            if let Some(o) = early {
                g.after(TEST_COPY_MS, move |g| {
                    o.release(g);
                    Ok(())
                });
            }
            Ok(Flow::Stop)
        });
        Ok(())
    }

    /// Test: watch the ranges in trace.txt ("address length" in hex; "- rva" leaves an instruction
    /// out) for 20 seconds and log who reads them.
    fn test_trace(&self, g: &Game<'_>) {
        let text = g.read_mod_text("trace.txt").unwrap_or_default();
        let ranges: Vec<(usize, usize)> = text
            .lines()
            .filter_map(|l| {
                let mut w = l.split_whitespace().map(|x| usize::from_str_radix(x.trim_start_matches("0x"), 16).ok());
                Some((w.next()??, w.next()??))
            })
            .collect();
        if ranges.is_empty() {
            return;
        }
        let skip: Vec<usize> = text
            .lines()
            .filter_map(|l| l.trim().strip_prefix('-').and_then(|x| usize::from_str_radix(x.trim().trim_start_matches("0x"), 16).ok()))
            .collect();
        trace::ignore(&skip);
        viper::log!("trace: {}", trace::watch(&ranges));
        let until = g.now_ms() + 20_000;
        let mut from = trace::drain(usize::MAX).1;
        let mut said = alloc::collections::BTreeSet::new();
        g.every(1, move |g| {
            let (seen, next, calls) = trace::drain(from);
            from = next;
            for (rip, offset) in seen {
                if said.insert((rip, offset & 0xFFFF_FFFF)) {
                    let st = trace::stack((offset >> 32) as usize);
                    viper::log!("trace: range {} +{:X} at {rip:X} ({calls}) from {:X?}", (offset >> 12) & 0xF, offset & 0xFFF, st);
                    viper::log!("trace:   rbx rsi rdi r12 r13 r14 r15 rcx {:X?}", trace::regs((offset >> 32) as usize));
                }
            }
            if g.now_ms() > until {
                trace::stop();
                viper::log!("trace: stopped");
                return Ok(Flow::Stop);
            }
            Ok(Flow::Continue)
        });
    }

    /// A character of the player's model next to the player, in `items`.
    fn test_twin(&mut self, g: &Game<'_>, items: Vec<Item>) {
        if let Some(old) = self.test_clone.take().and_then(|h| g.ped_from_handle(h)) {
            let _ = old.entity().delete();
        }
        let Ok(me) = g.player() else { return };
        let (Ok(model), Ok(at), Ok(heading), Ok(basis)) = (me.model(), me.position(), me.heading(), me.basis()) else { return };
        let twin = match g.spawn_ped(model, at + basis[0] * 1.2, heading) {
            Ok(p) => p,
            Err(e) => {
                say(g, &format!("Can't make the second character: {e}"));
                return;
            }
        };
        let _ = twin.stand_still(None);
        let Ok(who) = twin.entity().handle() else { return };
        self.test_clone = Some(who);
        let ready = match fast::prepare(g, &items) {
            Ok(r) => r,
            Err(e) => {
                say(g, &format!("Can't dress the second character: {e}"));
                return;
            }
        };
        let o = ready.outfit;
        g.when(TEST_COPY_MS, move |_| fast::is_loaded(o), move |g, loaded| {
            if loaded && g.ped_from_handle(who).is_some() {
                let ok = fast::apply(o, who);
                viper::log!("copy: the second character wears the bases: {ok}");
            } else {
                say(g, "The second character's clothes didn't load in time");
            }
            g.after(3_000, move |g| {
                o.release(g);
                Ok(())
            });
            Ok(())
        });
    }

    /// Makes the folders for custom models, with the sections of the lists.
    fn make_custom_tree(&self, g: &Game<'_>) {
        let mut sections: BTreeMap<String, Vec<(u32, String)>> = BTreeMap::new();
        for p in &self.pieces {
            let top = p.kind.split(SEP).next().unwrap_or("");
            if LAST.contains(&top) || top == "Custom" {
                continue;
            }
            let steps: Vec<String> = p.kind.split(SEP).map(custom::folder_name).collect();
            let path = format!("{}/{}", if p.body { "Body" } else { "Clothes" }, steps.join("/"));
            let list = sections.entry(path).or_default();
            if list.len() < 20 {
                list.push((p.hash, p.label.clone()));
            }
        }
        custom::make_tree(g, sections.into_iter().map(|(path, pieces)| custom::Section { path, pieces }).collect());
    }

    // --- The wardrobe screen -----------------------------------------------------------------

    /// Opens the wardrobe screen on these choices; `pos` is the one to begin with (`None`: the one
    /// that is worn). `place` is the section they come from.
    fn open_shop(&mut self, g: &Game<'_>, menu: &mut Menu, mut list: Vec<Choice>, pos: Option<usize>, place: &str, names: Vec<String>) -> Result<()> {
        let (who, base) = self.current(g)?;
        if names.is_empty() {
            self.custom_files.clear();
        }
        self.remember(who, &base);
        // Several styles of one piece: that piece, in its style.
        let mut pos = pos;
        if let Some(&Choice::Piece(i, _)) = list.first() {
            if names.is_empty() && list.len() > 1 && list.iter().all(|c| matches!(c, Choice::Piece(j, _) if *j == i)) {
                list = alloc::vec![list[pos.unwrap_or(0)]];
                pos = Some(0);
            }
        }
        // Worn pieces in the style they are worn in; Favorites open in their saved style.
        let fav_group = self.group == Group::Favorites;
        for c in list.iter_mut() {
            if let Choice::Piece(i, v) = c {
                let p = &self.pieces[*i];
                let worn = base.iter().find(|w| w.hash == p.hash);
                if let (Some(w), 0) = (worn, *v) {
                    *v = p.variants.iter().position(|x| *x == w.variant).unwrap_or(0);
                } else if fav_group && *v == 0 {
                    if let Some(saved) = self.favorites.variant(self.fav_model, p.hash) {
                        *v = p.variants.iter().position(|x| *x == saved).unwrap_or(0);
                    }
                }
            }
        }
        let worn = |c: &Choice| matches!(c, Choice::Piece(i, _) if base.iter().any(|w| w.hash == self.pieces[*i].hash));
        let pos = pos.unwrap_or_else(|| list.iter().position(worn).unwrap_or(0));
        let place = match (place, list[pos]) {
            ("", Choice::Piece(i, _)) => self.pieces[i].kind.to_string(),
            (p, _) => p.to_string(),
        };
        let (title, sub) = if fav_group && place.is_empty() {
            ("Favorites".to_string(), String::new())
        } else {
            match place.rsplit_once(SEP) {
                Some((up, last)) => (last.to_string(), up.replace(SEP, " - ")),
                None if place.is_empty() => ("Outfits".to_string(), String::new()),
                None => (place.clone(), String::new()),
            }
        };
        let shown: Vec<usize> = (0..list.len()).collect();
        let rows = shown.iter().map(|_| Row::action("")).collect();
        self.preview = Some(Preview { who, base, list, pos, id: 0 });
        self.shop = Some(Shop { title: title.to_uppercase(), sub, shown, at: pos, search: String::new(), place, names });
        if !self.show_preview(g) {
            self.shop = None;
            return Ok(());
        }
        self.start_fav_watcher(g);
        let mut p = Page::new(SHOP, "", rows).with_search().drawn_by_mod();
        p.select(pos);
        menu.push(p);
        self.draw_shop(g, menu);
        Ok(())
    }

    /// Brings the screen and the camera up to date.
    fn draw_shop(&mut self, g: &Game<'_>, menu: &Menu) {
        let at = menu.page().map_or(0, |p| p.selected());
        if let Some(shop) = self.shop.as_mut() {
            shop.at = at;
        }
        self.redraw_shop_screen(g);
    }

    /// Renders the wardrobe screen from the current `Shop` / `Preview` state (also called when
    /// `Tab` or `Y` toggles a favorite live without a menu navigation event).
    fn redraw_shop_screen(&mut self, g: &Game<'_>) {
        let (Some(shop), Some(p)) = (self.shop.as_ref(), self.preview.as_ref()) else { return };
        let n = shop.shown.len();
        let at = if n == 0 { 0 } else { shop.at.min(n - 1) };
        let top = at.saturating_sub(screen::ROWS / 2).min(n.saturating_sub(screen::ROWS));
        let clean = |s: &str| s.replace(['\t', '\n', '\r'], " ");
        let fav_group = self.group == Group::Favorites;
        let mut rows: Vec<String> = Vec::new();
        for &i in shop.shown.iter().skip(top).take(screen::ROWS) {
            let c = p.list[i];
            let (detail, worn, fav) = match c {
                Choice::Piece(k, _) => {
                    let piece = &self.pieces[k];
                    let d = if fav_group {
                        leaf(piece.kind).to_string()
                    } else {
                        match piece.variants.len() {
                            1 => String::new(),
                            n => format!("{n} styles"),
                        }
                    };
                    let is_fav = shop.names.is_empty() && self.favorites.is_favorite(self.fav_model, piece.hash);
                    (d, p.base.iter().any(|w| w.hash == piece.hash), is_fav)
                }
                Choice::Set(k) => (format!("{} pieces", self.sets[k].items.len()), false, false),
            };
            let base_name = shop.names.get(i).map_or(self.label(c), |n| n.as_str());
            let name = if fav { format!("* {}", clean(base_name)) } else { clean(base_name) };
            rows.push(format!("{name}\t{detail}\t{}", u8::from(worn)));
        }
        let (mut style, mut about) = (String::new(), String::new());
        let mut place = shop.place.clone();
        if n > 0 {
            match p.list[p.pos] {
                Choice::Piece(k, v) => {
                    let piece = &self.pieces[k];
                    if piece.variants.len() > 1 {
                        style = format!("{}\t{}/{}", clean(&self.style_name(g, piece, v)), v + 1, piece.variants.len());
                    }
                    place = piece.kind.to_string();
                    let fav_tag = if shop.names.is_empty() && self.favorites.is_favorite(self.fav_model, piece.hash) {
                        "  [Favorited]"
                    } else {
                        ""
                    };
                    let desc = if fav_group { piece.kind } else { about::section(piece.kind) };
                    about = format!("{}{fav_tag}\n{desc}", self.code(piece.hash, &piece.raw));
                }
                Choice::Set(k) => about = self.code(self.sets[k].hash, &self.sets[k].raw),
            }
        }
        let view = screen::View {
            title: shop.title.clone(),
            sub: shop.sub.clone(),
            search: shop.search.clone(),
            counter: format!("{}/{n}", if n == 0 { 0 } else { at + 1 }),
            rows: rows.join("\n"),
            highlighted: if n == 0 { -1 } else { (at - top) as i32 },
            style,
            about,
            hints: "Enter/A wear  B back  Tab/Y fav  RS turn+height  LT-RT zoom".into(),
        };
        self.screen.show(g, view);
        if !self.on_cellphone() {
            self.camera.look(g, camera::focus(&place));
        }
    }

    fn shop_event(&mut self, g: &Game<'_>, menu: &mut Menu, event: Event) {
        if self.shop.is_none() || self.preview.is_none() {
            // Something else changed the clothes meanwhile (a preset's key).
            self.leave_shop(g);
            if menu.page().is_some_and(|p| p.id == SHOP) {
                menu.input(Input::Back);
            }
            return;
        }
        match event {
            Event::Moved { row, .. } => {
                let next = self.shop.as_ref().and_then(|s| s.shown.get(row).copied());
                let Some(p) = self.preview.as_mut() else { return };
                if let Some(i) = next.filter(|&i| i != p.pos) {
                    p.pos = i;
                    self.show_preview(g);
                }
            }
            Event::Side { right, .. } => {
                let Some(p) = self.preview.as_mut() else { return };
                if let Choice::Piece(i, v) = p.list[p.pos] {
                    let n = self.pieces[i].variants.len();
                    if n > 1 {
                        p.list[p.pos] = Choice::Piece(i, if right { (v + 1) % n } else { (v + n - 1) % n });
                        self.show_preview(g);
                    }
                }
            }
            Event::Search { text, .. } => {
                let Some(p) = self.preview.as_ref() else { return };
                let found: Vec<usize> = (0..p.list.len())
                    .filter(|&i| match p.list[i] {
                        Choice::Piece(k, _) => matches(&self.pieces[k].haystack, &text),
                        Choice::Set(k) => matches(&self.sets[k].haystack, &text),
                    })
                    .collect();
                // Stays on the same piece if it is still there.
                let at = found.iter().position(|&i| i == p.pos).unwrap_or(0);
                if let Some(page) = menu.page_mut() {
                    page.set_rows(found.iter().map(|_| Row::action("")).collect());
                    page.select(at);
                }
                let next = found.get(at).copied();
                if let Some(s) = self.shop.as_mut() {
                    (s.shown, s.search) = (found, text);
                }
                let Some(p) = self.preview.as_mut() else { return };
                if let Some(i) = next.filter(|&i| i != p.pos) {
                    p.pos = i;
                    self.show_preview(g);
                }
            }
            Event::Selected { .. } => {
                let Some(p) = self.preview.as_ref() else { return };
                if self.shop.as_ref().is_some_and(|s| s.shown.is_empty()) {
                    return;
                }
                let c = p.list[p.pos];
                let prev_base = p.base.clone();
                let (who, mut items) = (p.who, self.with(&prev_base, c));
                self.decent(g, who, &mut items);
                self.record_body_hair_edit(g, who, &prev_base, &items);
                self.record_live_profile_edit(g, who, &items);
                if let Choice::Piece(k, v) = c {
                    // The body editor goes on with the piece that is worn now.
                    let new = &self.pieces[k];
                    let (by_hash, pieces) = (&self.by_hash, &self.pieces);
                    let same = |i: &Item| by_hash.get(&i.hash).is_some_and(|&j| pieces[j].kind_hash == new.kind_hash);
                    if let Some(i) = self.body_items.get_mut(self.body_open).filter(|i| new.body && same(i)) {
                        *i = Item { hash: new.hash, variant: new.variants[v] };
                    }
                }
                let msg = format!("Wearing: {}", self.label(c));
                say(g, &msg);
                if let Some(p) = self.preview.as_mut() {
                    p.base = items;
                }
            }
            _ => {}
        }
        self.draw_shop(g, menu);
    }

    /// Default framing outside a piece browser. SharedMenu overrides this for clothing
    /// categories once their main-screen overlay is available.
    #[inline]
    fn on_cellphone(&self) -> bool {
        (self.opened_on_phone || height::is_cellphone_active()) && self.shop.is_none()
    }

    /// True when the fullscreen wardrobe screen (`screen.gfx`) should be used instead of plain lists.
    #[inline]
    fn use_shop_screen(&self) -> bool {
        self.shop_on && !self.screen.failed()
    }

    /// The camera while the menu is open and no piece is being chosen: the whole character.
    fn rest_camera(&self, g: &Game<'_>) {
        if self.camera_on && !self.on_cellphone() {
            self.camera.look(g, camera::WHOLE);
        } else {
            self.camera.off(g);
        }
    }

    /// Leaves the wardrobe screen; what wasn't kept goes away.
    fn leave_shop(&mut self, g: &Game<'_>) {
        if self.shop.take().is_none() {
            return;
        }
        self.screen.hide(g);
        self.rest_camera(g);
        self.end_preview(g, "Wardrobe closed");
    }

    /// Dresses the player as before the preview.
    fn end_preview(&mut self, g: &Game<'_>, why: &str) {
        self.forget_next(g);
        let Some(p) = self.preview.take() else { return };
        if let Err(e) = self.dress(g, Job { who: p.who, items: p.base, what: why.to_string(), preset: None, silent: false }) {
            say(g, &format!("{why}, but your clothes can't be put back: {e}"));
        }
    }

    fn preview_page(&self, g: &Game<'_>, menu: &mut Menu) {
        let (Some(p), Some(page)) = (self.preview.as_ref(), menu.page_mut()) else { return };
        let c = p.list[p.pos];
        let note = format!("{}. Undone after {} s unless you keep it.", self.label(c), self.preview_ms / 1000);
        page.title = "Preview".to_string();
        let mut rows = alloc::vec![
            Row::action("Keep it").description(format!("{note} Keep it: you wear it from now on.")),
            Row::action("Next").detail(format!("{}/{}", p.pos + 1, p.list.len())).description(format!("{note} Next: tries on the next one in the list.")),
            Row::action("Previous").description(format!("{note} Previous: tries on the one before.")),
            Row::action("Cancel preview").description(format!("{note} Cancel: you look as before.")),
        ];
        if let Choice::Piece(i, v) = c {
            let piece = &self.pieces[i];
            if piece.variants.len() > 1 {
                let name = self.style_name(g, piece, v);
                rows.push(Row::action("Next style").detail(name).description(format!("Another color or variant of the same piece. {}", self.code(piece.hash, &piece.raw))));
            }
            let fav = self.favorites.is_favorite(self.fav_model, piece.hash);
            rows.push(
                Row::action(if fav { "Remove from Favorites" } else { "Add to Favorites" })
                    .description("Star or unstar this part for the current character."),
            );
            if (piece.body || piece.raw.is_empty()) && !is_body_shape_kind(piece.kind_hash) {
                rows.push(
                    Row::action("Set custom name...")
                        .description("Ends the preview and asks for your own name for this whole section. Leave it empty to get the usual name back."),
                );
            }
        }
        page.set_rows(rows);
    }

    fn preview_event(&mut self, g: &Game<'_>, menu: &mut Menu, row: usize) {
        if self.preview.as_ref().is_none_or(|p| p.list.is_empty()) {
            say(g, "The preview has ended");
            menu.input(Input::Back);
            return;
        }
        if let Some(Choice::Piece(i, v)) = self.preview.as_ref().map(|p| p.list[p.pos]) {
            let piece = &self.pieces[i];
            let fav_row = 4 + usize::from(piece.variants.len() > 1);
            if row == fav_row {
                let (hash, variant) = (piece.hash, piece.variants[v]);
                self.toggle_favorite(g, hash, variant);
                self.preview_page(g, menu);
                return;
            }
            if (piece.body || piece.raw.is_empty()) && !is_body_shape_kind(piece.kind_hash) && row == fav_row + 1 {
                let kind = piece.kind_hash;
                self.end_preview(g, "Preview ended");
                menu.close();
                if let Err(e) = self.ask_kind_name(g, kind) {
                    say(g, &format!("Can't do this: {e}"));
                }
                return;
            }
        }
        match row {
            0 => {
                self.forget_next(g);
                if let Some(p) = self.preview.take() {
                    let c = p.list[p.pos];
                    let mut items = self.with(&p.base, c);
                    self.decent(g, p.who, &mut items);
                    self.record_body_hair_edit(g, p.who, &p.base, &items);
                    self.record_live_profile_edit(g, p.who, &items);
                    if let Choice::Piece(k, v) = c {
                        // The body editor goes on with the piece that is worn now.
                        let new = &self.pieces[k];
                        let (by_hash, pieces) = (&self.by_hash, &self.pieces);
                        let same = |i: &Item| by_hash.get(&i.hash).is_some_and(|&j| pieces[j].kind_hash == new.kind_hash);
                        if let Some(i) = self.body_items.get_mut(self.body_open).filter(|i| new.body && same(i)) {
                            *i = Item { hash: new.hash, variant: new.variants[v] };
                        }
                    }
                    let msg = format!("Wearing: {}", self.label(c));
                    say(g, &msg);
                }
                menu.input(Input::Back);
            }
            3 => {
                self.end_preview(g, "Preview cancelled");
                menu.input(Input::Back);
            }
            _ => {
                let Some(p) = self.preview.as_mut() else { return };
                let n = p.list.len();
                match row {
                    1 => p.pos = (p.pos + 1) % n,
                    2 => p.pos = (p.pos + n - 1) % n,
                    _ => {
                        if let Choice::Piece(i, v) = p.list[p.pos] {
                            p.list[p.pos] = Choice::Piece(i, (v + 1) % self.pieces[i].variants.len());
                        }
                    }
                }
                if self.show_preview(g) {
                    self.preview_page(g, menu);
                } else {
                    menu.input(Input::Back);
                }
            }
        }
    }

    fn put_back(&mut self, g: &Game<'_>) -> Result<()> {
        if let Some(slot) = self.offline_slot {
            self.read_profiles(g);
            let who_name = if slot == 0 { "Jason" } else { "Lucia" };
            if !self.profiles.leads[slot].staged.is_empty() {
                self.profiles.leads[slot].staged.clear();
                self.write_profiles(g);
                say(g, &format!("Cleared staged edits for {who_name}"));
            } else {
                say(g, &format!("No staged edits for {who_name}"));
            }
            return Ok(());
        }
        let (who, now) = self.current(g)?;
        let Some((_, items)) = self.before.iter().find(|b| b.0 == who).cloned() else {
            say(g, "Nothing was changed yet");
            return Ok(());
        };
        self.change(g, who, &now, items, "Your clothes are back".into());
        Ok(())
    }

    // --- Lower-body details & tights/socks body culling --------------------------------------

    fn read_body_details(&mut self, g: &Game<'_>) {
        let text = g.read_mod_text(details::OPTIONS_FILE).ok();
        let (keep, cull, rewrite) =
            details::resolve_options(self.details.toml_keep, self.details.toml_cull, text.as_deref());
        self.details.keep_lower_details = keep;
        self.details.no_tights_cull = cull;
        if rewrite {
            self.write_body_details(g);
        }
        if self.details.needs_sweep() {
            self.step_details_sweep(g, &[]);
        }
    }

    fn step_details_sweep(&mut self, g: &Game<'_>, priority_items: &[Item]) {
        let stats = self.details.step_sweep(|| g.now_ms(), priority_items);
        if stats.completed || self.details_sweeping {
            return;
        }
        self.details_sweeping = true;
        let this = self.this.clone();
        g.every(16, move |g| {
            let Some(this) = this.upgrade() else { return Ok(Flow::Stop) };
            let Ok(mut w) = this.try_borrow_mut() else { return Ok(Flow::Continue) };
            if !w.details.needs_sweep() {
                w.details_sweeping = false;
                return Ok(Flow::Stop);
            }
            let st = w.details.step_sweep(|| g.now_ms(), &[]);
            if st.completed {
                w.details_sweeping = false;
                return Ok(Flow::Stop);
            }
            Ok(Flow::Continue)
        });
    }

    fn write_body_details(&self, g: &Game<'_>) {
        let text = details::format_options(
            self.details.keep_lower_details,
            self.details.no_tights_cull,
            self.details.toml_keep,
            self.details.toml_cull,
        );
        if let Err(e) = g.write_mod_file(details::OPTIONS_FILE, text.as_bytes()) {
            viper::log!("appearance: {} not saved: {e}", details::OPTIONS_FILE);
        }
    }

    fn reapply_for_details(&mut self, g: &Game<'_>, what: &str) {
        if let Ok((who, now)) = self.current(g) {
            if !now.is_empty() {
                let _ = self.change(g, who, &now, now.clone(), what.to_string());
            }
        }
    }

    fn set_keep_lower_details(&mut self, g: &Game<'_>, on: bool) {
        if self.details.keep_lower_details == on {
            return;
        }
        self.details.keep_lower_details = on;
        self.write_body_details(g);
        let current_items = self.current(g).map(|(_, items)| items).unwrap_or_default();
        self.step_details_sweep(g, &current_items);
        let (styles, masks) = self.details.active_patch_counts();
        let msg = if on {
            format!("Keep lower-body details: On ({styles} style, {masks} mask)")
        } else {
            "Keep lower-body details: Off (game default restored)".to_string()
        };
        say(g, &msg);
        self.reapply_for_details(g, &msg);
    }

    fn set_no_tights_cull(&mut self, g: &Game<'_>, on: bool) {
        if self.details.no_tights_cull == on {
            return;
        }
        self.details.no_tights_cull = on;
        self.write_body_details(g);
        let current_items = self.current(g).map(|(_, items)| items).unwrap_or_default();
        self.step_details_sweep(g, &current_items);
        let (styles, masks) = self.details.active_patch_counts();
        let msg = if on {
            format!("No body culling under tights & socks: On ({styles} style, {masks} mask)")
        } else {
            "No body culling under tights & socks: Off (game default restored)".to_string()
        };
        say(g, &msg);
        self.reapply_for_details(g, &msg);
    }

    // --- Persisted body & genital hair & anti-outfit-reset anchor accessory ------------------

    pub(crate) fn piece_kind_of(&self, hash: u32) -> Option<u32> {
        self.by_hash
            .get(&hash)
            .map(|&k| self.pieces[k].kind_hash)
            .or_else(|| body_hair::known_piece_kind(hash))
            .or_else(|| catalog::kind_of_piece_fast(hash))
    }

    /// True when we should restrict anti-reset anchor accessories to `bbc-mods`-safe kinds
    /// (earlobe/ear/body piercings, anklets, left bracelets — excluded from `vi_body`'s 42-slot
    /// `FULL_NAKED_STRIP`) so `wardrobe_naked` never strips the anchor back off.
    pub(crate) fn bbc_safe_anchor_mode(&self) -> bool {
        self.sliders.cbbe_yielding()
            || sliders::external_body_mod_detected()
            || wardrobe_native::external_wardrobe_detected()
    }

    /// Observes a ped's live items to remember its smallest tiny unobtrusive anchor accessory.
    pub(crate) fn observe_anchor_for_model(&mut self, model: u64, items: &[Item]) {
        if model == 0 || items.is_empty() {
            return;
        }
        let by_hash = &self.by_hash;
        let pieces = &self.pieces;
        self.anchors.observe(model, items, |h| {
            by_hash
                .get(&h)
                .map(|&k| pieces[k].kind_hash)
                .or_else(|| catalog::kind_of_piece_fast(h))
        });
    }

    fn observe_anchor_for_handle(&mut self, g: &Game<'_>, who: ScriptHandle, items: &[Item]) {
        if let Some(model) = g.ped_from_handle(who).and_then(|p| p.model().ok()).map(|m| m.hash()) {
            self.observe_anchor_for_model(model, items);
        }
    }

    /// Picks the smallest gender-compatible tiny anchor accessory from the loaded catalog as a
    /// last-resort fallback when a fresh save has never worn a piercing/ring/anklet yet.
    pub(crate) fn catalog_anchor_fallback(
        &self,
        model: u64,
        bbc_safe_only: bool,
        refused: &[Item],
    ) -> Option<Item> {
        if self.pieces.is_empty() {
            return None;
        }
        let want_who = if model == LEAD_MAN.hash() {
            Some(Who::Man)
        } else if model == LEAD_WOMAN.hash() {
            Some(Who::Woman)
        } else {
            None
        };
        let mut best: Option<(u8, u8, u8, Item)> = None;
        for p in &self.pieces {
            let Some(prio) = anchor::anchor_priority(p.kind_hash, bbc_safe_only) else { continue };
            if prio > 5 {
                continue;
            }
            if let Some(w) = want_who {
                if p.who != w && p.who != Who::Anyone {
                    continue;
                }
            }
            let Some(&variant) = p.variants.first() else { continue };
            let item = Item { hash: p.hash, variant };
            if refused.contains(&item) {
                continue;
            }
            // Prefer always-resident native base accessories (`source_of == None`) first so
            // anti-reset anchors apply immediately without streaming NPC sets, then priority & gender.
            let resident_rank = if self.source_of(p.hash).is_none() { 0 } else { 1 };
            let who_rank = if want_who.is_some_and(|w| p.who == w) { 0 } else { 1 };
            let cand = (resident_rank, prio, who_rank, item);
            if best.is_none_or(|b| (cand.0, cand.1, cand.2, cand.3.hash) < (b.0, b.1, b.2, b.3.hash)) {
                best = Some(cand);
            }
        }
        best.map(|(_, _, _, it)| it)
    }

    /// Ensures `target` carries at least 1 tiny wearable anti-reset accessory when
    /// `keep_anchor_accessory` is ON and `target` would otherwise have 0 wearable clothing/piercing
    /// items (preventing GTA VI from forcing default blue jeans + black tank top).
    pub(crate) fn ensure_anchor_on_target(
        &self,
        g: &Game<'_>,
        who: ScriptHandle,
        cur_items: &[Item],
        target: &mut Vec<Item>,
    ) -> Option<Item> {
        if !self.sliders.keep_anchor_accessory || self.pieces.is_empty() {
            return None;
        }
        let model = g.ped_from_handle(who).and_then(|p| p.model().ok()).map(|m| m.hash()).unwrap_or(0);
        // Only enforce anti-reset anchor on protagonist models (Jason / Lucia / redirected lead).
        let is_lead = model != 0 && self.active_lead_slot(Model::from_hash(model)).is_some();
        if !is_lead {
            return None;
        }
        let before: &[Item] = self.before.iter().find(|b| b.0 == who).map_or(&[], |b| b.1.as_slice());
        let refused: &[Item] = self.refused.iter().find(|r| r.0 == who).map_or(&[], |r| r.1.as_slice());
        let bbc_safe = self.bbc_safe_anchor_mode();
        anchor::ensure_anchor(
            true,
            bbc_safe,
            model,
            &self.anchors,
            cur_items,
            before,
            target,
            |h| self.piece_kind_of(h),
            |h| self.is_identity_hash(h),
            |safe| self.catalog_anchor_fallback(model, safe, refused),
            refused,
        )
    }

    /// Syncs the `RVA_REQ_ADD` shave guard (`0x1058_A252` `ITEM_FR1_PUBIC_HAIR`) with Lucia's
    /// persisted `body_hair.txt` state and `persist_body_hair` setting.
    pub(crate) fn sync_shave_block(&self) {
        let shaved = self.sliders.persist_body_hair
            && [LEAD_WOMAN.hash(), self.lead_model_for(1).hash()]
                .into_iter()
                .any(|m| {
                    self.body_hair.get(m).is_some_and(|map| {
                        map.get(&body_hair::KIND_BODY_HAIR) == Some(&body_hair::HairSlot::Removed)
                    })
                });
        wardrobe_native::set_shave_block_fr1_pubic(shaved);
    }

    pub(crate) fn read_body_hair(&mut self, g: &Game<'_>) {
        if self.body_hair_read {
            return;
        }
        self.body_hair_read = true;
        let Ok(text) = g.read_mod_text(body_hair::FILE) else {
            self.sync_shave_block();
            return;
        };
        self.body_hair = body_hair::Store::parse(&text);
        let cleaned = self.body_hair.sanitize();
        if cleaned > 0 {
            self.write_body_hair(g);
            viper::log!(
                "appearance: auto-cleaned {cleaned} orphan hair-color override(s) in {}",
                body_hair::FILE
            );
        }
        self.sync_shave_block();
        if !self.body_hair.is_empty() {
            viper::log!(
                "appearance: loaded saved body/genital hair (Jason: {} kind(s), Lucia: {} kind(s))",
                self.body_hair.count(LEAD_MAN.hash()),
                self.body_hair.count(LEAD_WOMAN.hash()),
            );
        }
    }

    fn write_body_hair(&self, g: &Game<'_>) {
        self.sync_shave_block();
        let text = self.body_hair.format();
        if let Err(e) = g.write_mod_file(body_hair::FILE, text.as_bytes()) {
            viper::log!("appearance: {} not saved: {e}", body_hair::FILE);
        }
    }

    /// Records any body/genital hair change between `old` and `new` for `who`'s ped model and
    /// persists `body_hair.txt` immediately so startup, save loads, and character switches keep it.
    pub(crate) fn record_body_hair_edit(&mut self, g: &Game<'_>, who: ScriptHandle, old: &[Item], new: &[Item]) {
        let Some(model) = g.ped_from_handle(who).and_then(|p| p.model().ok()).map(|m| m.hash()) else { return };
        if model == 0 || self.pieces.is_empty() {
            return;
        }
        self.read_body_hair(g);
        let by_hash = &self.by_hash;
        let pieces = &self.pieces;
        let changed = self.body_hair.record_diff(model, old, new, |h| {
            by_hash
                .get(&h)
                .map(|&k| pieces[k].kind_hash)
                .or_else(|| body_hair::known_piece_kind(h))
                .or_else(|| catalog::kind_of_piece_fast(h))
        });
        if changed {
            self.write_body_hair(g);
            viper::log!(
                "appearance: saved body/genital hair for {:016X} ({} kind(s) persisted)",
                model,
                self.body_hair.count(model)
            );
        }
    }

    /// Updates `model`'s persisted body/genital hair state after wearing a full (non-clothing-only)
    /// preset so subsequent startup, save loads, and character switches keep the preset's hair.
    pub(crate) fn sync_body_hair_from_preset(&mut self, g: &Game<'_>, model: u64, preset: &Preset) {
        if model == 0 || self.pieces.is_empty() {
            return;
        }
        self.read_body_hair(g);
        let by_hash = &self.by_hash;
        let pieces = &self.pieces;
        let changed = self.body_hair.sync_from_full_preset(
            model,
            &preset.items,
            &preset.body_hair,
            |h| {
                by_hash
                    .get(&h)
                    .map(|&k| pieces[k].kind_hash)
                    .or_else(|| body_hair::known_piece_kind(h))
                    .or_else(|| catalog::kind_of_piece_fast(h))
            },
        );
        if changed {
            self.write_body_hair(g);
            viper::log!(
                "appearance: synced saved body/genital hair for {:016X} from preset '{}' ({} kind(s))",
                model,
                preset.name,
                self.body_hair.count(model)
            );
        }
    }

    fn clear_saved_body_hair(&mut self, g: &Game<'_>) {
        let model = self.subject_model(g);
        if model == 0 {
            return;
        }
        self.read_body_hair(g);
        let cleared_hair = self.body_hair.clear_model(model);
        if cleared_hair {
            self.write_body_hair(g);
        }
        let mut cleared_body = false;
        if let Some(slot) = self.active_lead_slot(Model::from_hash(model)) {
            self.read_profiles(g);
            if self.profiles.clear_saved_body(slot) {
                self.write_profiles(g);
                cleared_body = true;
            }
        }
        if cleared_hair || cleared_body {
            say(g, "Cleared saved body & genital hair overrides for this character");
        } else {
            say(g, "No saved body & genital hair for this character");
        }
    }

    /// Shaves / removes both genital hair (`0x8C8F_5410`) and body hair (`0xA228_CC57`, including
    /// Lucia's `0x1058_A252` pubic hair) immediately and persists `Removed` in `body_hair.txt`.
    fn shave_body_and_genital_hair(&mut self, g: &Game<'_>) {
        let model = self.subject_model(g);
        if model == 0 {
            return;
        }
        self.read_body_hair(g);
        if self.body_hair.set_shaved_genital_and_body(model) {
            self.write_body_hair(g);
        }
        self.hair_guard.reset();
        if let Ok((who, now)) = self.current(g) {
            let saved = self.body_hair.get(model).cloned().unwrap_or_default();
            let target = body_hair::apply_to_items(&now, &saved, |h| self.piece_kind_of(h), &[]);
            // Inside the native Safehouse Wardrobe, the onscreen preview/clone ped may still wear
            // Lucia's default `0x1058_A252` pubic hair even if `player_ped` is already shaved.
            let clone_needs_shave = target.is_none()
                && wardrobe_native::is_in_wardrobe()
                && self.wardrobe_clone_peds(g, who).into_iter().any(|ch| {
                    g.ped_from_handle(ch)
                        .and_then(|p| Outfit::of(g, &p).ok())
                        .is_some_and(|o| {
                            let c_items = o.items(g);
                            o.release(g);
                            body_hair::apply_to_items(&c_items, &saved, |h| self.piece_kind_of(h), &[])
                                .is_some()
                        })
                });
            if let Some(items) = target.or_else(|| clone_needs_shave.then(|| now.clone())) {
                if wardrobe_native::is_in_wardrobe() {
                    self.native_committed = Some((model, items.clone()));
                    self.native_preview_base = Some((who, items.clone()));
                }
                let _ = self.change_to_with_record(
                    g,
                    who,
                    &now,
                    items,
                    String::from("Shaved genital & body hair (persisted)"),
                    None,
                    false,
                    false,
                );
                return;
            }
        }
        say(g, "Genital & body hair shaved (persisted)");
    }

    /// Pure helper: strips all 40 MetaPed `BODY_SHAPE` morph kinds from `items` while keeping all
    /// clothing, hair, body hair, head/face, skin, nipples, genitals, makeup, tattoos, and piercings.
    fn strip_body_shape_items(&self, items: &[Item]) -> (Vec<Item>, usize) {
        let mut kept = Vec::with_capacity(items.len());
        let mut removed = 0usize;
        for &it in items {
            let is_shape = self.piece_kind_of(it.hash).is_some_and(is_body_shape_kind);
            if is_shape {
                removed += 1;
            } else {
                kept.push(it);
            }
        }
        (kept, removed)
    }

    /// Removes all worn MetaPed `bodyshape*` morph pieces from the current character (and from
    /// their saved `Body Only` profile in `profiles.txt`) so external CBBE / `vi_body` presets
    /// never flash or fight old Appearance Menu morph pieces saved on the ped.
    fn clear_body_shape_morphs(&mut self, g: &Game<'_>) {
        let model = self.subject_model(g);
        let mut cleared_profile = 0usize;
        if let Some(slot) = self.active_lead_slot(Model::from_hash(model)) {
            self.read_profiles(g);
            let old = &self.profiles.leads[slot].saved_body;
            if !old.is_empty() {
                let (cleaned, removed) = self.strip_body_shape_items(old);
                if removed > 0 {
                    self.profiles.leads[slot].saved_body = cleaned;
                    self.write_profiles(g);
                    cleared_profile = removed;
                }
            }
        }
        if let Ok((who, now)) = self.current(g) {
            let (cleaned, removed) = self.strip_body_shape_items(&now);
            if removed > 0 {
                viper::log!(
                    "appearance: cleared {removed} worn Body Shape morph piece(s) (and {cleared_profile} saved) for CBBE compatibility"
                );
                let _ = self.change_to_with_record(
                    g,
                    who,
                    &now,
                    cleaned,
                    format!("Cleared {removed} Body Shape morph(s) for CBBE"),
                    None,
                    false,
                    false,
                );
                return;
            }
        }
        if cleared_profile > 0 {
            say(
                g,
                &format!("Cleared {cleared_profile} saved Body Shape morph(s) for CBBE"),
            );
        } else {
            say(g, "No MetaPed Body Shape morphs worn (already clean for CBBE)");
        }
    }

    /// Number of kinds currently marked `|clothes` (`Moved from the body`) in `custom_names.txt`.
    fn moved_from_body_count(&self) -> usize {
        self.labels.values().filter(|l| l.1).count()
    }

    /// Builds the `Moved from the body` management page allowing one-click restore of all moved
    /// kinds or reverting individual kinds back to their original Body categories.
    fn moved_from_body_page(&mut self) -> Page {
        self.moved_kinds = self
            .labels
            .iter()
            .filter(|(_, l)| l.1)
            .map(|(&k, _)| k)
            .collect();
        let mut rows: Vec<Row> = Vec::new();
        if self.moved_kinds.is_empty() {
            rows.push(
                Row::action("No moved-from-body kinds in custom_names.txt")
                    .description("All body parts are already in their original Body categories."),
            );
        } else {
            let n = self.moved_kinds.len();
            rows.push(
                Row::action(format!("Restore ALL ({n}) back to Body"))
                    .detail("one click")
                    .description("Clears every '|clothes' override in custom_names.txt and refreshes the catalog so all moved pieces return to Body."),
            );
            for &kind in &self.moved_kinds {
                let orig_name = kinds::find(kind)
                    .map(|(_, at)| at)
                    .unwrap_or("Original Body category");
                let custom = self.labels.get(&kind).map(|l| l.0.as_str()).unwrap_or("");
                let label = if custom.is_empty() {
                    format!("Revert {orig_name}")
                } else {
                    format!("Revert '{custom}' -> {orig_name}")
                };
                rows.push(
                    Row::action(label)
                        .detail(format!("{kind:08X}"))
                        .description("Moves this kind back from Clothes ('Extras / Moved from the body') to Body."),
                );
            }
        }
        page(MOVED_FROM_BODY, "Moved from the body", rows)
    }

    /// Clears `|clothes` for `kind` in `self.labels` (removing the entry if its custom name is empty).
    fn clear_moved_flag_for(&mut self, kind: u32) -> bool {
        let Some(entry) = self.labels.get_mut(&kind) else { return false };
        if !entry.1 {
            return false;
        }
        entry.1 = false;
        if entry.0.is_empty() {
            self.labels.remove(&kind);
        }
        true
    }

    /// Clears `|clothes` for ALL moved kinds in `self.labels`, returning how many were reverted.
    fn clear_all_moved_flags(&mut self) -> usize {
        let kinds: Vec<u32> = self
            .labels
            .iter()
            .filter(|(_, l)| l.1)
            .map(|(&k, _)| k)
            .collect();
        let mut count = 0;
        for k in kinds {
            if self.clear_moved_flag_for(k) {
                count += 1;
            }
        }
        count
    }

    fn revert_moved_kind(&mut self, g: &Game<'_>, kind: u32) {
        if !self.clear_moved_flag_for(kind) {
            return;
        }
        let _ = self.write_labels(g);
        self.refresh(g, true);
        let orig = kinds::find(kind).map(|(_, at)| at).unwrap_or("Body");
        viper::log!("appearance: reverted moved-from-body kind {kind:08X} back to {orig}");
        say(g, &format!("Restored {orig} back to Body"));
    }

    fn revert_all_moved_kinds(&mut self, g: &Game<'_>) {
        let count = self.clear_all_moved_flags();
        if count == 0 {
            say(g, "No moved-from-body kinds to restore");
            return;
        }
        let _ = self.write_labels(g);
        self.refresh(g, true);
        viper::log!("appearance: restored {count} moved-from-body kind(s) back to Body");
        say(g, &format!("Restored {count} moved kind(s) back to Body"));
    }

    // --- Target character (`Current Player` / `Jason` / `Lucia`) & protagonist profiles ------

    pub(crate) fn lead_model_for(&self, slot: usize) -> Model {
        let lead = if slot == 0 { LEAD_MAN } else { LEAD_WOMAN };
        self.lead_redirects[slot].unwrap_or(lead)
    }

    pub(crate) fn read_profiles(&mut self, g: &Game<'_>) {
        if self.profiles_read {
            return;
        }
        self.profiles_read = true;
        let Ok(text) = g.read_mod_text(profile::FILE) else { return };
        self.profiles = ProfileStore::parse(&text);
        if self.profiles.has_any_pending() || self.profiles.has_any_saved_body() {
            viper::log!(
                "appearance: loaded protagonist profiles (Jason: staged={}, body={}; Lucia: staged={}, body={})",
                self.profiles.leads[0].staged.pending,
                self.profiles.leads[0].saved_body.len(),
                self.profiles.leads[1].staged.pending,
                self.profiles.leads[1].saved_body.len(),
            );
        }
    }

    pub(crate) fn write_profiles(&self, g: &Game<'_>) {
        let text = self.profiles.format();
        if let Err(e) = g.write_mod_file(profile::FILE, text.as_bytes()) {
            viper::log!("appearance: {} not saved: {e}", profile::FILE);
        }
    }

    pub(crate) fn update_saved_body_for_slot(&mut self, g: &Game<'_>, slot: usize, outfit: &[Item]) {
        if slot >= 2 || self.pieces.is_empty() {
            return;
        }
        self.read_profiles(g);
        let by_hash = &self.by_hash;
        let pieces = &self.pieces;
        let is_id = |h: u32| {
            by_hash.get(&h).map_or(true, |&k| {
                let p = &pieces[k];
                is_identity_piece(p.body, p.slot, p.kind)
            })
        };
        if self.profiles.update_saved_body(slot, outfit, is_id) {
            self.write_profiles(g);
            viper::log!(
                "appearance: saved Body Only profile for {} ({} body item(s))",
                if slot == 0 { "Jason" } else { "Lucia" },
                self.profiles.leads[slot].saved_body.len()
            );
        }
    }

    /// Snapshots the currently targeted protagonist's live body/morphs/hair when switching into
    /// `Body Only` mode so body persistence activates immediately even without pinning a preset.
    pub(crate) fn snapshot_current_body_if_lead(&mut self, g: &Game<'_>) {
        if self.pieces.is_empty() {
            return;
        }
        let slot = if let Some(s) = self.offline_slot {
            Some(s)
        } else {
            self.subject(g)
                .ok()
                .and_then(|p| p.model().ok())
                .and_then(|m| self.active_lead_slot(m))
        };
        let Some(slot) = slot else { return };
        if let Ok(items) = self.target_items(g) {
            if !items.is_empty() {
                self.update_saved_body_for_slot(g, slot, &items);
            }
        }
    }

    /// Records a manual live edit on Jason/Lucia (active player OR live companion):
    /// - Keeps `last_seen` up to date for offline inspection,
    /// - Updates `saved_body` when `Body Only` persistence mode is active,
    /// - Pauses a conflicting pinned preset on that ped handle so `persist_tick` won't undo live edits.
    fn record_live_profile_edit(&mut self, g: &Game<'_>, who: ScriptHandle, new_items: &[Item]) {
        let Some(model) = g.ped_from_handle(who).and_then(|p| p.model().ok()) else { return };
        let Some(slot) = self.active_lead_slot(model) else { return };
        self.read_profiles(g);
        self.profiles.leads[slot].last_seen = new_items.to_vec();
        if self.preset_mode == PresetMode::BodyOnly {
            self.update_saved_body_for_slot(g, slot, new_items);
        }
        if !self.preset_pins[slot].is_empty() && self.other == Some(who) {
            self.pin_paused_for[slot] = Some(who);
        }
    }

    /// Locates a live ped for protagonist `slot` (`0 = Jason`, `1 = Lucia`).
    /// Returns `Some((ped, is_active_player))`, or `None` if that protagonist is not currently spawned.
    fn find_protagonist_ped<'g>(&self, g: &'g Game<'_>, slot: usize) -> Option<(viper::Ped<'g>, bool)> {
        if let Ok(me) = g.player() {
            if me.is_alive() {
                if let Ok(m) = me.model() {
                    if self.active_lead_slot(m) == Some(slot) {
                        return Some((*me, true));
                    }
                }
            }
        }
        let want = self.lead_model_for(slot);
        let me_handle = g.player().ok().and_then(|p| p.entity().handle().ok());
        for ped in g.peds() {
            if !ped.is_alive() {
                continue;
            }
            if ped.entity().handle().ok() == me_handle {
                continue;
            }
            if ped.model().ok() == Some(want) {
                return Some((ped, false));
            }
        }
        None
    }

    /// Resolves `self.target` (`Current Player`, `Jason`, or `Lucia`) onto either the active player,
    /// the live nearby companion ped (`self.other`), or an offline staged profile (`self.offline_slot`).
    fn apply_target(&mut self, g: &Game<'_>) {
        self.leave_previews(g);
        match self.target {
            TargetCharacter::CurrentPlayer => {
                self.offline_slot = None;
            }
            TargetCharacter::Jason | TargetCharacter::Lucia => {
                let slot = self.target.lead_slot().unwrap_or(0);
                // Release any previously held other ped before switching targets.
                self.free_other(g);
                match self.find_protagonist_ped(g, slot) {
                    Some((_, true)) => {
                        self.other = None;
                        self.offline_slot = None;
                    }
                    Some((ped, false)) => {
                        self.other = ped.entity().handle().ok();
                        self.offline_slot = None;
                        self.hold_other(g);
                    }
                    None => {
                        self.other = None;
                        self.offline_slot = Some(slot);
                    }
                }
            }
        }
        self.fav_model = self.target_model(g).hash();
        self.rest_camera(g);
    }

    fn cycle_target(&mut self, g: &Game<'_>) {
        // Leaving a focused ambient NPC releases it cleanly.
        if self.target == TargetCharacter::CurrentPlayer && self.other.is_some() {
            self.free_other(g);
        }
        self.target = self.target.next();
        if self.target == TargetCharacter::CurrentPlayer {
            self.free_other(g);
        }
        self.apply_target(g);
        let detail = self.target_detail(g);
        say(g, &format!("Target: {detail}"));
    }

    /// Model hash of whoever is currently targeted (active player, live companion, focused NPC,
    /// or offline protagonist `Jason`/`Lucia`).
    pub(crate) fn target_model(&self, g: &Game<'_>) -> Model {
        if let Some(slot) = self.offline_slot {
            return self.lead_model_for(slot);
        }
        self.subject(g).and_then(|p| p.model()).unwrap_or(LEAD_MAN)
    }

    fn target_detail(&self, g: &Game<'_>) -> String {
        match self.target {
            TargetCharacter::CurrentPlayer => {
                if let Some(name) = self.other_name(g) {
                    format!("Focused ({name})")
                } else {
                    match g.player().ok().and_then(|p| p.model().ok()).and_then(|m| self.active_lead_slot(m)) {
                        Some(0) => String::from("Current Player (Jason)"),
                        Some(1) => String::from("Current Player (Lucia)"),
                        _ => String::from("Current Player"),
                    }
                }
            }
            TargetCharacter::Jason | TargetCharacter::Lucia => {
                let slot = self.target.lead_slot().unwrap_or(0);
                let name = self.target.name();
                if self.offline_slot == Some(slot) {
                    if self.profiles.leads[slot].staged.pending {
                        format!("{name} (offline, staged)")
                    } else {
                        format!("{name} (offline)")
                    }
                } else if self.other.is_some() {
                    format!("{name} (companion)")
                } else {
                    format!("{name} (active)")
                }
            }
        }
    }

    /// Returns the targeted character's current items (live ped outfit, or `last_seen` merged with
    /// pending `staged` edits when targeting an offline protagonist).
    pub(crate) fn target_items(&self, g: &Game<'_>) -> Result<Vec<Item>> {
        if let Some(slot) = self.offline_slot {
            let p = &self.profiles.leads[slot];
            let base = if !p.last_seen.is_empty() {
                p.last_seen.as_slice()
            } else {
                p.saved_body.as_slice()
            };
            let mut items = p.staged.apply_onto(
                base,
                |h| self.piece_kind_of(h),
                |h| self.is_identity_hash(h),
                &[],
            );
            let model = self.lead_model_for(slot).hash();
            if let Some(saved_hair) = self.body_hair.get(model) {
                if let Some(updated) = body_hair::apply_to_items(&items, saved_hair, |h| self.piece_kind_of(h), &[]) {
                    items = updated;
                }
            }
            return Ok(items);
        }
        Ok(self.current(g)?.1)
    }

    /// Stages a single piece or game outfit set onto an offline protagonist (`0 = Jason`, `1 = Lucia`).
    fn stage_choice_for_offline(&mut self, g: &Game<'_>, slot: usize, c: Choice) {
        self.read_profiles(g);
        self.read_body_hair(g);
        let who_name = if slot == 0 { "Jason" } else { "Lucia" };
        let model = self.lead_model_for(slot).hash();
        let label = self.label(c).to_string();
        match c {
            Choice::Piece(i, v) => {
                let p = &self.pieces[i];
                let item = Item { hash: p.hash, variant: p.variants[v] };
                let kind_hash = p.kind_hash;
                let is_body_piece = p.body;
                // Find any previously staged items in `added`/`full_items` replaced by this piece.
                let existing: Vec<Item> = self.profiles.leads[slot]
                    .staged
                    .full_items
                    .as_ref()
                    .unwrap_or(&self.profiles.leads[slot].staged.added)
                    .clone();
                let conflicts: Vec<u32> = existing
                    .iter()
                    .filter(|it| {
                        (self.replace || is_body_piece)
                            && self.by_hash.get(&it.hash).is_some_and(|&k| Self::replaces(p, &self.pieces[k]))
                    })
                    .map(|it| it.hash)
                    .collect();
                let body_kind = is_body_piece.then_some(kind_hash);
                self.profiles.leads[slot].staged.stage_add(item, body_kind, &conflicts);
                if body_hair::is_body_hair_kind(kind_hash) {
                    let by_hash = &self.by_hash;
                    let pieces = &self.pieces;
                    if self.body_hair.record_diff(model, &[], &[item], |h| by_hash.get(&h).map(|&k| pieces[k].kind_hash)) {
                        self.write_body_hair(g);
                    }
                }
                if self.preset_mode == PresetMode::BodyOnly && self.is_identity_hash(item.hash) {
                    if let Ok(merged) = self.target_items(g) {
                        self.update_saved_body_for_slot(g, slot, &merged);
                    }
                }
            }
            Choice::Set(i) => {
                let items: Vec<Item> = self.sets[i].items.iter().map(|&(hash, variant)| Item { hash, variant }).collect();
                let clothes: Vec<Item> = items.iter().copied().filter(|it| !self.is_identity_hash(it.hash)).collect();
                if !clothes.is_empty() {
                    self.profiles.leads[slot].staged.stage_clothing_preset(clothes, None);
                }
                let body_additions: Vec<(Item, Option<u32>)> = items
                    .iter()
                    .copied()
                    .filter(|it| self.is_identity_hash(it.hash))
                    .map(|it| (it, self.by_hash.get(&it.hash).map(|&k| self.pieces[k].kind_hash)))
                    .collect();
                for (it, body_kind) in body_additions {
                    self.profiles.leads[slot].staged.stage_add(it, body_kind, &[]);
                }
            }
        }
        self.write_profiles(g);
        self.last_pin_apply = 0;
        viper::log!("appearance: staged '{}' for offline {}", label, who_name);
        say(g, &format!("Staged for {who_name}: {label} (applies on spawn/switch)"));
    }

    /// Stages taking off / hiding a specific item hash on an offline protagonist.
    fn stage_remove_for_offline(&mut self, g: &Game<'_>, slot: usize, hash: u32, label: &str) {
        self.read_profiles(g);
        self.read_body_hair(g);
        let who_name = if slot == 0 { "Jason" } else { "Lucia" };
        let model = self.lead_model_for(slot).hash();
        let kind_opt = self.piece_kind_of(hash);
        self.profiles.leads[slot].staged.stage_remove(hash);
        if let Some(kind) = kind_opt.filter(|&k| body_hair::is_body_hair_kind(k)) {
            let by_hash = &self.by_hash;
            let pieces = &self.pieces;
            let old = [Item { hash, variant: 0 }];
            if self.body_hair.record_diff(model, &old, &[], |h| {
                if h == hash { Some(kind) } else { by_hash.get(&h).map(|&k| pieces[k].kind_hash) }
            }) {
                self.write_body_hair(g);
            }
        }
        if self.preset_mode == PresetMode::BodyOnly {
            if let Ok(merged) = self.target_items(g) {
                self.update_saved_body_for_slot(g, slot, &merged);
            }
        }
        self.write_profiles(g);
        self.last_pin_apply = 0;
        say(g, &format!("Staged removal for {who_name}: {label}"));
    }

    // --- Favorites ---------------------------------------------------------------------------

    fn read_favorites(&mut self, g: &Game<'_>) {
        if self.favorites_read {
            return;
        }
        self.favorites_read = true;
        let Ok(text) = g.read_mod_text(favorites::FILE) else { return };
        self.favorites = favorites::Favorites::parse(&text);
        let total = self.favorites.total_count();
        if total > 0 {
            viper::log!("appearance: loaded {total} favorite part(s) from {}", favorites::FILE);
        }
    }

    fn write_favorites(&self, g: &Game<'_>) {
        let text = self.favorites.format();
        if let Err(e) = g.write_mod_file(favorites::FILE, text.as_bytes()) {
            viper::log!("appearance: can't write {}: {e}", favorites::FILE);
        }
    }

    fn subject_model(&self, g: &Game<'_>) -> u64 {
        self.target_model(g).hash()
    }

    fn fav_style_idx(&self, p: &Piece) -> usize {
        self.favorites
            .variant(self.fav_model, p.hash)
            .and_then(|saved| p.variants.iter().position(|&v| v == saved))
            .unwrap_or(0)
    }

    fn toggle_favorite(&mut self, g: &Game<'_>, hash: u32, variant: u32) -> Option<favorites::ToggleResult> {
        let model = if self.fav_model != 0 { self.fav_model } else { self.subject_model(g) };
        if model == 0 || hash == 0 {
            return None;
        }
        self.fav_model = model;
        let label = self
            .by_hash
            .get(&hash)
            .map(|&k| self.pieces[k].label.clone())
            .unwrap_or_else(|| format!("Piece {hash:08X}"));
        let res = self.favorites.toggle(model, hash, variant);
        match res {
            favorites::ToggleResult::Added => {
                self.write_favorites(g);
                say(g, &format!("Added to Favorites: {label}"));
            }
            favorites::ToggleResult::Removed => {
                self.write_favorites(g);
                say(g, &format!("Removed from Favorites: {label}"));
            }
            favorites::ToggleResult::CapacityFull => {
                say(g, &format!("Favorites limit reached ({} per character)", favorites::MAX_PER_MODEL));
            }
        }
        Some(res)
    }

    /// Watches `Tab` (KB) and `Y` / `Triangle` (Xbox & DualSense) while the wardrobe screen is open.
    fn start_fav_watcher(&mut self, g: &Game<'_>) {
        self.fav_input.sync();
        if self.fav_watching {
            return;
        }
        self.fav_watching = true;
        let this = self.this.clone();
        g.every(33, move |g| {
            let Some(this) = this.upgrade() else { return Ok(Flow::Stop) };
            let Ok(mut w) = this.try_borrow_mut() else { return Ok(Flow::Continue) };
            if !w.menu_open || w.shop.is_none() || w.preview.is_none() {
                w.fav_watching = false;
                return Ok(Flow::Stop);
            }
            if !w.fav_input.poll_pressed() {
                return Ok(Flow::Continue);
            }
            let target = match (w.shop.as_ref(), w.preview.as_ref()) {
                (Some(shop), Some(p)) if shop.names.is_empty() && !shop.shown.is_empty() => match p.list.get(p.pos).copied() {
                    Some(Choice::Piece(k, v)) => w.pieces.get(k).map(|pc| (pc.hash, pc.variants[v])),
                    _ => None,
                },
                _ => None,
            };
            if let Some((hash, variant)) = target {
                w.toggle_favorite(g, hash, variant);
                w.redraw_shop_screen(g);
            }
            Ok(Flow::Continue)
        });
    }

    fn favorites_page(&mut self, g: &Game<'_>) -> Page {
        self.read_favorites(g);
        self.fav_model = self.subject_model(g);
        self.fav_clear_asked = false;
        let mut by_top: BTreeMap<(bool, &'static str), (usize, bool)> = BTreeMap::new();
        let mut total = 0usize;
        for p in self.pieces.iter().filter(|p| self.favorites.is_favorite(self.fav_model, p.hash)) {
            total += 1;
            let (step, deeper) = p.kind.split_once(SEP).map_or((p.kind, false), |x| (x.0, true));
            let c = by_top.entry((LAST.contains(&step), step)).or_default();
            c.0 += 1;
            c.1 |= deeper;
        }
        let mut rows = Vec::new();
        let mut to = Vec::new();
        if total > 0 {
            rows.push(
                Row::submenu("All favorites")
                    .detail(format!("{total}"))
                    .description("Every starred part for this character in one list. Select to wear; press Tab (KB) or Y/Triangle (controller) to unstar."),
            );
            to.push(FavRow::All);
            for ((_, step), (n, deeper)) in by_top {
                rows.push(Row::submenu(step).detail(format!("{n}")).description(about::section(step)));
                to.push(if deeper { FavRow::Section(step.to_string()) } else { FavRow::List(step.to_string()) });
            }
        } else {
            rows.push(
                Row::action("No favorites yet").description(
                    "While browsing clothes, body parts or Body shape, press Tab (KB) or Y/Triangle (controller) to star any part, or use 'Star from currently worn' below.",
                ),
            );
            to.push(FavRow::None);
        }
        rows.push(
            Row::submenu("Star from currently worn")
                .description("Toggle favorites on any clothing, hair, tattoo or body shape morph this character wears right now."),
        );
        to.push(FavRow::Worn);
        let saved_count = self.favorites.count(self.fav_model);
        if saved_count > 0 {
            rows.push(
                Row::submenu("Remove a favorite")
                    .detail(format!("{saved_count}"))
                    .description("Search your starred parts for this character and choose one to remove it."),
            );
            to.push(FavRow::Remove);
            rows.push(
                Row::action("Clear all favorites")
                    .description("Removes every favorite for this character (other characters keep theirs). Asks once more."),
            );
            to.push(FavRow::Clear);
        }
        self.fav_rows = to;
        page(FAVORITES, "Favorites", rows)
    }

    fn favorites_event(&mut self, g: &Game<'_>, menu: &mut Menu, row: usize) -> Result<()> {
        let Some(action) = self.fav_rows.get(row) else { return Ok(()) };
        let clear_clicked = matches!(action, FavRow::Clear);
        if !clear_clicked && self.fav_clear_asked {
            self.fav_clear_asked = false;
            let p = self.favorites_page(g);
            if let Some(cur) = menu.page_mut() {
                cur.set_rows(p.rows);
            }
        }
        match self.fav_rows.get(row) {
            Some(FavRow::All) => {
                (self.group, self.kind, self.exact) = (Group::Favorites, None, false);
                let rows = self.list_rows(g, "");
                if self.shown.is_empty() {
                    let updated = self.favorites_page(g);
                    if let Some(p) = menu.page_mut() {
                        p.set_rows(updated.rows);
                    }
                } else if self.use_shop_screen() && self.preview_on {
                    let list: Vec<Choice> = self.shown.iter().map(|&i| Choice::Piece(i, self.fav_style_idx(&self.pieces[i]))).collect();
                    if let Err(e) = self.open_shop(g, menu, list, None, "", Vec::new()) {
                        say(g, &format!("Can't do this: {e}"));
                    }
                } else {
                    menu.push(page(LIST, "Favorites", rows).with_search());
                }
            }
            Some(FavRow::Section(step)) => {
                let step = step.clone();
                let p = self.tree_page(g, Group::Favorites, &step, 0, &step);
                menu.push(p);
            }
            Some(FavRow::List(step)) => {
                let step = step.clone();
                (self.group, self.kind, self.exact) = (Group::Favorites, Some(step.clone()), false);
                let rows = self.list_rows(g, "");
                if self.use_shop_screen() && self.preview_on && !self.shown.is_empty() {
                    let list: Vec<Choice> = self.shown.iter().map(|&i| Choice::Piece(i, self.fav_style_idx(&self.pieces[i]))).collect();
                    if let Err(e) = self.open_shop(g, menu, list, None, &step, Vec::new()) {
                        say(g, &format!("Can't do this: {e}"));
                    }
                } else {
                    menu.push(page(LIST, step, rows).with_search());
                }
            }
            Some(FavRow::Worn) => {
                let (_, items) = self.current(g)?;
                self.fav_worn_items = items;
                menu.push(page(FAV_WORN, "Star worn parts", self.fav_worn_rows()));
            }
            Some(FavRow::Remove) => {
                menu.push(page(FAV_REMOVE, "Remove favorite", self.fav_remove_rows("")).with_search());
            }
            Some(FavRow::Clear) if !self.fav_clear_asked => {
                self.fav_clear_asked = true;
                let n = self.favorites.count(self.fav_model);
                if let Some(r) = menu.page_mut().and_then(|p| p.rows.get_mut(row)) {
                    r.label = format!("Clear {n} favorites: press Enter again");
                }
            }
            Some(FavRow::Clear) => {
                let cleared = self.favorites.clear_model(self.fav_model);
                self.fav_clear_asked = false;
                self.write_favorites(g);
                say(g, &format!("Cleared {cleared} favorite(s) for this character"));
                let updated = self.favorites_page(g);
                if let Some(p) = menu.page_mut() {
                    p.set_rows(updated.rows);
                }
            }
            Some(FavRow::None) | None => {}
        }
        Ok(())
    }

    fn fav_worn_rows(&self) -> Vec<Row> {
        if self.fav_worn_items.is_empty() {
            return alloc::vec![Row::action("Nothing worn").description("No pieces reported on this character.")];
        }
        self.fav_worn_items
            .iter()
            .map(|i| {
                let fav = self.favorites.is_favorite(self.fav_model, i.hash);
                let (base_label, detail) = match self.by_hash.get(&i.hash) {
                    Some(&k) => (self.pieces[k].label.clone(), leaf(self.pieces[k].kind)),
                    None => (format!("Unknown {:08X}", i.hash), "unknown"),
                };
                let label = if fav { format!("* {base_label}") } else { base_label };
                Row::action(label)
                    .detail(detail)
                    .description(format!("Toggle favorite. ID {:08X} {:08X}", i.hash, i.variant))
            })
            .collect()
    }

    fn fav_remove_rows(&mut self, query: &str) -> Vec<Row> {
        let items: Vec<favorites::Favorite> = self.favorites.list(self.fav_model).to_vec();
        self.fav_remove_shown.clear();
        let mut rows = Vec::new();
        for f in items {
            let (label, detail, haystack) = match self.by_hash.get(&f.hash) {
                Some(&k) => {
                    let p = &self.pieces[k];
                    (p.label.clone(), leaf(p.kind).to_string(), p.haystack.clone())
                }
                None => (format!("Piece {:08X}", f.hash), String::new(), format!("{:08x}", f.hash)),
            };
            if !matches(&haystack, query) {
                continue;
            }
            self.fav_remove_shown.push(f.hash);
            rows.push(
                Row::action(format!("* {label}"))
                    .detail(detail)
                    .description(format!("Choose to remove from Favorites. ID {:08X} {:08X}", f.hash, f.variant)),
            );
        }
        if rows.is_empty() {
            rows.push(Row::action("No favorites match").description("Press Backspace to go back."));
        }
        rows
    }

    /// Finds what the player typed: `ID`, `ID STYLE` or the game's internal name.
    fn find_id(&self, text: &str) -> Option<Choice> {
        let mut words = text.split(|c: char| c.is_whitespace() || c == ':').filter(|w| !w.is_empty());
        let id = words.next()?;
        let style = words.next();
        let hashes = [hex(id), id.parse::<u32>().ok(), Some(catalog::name_hash(id))];
        for h in hashes.into_iter().flatten() {
            if let Some(&i) = self.by_hash.get(&h) {
                let vs = &self.pieces[i].variants;
                let v = match style {
                    None => 0,
                    Some(s) => hex(s)
                        .and_then(|h| vs.iter().position(|v| *v == h))
                        .or_else(|| s.parse::<usize>().ok().and_then(|n| n.checked_sub(1)).filter(|n| *n < vs.len()))?,
                };
                return Some(Choice::Piece(i, v));
            }
            if let Some(i) = self.sets.iter().position(|s| s.hash == h) {
                return Some(Choice::Set(i));
            }
        }
        None
    }

    fn ask_id(&mut self, g: &Game<'_>) -> Result<()> {
        let this = self.this.clone();
        let other = self.other;
        let offline = self.offline_slot;
        g.ask_text("Type an ID", "", move |g, answer| {
            let (Some(text), Some(this)) = (answer, this.upgrade()) else { return Ok(()) };
            let mut w = this.borrow_mut();
            let Some(c) = w.find_id(&text) else {
                say(g, &format!("The game has no clothing with the ID {}", text.trim()));
                return Ok(());
            };
            if let Some(slot) = offline {
                w.stage_choice_for_offline(g, slot, c);
                return Ok(());
            }
            let now = core::mem::replace(&mut w.other, other);
            let r = w.current(g);
            w.other = now;
            let (who, base) = r?;
            let (items, what) = (w.with(&base, c), format!("Wearing: {}", w.label(c)));
            w.change(g, who, &base, items, what);
            Ok(())
        })
    }

    fn build_main_page(&mut self, g: &Game<'_>) -> Page {
        let title = match self.target {
            TargetCharacter::Jason => "Appearance: Jason",
            TargetCharacter::Lucia => "Appearance: Lucia",
            TargetCharacter::CurrentPlayer => self.other_name(g).unwrap_or("Appearance"),
        };
        let mut page = self.branch_page(MAIN, title);
        let target_detail = self.target_detail(g);
        if let Some(r) = page.rows.iter_mut().zip(MAIN_ROWS).find(|(_, b)| b.0 == Go::Target).map(|(r, _)| r) {
            r.detail = target_detail;
        }
        let (detail, what, path) = self.status_text(g);
        self.current_path = path;
        if let Some(r) = page.rows.iter_mut().zip(MAIN_ROWS).find(|(_, b)| b.0 == Go::Current).map(|(r, _)| r) {
            r.detail = detail;
            r.description = what;
        }
        let fav_count = self.favorites.count(self.fav_model);
        if fav_count > 0 {
            if let Some(r) = page.rows.iter_mut().zip(MAIN_ROWS).find(|(_, b)| b.0 == Go::Favorites).map(|(r, _)| r) {
                r.detail = format!("{fav_count}");
            }
        }
        page
    }

    // --- Continuous Native Body Sliders & CBBE Compatibility ---------------------------------

    pub(crate) fn read_sliders(&mut self, g: &Game<'_>) {
        if self.sliders.loaded {
            return;
        }
        self.sliders.loaded = true;
        if let Ok(text) = g.read_mod_text(sliders::FILE) {
            if self.sliders.load_text(&text) {
                self.write_sliders(g);
            }
        } else {
            self.sliders.sync_atomics();
        }
        wardrobe_native::set_enabled(self.sliders.native_wardrobe);
        self.sync_shave_block();
    }

    fn write_sliders(&self, g: &Game<'_>) {
        let _ = g.write_mod_file(sliders::FILE, self.sliders.format_text().as_bytes());
    }

    /// Resolves which protagonist slider slot (`0 = Jason`, `1 = Lucia`) is being edited.
    fn slider_slot(&self, g: &Game<'_>) -> usize {
        if let Some(slot) = self.offline_slot.or_else(|| self.target.lead_slot()) {
            return slot;
        }
        if let Ok(me) = self.subject(g) {
            if let Ok(m) = me.model() {
                if let Some(slot) = self.active_lead_slot(m) {
                    return slot;
                }
            }
        }
        self.last_lead_slot.min(1)
    }

    /// Applies the active continuous sliders for `slot` (`0 = Jason`, `1 = Lucia`) directly onto
    /// any matching live ped (active player or spawned companion) at 60 FPS with zero outfit rebuild.
    pub(crate) fn apply_sliders_now(&self, g: &Game<'_>, slot: usize) -> (bool, bool) {
        if self.sliders.cbbe_yielding() {
            return (false, false);
        }
        let lead_model = if slot == 0 { LEAD_MAN } else { LEAD_WOMAN };
        let target_model = self.lead_redirects[slot].unwrap_or(lead_model);
        let is_male = slot == 0;
        let profile = &self.sliders.leads[slot];
        let mut applied = (false, false);
        if let Ok(me) = g.player() {
            if me.is_alive() && me.model().ok().is_some_and(|m| m == lead_model || m == target_model) {
                let res = sliders::apply_to_ped(me.entity().address(), is_male, self.sliders.uncapped, profile);
                applied.0 |= res.0;
                applied.1 |= res.1;
            }
        }
        for ped in g.peds() {
            if !ped.is_alive() {
                continue;
            }
            if ped.model().ok().is_some_and(|m| m == lead_model || m == target_model) {
                let res = sliders::apply_to_ped(ped.entity().address(), is_male, self.sliders.uncapped, profile);
                applied.0 |= res.0;
                applied.1 |= res.1;
            }
        }
        applied
    }

    /// Periodic slider re-apply for live leads (covers transitions where `ApplyBodyshape` didn't fire).
    pub(crate) fn reapply_live_sliders(&mut self, g: &Game<'_>) {
        if self.sliders.cbbe_yielding() {
            return;
        }
        for slot in 0..2 {
            if !self.sliders.leads[slot].is_empty() {
                let (e_ok, r_ok) = self.apply_sliders_now(g, slot);
                if (e_ok || r_ok) && !self.slider_apply_logged[slot] {
                    self.slider_apply_logged[slot] = true;
                    let who = if slot == 0 { "Jason" } else { "Lucia" };
                    viper::log!(
                        "sliders: live apply on {who} (expr={e_ok}, rig={r_ok}, channels={}, hook_applies={})",
                        self.sliders.leads[slot].values.len(),
                        sliders::hook_apply_count()
                    );
                }
            }
        }
    }

    fn body_sliders_page(&self, g: &Game<'_>) -> Page {
        let slot = self.slider_slot(g);
        let who = if slot == 0 { "Jason" } else { "Lucia" };
        let lead = &self.sliders.leads[slot];
        let yielding = self.sliders.cbbe_yielding();
        let active_n = lead.values.len();
        let status_detail = if yielding {
            String::from("Yielding to CBBE/vi_body")
        } else if !lead.active_preset.is_empty() {
            lead.active_preset.clone()
        } else if active_n > 0 {
            format!("{active_n} active")
        } else {
            String::from("Vanilla stock")
        };
        let mut rows = alloc::vec![
            Row::submenu("CBBE / VICBBE presets")
                .detail(status_detail)
                .description(if yielding {
                    "CBBE / External Body Mod compatibility is yielding body morphs. Switch compat to Off in Settings to drive sliders from Appearance Menu."
                } else {
                    "Built-in presets plus standalone VICBBE (.json) & BodySlide (.xml) presets from cbbe_presets/ or body_studio/presets/."
                }),
            Row::toggle("Uncapped slider range", self.sliders.uncapped)
                .description("Off: safe standard range (-1.0 to +1.0). On: extended BodySlide range (-1.5 to +2.2)."),
            Row::action("Skin Normal / Abs Tier")
                .detail(lead.normal_tier.label())
                .description("Cycles native GTA VI sculpted skin normals (Auto / Smooth / Athletic / Six-Pack Abs / Heavy) on Lucia, Jason, Mandy & Vicky."),
        ];
        for cat in sliders::SliderCategory::ALL {
            let count = sliders::CHANNELS
                .iter()
                .filter(|c| c.category == cat && if slot == 0 { c.male } else { c.female })
                .count();
            let modified = sliders::CHANNELS
                .iter()
                .filter(|c| c.category == cat && lead.get(c.id).abs() >= 0.005)
                .count();
            let detail = if modified > 0 {
                format!("{modified}/{count} edited")
            } else {
                format!("{count}")
            };
            rows.push(Row::submenu(cat.label()).detail(detail).description(cat.description()));
        }
        rows.push(
            Row::submenu("OBody: NPC Switcher & Settings")
                .detail(format!("{:.0}m · {} saved", self.obody_cfg.max_target_dist_m, self.obody_cfg.npc_model_assignments.len()))
                .description("Configure VI OBody Live (stare-at-NPC targeting, Max Stare Range 6–20 m, Hold NPC Still, controller combo, World Auto-Distribution, and saved NPC models)."),
        );
        rows.push(
            Row::action("OBody: Undress / Redress Stared NPC")
                .detail("Toggle")
                .description("Strips clothing off the NPC you are looking at (or closest within range) so you can inspect their body, and restores their exact original outfit on Redress."),
        );
        rows.push(
            Row::action("Reset all sliders to Stock")
                .detail(who)
                .description("Clears all continuous body slider overrides for this character and restores vanilla stock shape."),
        );
        page(BODY_SLIDERS, &format!("Body sliders: {who}"), rows)
    }

    /// Discovers every existing `<runtime>\mods\body_studio` folder across:
    /// 1) `<exe_dir>\mods\body_studio`
    /// 2) `<parent(exe_dir)>\mods\body_studio` (handles VIper `.viper-rt-*` patched subfolders)
    /// 3) Sibling runtime folders under `<parent(exe_dir)>` and `<parent(parent(exe_dir))>`
    ///    (e.g. `X:\gta 6 runtimes\vodka-BBC\mods\body_studio` when running `vodka-hotcofvie`).
    #[cfg(all(not(test), target_os = "windows", target_arch = "x86_64"))]
    fn discover_bbc_body_studio_dirs() -> Vec<viper_rt::sys::WidePath> {
        let exe_dir = viper_rt::sys::exe_dir();
        let (direct_roots, containers) = obody::bbc_search_bases(&exe_dir);
        let mut seen: Vec<String> = Vec::new();
        let mut out: Vec<viper_rt::sys::WidePath> = Vec::new();
        let mut try_push = |p: viper_rt::sys::WidePath| {
            if viper_rt::sys::is_dir(&p) {
                let key = obody::u16_path_display(p.units()).to_ascii_lowercase();
                if !seen.iter().any(|s| s == &key) {
                    seen.push(key);
                    out.push(p);
                }
            }
        };
        for root in &direct_roots {
            try_push(viper_rt::sys::WidePath::join(&[root.as_slice()], "mods\\body_studio"));
        }
        for cont in &containers {
            let cont_wp = viper_rt::sys::WidePath::join(&[cont.as_slice()], "");
            if let Some(entries) = viper_rt::sys::list_dir(&cont_wp) {
                for e in entries {
                    if !e.is_dir || e.name.starts_with(".viper-rt") || e.name.starts_with('.') {
                        continue;
                    }
                    let tail = format!("{}\\mods\\body_studio", e.name);
                    try_push(viper_rt::sys::WidePath::join(&[cont.as_slice()], &tail));
                }
            }
        }
        out
    }

    #[cfg(not(all(not(test), target_os = "windows", target_arch = "x86_64")))]
    fn discover_bbc_body_studio_dirs() -> Vec<viper_rt::sys::WidePath> {
        Vec::new()
    }

    /// Non-destructively copies any `.json` / `.xml` presets found in BBC/VICBBE
    /// `mods\body_studio\presets\` folders into `mods\viper_appearance_menu\cbbe_presets\`
    /// without overwriting existing user presets.
    fn migrate_bbc_presets_once(&mut self, g: &Game<'_>) {
        if self.bbc_presets_migrated {
            return;
        }
        self.bbc_presets_migrated = true;
        let bs_dirs = Self::discover_bbc_body_studio_dirs();
        for bs_dir in bs_dirs {
            let presets_dir = viper_rt::sys::WidePath::join(&[bs_dir.units()], "presets");
            let Some(entries) = viper_rt::sys::list_dir(&presets_dir) else {
                continue;
            };
            let mut imported = 0usize;
            for e in entries {
                if e.is_dir {
                    continue;
                }
                let lower = e.name.to_ascii_lowercase();
                if !lower.ends_with(".json") && !lower.ends_with(".xml") {
                    continue;
                }
                let dest_rel = format!("cbbe_presets/{}", e.name);
                if g.read_mod_file(&dest_rel).is_ok() {
                    continue;
                }
                let src_path = viper_rt::sys::WidePath::join(&[presets_dir.units()], &e.name);
                if let Some(bytes) = viper_rt::sys::read_file(&src_path, 512 * 1024) {
                    if g.write_mod_file(&dest_rel, &bytes).is_ok() {
                        imported += 1;
                    }
                }
            }
            if imported > 0 {
                let src_disp = obody::u16_path_display(presets_dir.units());
                viper::log!(
                    "presets: imported {imported} preset(s) from {src_disp} into cbbe_presets/"
                );
            }
        }
    }

    fn load_vicbbe_presets(&mut self, g: &Game<'_>) {
        let first_pass = !self.bbc_presets_migrated;
        self.migrate_bbc_presets_once(g);
        self.vicbbe_presets.clear();
        let mut seen: Vec<String> = Vec::new();
        let mut push_file = |name: &str, text: String| {
            let lower = name.to_ascii_lowercase();
            let stem = name
                .rsplit_once('.')
                .map(|(s, _)| s)
                .unwrap_or(name);
            let parsed = if lower.ends_with(".json") {
                sliders::parse_vicbbe_json(&text, stem)
            } else if lower.ends_with(".xml") {
                sliders::parse_bodyslide_xml(&text, stem)
            } else {
                None
            };
            if let Some(preset) = parsed {
                let key = preset.name.to_ascii_lowercase();
                if !seen.iter().any(|s| s == &key) {
                    seen.push(key);
                    self.vicbbe_presets.push(preset);
                }
            }
        };
        if let Ok(files) = g.mod_files("cbbe_presets") {
            for entry in files {
                if !entry.is_dir {
                    let rel = format!("cbbe_presets/{}", entry.name);
                    if let Ok(text) = g.read_mod_text(&rel) {
                        push_file(&entry.name, text);
                    }
                }
            }
        }
        if let Ok(files) = g.other_mod_files("body_studio", "presets") {
            for entry in files {
                if !entry.is_dir {
                    let rel = format!("presets/{}", entry.name);
                    if let Ok(text) = g.read_other_mod_text("body_studio", &rel) {
                        push_file(&entry.name, text);
                    }
                }
            }
        }
        self.vicbbe_presets
            .sort_by(|a, b| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()));
        if first_pass && !self.vicbbe_presets.is_empty() {
            viper::log!(
                "presets: {} user VICBBE/BodySlide preset(s) ready in cbbe_presets/",
                self.vicbbe_presets.len()
            );
        }
    }

    fn slider_presets_page(&mut self, g: &Game<'_>) -> Page {
        self.load_vicbbe_presets(g);
        let slot = self.slider_slot(g);
        let is_male = slot == 0;
        let active = self.sliders.leads[slot].active_preset.clone();
        let mut rows: Vec<Row> = alloc::vec![
            Row::action("Save Current Sliders as Custom VICBBE Preset")
                .detail(".json")
                .description("Saves your current sliders & Skin Normal Tier as a standalone VICBBE .json preset in mods/viper_appearance_menu/cbbe_presets/."),
        ];
        for p in sliders::STARTER_PRESETS.iter().filter(|p| p.is_male == is_male) {
            let mut r = Row::action(p.name).description(p.description);
            if active == p.name {
                r = r.detail("Active");
            } else if p.normal_tier != sliders::NormalTier::Auto {
                r = r.detail(p.normal_tier.as_key());
            }
            rows.push(r);
        }
        for p in self.vicbbe_presets.iter().filter(|p| p.is_male == is_male) {
            let tag = if p.is_male { "VICBBE Male" } else { "VICBBE" };
            let detail = if active == p.name {
                String::from("Active")
            } else {
                format!("{tag} · {}", p.normal_tier.as_key())
            };
            let desc = format!(
                "Standalone preset ({} channels, normals: {}). Drop .json or BodySlide .xml files in mods/viper_appearance_menu/cbbe_presets/.",
                p.morphs.len(),
                p.normal_tier.label()
            );
            rows.push(Row::action(&p.name).detail(detail).description(desc));
        }
        page(SLIDER_PRESETS, "CBBE / VICBBE presets", rows)
    }

    fn slider_cat_page(&mut self, g: &Game<'_>, cat: sliders::SliderCategory) -> Page {
        self.slider_cat = cat;
        let slot = self.slider_slot(g);
        let is_male = slot == 0;
        let lead = &self.sliders.leads[slot];
        let uncapped = self.sliders.uncapped;
        self.slider_channels = sliders::CHANNELS
            .iter()
            .enumerate()
            .filter(|(_, c)| c.category == cat && if is_male { c.male } else { c.female })
            .map(|(i, _)| i)
            .collect();
        let rows: Vec<Row> = self
            .slider_channels
            .iter()
            .map(|&idx| {
                let ch = &sliders::CHANNELS[idx];
                let (lo, hi) = ch.range(uncapped);
                let val = lead.get(ch.id).clamp(lo, hi);
                Row::submenu(ch.label)
                    .detail(format!("{val:+.2}"))
                    .description(format!("Range {lo:+.1} to {hi:+.1}. Select to adjust live in real time."))
            })
            .collect();
        page(SLIDER_CAT, cat.label(), rows)
    }

    fn slider_edit_page(&self, g: &Game<'_>, idx: usize) -> Page {
        let ch = &sliders::CHANNELS[idx];
        let slot = self.slider_slot(g);
        let (lo, hi) = ch.range(self.sliders.uncapped);
        let val = self.sliders.leads[slot].get(ch.id).clamp(lo, hi);
        let val_text = format!("{val:+.2}");
        let range_desc = format!("Current: {val:+.2} (range {lo:+.1}..{hi:+.1}). Applies live at 60 FPS with zero outfit rebuild.");
        let rows = alloc::vec![
            Row::action("Increase +0.10").detail(val_text.clone()).description(range_desc.clone()),
            Row::action("Decrease -0.10").detail(val_text.clone()).description(range_desc.clone()),
            Row::action("Increase +0.05 (fine)").detail(val_text.clone()).description(range_desc.clone()),
            Row::action("Decrease -0.05 (fine)").detail(val_text.clone()).description(range_desc.clone()),
            Row::action("Increase +0.25 (fast)").detail(val_text.clone()).description(range_desc.clone()),
            Row::action("Decrease -0.25 (fast)").detail(val_text.clone()).description(range_desc.clone()),
            Row::action("Reset to 0.00").detail(val_text).description("Returns this single channel to vanilla stock (0.00)."),
        ];
        page(SLIDER_EDIT, ch.label, rows)
    }

    fn body_sliders_event(&mut self, g: &Game<'_>, menu: &mut Menu, row: usize) -> Result<()> {
        match row {
            0 => {
                let p = self.slider_presets_page(g);
                menu.push(p);
            }
            1 => {} // toggle handled in Event::Toggled
            2 => {
                let slot = self.slider_slot(g);
                let next = self.sliders.leads[slot].normal_tier.next();
                self.sliders.leads[slot].normal_tier = next;
                self.sliders.sync_atomics();
                self.write_sliders(g);
                let who = if slot == 0 { "Jason" } else { "Lucia / Female" };
                say(g, &format!("{who} Skin Normals: {} (re-equip/refresh body to see immediately)", next.label()));
                let updated = self.body_sliders_page(g);
                if let Some(p) = menu.page_mut() {
                    p.set_rows(updated.rows);
                }
            }
            r if r >= 3 && r < 3 + sliders::SliderCategory::ALL.len() => {
                let cat = sliders::SliderCategory::ALL[r - 3];
                let p = self.slider_cat_page(g, cat);
                menu.push(p);
            }
            r if r == 3 + sliders::SliderCategory::ALL.len() => {
                // OBody: NPC Switcher & Settings (1:1 VI CBBE v1.2.0 in-game settings).
                menu.push(self.obody_settings_page());
            }
            r if r == 4 + sliders::SliderCategory::ALL.len() => {
                self.toggle_undress_closest_npc(g);
            }
            _ => {
                let slot = self.slider_slot(g);
                self.sliders.leads[slot].clear();
                self.sliders.sync_atomics();
                self.write_sliders(g);
                let _ = self.apply_sliders_now(g, slot);
                let who = if slot == 0 { "Jason" } else { "Lucia" };
                say(g, &format!("Reset {who}'s body sliders to Stock"));
                let updated = self.body_sliders_page(g);
                if let Some(p) = menu.page_mut() {
                    p.set_rows(updated.rows);
                }
            }
        }
        Ok(())
    }

    // --- 1:1 VI CBBE v1.2.0 `VI OBody` (Camera-Stare Targeting, Live Floating List & obody.json) --

    fn read_obody_config(&mut self, g: &Game<'_>) {
        let raw = g
            .read_mod_file("../body_studio/obody.json")
            .ok()
            .or_else(|| g.read_mod_file("obody.json").ok());
        if let Some(bytes) = raw {
            if let Ok(text) = core::str::from_utf8(&bytes) {
                let cfg = obody::parse_obody_json(text);
                self.obody_pad_hold = obody::parse_pad_button(&cfg.pad_hold);
                self.obody_pad_press = obody::parse_pad_button(&cfg.pad_press);
                self.sliders.obody_world_auto = cfg.auto_distribute;
                self.sliders.sync_atomics();
                self.obody_cfg = cfg;
                viper::log!(
                    "obody: loaded obody.json (range={:.0}m, hold_still={}, auto_dist={}, saved_models={})",
                    self.obody_cfg.max_target_dist_m,
                    self.obody_cfg.hold_npc_still,
                    self.obody_cfg.auto_distribute,
                    self.obody_cfg.npc_model_assignments.len(),
                );
            }
        }
        // Non-destructively import any saved NPC model assignments from BBC's `mods\body_studio\obody.json`
        // across runtime / `.viper-rt-*` parent / sibling runtime folders.
        let mut imported_models = 0usize;
        for bs_dir in Self::discover_bbc_body_studio_dirs() {
            let ob_path = viper_rt::sys::WidePath::join(&[bs_dir.units()], "obody.json");
            if let Some(bytes) = viper_rt::sys::read_file(&ob_path, 512 * 1024) {
                if let Ok(text) = core::str::from_utf8(&bytes) {
                    let ext = obody::parse_obody_json(text);
                    let mut from_here = 0usize;
                    for (model_key, slug) in ext.npc_model_assignments {
                        if !self.obody_cfg.npc_model_assignments.contains_key(&model_key) {
                            self.obody_cfg.npc_model_assignments.insert(model_key, slug);
                            from_here += 1;
                            imported_models += 1;
                        }
                    }
                    if from_here > 0 {
                        let disp = obody::u16_path_display(ob_path.units());
                        viper::log!(
                            "obody: imported {from_here} saved NPC model assignment(s) from {disp}"
                        );
                    }
                }
            }
        }
        if imported_models > 0 {
            self.write_obody_config(g);
        }
    }

    fn write_obody_config(&self, g: &Game<'_>) {
        let json = obody::serialize_obody_json(&self.obody_cfg);
        let _ = g.write_mod_file("../body_studio/obody.json", json.as_bytes());
        let _ = g.write_mod_file("obody.json", json.as_bytes());
    }

    /// Scans all live peds within `max_target_dist_m`, scoring stared NPCs in the camera view cone
    /// first (`obody::score_gaze_segment`), then closest fallback NPCs, and finally self-targeting.
    fn find_obody_targets(&self, g: &Game<'_>) -> Vec<ObodyNpcTarget> {
        let Ok(me) = g.player() else { return Vec::new() };
        let Ok(mp) = me.position() else { return Vec::new() };
        let my_addr = me.entity().address();
        let cam = g.gameplay_camera();
        let cam_pos = [cam.position.x, cam.position.y, cam.position.z];
        let cam_fwd = obody::camera_forward(cam.rotation.pitch, cam.rotation.yaw);
        let max_d = self.obody_cfg.max_target_dist_m.clamp(6.0, 20.0);

        let mut stared: Vec<(f32, ObodyNpcTarget)> = Vec::new();
        let mut nearby_fallback: Vec<(f32, ObodyNpcTarget)> = Vec::new();
        let mut seen_addrs: Vec<usize> = Vec::new();

        // 1. Verbatim `VICBBE` `camManager::PropagateFrame` + `WorldProbe` LOS stared-NPC lock!
        if let Some(t) = obody_target::find_stared_npc(max_d, true) {
            if let Some(h) = g
                .peds()
                .into_iter()
                .find(|p| p.entity().address() == t.ped)
                .and_then(|p| p.entity().handle().ok())
            {
                seen_addrs.push(t.ped);
                stared.push((
                    -1.0,
                    ObodyNpcTarget {
                        handle: h,
                        addr: t.ped,
                        dist_m: 1.0,
                        is_male: t.is_male,
                        is_player: false,
                        model_hash: t.model_key,
                        display_name: t.display_name,
                    },
                ));
            }
        }

        for ped in g.peds() {
            if !ped.is_alive() {
                continue;
            }
            let addr = ped.entity().address();
            if addr < 0x1_0000 || addr == my_addr || seen_addrs.contains(&addr) {
                continue;
            }
            let Ok(pp) = ped.position() else { continue };
            let dx = pp.x - mp.x;
            let dy = pp.y - mp.y;
            let dz = pp.z - mp.z;
            let d_player = sqrtf_approx(dx * dx + dy * dy + dz * dz);
            if d_player > max_d + 2.0 {
                continue;
            }
            let Ok(handle) = ped.entity().handle() else { continue };
            let model = ped.model().ok().unwrap_or(Model::from_hash(0));
            let is_female = catalog::is_female(sets::archetype_of(model)).unwrap_or(true);
            let is_male = !is_female;
            let model_hash = model.hash();
            let display_name = obody::friendly_ped_name(model_hash, is_male, false);

            let seg_a = [pp.x, pp.y, pp.z];
            let seg_b = [pp.x, pp.y, pp.z + 0.72];
            if let Some((score, dist_m)) =
                obody::score_gaze_segment(cam_pos, cam_fwd, seg_a, seg_b, max_d)
            {
                stared.push((
                    score,
                    ObodyNpcTarget {
                        handle,
                        addr,
                        dist_m,
                        is_male,
                        is_player: false,
                        model_hash,
                        display_name,
                    },
                ));
            } else if d_player <= max_d {
                nearby_fallback.push((
                    d_player,
                    ObodyNpcTarget {
                        handle,
                        addr,
                        dist_m: d_player,
                        is_male,
                        is_player: false,
                        model_hash,
                        display_name,
                    },
                ));
            }
        }

        stared.sort_by(|a, b| a.0.total_cmp(&b.0));
        nearby_fallback.sort_by(|a, b| a.0.total_cmp(&b.0));

        let mut out: Vec<ObodyNpcTarget> = stared.into_iter().map(|(_, t)| t).collect();
        for (_, t) in nearby_fallback.into_iter().take(4) {
            out.push(t);
        }
        // Append self-target (Lucia / Mandy / Vicki / Jason) as fallback or Switch Target option.
        if let Ok(handle) = me.entity().handle() {
            let model = me.model().ok().unwrap_or(Model::from_hash(0));
            let is_male = model.hash() == LEAD_MAN.hash();
            out.push(ObodyNpcTarget {
                handle,
                addr: my_addr,
                dist_m: 0.0,
                is_male,
                is_player: true,
                model_hash: model.hash(),
                display_name: obody::friendly_ped_name(model.hash(), is_male, true),
            });
        }
        out
    }

    fn release_held_obody_npc(&mut self, g: &Game<'_>) {
        if let Some(who) = self.obody_held_npc.take() {
            if let Some(ped) = g.ped_from_handle(who) {
                if let Ok(t) = ped.stand_still(Some(1)) {
                    t.cancel(g);
                }
            }
        }
    }

    fn hold_obody_target_if_enabled(&mut self, g: &Game<'_>, t: &ObodyNpcTarget) {
        self.release_held_obody_npc(g);
        if self.obody_cfg.hold_npc_still && !t.is_player {
            if let Some(ped) = g.ped_from_handle(t.handle) {
                let _ = ped.stand_still(None);
                self.obody_held_npc = Some(t.handle);
            }
        }
    }

    fn current_sliders_for_target(&self, t: &ObodyNpcTarget) -> sliders::CharacterSliders {
        if t.is_player {
            let slot = if t.is_male { 0 } else { 1 };
            self.sliders.leads[slot].clone()
        } else {
            self.obody_npc_sliders
                .get(&t.addr)
                .map(|(_, s)| s.clone())
                .unwrap_or_default()
        }
    }

    fn start_obody_session(&mut self, g: &Game<'_>) {
        self.obody_candidates = self.find_obody_targets(g);
        self.obody_candidate_idx = 0;
        self.obody_target = self.obody_candidates.first().cloned();
        self.obody_active_slug.clear();
        if let Some(t) = self.obody_target.clone() {
            let prev = self.current_sliders_for_target(&t);
            self.obody_preview_base = Some((t.addr, t.is_male, prev));
            self.hold_obody_target_if_enabled(g, &t);
        } else {
            self.obody_preview_base = None;
        }
    }

    fn close_obody_session(&mut self, g: &Game<'_>) {
        if let Some((addr, is_male, prev)) = self.obody_preview_base.take() {
            let _ = sliders::apply_to_ped(addr, is_male, self.sliders.uncapped, &prev);
        }
        self.release_held_obody_npc(g);
    }

    fn trigger_obody_live_popup(&mut self, g: &Game<'_>) {
        if sliders::external_body_mod_detected() {
            return;
        }
        if obody_gdl::is_open() {
            self.close_obody_gdl_session(g, false, true);
            return;
        }
        if self.menu_open || wardrobe_native::is_in_wardrobe() {
            return;
        }
        if !self.open_obody_gdl_session(g) {
            say(
                g,
                "VI OBody: look directly at an NPC (within range) or play as Lucia/Mandy/Vicki/Jason",
            );
        }
    }

    fn build_obody_gdl_rows(&self, target: &ObodyNpcTarget) -> (Vec<ObodyGdlRowKind>, Vec<obody_gdl::GdlRow>) {
        let mut kinds = Vec::with_capacity(obody_gdl::MAX_OBODY_ROWS);
        let mut rows = Vec::with_capacity(obody_gdl::MAX_OBODY_ROWS);

        let saved_slug = self
            .obody_cfg
            .preset_for_model(target.model_hash)
            .unwrap_or("");
        let active_name = if self.obody_active_slug.is_empty() {
            String::from("Vanilla Stock")
        } else {
            self.obody_active_slug.clone()
        };

        kinds.push(ObodyGdlRowKind::Header);
        rows.push(obody_gdl::GdlRow {
            label: format!("~y~OBODY  -  {}~s~", target.display_name),
            value: active_name,
            enabled: true,
            selectable: false,
        });

        let has_alt = self.obody_candidates.len() > 1;
        let reserved_footer = if has_alt { 5 } else { 4 };
        let max_presets = obody_gdl::MAX_OBODY_ROWS.saturating_sub(1 + reserved_footer);
        let mut added = 0usize;

        for p in sliders::STARTER_PRESETS.iter().filter(|p| p.is_male == target.is_male) {
            if added >= max_presets {
                break;
            }
            let tag = if self.obody_active_slug.eq_ignore_ascii_case(p.id) {
                "ACTIVE"
            } else if saved_slug.eq_ignore_ascii_case(p.id) {
                "SAVED"
            } else {
                "CBBE"
            };
            kinds.push(ObodyGdlRowKind::Preset {
                slug: String::from(p.id),
                name: String::from(p.name),
            });
            rows.push(obody_gdl::GdlRow {
                label: String::from(p.name),
                value: String::from(tag),
                enabled: true,
                selectable: true,
            });
            added += 1;
        }
        for vp in self.vicbbe_presets.iter().filter(|p| p.is_male == target.is_male) {
            if added >= max_presets {
                break;
            }
            let tag = if self.obody_active_slug.eq_ignore_ascii_case(&vp.name) {
                "ACTIVE"
            } else if saved_slug.eq_ignore_ascii_case(&vp.name) {
                "SAVED"
            } else {
                "USER"
            };
            kinds.push(ObodyGdlRowKind::Preset {
                slug: vp.name.clone(),
                name: vp.name.clone(),
            });
            rows.push(obody_gdl::GdlRow {
                label: vp.name.clone(),
                value: String::from(tag),
                enabled: true,
                selectable: true,
            });
            added += 1;
        }

        let is_undressed = self.obody_saved_outfits.iter().any(|(h, _)| *h == target.handle);
        kinds.push(ObodyGdlRowKind::UndressToggle);
        rows.push(obody_gdl::GdlRow {
            label: String::from(if is_undressed {
                "Redress Target NPC"
            } else {
                "Undress Target NPC"
            }),
            value: String::from(if is_undressed { "DRESS" } else { "STRIP" }),
            enabled: true,
            selectable: true,
        });

        kinds.push(ObodyGdlRowKind::RandomPreset);
        rows.push(obody_gdl::GdlRow {
            label: String::from("Random Installed CBBE Preset"),
            value: String::from("ROLL"),
            enabled: true,
            selectable: true,
        });

        kinds.push(ObodyGdlRowKind::SaveForModel);
        rows.push(obody_gdl::GdlRow {
            label: String::from("Save Preset For This NPC Model"),
            value: String::from(if !self.obody_active_slug.is_empty() && saved_slug.eq_ignore_ascii_case(&self.obody_active_slug) {
                "SAVED"
            } else {
                "SAVE"
            }),
            enabled: true,
            selectable: true,
        });

        if has_alt {
            let next_idx = (self.obody_candidate_idx + 1) % self.obody_candidates.len();
            let next_nm = &self.obody_candidates[next_idx].display_name;
            kinds.push(ObodyGdlRowKind::SwitchTarget);
            rows.push(obody_gdl::GdlRow {
                label: format!("Switch Target -> {}", next_nm),
                value: String::from("SWAP"),
                enabled: true,
                selectable: true,
            });
        }

        kinds.push(ObodyGdlRowKind::VanillaStock);
        rows.push(obody_gdl::GdlRow {
            label: String::from("Vanilla Stock (Reset)"),
            value: String::from(if self.obody_active_slug.is_empty() {
                "ACTIVE"
            } else {
                "STOCK"
            }),
            enabled: true,
            selectable: true,
        });

        (kinds, rows)
    }

    fn open_obody_gdl_session(&mut self, g: &Game<'_>) -> bool {
        self.start_obody_session(g);
        let Some(target) = self.obody_target.clone() else {
            return false;
        };
        if let Some(saved) = self.obody_cfg.preset_for_model(target.model_hash) {
            self.obody_active_slug = String::from(saved);
        }
        let (kinds, gdl_rows) = self.build_obody_gdl_rows(&target);
        let held_ptr = if self.obody_cfg.hold_npc_still && !target.is_player {
            target.addr
        } else {
            0
        };
        let now = g.now_ms();
        if obody_gdl::open_window(&gdl_rows, held_ptr, now) {
            self.obody_gdl_rows = kinds;
            self.obody_gdl_focused = 1;
            true
        } else {
            self.close_obody_session(g);
            false
        }
    }

    fn close_obody_gdl_session(&mut self, g: &Game<'_>, commit: bool, close_native: bool) {
        obody_gdl::close_window(close_native, g.now_ms());
        if commit {
            self.obody_preview_base = None;
            self.release_held_obody_npc(g);
        } else {
            self.close_obody_session(g);
        }
        self.obody_gdl_rows.clear();
    }

    fn preview_obody_gdl_slug(&mut self, g: &Game<'_>, slug: Option<&str>) {
        let Some(target) = self.obody_target.clone() else {
            return;
        };
        match slug {
            Some(s) if !s.is_empty() => {
                if let Some((sl, uncapped)) = self.apply_slug_to_sliders(s, target.is_male) {
                    let _ = sliders::apply_to_ped(target.addr, target.is_male, uncapped, &sl);
                    if target.is_player {
                        let slot = if target.is_male { 0 } else { 1 };
                        self.sliders.leads[slot] = sl;
                    } else {
                        self.obody_npc_sliders.insert(target.addr, (target.is_male, sl));
                    }
                    self.obody_active_slug = String::from(s);
                }
            }
            _ => {
                let stock = sliders::CharacterSliders::default();
                let _ = sliders::apply_to_ped(target.addr, target.is_male, false, &stock);
                if target.is_player {
                    let slot = if target.is_male { 0 } else { 1 };
                    self.sliders.leads[slot] = stock;
                } else {
                    self.obody_npc_sliders.remove(&target.addr);
                }
                self.obody_active_slug.clear();
            }
        }
        let (_, gdl_rows) = self.build_obody_gdl_rows(&target);
        obody_gdl::sync_rows(&gdl_rows, true);
        let _ = g;
    }

    fn tick_obody_gdl(&mut self, g: &Game<'_>) {
        let now = g.now_ms();
        if obody_gdl::poll_watchdog(now) {
            self.close_obody_gdl_session(g, false, false);
            return;
        }
        if !obody_gdl::is_open() {
            return;
        }
        for ev in obody_gdl::drain_events() {
            match ev {
                obody_gdl::GdlAction::Ignore => {}
                obody_gdl::GdlAction::Back => {
                    self.close_obody_gdl_session(g, false, true);
                    return;
                }
                obody_gdl::GdlAction::FocusRow(idx) => {
                    if idx < self.obody_gdl_rows.len() {
                        self.obody_gdl_focused = idx;
                        match self.obody_gdl_rows[idx].clone() {
                            ObodyGdlRowKind::Preset { slug, .. } => {
                                self.preview_obody_gdl_slug(g, Some(&slug));
                            }
                            ObodyGdlRowKind::VanillaStock => {
                                self.preview_obody_gdl_slug(g, None);
                            }
                            _ => {}
                        }
                    }
                }
                obody_gdl::GdlAction::SelectRow(explicit_idx) => {
                    let idx = explicit_idx.unwrap_or(self.obody_gdl_focused);
                    let Some(row) = self.obody_gdl_rows.get(idx).cloned() else {
                        continue;
                    };
                    match row {
                        ObodyGdlRowKind::Header => {}
                        ObodyGdlRowKind::Preset { slug, name } => {
                            self.preview_obody_gdl_slug(g, Some(&slug));
                            if let Some(t) = &self.obody_target {
                                if t.is_player {
                                    self.write_sliders(g);
                                }
                                say(g, &format!("VI OBody: applied {} to {}", name, t.display_name));
                            }
                            self.close_obody_gdl_session(g, true, true);
                            return;
                        }
                        ObodyGdlRowKind::VanillaStock => {
                            self.preview_obody_gdl_slug(g, None);
                            if let Some(t) = &self.obody_target {
                                if t.is_player {
                                    self.write_sliders(g);
                                }
                                say(g, &format!("VI OBody: reset {} to Vanilla Stock", t.display_name));
                            }
                            self.close_obody_gdl_session(g, true, true);
                            return;
                        }
                        ObodyGdlRowKind::UndressToggle => {
                            if let Some(t) = self.obody_target.clone() {
                                let _ = self.toggle_undress_npc(g, t.handle);
                                let (_, gdl_rows) = self.build_obody_gdl_rows(&t);
                                obody_gdl::sync_rows(&gdl_rows, true);
                            }
                        }
                        ObodyGdlRowKind::RandomPreset => {
                            let slugs: Vec<String> = self
                                .obody_gdl_rows
                                .iter()
                                .filter_map(|r| match r {
                                    ObodyGdlRowKind::Preset { slug, .. } => Some(slug.clone()),
                                    _ => None,
                                })
                                .collect();
                            if !slugs.is_empty() {
                                let mut x = self.obody_rng ^ now.wrapping_mul(0x9E37_79B9_7F4A_7C15);
                                if x == 0 {
                                    x = 0xA5A5_5A5A_1234_5678;
                                }
                                x ^= x >> 12;
                                x ^= x << 25;
                                x ^= x >> 27;
                                self.obody_rng = x;
                                let pick = (x.wrapping_mul(0x2545_F491_4F6C_DD1D) as usize) % slugs.len();
                                let chosen = slugs[pick].clone();
                                self.preview_obody_gdl_slug(g, Some(&chosen));
                            }
                        }
                        ObodyGdlRowKind::SaveForModel => {
                            if let Some(t) = self.obody_target.clone() {
                                let slug_opt = if self.obody_active_slug.is_empty() {
                                    None
                                } else {
                                    Some(self.obody_active_slug.clone())
                                };
                                self.obody_cfg.set_preset_for_model(t.model_hash, slug_opt);
                                self.write_obody_config(g);
                                self.obody_preview_base = None;
                                let (_, gdl_rows) = self.build_obody_gdl_rows(&t);
                                obody_gdl::sync_rows(&gdl_rows, true);
                                say(g, &format!("VI OBody: saved preset for {} model", t.display_name));
                            }
                        }
                        ObodyGdlRowKind::SwitchTarget => {
                            if self.obody_candidates.len() > 1 {
                                self.close_obody_session(g);
                                self.obody_candidate_idx =
                                    (self.obody_candidate_idx + 1) % self.obody_candidates.len();
                                if let Some(next_t) =
                                    self.obody_candidates.get(self.obody_candidate_idx).cloned()
                                {
                                    let prev = self.current_sliders_for_target(&next_t);
                                    self.obody_preview_base =
                                        Some((next_t.addr, next_t.is_male, prev));
                                    self.obody_active_slug = self
                                        .obody_cfg
                                        .preset_for_model(next_t.model_hash)
                                        .map(String::from)
                                        .unwrap_or_default();
                                    let held_ptr =
                                        if self.obody_cfg.hold_npc_still && !next_t.is_player {
                                            next_t.addr
                                        } else {
                                            0
                                        };
                                    obody_gdl::set_held_ped(held_ptr);
                                    self.hold_obody_target_if_enabled(g, &next_t);
                                    self.obody_target = Some(next_t.clone());
                                    let (kinds, gdl_rows) = self.build_obody_gdl_rows(&next_t);
                                    self.obody_gdl_rows = kinds;
                                    obody_gdl::sync_rows(&gdl_rows, true);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    fn sync_pause_mod_settings_state(&self, g: &Game<'_>) {
        // Use exact native gender detection (`upstream_rva::local_player_is_male()`, falling back
        // strictly to `model == LEAD_MAN` so Lucia is NEVER misclassified as Jason when archetype
        // lookup hasn't finished yet!).
        let is_male = upstream_rva::local_player_is_male().unwrap_or_else(|| {
            g.player()
                .ok()
                .and_then(|p| p.model().ok())
                .is_some_and(|m| m.hash() == LEAD_MAN.hash())
        });
        let active_slot = if is_male { 0 } else { 1 };

        // Strictly gender-isolated preset lists for BOTH Female (Lucia/Mandy/Vicki) and Male (Jason)!
        let build_list = |male: bool, active_name: &str| -> (Vec<String>, usize) {
            let mut names = alloc::vec![String::from("Vanilla Stock")];
            for p in sliders::STARTER_PRESETS.iter().filter(|p| p.is_male == male) {
                names.push(String::from(p.name));
            }
            for vp in self.vicbbe_presets.iter().filter(|p| p.is_male == male) {
                names.push(vp.name.clone());
            }
            let idx = if active_name.is_empty() {
                0
            } else {
                names
                    .iter()
                    .position(|n| n.eq_ignore_ascii_case(active_name))
                    .unwrap_or(0)
            };
            (names, idx)
        };
        let (fem_names, fem_idx) = build_list(false, &self.sliders.leads[1].active_preset);
        let (male_names, male_idx) = build_list(true, &self.sliders.leads[0].active_preset);

        let tier_idx = match self.sliders.leads[active_slot].normal_tier {
            sliders::NormalTier::Auto => 0,
            sliders::NormalTier::Smooth => 1,
            sliders::NormalTier::Athletic => 2,
            sliders::NormalTier::SixPackAbs => 3,
            sliders::NormalTier::Heavy => 4,
        };
        let lead = &self.sliders.leads[active_slot];
        pause_mod_settings::sync_body_studio_state(
            fem_names,
            fem_idx,
            male_names,
            male_idx,
            tier_idx,
            self.sliders.uncapped,
            wardrobe_naked::keep_naked_on_exit(),
            lead.jiggle_mirror_all,
            height::jiggle_to_x100(lead.breast_jiggle()),
        );
        pause_mod_settings::sync_obody_state(
            true,
            self.obody_cfg.max_target_dist_m,
            self.obody_cfg.hold_npc_still,
            self.obody_cfg.auto_distribute,
            0x4F,
            self.obody_pad_hold,
            self.obody_pad_press,
        );
    }

    fn apply_pause_preset_for_slot(&mut self, g: &Game<'_>, slot: usize, idx: usize) {
        let is_male = slot == 0;
        if idx == 0 {
            self.sliders.leads[slot].clear();
        } else {
            let starters: Vec<&sliders::StarterPreset> = sliders::STARTER_PRESETS
                .iter()
                .filter(|p| p.is_male == is_male)
                .collect();
            let user_p: Vec<&sliders::VicbbePreset> = self
                .vicbbe_presets
                .iter()
                .filter(|p| p.is_male == is_male)
                .collect();
            let p_idx = idx - 1;
            if let Some(st) = starters.get(p_idx) {
                if st.uncapped {
                    self.sliders.uncapped = true;
                }
                self.sliders.leads[slot].apply_starter(st);
            } else if let Some(vp) = user_p.get(p_idx.saturating_sub(starters.len())) {
                if vp.uncapped {
                    self.sliders.uncapped = true;
                }
                self.sliders.leads[slot].apply_vicbbe_preset(vp);
            }
        }
        // CRITICAL (Bug 5b fix): ALWAYS sync lock-free atomics BEFORE applying to the live ped so
        // `hook_apply_bodyshape` keeps the new preset on every subsequent frame instead of wiping it!
        self.sliders.sync_atomics();
        self.write_sliders(g);
        let _ = self.apply_sliders_now(g, slot);
        if let Ok(player) = g.player() {
            let active_is_male = upstream_rva::local_player_is_male().unwrap_or_else(|| {
                player
                    .model()
                    .ok()
                    .is_some_and(|m| m.hash() == LEAD_MAN.hash())
            });
            if active_is_male == is_male {
                let _ = sliders::apply_to_ped(
                    player.entity().address(),
                    is_male,
                    self.sliders.uncapped,
                    &self.sliders.leads[slot],
                );
            }
        }
        self.sync_pause_mod_settings_state(g);
    }

    fn tick_pause_mod_settings(&mut self, g: &Game<'_>) {
        let actions = pause_mod_settings::drain_actions();
        if actions.is_empty() {
            return;
        }
        for act in actions {
            match act {
                pause_mod_settings::PauseModAction::SwapCharacter(idx) => {
                    self.swap_female_character(g, idx as u8);
                }
                pause_mod_settings::PauseModAction::ApplyFemalePreset(idx) => {
                    self.apply_pause_preset_for_slot(g, 1, idx);
                }
                pause_mod_settings::PauseModAction::ApplyMalePreset(idx) => {
                    self.apply_pause_preset_for_slot(g, 0, idx);
                }
                pause_mod_settings::PauseModAction::SetNormalTier(idx) => {
                    let is_male = upstream_rva::local_player_is_male().unwrap_or_else(|| {
                        g.player()
                            .ok()
                            .and_then(|p| p.model().ok())
                            .is_some_and(|m| m.hash() == LEAD_MAN.hash())
                    });
                    let slot = if is_male { 0 } else { 1 };
                    let tier = match idx {
                        1 => sliders::NormalTier::Smooth,
                        2 => sliders::NormalTier::Athletic,
                        3 => sliders::NormalTier::SixPackAbs,
                        4 => sliders::NormalTier::Heavy,
                        _ => sliders::NormalTier::Auto,
                    };
                    self.sliders.leads[slot].normal_tier = tier;
                    self.sliders.sync_atomics();
                    self.write_sliders(g);
                    let _ = self.apply_sliders_now(g, slot);
                }
                pause_mod_settings::PauseModAction::SetUncapped(on) => {
                    self.sliders.uncapped = on;
                    self.sliders.sync_atomics();
                    self.write_sliders(g);
                }
                pause_mod_settings::PauseModAction::SetKeepNaked(on) => {
                    wardrobe_naked::set_keep_naked_on_exit(on);
                }
                pause_mod_settings::PauseModAction::SetJiggleMirrorAll(on) => {
                    for slot in 0..2 {
                        self.sliders.leads[slot].set_jiggle_mirror_all(on);
                    }
                    self.sliders.sync_atomics();
                    self.write_sliders(g);
                }
                pause_mod_settings::PauseModAction::SetMasterJiggleX100(x100) => {
                    let is_male = upstream_rva::local_player_is_male().unwrap_or_else(|| {
                        g.player()
                            .ok()
                            .and_then(|p| p.model().ok())
                            .is_some_and(|m| m.hash() == LEAD_MAN.hash())
                    });
                    let slot = if is_male { 0 } else { 1 };
                    let jm = height::jiggle_from_x100(x100);
                    self.native_jiggle_preview = None;
                    self.sliders.leads[slot].set_breast_jiggle(jm);
                    self.sliders.sync_atomics();
                    self.write_sliders(g);
                    let (body_m, head_m, _) = self.effective_scales(slot);
                    let _ = self.apply_scales_now(g, slot, body_m, head_m, jm, true);
                }
                pause_mod_settings::PauseModAction::SetObodyEnabled(_on) => {}
                pause_mod_settings::PauseModAction::SetObodyRangeMeters(m) => {
                    self.obody_cfg.max_target_dist_m = m.clamp(6.0, 20.0);
                    self.write_obody_config(g);
                }
                pause_mod_settings::PauseModAction::SetObodyHoldStill(on) => {
                    self.obody_cfg.hold_npc_still = on;
                    self.write_obody_config(g);
                }
                pause_mod_settings::PauseModAction::SetObodyWorldAuto(on) => {
                    self.obody_cfg.auto_distribute = on;
                    self.sliders.obody_world_auto = on;
                    self.sliders.sync_atomics();
                    self.write_obody_config(g);
                    self.write_sliders(g);
                }
                pause_mod_settings::PauseModAction::SetObodyKbVk(_vk) => {}
                pause_mod_settings::PauseModAction::SetObodyPadCombo(m, b) => {
                    self.obody_pad_hold = m;
                    self.obody_pad_press = b;
                    self.obody_cfg.pad_hold = String::from(obody::pad_button_label(m));
                    self.obody_cfg.pad_press = String::from(obody::pad_button_label(b));
                    self.write_obody_config(g);
                }
                pause_mod_settings::PauseModAction::ClearSavedObodyModels => {
                    self.obody_cfg.npc_model_assignments.clear();
                    self.write_obody_config(g);
                    say(g, "VI OBody: cleared all saved NPC model assignments");
                }
            }
        }
    }

    fn apply_slug_to_sliders(
        &self,
        slug: &str,
        is_male: bool,
    ) -> Option<(sliders::CharacterSliders, bool)> {
        if let Some(st) = sliders::STARTER_PRESETS
            .iter()
            .find(|p| p.is_male == is_male && p.id.eq_ignore_ascii_case(slug))
        {
            let mut sl = sliders::CharacterSliders::default();
            sl.apply_starter(st);
            return Some((sl, self.sliders.uncapped || st.uncapped));
        }
        if let Some(vp) = self
            .vicbbe_presets
            .iter()
            .find(|p| p.is_male == is_male && p.name.eq_ignore_ascii_case(slug))
        {
            let mut sl = sliders::CharacterSliders::default();
            sl.apply_vicbbe_preset(vp);
            return Some((sl, self.sliders.uncapped || vp.uncapped));
        }
        None
    }

    fn tick_obody_pad(&mut self, g: &Game<'_>) {
        let now = g.now_ms();
        // Periodically keep live OBody per-instance AND saved `obody.json` per-model overrides applied,
        // and inherit VIP dancer bodies onto Hot-CofVIe cloned doubles (`hotcofvie_club.luau`)!
        if !sliders::external_body_mod_detected()
            && (!self.obody_npc_sliders.is_empty()
                || !self.obody_cfg.npc_model_assignments.is_empty()
                || self.obody_cfg.auto_distribute)
            && now.saturating_sub(self.obody_reapply_ms) >= 500
        {
            self.obody_reapply_ms = now;
            let hc_present = height::is_hotcofvie_present();
            let my_addr = g.player().ok().map(|p| p.entity().address()).unwrap_or(0);
            for ped in g.peds() {
                if !ped.is_alive() {
                    continue;
                }
                let addr = ped.entity().address();
                if addr < 0x1_0000 || addr == my_addr {
                    continue;
                }
                let model = ped.model().ok();
                let model_hash = model.map(|m| m.hash()).unwrap_or(0);
                let ped_pos = ped.position().ok().map(|p| [p.x, p.y, p.z]);

                if let Some((is_male, sl)) = self.obody_npc_sliders.get(&addr).cloned() {
                    let _ = sliders::apply_to_ped(addr, is_male, self.sliders.uncapped, &sl);
                    if model_hash != 0 {
                        if let Some(pos) = ped_pos {
                            let list = self.obody_recent_models.entry(model_hash).or_default();
                            list.retain(|r| {
                                r.addr != addr
                                    && now.saturating_sub(r.seen_ms) <= obody::VIP_DOUBLE_TTL_MS
                            });
                            if list.len() >= 4 {
                                list.remove(0);
                            }
                            list.push(obody::RecentModelBody {
                                addr,
                                pos,
                                seen_ms: now,
                                body: (is_male, sl),
                            });
                        }
                    }
                } else if let Some(m) = model {
                    if let Some(slug) = self.obody_cfg.preset_for_model(model_hash) {
                        let is_female = catalog::is_female(sets::archetype_of(m)).unwrap_or(true);
                        let is_male = !is_female;
                        if let Some((sl, uncapped)) = self.apply_slug_to_sliders(slug, is_male) {
                            let _ = sliders::apply_to_ped(addr, is_male, uncapped, &sl);
                        }
                    } else if hc_present && model_hash != 0 {
                        // VIP booth cloned double inheritance: inherit from any live/recent ped
                        // of the exact same `model_hash` within 15 m!
                        let inherited = ped_pos.and_then(|pos| {
                            self.obody_recent_models
                                .get(&model_hash)
                                .and_then(|list| obody::find_inherited_vip_double(list, addr, pos, now))
                        });
                        if let Some((is_male, sl)) = inherited {
                            let _ = sliders::apply_to_ped(addr, is_male, self.sliders.uncapped, &sl);
                            self.obody_npc_sliders.insert(addr, (is_male, sl));
                        } else if self.obody_cfg.auto_distribute {
                            let is_female = catalog::is_female(sets::archetype_of(m)).unwrap_or(false);
                            if is_female {
                                let fem_starters: Vec<&sliders::StarterPreset> = sliders::STARTER_PRESETS
                                    .iter()
                                    .filter(|p| !p.is_male)
                                    .collect();
                                if !fem_starters.is_empty() {
                                    let idx = obody::deterministic_model_preset_idx(
                                        model_hash,
                                        fem_starters.len(),
                                    );
                                    let st = fem_starters[idx];
                                    let mut sl = sliders::CharacterSliders::default();
                                    sl.apply_starter(st);
                                    let _ = sliders::apply_to_ped(
                                        addr,
                                        false,
                                        self.sliders.uncapped || st.uncapped,
                                        &sl,
                                    );
                                    self.obody_npc_sliders.insert(addr, (false, sl));
                                }
                            }
                        }
                    }
                }
            }
        }

        if sliders::external_body_mod_detected()
            || self.menu_open
            || wardrobe_native::is_in_wardrobe()
            || self.obody_pad_press == 0
        {
            return;
        }
        let buttons = viper::pad::read_game_pad(now).buttons;
        let prev = self.obody_pad_prev;
        self.obody_pad_prev = buttons;
        let hold_ok = self.obody_pad_hold == 0 || (buttons & self.obody_pad_hold) != 0;
        let just_pressed = (buttons & self.obody_pad_press) != 0 && (prev & self.obody_pad_press) == 0;
        if hold_ok && just_pressed {
            self.trigger_obody_live_popup(g);
        }
    }

    fn toggle_undress_npc(&mut self, g: &Game<'_>, who: ScriptHandle) -> bool {
        let _ = self.load(g);
        let Some(ped) = g.ped_from_handle(who) else {
            say(g, "OBody: target NPC is no longer loaded");
            return false;
        };
        let Ok(o) = Outfit::of(g, &ped) else {
            say(g, "OBody: could not read NPC outfit");
            return false;
        };
        let cur = o.items(g);
        o.release(g);

        if let Some(pos) = self.obody_saved_outfits.iter().position(|(h, _)| *h == who) {
            let (_, saved) = self.obody_saved_outfits.remove(pos);
            let _ = self.change(g, who, &cur, saved, String::from("OBody: Redressed NPC"));
            say(g, "OBody: Redressed NPC");
            false
        } else {
            let body_only: Vec<Item> = cur
                .iter()
                .copied()
                .filter(|old| {
                    self.by_hash
                        .get(&old.hash)
                        .is_none_or(|&pi| self.pieces[pi].body)
                })
                .collect();
            self.obody_saved_outfits.push((who, cur.clone()));
            let _ = self.change(g, who, &cur, body_only, String::from("OBody: Undressed NPC"));
            say(g, "OBody: Undressed NPC (press again to Redress)");
            true
        }
    }

    fn toggle_undress_closest_npc(&mut self, g: &Game<'_>) {
        let targets = self.find_obody_targets(g);
        if let Some(t) = targets.into_iter().find(|t| !t.is_player) {
            let h = t.handle;
            self.obody_target = Some(t);
            let _ = self.toggle_undress_npc(g, h);
        } else {
            say(g, "OBody: no nearby NPC within stare range");
        }
    }

    /// Returns `(slug, display_name, is_starter, idx)` for every gender-matched installed preset.
    fn obody_preset_entries(&self, is_male: bool) -> Vec<(String, String, bool, usize)> {
        let mut out = Vec::new();
        for (i, p) in sliders::STARTER_PRESETS.iter().enumerate() {
            if p.is_male == is_male {
                out.push((String::from(p.id), String::from(p.name), true, i));
            }
        }
        for (i, vp) in self.vicbbe_presets.iter().enumerate() {
            if vp.is_male == is_male {
                out.push((vp.name.clone(), vp.name.clone(), false, i));
            }
        }
        out
    }

    /// 1:1 VI CBBE v1.2.0 `OBODY_LIVE` floating scrollable list:
    /// - Gender-matched CBBE/HIMBO/VICBBE presets right at the top (scroll previews live, Select commits & closes!)
    /// - Undress/Redress, Edit Live Body Sliders, Random Preset, Save For This NPC Model (`obody.json`), Switch Target, Vanilla Stock (Reset).
    fn obody_live_page(&self, _g: &Game<'_>) -> Page {
        let Some(t) = self.obody_target.as_ref() else {
            return page(
                OBODY_LIVE,
                "VI OBody: No target in range",
                alloc::vec![
                    Row::action("Switch Target / Rescan")
                        .description("Look directly at an NPC within Max Stare Range and select to lock onto them."),
                ],
            );
        };
        let mut rows = Vec::new();
        let presets = self.obody_preset_entries(t.is_male);
        let saved_slug = self.obody_cfg.preset_for_model(t.model_hash);
        for (slug, name, is_starter, _) in &presets {
            let tag = if saved_slug == Some(slug.as_str()) {
                "Saved"
            } else if *is_starter {
                "Built-in"
            } else {
                "VICBBE"
            };
            rows.push(
                Row::action(name)
                    .detail(tag)
                    .description("Scroll to preview live in 3D · Select to commit & close · Back to revert."),
            );
        }
        let undressed = self.obody_saved_outfits.iter().any(|(h, _)| *h == t.handle);
        rows.push(
            Row::action("Undress / Redress Target")
                .detail(if undressed { "Naked (Redress)" } else { "Clothed (Undress)" })
                .description("Strips clothing off this target so you can inspect their body, and restores their exact original outfit on Redress."),
        );
        rows.push(
            Row::submenu("Edit Live Body Sliders")
                .detail("Real-time")
                .description("Adjust individual CBBE / VICBBE body sliders directly on this target in real time."),
        );
        rows.push(
            Row::action("Random Installed CBBE Preset")
                .detail(format!("{} pool", presets.len()))
                .description("Picks a random gender-matched installed preset and applies it live."),
        );
        rows.push(
            Row::action("Save Preset For This NPC Model")
                .detail(if t.is_player { "Player" } else { "obody.json" })
                .description("Persists the current preset for all instances of this NPC model in mods/body_studio/obody.json."),
        );
        rows.push(
            Row::action("Switch Target")
                .detail(format!("{}/{}", self.obody_candidate_idx + 1, self.obody_candidates.len().max(1)))
                .description("Cycles to the next NPC in view (or yourself)."),
        );
        rows.push(
            Row::action("Vanilla Stock (Reset)")
                .detail("0.00")
                .description("Restores this target's exact vanilla stock body shape."),
        );
        let title = if t.is_player {
            format!("VI OBody: {}", t.display_name)
        } else {
            format!("VI OBody: {} ({:.1}m)", t.display_name, t.dist_m)
        };
        page(OBODY_LIVE, &title, rows)
    }

    fn apply_obody_preset_index(&mut self, g: &Game<'_>, idx: usize, commit: bool) {
        let Some(t) = self.obody_target.clone() else { return };
        let entries = self.obody_preset_entries(t.is_male);
        let Some((slug, name, is_starter, raw_idx)) = entries.get(idx).cloned() else { return };
        let mut sl = self.current_sliders_for_target(&t);
        let mut uncapped = self.sliders.uncapped;
        if is_starter {
            if let Some(st) = sliders::STARTER_PRESETS.get(raw_idx) {
                sl.apply_starter(st);
                uncapped |= st.uncapped;
            }
        } else if let Some(vp) = self.vicbbe_presets.get(raw_idx) {
            sl.apply_vicbbe_preset(vp);
            uncapped |= vp.uncapped;
        }
        let _ = sliders::apply_to_ped(t.addr, t.is_male, uncapped, &sl);
        self.obody_active_slug = slug;
        if commit {
            if t.is_player {
                let slot = if t.is_male { 0 } else { 1 };
                self.sliders.leads[slot] = sl;
                self.sliders.sync_atomics();
                self.write_sliders(g);
            } else {
                self.obody_npc_sliders.insert(t.addr, (t.is_male, sl));
            }
            self.obody_preview_base = None;
            say(g, &format!("VI OBody: applied {name} to {}", t.display_name));
        }
    }

    fn obody_live_moved(&mut self, g: &Game<'_>, row: usize) {
        let Some(t) = self.obody_target.as_ref() else { return };
        let preset_n = self.obody_preset_entries(t.is_male).len();
        if row < preset_n {
            self.apply_obody_preset_index(g, row, false);
        }
    }

    fn obody_live_event(&mut self, g: &Game<'_>, menu: &mut Menu, row: usize) {
        let Some(t) = self.obody_target.clone() else {
            self.start_obody_session(g);
            let updated = self.obody_live_page(g);
            if let Some(p) = menu.page_mut() {
                p.set_rows(updated.rows);
            }
            return;
        };
        let presets = self.obody_preset_entries(t.is_male);
        let n = presets.len();
        if row < n {
            self.apply_obody_preset_index(g, row, true);
            menu.close();
            return;
        }
        match row - n {
            0 => {
                // Undress / Redress Target
                let _ = self.toggle_undress_npc(g, t.handle);
                let updated = self.obody_live_page(g);
                if let Some(p) = menu.page_mut() {
                    p.set_rows(updated.rows);
                }
            }
            1 => {
                // Edit Live Body Sliders
                self.obody_slider_channels = sliders::CHANNELS
                    .iter()
                    .enumerate()
                    .filter(|(_, c)| if t.is_male { c.male } else { c.female })
                    .map(|(i, _)| i)
                    .collect();
                menu.push(self.obody_sliders_page(&t));
            }
            2 => {
                // Random Installed CBBE Preset
                if n > 0 {
                    let mut x = self.obody_rng ^ g.now_ms().wrapping_mul(0x9E37_79B9_7F4A_7C15);
                    if x == 0 {
                        x = 0xD1B5_4A32_D192_ED03;
                    }
                    x ^= x << 13;
                    x ^= x >> 7;
                    x ^= x << 17;
                    self.obody_rng = x;
                    let pick = (x as usize) % n;
                    self.apply_obody_preset_index(g, pick, true);
                }
            }
            3 => {
                // Save Preset For This NPC Model (`obody.json`)
                if t.is_player {
                    let _slot = if t.is_male { 0 } else { 1 };
                    self.sliders.sync_atomics();
                    self.write_sliders(g);
                    say(g, &format!("VI OBody: saved {} body sliders", t.display_name));
                } else {
                    let slug = if !self.obody_active_slug.is_empty() {
                        self.obody_active_slug.clone()
                    } else {
                        presets.first().map(|p| p.0.clone()).unwrap_or_default()
                    };
                    if !slug.is_empty() {
                        self.obody_cfg.set_preset_for_model(t.model_hash, Some(slug.clone()));
                        self.write_obody_config(g);
                        self.obody_preview_base = None;
                        say(
                            g,
                            &format!("VI OBody: saved '{slug}' for {} in obody.json", t.display_name),
                        );
                        let updated = self.obody_live_page(g);
                        if let Some(p) = menu.page_mut() {
                            p.set_rows(updated.rows);
                        }
                    }
                }
            }
            4 => {
                // Switch Target
                if let Some((addr, is_male, prev)) = self.obody_preview_base.take() {
                    let _ = sliders::apply_to_ped(addr, is_male, self.sliders.uncapped, &prev);
                }
                if self.obody_candidates.len() <= 1 {
                    self.obody_candidates = self.find_obody_targets(g);
                    self.obody_candidate_idx = 0;
                } else {
                    self.obody_candidate_idx =
                        (self.obody_candidate_idx + 1) % self.obody_candidates.len();
                }
                self.obody_target = self.obody_candidates.get(self.obody_candidate_idx).cloned();
                self.obody_active_slug.clear();
                if let Some(nt) = self.obody_target.clone() {
                    let prev = self.current_sliders_for_target(&nt);
                    self.obody_preview_base = Some((nt.addr, nt.is_male, prev));
                    self.hold_obody_target_if_enabled(g, &nt);
                }
                let updated = self.obody_live_page(g);
                if let Some(p) = menu.page_mut() {
                    p.set_rows(updated.rows);
                }
            }
            _ => {
                // Vanilla Stock (Reset)
                let stock = sliders::CharacterSliders::default();
                if t.is_player {
                    let slot = if t.is_male { 0 } else { 1 };
                    self.sliders.leads[slot].clear();
                    self.sliders.sync_atomics();
                    self.write_sliders(g);
                } else {
                    self.obody_npc_sliders.remove(&t.addr);
                    self.obody_cfg.set_preset_for_model(t.model_hash, None);
                    self.write_obody_config(g);
                }
                let _ = sliders::apply_to_ped(t.addr, t.is_male, self.sliders.uncapped, &stock);
                self.obody_preview_base = None;
                say(g, &format!("VI OBody: reset {} to Vanilla Stock", t.display_name));
            }
        }
    }

    fn obody_sliders_page(&self, t: &ObodyNpcTarget) -> Page {
        let sl = self.current_sliders_for_target(t);
        let uncapped = self.sliders.uncapped;
        let rows: Vec<Row> = self
            .obody_slider_channels
            .iter()
            .filter_map(|&idx| sliders::CHANNELS.get(idx))
            .map(|ch| {
                let (lo, hi) = ch.range(uncapped);
                let v = sl.get(ch.id).clamp(lo, hi);
                Row::submenu(ch.label)
                    .detail(format!("{v:+.2}"))
                    .description(format!("Range {lo:+.1} to {hi:+.1}. Use Left/Right to nudge live, or Select for fine steps."))
            })
            .collect();
        page(OBODY_SLIDERS, &format!("Sliders: {}", t.display_name), rows)
    }

    fn obody_slider_edit_page(&self, t: &ObodyNpcTarget, idx: usize) -> Page {
        let ch = &sliders::CHANNELS[idx];
        let (lo, hi) = ch.range(self.sliders.uncapped);
        let cur = self.current_sliders_for_target(t).get(ch.id).clamp(lo, hi);
        let cur_s = format!("{cur:+.2}");
        let rows = alloc::vec![
            Row::action("Increase (+0.10)").detail(cur_s.clone()),
            Row::action("Decrease (-0.10)").detail(cur_s.clone()),
            Row::action("Fine increase (+0.02)").detail(cur_s.clone()),
            Row::action("Fine decrease (-0.02)").detail(cur_s),
            Row::action("Jump to Maximum").detail(format!("{hi:+.2}")),
            Row::action("Reset to Stock (0.00)").detail("0.00"),
            Row::action("Jump to Minimum").detail(format!("{lo:+.2}")),
        ];
        page(OBODY_SLIDER_EDIT, ch.label, rows)
    }

    fn obody_set_target_channel(&mut self, g: &Game<'_>, t: &ObodyNpcTarget, ch_id: &str, next: f32) {
        self.obody_preview_base = None;
        if t.is_player {
            let slot = if t.is_male { 0 } else { 1 };
            self.sliders.leads[slot].set(ch_id, next);
            self.sliders.sync_atomics();
            self.write_sliders(g);
            let _ = sliders::apply_to_ped(
                t.addr,
                t.is_male,
                self.sliders.uncapped,
                &self.sliders.leads[slot],
            );
        } else {
            let entry = self
                .obody_npc_sliders
                .entry(t.addr)
                .or_insert_with(|| (t.is_male, sliders::CharacterSliders::default()));
            entry.1.set(ch_id, next);
            let sl_clone = entry.1.clone();
            let _ = sliders::apply_to_ped(t.addr, t.is_male, self.sliders.uncapped, &sl_clone);
        }
    }

    fn obody_slider_edit_event(&mut self, g: &Game<'_>, menu: &mut Menu, row: usize) {
        let Some(t) = self.obody_target.clone() else { return };
        let Some(ch) = sliders::CHANNELS.get(self.obody_slider_idx) else { return };
        let (lo, hi) = ch.range(self.sliders.uncapped);
        let cur = self.current_sliders_for_target(&t).get(ch.id);
        let next = match row {
            0 => (cur + 0.10).clamp(lo, hi),
            1 => (cur - 0.10).clamp(lo, hi),
            2 => (cur + 0.02).clamp(lo, hi),
            3 => (cur - 0.02).clamp(lo, hi),
            4 => hi,
            5 => 0.0,
            _ => lo,
        };
        self.obody_set_target_channel(g, &t, ch.id, next);
        let updated = self.obody_slider_edit_page(&t, self.obody_slider_idx);
        if let Some(p) = menu.page_mut() {
            p.set_rows(updated.rows);
        }
    }

    fn obody_sliders_side(&mut self, g: &Game<'_>, menu: &mut Menu, right: bool) {
        let Some(t) = self.obody_target.clone() else { return };
        let Some(ch) = sliders::CHANNELS.get(self.obody_slider_idx) else { return };
        let (lo, hi) = ch.range(self.sliders.uncapped);
        let cur = self.current_sliders_for_target(&t).get(ch.id);
        let next = (cur + if right { 0.10 } else { -0.10 }).clamp(lo, hi);
        self.obody_set_target_channel(g, &t, ch.id, next);
        let updated = self.obody_sliders_page(&t);
        if let Some(p) = menu.page_mut() {
            p.set_rows(updated.rows);
        }
    }

    /// 1:1 VI CBBE v1.2.0 `OBody: NPC Switcher` in-game settings page.
    fn obody_settings_page(&self) -> Page {
        let saved_n = self.obody_cfg.npc_model_assignments.len();
        let rows = alloc::vec![
            Row::submenu("Open OBody Live Now")
                .detail("O / Pad Combo")
                .description("Locks onto the NPC you are staring at (or yourself) and opens the live preset & slider picker."),
            Row::action("Undress / Redress Stared NPC")
                .detail("Toggle")
                .description("Strips clothing off the stared NPC to inspect their body, and restores their outfit on Redress."),
            Row::action("Max Stare Range")
                .detail(format!("{:.0} m", self.obody_cfg.max_target_dist_m))
                .description("Cycles camera-stare targeting distance (6 m / 8 m / 10 m / 12 m / 16 m / 20 m)."),
            Row::action("Hold Targeted NPC Still")
                .detail(if self.obody_cfg.hold_npc_still { "ON" } else { "OFF" })
                .description("Keeps the targeted NPC standing still while browsing presets in OBody Live, then releases them on close."),
            Row::action("Controller Hold Button")
                .detail(self.obody_cfg.pad_hold.clone())
                .description("Hold button for the controller OBody combo (LB / RB / BACK / LS / RS / none)."),
            Row::action("Controller Tap Button")
                .detail(self.obody_cfg.pad_press.clone())
                .description("Tap button for the controller OBody combo (DPAD_DOWN / RIGHT / LEFT / UP / Y / X / B / A / RS / LS / none)."),
            Row::action("World Auto-Distribution (Female NPCs)")
                .detail(if self.obody_cfg.auto_distribute { "ON" } else { "OFF" })
                .description("Automatically distributes installed female CBBE presets across spawning world NPCs (auto-yields to vi_body.dll)."),
            Row::action("Clear Saved NPC Models")
                .detail(format!("{saved_n} saved"))
                .description("Clears all per-NPC-model preset assignments saved in mods/body_studio/obody.json."),
        ];
        page(OBODY_SETTINGS, "OBody: NPC Switcher", rows)
    }

    fn obody_settings_event(&mut self, g: &Game<'_>, menu: &mut Menu, row: usize) {
        match row {
            0 => {
                self.load_vicbbe_presets(g);
                self.start_obody_session(g);
                menu.push(self.obody_live_page(g));
                return;
            }
            1 => {
                self.toggle_undress_closest_npc(g);
            }
            2 => {
                let cur = self.obody_cfg.max_target_dist_m;
                let next_i = obody::STARE_RANGE_CHOICES
                    .iter()
                    .position(|&r| (r - cur).abs() < 0.5)
                    .map(|i| (i + 1) % obody::STARE_RANGE_CHOICES.len())
                    .unwrap_or(3);
                self.obody_cfg.max_target_dist_m = obody::STARE_RANGE_CHOICES[next_i];
                self.write_obody_config(g);
            }
            3 => {
                self.obody_cfg.hold_npc_still = !self.obody_cfg.hold_npc_still;
                self.write_obody_config(g);
            }
            4 => {
                let next_i = obody::PAD_HOLD_CHOICES
                    .iter()
                    .position(|&b| b.eq_ignore_ascii_case(&self.obody_cfg.pad_hold))
                    .map(|i| (i + 1) % obody::PAD_HOLD_CHOICES.len())
                    .unwrap_or(0);
                self.obody_cfg.pad_hold = String::from(obody::PAD_HOLD_CHOICES[next_i]);
                self.obody_pad_hold = obody::parse_pad_button(&self.obody_cfg.pad_hold);
                self.write_obody_config(g);
            }
            5 => {
                let next_i = obody::PAD_PRESS_CHOICES
                    .iter()
                    .position(|&b| b.eq_ignore_ascii_case(&self.obody_cfg.pad_press))
                    .map(|i| (i + 1) % obody::PAD_PRESS_CHOICES.len())
                    .unwrap_or(0);
                self.obody_cfg.pad_press = String::from(obody::PAD_PRESS_CHOICES[next_i]);
                self.obody_pad_press = obody::parse_pad_button(&self.obody_cfg.pad_press);
                self.write_obody_config(g);
            }
            6 => {
                self.obody_cfg.auto_distribute = !self.obody_cfg.auto_distribute;
                self.sliders.obody_world_auto = self.obody_cfg.auto_distribute;
                self.sliders.sync_atomics();
                self.write_sliders(g);
                self.write_obody_config(g);
            }
            _ => {
                self.obody_cfg.npc_model_assignments.clear();
                self.write_obody_config(g);
                say(g, "VI OBody: cleared all saved NPC model assignments");
            }
        }
        let updated = self.obody_settings_page();
        if let Some(p) = menu.page_mut() {
            p.set_rows(updated.rows);
        }
    }

    fn slider_presets_event(&mut self, g: &Game<'_>, menu: &mut Menu, row: usize) -> Result<()> {
        let slot = self.slider_slot(g);
        let is_male = slot == 0;
        if row == 0 {
            let who = if is_male { "jason" } else { "lucia" };
            let existing = self.vicbbe_presets.len() + 1;
            let name = format!("Custom {} #{existing}", if is_male { "Jason" } else { "Lucia" });
            let filename = format!("cbbe_presets/custom_{who}_{existing}.json");
            let json = sliders::serialize_vicbbe_json(
                &name,
                is_male,
                self.sliders.uncapped,
                &self.sliders.leads[slot],
            );
            match g.write_mod_file(&filename, json.as_bytes()) {
                Ok(()) => {
                    self.sliders.leads[slot].active_preset = name.clone();
                    self.write_sliders(g);
                    say(g, &format!("Saved custom VICBBE preset: {name}"));
                }
                Err(_) => say(g, "Could not save custom preset file"),
            }
            let updated = self.slider_presets_page(g);
            if let Some(p) = menu.page_mut() {
                p.set_rows(updated.rows);
            }
            return Ok(());
        }
        let idx = row - 1;
        let starters: Vec<&sliders::StarterPreset> = sliders::STARTER_PRESETS
            .iter()
            .filter(|p| p.is_male == is_male)
            .collect();
        let preset_name: String;
        if let Some(&preset) = starters.get(idx) {
            if preset.uncapped {
                self.sliders.uncapped = true;
            }
            self.sliders.leads[slot].apply_starter(preset);
            preset_name = preset.name.to_string();
        } else {
            let v_idx = idx.saturating_sub(starters.len());
            let filtered_v: Vec<sliders::VicbbePreset> = self
                .vicbbe_presets
                .iter()
                .filter(|p| p.is_male == is_male)
                .cloned()
                .collect();
            let Some(vp) = filtered_v.get(v_idx).cloned() else {
                return Ok(());
            };
            if vp.uncapped {
                self.sliders.uncapped = true;
            }
            self.sliders.leads[slot].apply_vicbbe_preset(&vp);
            preset_name = vp.name;
        }
        self.sliders.sync_atomics();
        self.write_sliders(g);
        let (e_ok, r_ok) = self.apply_sliders_now(g, slot);
        if self.sliders.cbbe_yielding() {
            say(g, "Saved preset (CBBE compat is yielding — switch to Off to apply via AM)");
        } else if e_ok || r_ok {
            say(g, &format!("Applied body preset: {preset_name}"));
        } else {
            let who = if slot == 0 { "Jason" } else { "Lucia" };
            say(g, &format!("Saved body preset for {who}: {preset_name}"));
        }
        let updated = self.slider_presets_page(g);
        if let Some(p) = menu.page_mut() {
            p.set_rows(updated.rows);
        }
        Ok(())
    }

    /// True in-place Lucia -> Mandy / Vicki character replacement (verbatim `bbc-mods` `swap/`
    /// hooks!), keeping Lucia as the true player ped so Safehouse Wardrobe, story missions, and
    /// all clothing/body mods stay 100% functional!
    fn swap_female_character(&mut self, g: &Game<'_>, target: u8) {
        let idx = (target as usize).min(2);
        let label = match idx {
            1 => "Mandy",
            2 => "Vicki",
            _ => "Lucia (herself)",
        };
        if char_swap::is_installed() {
            char_swap::set_lucia_choice(idx);
            say(g, &format!("Character Swap (In-Place): Lucia plays as {label}"));
        } else {
            // Only fall back to `set_player_model` on non-Windows tests or if hooks didn't install.
            match idx {
                0 => {
                    if g.player_model_changed() {
                        let _ = g.restore_player_model();
                    }
                    say(g, "Character Swap: Lucia (default)");
                }
                1 => {
                    let _ = g.set_player_model(LEAD_MANDY);
                    say(g, "Character Swap: Mandy");
                }
                2 => {
                    let _ = g.set_player_model(LEAD_VICKI);
                    say(g, "Character Swap: Vicki");
                }
                _ => {}
            }
        }
    }

    fn slider_edit_event(&mut self, g: &Game<'_>, menu: &mut Menu, row: usize) {
        let idx = self.slider_open_idx;
        if idx >= sliders::CHANNELS.len() {
            return;
        }
        let ch = &sliders::CHANNELS[idx];
        let slot = self.slider_slot(g);
        let (lo, hi) = ch.range(self.sliders.uncapped);
        let cur = self.sliders.leads[slot].get(ch.id);
        let next = match row {
            0 => (cur + 0.10).clamp(lo, hi),
            1 => (cur - 0.10).clamp(lo, hi),
            2 => (cur + 0.05).clamp(lo, hi),
            3 => (cur - 0.05).clamp(lo, hi),
            4 => (cur + 0.25).clamp(lo, hi),
            5 => (cur - 0.25).clamp(lo, hi),
            _ => 0.0,
        };
        self.sliders.leads[slot].active_preset.clear();
        self.sliders.leads[slot].set(ch.id, next);
        self.sliders.sync_atomics();
        self.write_sliders(g);
        let _ = self.apply_sliders_now(g, slot);
        let updated = self.slider_edit_page(g, idx);
        if let Some(p) = menu.page_mut() {
            p.set_rows(updated.rows);
        }
    }

    // --- Native Ped Height Scaling (0.50x-2.00x), Independent Head Scale (25%-300%) & Breast Jiggle (0%-250%) ---

    #[inline]
    fn effective_scales(&self, slot: usize) -> (f32, f32, f32) {
        let h = match self.native_height_preview {
            Some((s, v)) if s == slot => v,
            _ => self.sliders.leads[slot].height(),
        };
        let head = match self.native_head_preview {
            Some((s, v)) if s == slot => v,
            _ => self.sliders.leads[slot].head_scale(),
        };
        let jig = match self.native_jiggle_preview {
            Some((s, v)) if s == slot => v,
            _ => self.sliders.leads[slot].breast_jiggle(),
        };
        (h, head, jig)
    }

    /// Applies `(mult, head_mult, jiggle_mult)` onto every live ped matching protagonist `slot`
    /// (`player_ped`, spawned companion ped, and any active Safehouse Wardrobe mirror/clone ped).
    /// Hooks chain cleanly AFTER `vi_body` / CBBE / VISF so every frame stays rock-solid with zero flicker.
    pub(crate) fn apply_scales_now(
        &mut self,
        g: &Game<'_>,
        slot: usize,
        mult: f32,
        head_mult: f32,
        jiggle_mult: f32,
        force_restore_vanilla: bool,
    ) -> usize {
        if slot >= 2 {
            return 0;
        }
        let m = height::clamp(mult);
        let hm = height::clamp_head(head_mult);
        let jm = height::clamp_jiggle(jiggle_mult);
        height::set_slot_scales(slot, m, hm, jm);
        let eff_zones = if self.native_jiggle_preview.is_some_and(|(s, _)| s == slot) {
            if self.sliders.leads[slot].jiggle_mirror_all {
                [jm; height::NUM_JIGGLE_ZONES]
            } else {
                let mut z = self.sliders.leads[slot].effective_jiggle_zones();
                z[0] = jm;
                z
            }
        } else {
            self.sliders.leads[slot].effective_jiggle_zones()
        };
        height::set_slot_jiggle_zones(slot, eff_zones);
        let any_jiggle_custom = eff_zones.iter().any(|&v| !height::is_vanilla_jiggle(v));
        let all_vanilla = height::is_vanilla(m)
            && height::is_vanilla_head(hm)
            && !any_jiggle_custom
            && !face_sculpt::is_slot_active(slot)
            && !height::has_align_offset(slot)
            && height::get_auto_align_mm(slot) == [0, 0, 0];
        if all_vanilla && !force_restore_vanilla {
            return 0;
        }
        let now_ms = g.now_ms();
        let apply_hits = height::apply_scale_hits(slot);
        let lead_model = if slot == 0 { LEAD_MAN } else { LEAD_WOMAN };
        let target_model = self.lead_redirects[slot].unwrap_or(lead_model);
        let mut applied = 0usize;
        let mut seen = Vec::new();

        if let Ok(me) = g.player() {
            if me.is_alive() {
                let addr = me.entity().address();
                let matches_lead = me
                    .model()
                    .ok()
                    .is_some_and(|md| md == lead_model || md == target_model);
                let targeting_npc = self.target == TargetCharacter::CurrentPlayer
                    && !matches_lead
                    && self.slider_slot(g) == slot;
                if matches_lead || targeting_npc {
                    let opt_slot = matches_lead.then_some(slot);
                    if let Some(out) = height::apply_to_ped_full(
                        addr,
                        opt_slot,
                        m,
                        hm,
                        jm,
                        force_restore_vanilla,
                    ) {
                        seen.push(addr);
                        applied += 1;
                        if out.wrote {
                            if let Ok(p) = me.position() {
                                self.height_lock_guards[slot].note_write(
                                    addr,
                                    [p.x, p.y, p.z],
                                    out.encoded,
                                    now_ms,
                                    apply_hits,
                                );
                            }
                        }
                        if (out.wrote || !height::is_vanilla_head(hm) || !height::is_vanilla_jiggle(jm))
                            && !all_vanilla
                            && !self.height_apply_logged[slot]
                        {
                            self.height_apply_logged[slot] = true;
                            let who = if slot == 0 { "Jason" } else { "Lucia" };
                            let rb = height::read_live_scale(addr).unwrap_or((out.effective, out.effective));
                            viper::log!(
                                "height: active on {who} (body={m:.2}x head={}% jiggle={}%, natural={:.3}, effective={:.3}, live={:.3}/{:.3}, skel={:#x})",
                                height::head_to_x100(hm),
                                height::jiggle_to_x100(jm),
                                out.natural,
                                out.effective,
                                rb.0,
                                rb.1,
                                out.skel_addr
                            );
                        }
                    }
                }
            }
        }

        for ped in g.peds() {
            if !ped.is_alive() {
                continue;
            }
            let addr = ped.entity().address();
            if seen.contains(&addr) {
                continue;
            }
            if ped
                .model()
                .ok()
                .is_some_and(|md| md == lead_model || md == target_model)
            {
                if let Some(out) = height::apply_to_ped_full(
                    addr,
                    Some(slot),
                    m,
                    hm,
                    jm,
                    force_restore_vanilla,
                ) {
                    seen.push(addr);
                    applied += 1;
                    if (out.wrote || !height::is_vanilla_head(hm) || !height::is_vanilla_jiggle(jm))
                        && !all_vanilla
                        && !self.height_apply_logged[slot]
                    {
                        self.height_apply_logged[slot] = true;
                        let who = if slot == 0 { "Jason" } else { "Lucia" };
                        viper::log!(
                            "height: active on {who} (body={m:.2}x head={}% jiggle={}%, natural={:.3}, effective={:.3}, skel={:#x})",
                            height::head_to_x100(hm),
                            height::jiggle_to_x100(jm),
                            out.natural,
                            out.effective,
                            out.skel_addr
                        );
                    }
                }
            }
        }
        applied
    }

    /// Per-frame (`g.every(0)`) scale keeper: O(1) no-op when both protagonists are at vanilla
    /// height (`1.00x`), head (`100%`), and breast jiggle (`100%`). Keeps `TRACKED_PEDS` /
    /// `skel_addr` registered for our real-time `CPed::SetMatrix`, `ApplyScale`, and `crSkeleton`
    /// post-hooks, and respects `sliders.yield_scale_in_intimacy`.
    pub(crate) fn tick_live_heights(&mut self, g: &Game<'_>) {
        if !self.sliders.loaded {
            return;
        }
        let s0 = self.effective_scales(0);
        let s1 = self.effective_scales(1);
        let active0 = !height::is_vanilla(s0.0)
            || !height::is_vanilla_head(s0.1)
            || !height::is_vanilla_jiggle(s0.2)
            || height::slot_has_custom_jiggle(0)
            || face_sculpt::is_slot_active(0)
            || height::has_align_offset(0)
            || height::get_auto_align_mm(0) != [0, 0, 0]
            || self.align_hud;
        let active1 = !height::is_vanilla(s1.0)
            || !height::is_vanilla_head(s1.1)
            || !height::is_vanilla_jiggle(s1.2)
            || height::slot_has_custom_jiggle(1)
            || face_sculpt::is_slot_active(1)
            || height::has_align_offset(1)
            || height::get_auto_align_mm(1) != [0, 0, 0]
            || self.align_hud;
        if !active0 && !active1 {
            return;
        }
        let now_ms = g.now_ms();
        height::tick_deferred_pose_hook(now_ms);
        let allow_yield = self.sliders.yield_scale_in_intimacy;
        if self.sliders.auto_align_intimacy && !height::auto_align_enabled() {
            height::set_auto_align_config(true, self.sliders.align_contact_mode);
        }
        if now_ms.saturating_sub(self.bbc_log_poll_ms) >= 250 {
            self.bbc_log_poll_ms = now_ms;
            if let Some(tail) = height::poll_bbc_log_text(&mut self.bbc_log_stamp) {
                self.bbc_anim_hints[0] = height::parse_bbc_log_tail(&tail, true);
                self.bbc_anim_hints[1] = height::parse_bbc_log_tail(&tail, false);
            }
            if let Some(tail) = height::poll_hotcofvie_log_text(now_ms, &mut self.hotcofvie_log_stamp) {
                self.hc_tracker.update_from_tail(&tail, now_ms);
                self.bbc_anim_hints[0] = self.hc_tracker.hint(true).cloned();
                self.bbc_anim_hints[1] = self.hc_tracker.hint(false).cloned();
            }
        }
        // Only treat the Safehouse Wardrobe as open when `SHOP_MENU` UIApp (`0x4CE0_2008`) is
        // actively rendered on screen! GTA VI pre-queries `GET_CATALOG_SUBCATEGORIES(CAT_WARDROBE,
        // [NODE_WARDROBE])` in the background ~5s after spawning in the safehouse, which sets
        // `wardrobe_native::IN_WARDROBE` even when the player never opened the Wardrobe.
        let in_wardrobe_ui = wardrobe_native::is_in_wardrobe() && height::is_shop_menu_active();
        if wardrobe_native::is_in_wardrobe() && !in_wardrobe_ui {
            if let Ok(me) = g.player() {
                let in_veh = me.vehicle().ok().flatten().is_some();
                let moved_far = me.position().ok().is_some_and(|p| {
                    let cur = [p.x, p.y, p.z];
                    let anchor = *self.wardrobe_open_pos.get_or_insert(cur);
                    let dx = cur[0] - anchor[0];
                    let dy = cur[1] - anchor[1];
                    let dz = cur[2] - anchor[2];
                    dx * dx + dy * dy + dz * dz > 3.0 * 3.0
                });
                if in_veh || moved_far {
                    wardrobe_native::reset_session_state();
                    self.wardrobe_open_pos = None;
                }
            }
        } else {
            self.wardrobe_open_pos = None;
        }
        for (slot, active, (desired, head_m, jig_m)) in [(0usize, active0, s0), (1usize, active1, s1)]
        {
            if !active {
                continue;
            }
            // Locate the live protagonist ped for `slot` (either `g.player()` or spawned companion
            // lead ped so auto-alignment & auto-reset keep working even after character switches!).
            let lead_model = if slot == 0 { LEAD_MAN } else { LEAD_WOMAN };
            let target_model = self.lead_redirects[slot].unwrap_or(lead_model);
            let subject: Option<(usize, Option<Model>, [f32; 3], bool, f32)> = g
                .player()
                .ok()
                .filter(|me| {
                    me.is_alive()
                        && me
                            .model()
                            .ok()
                            .is_some_and(|md| md == lead_model || md == target_model)
                })
                .and_then(|me| {
                    let p = me.position().ok()?;
                    let on_foot = me.vehicle().ok().flatten().is_none();
                    let speed = me.entity().speed().unwrap_or(0.0);
                    Some((me.entity().address(), me.model().ok(), [p.x, p.y, p.z], on_foot, speed))
                })
                .or_else(|| {
                    for ped in g.peds() {
                        if !ped.is_alive() {
                            continue;
                        }
                        if ped
                            .model()
                            .ok()
                            .is_some_and(|md| md == lead_model || md == target_model)
                        {
                            if let Ok(p) = ped.position() {
                                let on_foot = ped.vehicle().ok().flatten().is_none();
                                let speed = ped.entity().speed().unwrap_or(0.0);
                                return Some((
                                    ped.entity().address(),
                                    ped.model().ok(),
                                    [p.x, p.y, p.z],
                                    on_foot,
                                    speed,
                                ));
                            }
                        }
                    }
                    None
                });

            // Disable foot-grounding Z shift while seated inside a vehicle (seat anchor owns Z!),
            // and run context-aware intimacy auto-alignment when keeping custom scale on foot!
            // Note: do NOT gate auto-alignment on `wardrobe_native::is_in_wardrobe()` because
            // GTA VI preloads the safehouse Wardrobe catalog in the background while standing in
            // the safehouse, and same-model Wardrobe clones are already filtered (`p_model == me_model`).
            if let Some((me_addr, me_model, cur, on_foot, my_speed)) = subject {
                // Disable ground/furniture height shift while in a vehicle OR during a Hot-CofVIe car scene!
                let hc_car = self.hc_tracker.is_in_car_scene();
                height::set_slot_ground_enabled(slot, on_foot && !hc_car);

                // Auto-align whenever the user enabled it AND this slot is NOT actively yielding to
                // 1.00x (and skip while in a Hot-CofVIe car scene or bed cuddle!).
                let slot_yielding = height::slot_yielding_active(slot);
                let auto_align_on = self.sliders.auto_align_intimacy
                    && !slot_yielding
                    && !hc_car
                    && !self.hc_tracker.cuddle_active;
                if auto_align_on && on_foot && !in_wardrobe_ui {
                    let mut best_partner: Option<(usize, Option<usize>, f32, f32, f32)> = None;
                    let mut check_candidate = |ped: &viper::Ped<'_>| {
                        if !ped.is_alive() {
                            return;
                        }
                        let p_addr = ped.entity().address();
                        if p_addr == me_addr || p_addr < 0x1_0000 {
                            return;
                        }
                        if ped.vehicle().ok().flatten().is_some() {
                            return;
                        }
                        // Skip Wardrobe duplicate clones of the exact same model.
                        let p_model = ped.model().ok();
                        if p_model == me_model {
                            return;
                        }
                        let Ok(pp) = ped.position() else { return };
                        let dx = pp.x - cur[0];
                        let dy = pp.y - cur[1];
                        let dz = pp.z - cur[2];
                        let d2 = dx * dx + dy * dy + dz * dz;
                        if d2 <= 2.50 * 2.50 && best_partner.is_none_or(|b| d2 < b.3) {
                            let p_slot = p_model.and_then(|m| self.active_lead_slot(m));
                            let p_mult = p_slot
                                .map(|ps| self.effective_scales(ps).0)
                                .unwrap_or(height::VANILLA_SCALE);
                            let p_speed = ped.entity().speed().unwrap_or(0.0);
                            best_partner = Some((p_addr, p_slot, p_mult, d2, p_speed));
                        }
                    };
                    if let Ok(pl) = g.player() {
                        check_candidate(&pl);
                    }
                    for ped in g.peds() {
                        check_candidate(&ped);
                    }
                    if let Some((p_addr, p_slot, p_mult, d2, p_speed)) = best_partner {
                        let anim_lock = self.bbc_anim_hints[slot].as_ref().and_then(|h| h.lock);
                        let contact = height::update_intimacy_auto_align(
                            slot, me_addr, p_addr, desired, p_slot, p_mult, my_speed, p_speed,
                            anim_lock,
                        );
                        if contact == height::ActiveContact::None
                            && d2 <= 1.35 * 1.35
                            && now_ms.saturating_sub(self.auto_align_diag_ms[slot]) >= 5_000
                        {
                            self.auto_align_diag_ms[slot] = now_ms;
                            let who = if slot == 0 { "Jason" } else { "Lucia" };
                            viper::log!(
                                "height: auto_align standby on {who} (scale={desired:.2}x, mode={}, d2={d2:.3}, spd={my_speed:.2}/{p_speed:.2}, partner={p_addr:#x}, on_foot={on_foot}, yielding={slot_yielding}, in_wardrobe_ui={in_wardrobe_ui})",
                                self.sliders.align_contact_mode.label(),
                            );
                        }
                    } else {
                        height::decay_auto_align(slot);
                    }
                } else {
                    height::decay_auto_align(slot);
                }

                // Live Auto-Align Targeting & Diagnostic HUD (when toggled ON in Scene alignment).
                if self.align_hud
                    && slot == self.slider_slot(g)
                    && now_ms.saturating_sub(self.align_hud_last_ms) >= 250
                {
                    self.align_hud_last_ms = now_ms;
                    let who = if slot == 0 { "Jason" } else { "Lucia" };
                    let t = height::auto_align_telemetry(slot);
                    let man = height::get_align_mm(slot);
                    let clamp_tag = if t.clamped { " [CLAMPED!]" } else { "" };
                    let scene_tag = if t.scene_paired { "PAIRED" } else { "FREE ROAM" };
                    let src_line = if t.from_anim {
                        let stage = self.bbc_anim_hints[slot]
                            .as_ref()
                            .map(|h| h.stage_name.as_str())
                            .unwrap_or("?");
                        format!("Source: ANIM LOCK (\"{stage}\")")
                    } else if self.sliders.align_contact_mode != height::AlignContactMode::Auto {
                        String::from("Source: MANUAL MODE LOCK")
                    } else {
                        String::from("Source: GEOMETRY")
                    };
                    let hud = format!(
                        "Mode: {} -> {}\n{src_line}\n{who} {desired:.2}x | Scene: {scene_tag} (root {:.2}m)\nDists: Pel {:.2}m | Oral {:.2}m | Hand {:.2}m\nAuto: {:+}/{:+}/{:+} mm (max +/-{}){clamp_tag} | Man: {}",
                        self.sliders.align_contact_mode.short_label(),
                        t.contact.hud_label(),
                        t.root_dist_mm as f32 * 0.001,
                        t.dists_mm[0] as f32 * 0.001,
                        t.dists_mm[1] as f32 * 0.001,
                        t.dists_mm[2] as f32 * 0.001,
                        t.applied_mm[0],
                        t.applied_mm[1],
                        t.applied_mm[2],
                        height::AUTO_ALIGN_MAX_MM,
                        height::format_align_cm(man),
                    );
                    let _ = g.help_text(&hud, 400);
                }

                // Auto-reset manual Scene/Intimacy alignment once the scene ends (entering a
                // vehicle, opening Wardrobe, or walking > 1.25 m away with no active contact).
                if self.sliders.auto_reset_align_on_exit && height::has_align_offset(slot) {
                    let anchor = *self.align_anchor_pos[slot].get_or_insert(cur);
                    let contact_active =
                        height::active_auto_contact(slot) != height::ActiveContact::None;
                    if height::should_auto_reset_align(
                        anchor,
                        cur,
                        !on_foot,
                        in_wardrobe_ui,
                        contact_active,
                    ) {
                        height::reset_align(slot);
                        self.align_anchor_pos[slot] = None;
                        let who = if slot == 0 { "Jason" } else { "Lucia" };
                        viper::log!(
                            "height: auto-reset manual scene alignment to 0 cm on {who} after leaving scene"
                        );
                    }
                } else if !height::has_align_offset(slot) {
                    self.align_anchor_pos[slot] = None;
                }
            }
            if !allow_yield {
                if self.height_lock_guards[slot].is_yielding() {
                    self.height_lock_guards[slot].reset();
                }
                height::set_slot_yielding(slot, false);
            } else if self.hc_tracker.is_active(now_ms) && !height::is_vanilla(desired) {
                // Official Hot-CofVIe v1.3.0 sex scene, bed cuddle, or 500 ms post-scene grace:
                // hold yield cleanly with zero 1-frame snap between `hotcoffee: ended` and `cuddle: after the scene`.
                if !height::slot_yielding_active(slot) {
                    height::set_slot_yielding(slot, true);
                    let who = if slot == 0 { "Jason" } else { "Lucia" };
                    viper::log!(
                        "height: Hot-CofVIe scene/cuddle active on {who} (car={}, cuddle={}) — yielding cleanly to 1.00x",
                        self.hc_tracker.is_in_car_scene(),
                        self.hc_tracker.cuddle_active
                    );
                }
                continue;
            } else if !height::is_vanilla(desired) {
                if !self.height_lock_guards[slot].is_yielding() && height::slot_yielding_active(slot)
                {
                    height::set_slot_yielding(slot, false);
                    let who = if slot == 0 { "Jason" } else { "Lucia" };
                    viper::log!(
                        "height: Hot-CofVIe scene/cuddle ended on {who} — restoring saved height {desired:.2}x"
                    );
                }
                // Check player ped against `ExternalLockGuard` so we yield cleanly if VISF intimacy
                // locks `CPed +0x5C/+0x6C` to exact `0.0` every frame (only when toggle is ON).
                let lead_model = if slot == 0 { LEAD_MAN } else { LEAD_WOMAN };
                let target_model = self.lead_redirects[slot].unwrap_or(lead_model);
                if let Ok(me) = g.player() {
                    if me.is_alive()
                        && me
                            .model()
                            .ok()
                            .is_some_and(|md| md == lead_model || md == target_model)
                    {
                        let addr = me.entity().address();
                        if let (Ok(p), Some((cur_xy, cur_z))) =
                            (me.position(), height::read_live_encoded(addr))
                        {
                            let nat = height::natural_scale_of(addr, Some(slot));
                            let target_enc = height::encode_mat34v_scale(nat, desired);
                            let hits = height::apply_scale_hits(slot);
                            match self.height_lock_guards[slot].step(
                                now_ms,
                                addr,
                                [p.x, p.y, p.z],
                                cur_xy,
                                cur_z,
                                target_enc,
                                hits,
                            ) {
                                height::SyncAction::EnteredYield => {
                                    height::set_slot_yielding(slot, true);
                                    let who = if slot == 0 { "Jason" } else { "Lucia" };
                                    viper::log!(
                                        "height: external scene matrix lock detected on {who} — yielding cleanly to 1.00x until scene ends"
                                    );
                                    continue;
                                }
                                height::SyncAction::Yielding => {
                                    continue;
                                }
                                height::SyncAction::ExitedYield => {
                                    height::set_slot_yielding(slot, false);
                                    let who = if slot == 0 { "Jason" } else { "Lucia" };
                                    viper::log!(
                                        "height: external scene ended on {who} — restoring saved height {desired:.2}x"
                                    );
                                }
                                height::SyncAction::Apply => {}
                            }
                        }
                    }
                }
            }
            let _ = self.apply_scales_now(g, slot, desired, head_m, jig_m, false);
        }
    }

    /// Restores any non-vanilla scaled protagonist peds back to exact vanilla scale on unload.
    pub(crate) fn restore_all_heights_to_vanilla(&mut self, g: &Game<'_>) {
        self.native_height_preview = None;
        self.native_head_preview = None;
        self.native_jiggle_preview = None;
        self.native_face_preview = None;
        for slot in 0..2 {
            face_sculpt::publish_slot(slot, &face_sculpt::CharacterFace::default());
            height::clear_auto_align(slot);
            if self.sliders.leads[slot].has_any_scale_override() || self.height_apply_logged[slot] {
                let _ = self.apply_scales_now(
                    g,
                    slot,
                    height::VANILLA_SCALE,
                    height::VANILLA_SCALE,
                    height::VANILLA_SCALE,
                    true,
                );
            }
        }
    }

    fn height_edit_page(&self, g: &Game<'_>) -> Page {
        let slot = self.slider_slot(g);
        let who = if slot == 0 { "Jason" } else { "Lucia" };
        let cur = self.sliders.leads[slot].height();
        let val_text = height::format_scale(cur);
        let desc = format!(
            "Current height for {who}: {val_text} (range 0.50x to 2.00x). Locked across CPed::SetMatrix, ApplyScale, and crSkeleton::m_Parent for zero frame flicker alongside CBBE / bbc-mods."
        );
        let yield_lbl = if self.sliders.yield_scale_in_intimacy { "ON" } else { "OFF" };
        let mut rows = alloc::vec![
            Row::action("Increase +0.05x").detail(val_text.clone()).description(desc.clone()),
            Row::action("Decrease -0.05x").detail(val_text.clone()).description(desc.clone()),
            Row::action("Increase +0.02x (fine)").detail(val_text.clone()).description(desc.clone()),
            Row::action("Decrease -0.02x (fine)").detail(val_text.clone()).description(desc.clone()),
            Row::action("Increase +0.25x (fast)").detail(val_text.clone()).description(desc.clone()),
            Row::action("Decrease -0.25x (fast)").detail(val_text.clone()).description(desc.clone()),
            Row::action("Restore Height to Vanilla (1.00x)")
                .detail(if height::is_vanilla(cur) { String::from("Active") } else { val_text })
                .description(format!(
                    "Resets {who}'s height back to exact vanilla natural scale (1.00x) and removes any saved height override."
                )),
            Row::action("Reset scale during intimacy")
                .detail(yield_lbl)
                .description("ON: temporarily yields Height & Head Scale to 1.00x during bbc-mods intimacy scenes so attached props stay aligned. OFF: keeps your custom Body & Head Scale even during intimacy scenes."),
            Row::action("Scaled Hair Mode")
                .detail(if height::hair_rigid_lbs() { "Rigid LBS" } else { "Live Physics" })
                .description("Live Physics (default): keeps GPU strand hair flowing naturally while clearing invisible 1.0x shoulder colliders. Rigid LBS: disables strand sim completely."),
        ];
        for &(val, label) in height::CLASSIC_PRESETS {
            let mut r = Row::action(label).description(format!("Set {who}'s height to {label}."));
            if (cur - val).abs() < 0.005 {
                r = r.detail("Active");
            }
            rows.push(r);
        }
        page(HEIGHT_EDIT, &format!("Height scale: {who}"), rows)
    }

    fn height_edit_event(&mut self, g: &Game<'_>, menu: &mut Menu, row: usize) {
        let slot = self.slider_slot(g);
        let who = if slot == 0 { "Jason" } else { "Lucia" };
        if row == 8 {
            let next_rigid = !height::hair_rigid_lbs();
            height::set_hair_rigid_lbs(next_rigid);
            say(
                g,
                if next_rigid {
                    "Scaled Hair Mode: Rigid LBS (strand sim off)"
                } else {
                    "Scaled Hair Mode: Live Physics (strand sim on)"
                },
            );
            let updated = self.height_edit_page(g);
            if let Some(p) = menu.page_mut() {
                p.set_rows(updated.rows);
            }
            return;
        }
        if row == 7 {
            let next_on = !self.sliders.yield_scale_in_intimacy;
            self.sliders.yield_scale_in_intimacy = next_on;
            self.sliders.sync_atomics();
            if !next_on {
                for sl in 0..2 {
                    self.height_lock_guards[sl].reset();
                    height::set_slot_yielding(sl, false);
                }
            }
            self.write_sliders(g);
            self.sync_native_wardrobe(g);
            say(
                g,
                if next_on {
                    "Reset scale during intimacy: ON (yields to 1.00x during intimacy)"
                } else {
                    "Reset scale during intimacy: OFF (keeps custom scale during intimacy)"
                },
            );
            let updated = self.height_edit_page(g);
            if let Some(p) = menu.page_mut() {
                p.set_rows(updated.rows);
            }
            return;
        }
        let cur = self.sliders.leads[slot].height();
        let next = match row {
            0 => height::step(cur, 0.05),
            1 => height::step(cur, -0.05),
            2 => height::step(cur, 0.02),
            3 => height::step(cur, -0.02),
            4 => height::step(cur, 0.25),
            5 => height::step(cur, -0.25),
            6 => height::VANILLA_SCALE,
            r if r >= 9 && r - 9 < height::CLASSIC_PRESETS.len() => height::CLASSIC_PRESETS[r - 9].0,
            _ => return,
        };
        self.native_height_preview = None;
        self.height_lock_guards[slot].reset();
        height::set_slot_yielding(slot, false);
        self.sliders.leads[slot].set_height(next);
        self.write_sliders(g);
        let (_, head_m, jig_m) = self.effective_scales(slot);
        let _ = self.apply_scales_now(g, slot, next, head_m, jig_m, true);
        if height::is_vanilla(next) {
            if !self.sliders.leads[slot].has_any_scale_override() {
                self.height_apply_logged[slot] = false;
            }
            say(g, &format!("Restored {who}'s height to Vanilla (1.00x)"));
        } else {
            say(g, &format!("{who} height: {:.2}x", next));
        }
        let updated = self.height_edit_page(g);
        if let Some(p) = menu.page_mut() {
            p.set_rows(updated.rows);
        }
    }

    fn head_scale_edit_page(&self, g: &Game<'_>) -> Page {
        let slot = self.slider_slot(g);
        let who = if slot == 0 { "Jason" } else { "Lucia" };
        let cur = self.sliders.leads[slot].head_scale();
        let val_text = height::format_head_scale(cur);
        let desc = format!(
            "Current head size for {who}: {val_text} (range 25% Pinhead to 300% Donkey Kong Mode). Scales SKEL_Head and all face/eye/hair descendants cleanly after CBBE / vi_body."
        );
        let mut rows = alloc::vec![
            Row::action("Increase +10%").detail(val_text.clone()).description(desc.clone()),
            Row::action("Decrease -10%").detail(val_text.clone()).description(desc.clone()),
            Row::action("Increase +5% (fine)").detail(val_text.clone()).description(desc.clone()),
            Row::action("Decrease -5% (fine)").detail(val_text.clone()).description(desc.clone()),
            Row::action("Increase +25% (fast)").detail(val_text.clone()).description(desc.clone()),
            Row::action("Decrease -25% (fast)").detail(val_text.clone()).description(desc.clone()),
            Row::action("Restore Head Size to Vanilla (100%)")
                .detail(if height::is_vanilla_head(cur) { String::from("Active") } else { val_text })
                .description(format!(
                    "Resets {who}'s head size back to exact Vanilla (100%) so it scales seamlessly with body height."
                )),
        ];
        for &(val, label) in height::HEAD_CLASSIC_PRESETS {
            let mut r = Row::action(label).description(format!("Set {who}'s head size to {label}."));
            if (cur - val).abs() < 0.005 {
                r = r.detail("Active");
            }
            rows.push(r);
        }
        page(HEAD_SCALE_EDIT, &format!("Head size scale: {who}"), rows)
    }

    fn head_scale_edit_event(&mut self, g: &Game<'_>, menu: &mut Menu, row: usize) {
        let slot = self.slider_slot(g);
        let who = if slot == 0 { "Jason" } else { "Lucia" };
        let cur = self.sliders.leads[slot].head_scale();
        let next = match row {
            0 => height::step_head(cur, 0.10),
            1 => height::step_head(cur, -0.10),
            2 => height::step_head(cur, 0.05),
            3 => height::step_head(cur, -0.05),
            4 => height::step_head(cur, 0.25),
            5 => height::step_head(cur, -0.25),
            6 => height::VANILLA_SCALE,
            r if r >= 7 && r - 7 < height::HEAD_CLASSIC_PRESETS.len() => height::HEAD_CLASSIC_PRESETS[r - 7].0,
            _ => return,
        };
        self.native_head_preview = None;
        self.sliders.leads[slot].set_head_scale(next);
        self.write_sliders(g);
        let (body_m, _, jig_m) = self.effective_scales(slot);
        let _ = self.apply_scales_now(g, slot, body_m, next, jig_m, true);
        if height::is_vanilla_head(next) {
            if !self.sliders.leads[slot].has_any_scale_override() {
                self.height_apply_logged[slot] = false;
            }
            say(g, &format!("Restored {who}'s head size to Vanilla (100%)"));
        } else {
            say(g, &format!("{who} head size: {}%", height::head_to_x100(next)));
        }
        let updated = self.head_scale_edit_page(g);
        if let Some(p) = menu.page_mut() {
            p.set_rows(updated.rows);
        }
    }

    fn jiggle_edit_page(&self, g: &Game<'_>) -> Page {
        let slot = self.slider_slot(g);
        let who = if slot == 0 { "Jason" } else { "Lucia" };
        let lead = &self.sliders.leads[slot];
        let cur = lead.breast_jiggle();
        let mirror = lead.jiggle_mirror_all;
        let val_text = height::format_jiggle_scale(cur);
        let desc = format!(
            "Current jiggle physics for {who}: {val_text} (range 0% Off to 250% Maximum; 100% = Vanilla). Mirrors across ALL 5 jiggle zones (Breasts, Butt/Glutes, Thighs, Belly/Stomach, Male Genitals) when Mirror All Parts is On, or tune each part individually (100% CBBE / vi_body compatible)."
        );
        let mut rows = alloc::vec![
            Row::action("Mirror to All Jiggle Parts")
                .detail(if mirror { "On (All 5 Parts)" } else { "Off (Per-Part)" })
                .description(String::from(
                    "On: Master Jiggle mirrors identically to Breasts, Butt/Glutes, Thighs, Belly/Stomach & Male Genitals. Off: customize each jiggle part individually below.",
                )),
            Row::action("Master Jiggle +25%").detail(val_text.clone()).description(desc.clone()),
            Row::action("Master Jiggle -25%").detail(val_text.clone()).description(desc.clone()),
            Row::action("Restore All Jiggle to Vanilla (100%)")
                .detail(if !lead.has_custom_breast_jiggle() { String::from("Active") } else { val_text })
                .description(format!(
                    "Resets all 5 jiggle zones on {who} back to Vanilla (100%)."
                )),
            Row::action("Butt / Glutes Jiggle (cycle +25%)")
                .detail(height::format_jiggle_scale(lead.jiggle_zone(height::JiggleZone::Butt)))
                .description(String::from("Cycle Butt / Glutes jiggle physics (0%..250%; detaches from Mirror All).")),
            Row::action("Thighs Jiggle (cycle +25%)")
                .detail(height::format_jiggle_scale(lead.jiggle_zone(height::JiggleZone::Thighs)))
                .description(String::from("Cycle Thighs jiggle physics (0%..250%; detaches from Mirror All).")),
            Row::action("Belly / Stomach Jiggle (cycle +25%)")
                .detail(height::format_jiggle_scale(lead.jiggle_zone(height::JiggleZone::Belly)))
                .description(String::from("Cycle Belly / Stomach jiggle physics (0%..250%; detaches from Mirror All).")),
            Row::action("Genitals Jiggle (Male, cycle +25%)")
                .detail(height::format_jiggle_scale(lead.jiggle_zone(height::JiggleZone::Genitals)))
                .description(String::from("Cycle Male Genitals jiggle physics (0%..250%; detaches from Mirror All).")),
        ];
        for &(x100, label) in height::JIGGLE_PRESETS.iter().skip(1) {
            let val = height::jiggle_from_x100(x100);
            let mut r = Row::action(label).description(format!("Set {who}'s master jiggle to {label}."));
            if (cur - val).abs() < 0.005 {
                r = r.detail("Active");
            }
            rows.push(r);
        }
        page(JIGGLE_EDIT, &format!("Jiggle physics (All Parts): {who}"), rows)
    }

    fn jiggle_edit_event(&mut self, g: &Game<'_>, menu: &mut Menu, row: usize) {
        let slot = self.slider_slot(g);
        let who = if slot == 0 { "Jason" } else { "Lucia" };
        let cur = self.sliders.leads[slot].breast_jiggle();
        let cycle_zone = |cur_z: f32| -> f32 {
            let x = height::jiggle_to_x100(cur_z);
            let next_x = if x >= 250 { 0 } else { x + 25 };
            height::jiggle_from_x100(next_x)
        };
        match row {
            0 => {
                let next_m = !self.sliders.leads[slot].jiggle_mirror_all;
                self.sliders.leads[slot].set_jiggle_mirror_all(next_m);
                self.sliders.sync_atomics();
                self.write_sliders(g);
                let (body_m, head_m, jig_m) = self.effective_scales(slot);
                let _ = self.apply_scales_now(g, slot, body_m, head_m, jig_m, true);
                say(
                    g,
                    if next_m {
                        "Jiggle: mirroring Master Jiggle to ALL 5 body parts"
                    } else {
                        "Jiggle: per-part independent mode active"
                    },
                );
            }
            1 | 2 | 3 => {
                let next = match row {
                    1 => height::step_jiggle(cur, 0.25),
                    2 => height::step_jiggle(cur, -0.25),
                    _ => height::VANILLA_SCALE,
                };
                self.native_jiggle_preview = None;
                if row == 3 {
                    self.sliders.leads[slot].reset_breast_jiggle();
                } else {
                    self.sliders.leads[slot].set_breast_jiggle(next);
                }
                self.sliders.sync_atomics();
                self.write_sliders(g);
                let (body_m, head_m, _) = self.effective_scales(slot);
                let _ = self.apply_scales_now(g, slot, body_m, head_m, next, true);
                if height::is_vanilla_jiggle(next) {
                    if !self.sliders.leads[slot].has_any_scale_override() {
                        self.height_apply_logged[slot] = false;
                    }
                    say(g, &format!("Restored {who}'s jiggle to Vanilla (100%)"));
                } else {
                    say(g, &format!("{who} jiggle: {}%", height::jiggle_to_x100(next)));
                }
            }
            4..=7 => {
                let zone = match row {
                    4 => height::JiggleZone::Butt,
                    5 => height::JiggleZone::Thighs,
                    6 => height::JiggleZone::Belly,
                    _ => height::JiggleZone::Genitals,
                };
                let cur_z = self.sliders.leads[slot].jiggle_zone(zone);
                let next_z = cycle_zone(cur_z);
                self.sliders.leads[slot].set_jiggle_zone(zone, next_z);
                self.sliders.sync_atomics();
                self.write_sliders(g);
                let (body_m, head_m, jig_m) = self.effective_scales(slot);
                let _ = self.apply_scales_now(g, slot, body_m, head_m, jig_m, true);
                say(
                    g,
                    &format!(
                        "{who} {} jiggle: {}",
                        zone.label(),
                        height::format_jiggle_scale(next_z)
                    ),
                );
            }
            r if r >= 8 && r - 7 < height::JIGGLE_PRESETS.len() => {
                let next = height::jiggle_from_x100(height::JIGGLE_PRESETS[r - 7].0);
                self.native_jiggle_preview = None;
                self.sliders.leads[slot].set_breast_jiggle(next);
                self.sliders.sync_atomics();
                self.write_sliders(g);
                let (body_m, head_m, _) = self.effective_scales(slot);
                let _ = self.apply_scales_now(g, slot, body_m, head_m, next, true);
                say(g, &format!("{who} jiggle: {}%", height::jiggle_to_x100(next)));
            }
            _ => return,
        }
        self.sync_pause_mod_settings_state(g);
        let updated = self.jiggle_edit_page(g);
        if let Some(p) = menu.page_mut() {
            p.set_rows(updated.rows);
        }
    }

    fn nudge_scene_align(&mut self, g: &Game<'_>, axis: usize, delta_mm: i32) {
        let slot = self.slider_slot(g);
        let who = if slot == 0 { "Jason" } else { "Lucia" };
        let mm = height::nudge_align_mm(slot, axis, delta_mm);
        if mm == [0, 0, 0] {
            self.align_anchor_pos[slot] = None;
        } else if let Ok(p) = g.player().and_then(|me| me.position()) {
            self.align_anchor_pos[slot] = Some([p.x, p.y, p.z]);
        }
        let (body_m, head_m, jig_m) = self.effective_scales(slot);
        let _ = self.apply_scales_now(g, slot, body_m, head_m, jig_m, true);
        say(g, &format!("{who} alignment: {}", height::format_align_cm(mm)));
    }

    fn reset_scene_align(&mut self, g: &Game<'_>) {
        let slot = self.slider_slot(g);
        let who = if slot == 0 { "Jason" } else { "Lucia" };
        height::reset_align(slot);
        self.align_anchor_pos[slot] = None;
        let (body_m, head_m, jig_m) = self.effective_scales(slot);
        let _ = self.apply_scales_now(g, slot, body_m, head_m, jig_m, true);
        say(g, &format!("Reset {who}'s scene alignment to 0 cm"));
    }

    fn face_sculpt_page(&self, g: &Game<'_>) -> Page {
        let slot = self.slider_slot(g);
        let who = if slot == 0 { "Jason" } else { "Lucia" };
        let face = self.sliders.leads[slot].face;
        let active = face.active_count();
        let mut rows = Vec::with_capacity(face_sculpt::PRESETS.len() + face_sculpt::NUM_FACE_CHANNELS);
        for (i, preset) in face_sculpt::PRESETS.iter().enumerate() {
            let mut r = Row::action(preset.name).description(preset.description);
            if i == 0 {
                r = r.detail(if active == 0 { String::from("Active") } else { format!("{active} active") });
            } else {
                r = r.detail("Preset");
            }
            rows.push(r);
        }
        for (idx, ch) in face_sculpt::CHANNELS.iter().enumerate() {
            let val = face.get(idx);
            rows.push(
                Row::submenu(ch.label)
                    .detail(face_sculpt::format_val(val))
                    .description(ch.description),
            );
        }
        page(FACE_SCULPT, &format!("Face sculptor: {who}"), rows)
    }

    fn face_sculpt_event(&mut self, g: &Game<'_>, menu: &mut Menu, row: usize) {
        let slot = self.slider_slot(g);
        let who = if slot == 0 { "Jason" } else { "Lucia" };
        let n_presets = face_sculpt::PRESETS.len();
        if row < n_presets {
            let preset = &face_sculpt::PRESETS[row];
            self.native_face_preview = None;
            self.sliders.leads[slot].face.apply_preset(preset);
            self.sliders.sync_atomics();
            self.write_sliders(g);
            let (h, head, jig) = self.effective_scales(slot);
            let _ = self.apply_scales_now(g, slot, h, head, jig, true);
            say(g, &format!("{who} face: {}", preset.name));
            let updated = self.face_sculpt_page(g);
            if let Some(p) = menu.page_mut() {
                p.set_rows(updated.rows);
            }
            return;
        }
        let ch_idx = row - n_presets;
        if ch_idx < face_sculpt::NUM_FACE_CHANNELS {
            self.face_open_idx = ch_idx;
            menu.push(self.face_sculpt_edit_page(g, ch_idx));
        }
    }

    fn face_sculpt_edit_page(&self, g: &Game<'_>, idx: usize) -> Page {
        let slot = self.slider_slot(g);
        let who = if slot == 0 { "Jason" } else { "Lucia" };
        let ch = &face_sculpt::CHANNELS[idx];
        let val = self.sliders.leads[slot].face.get(idx);
        let val_txt = face_sculpt::format_val(val);
        let desc = format!("{} (range -1.00 to +1.00, 0.00 = Vanilla). {}", ch.description, who);
        let rows = alloc::vec![
            Row::action("Increase +0.10").detail(val_txt.clone()).description(desc.clone()),
            Row::action("Decrease -0.10").detail(val_txt.clone()).description(desc.clone()),
            Row::action("Increase +0.25 (fast)").detail(val_txt.clone()).description(desc.clone()),
            Row::action("Decrease -0.25 (fast)").detail(val_txt.clone()).description(desc.clone()),
            Row::action("Increase +0.05 (fine)").detail(val_txt.clone()).description(desc.clone()),
            Row::action("Decrease -0.05 (fine)").detail(val_txt.clone()).description(desc.clone()),
            Row::action("Reset to 0.00 (Vanilla)")
                .detail(if val.abs() < 0.005 { String::from("Active") } else { val_txt })
                .description(format!("Resets {} back to 0.00 (Vanilla) for {who}.", ch.label)),
        ];
        page(FACE_SCULPT_EDIT, ch.label, rows)
    }

    fn face_sculpt_edit_event(&mut self, g: &Game<'_>, menu: &mut Menu, row: usize) {
        let idx = self.face_open_idx;
        if idx >= face_sculpt::NUM_FACE_CHANNELS {
            return;
        }
        let slot = self.slider_slot(g);
        let cur = self.sliders.leads[slot].face.get(idx);
        let next = match row {
            0 => face_sculpt::step(cur, 0.10),
            1 => face_sculpt::step(cur, -0.10),
            2 => face_sculpt::step(cur, 0.25),
            3 => face_sculpt::step(cur, -0.25),
            4 => face_sculpt::step(cur, 0.05),
            5 => face_sculpt::step(cur, -0.05),
            6 => 0.0,
            _ => return,
        };
        self.native_face_preview = None;
        self.sliders.leads[slot].face.set(idx, next);
        self.sliders.sync_atomics();
        self.write_sliders(g);
        let (h, head, jig) = self.effective_scales(slot);
        let _ = self.apply_scales_now(g, slot, h, head, jig, true);
        let updated = self.face_sculpt_edit_page(g, idx);
        if let Some(p) = menu.page_mut() {
            p.set_rows(updated.rows);
        }
    }

    fn align_edit_page(&self, g: &Game<'_>) -> Page {
        let slot = self.slider_slot(g);
        let who = if slot == 0 { "Jason" } else { "Lucia" };
        let mm = height::get_align_mm(slot);
        let auto_mm = height::get_auto_align_mm(slot);
        let txt = height::format_align_cm(mm);
        let auto_on = self.sliders.auto_align_intimacy;
        let auto_detail = if !auto_on {
            String::from("OFF")
        } else if height::slot_yielding_active(slot) {
            String::from("ON (Yielding to 1.00x)")
        } else {
            let contact = height::active_auto_contact(slot);
            if contact == height::ActiveContact::None {
                String::from("ON (Standby)")
            } else {
                format!("{} ({})", contact.label(), height::format_align_cm(auto_mm))
            }
        };
        let mode_lbl = self.sliders.align_contact_mode.label();
        let auto_reset_lbl = if self.sliders.auto_reset_align_on_exit { "ON" } else { "OFF" };
        let hud_lbl = if self.align_hud { "ON" } else { "OFF" };
        let desc = format!(
            "Manual fine-tune for {who}: {txt} (range +/-150 cm Z, +/-100 cm X/Y; stacks additively with Auto-align up to +/-{} cm!). Bindable via VIper Launcher -> Appearance Menu -> Hotkeys.",
            height::AUTO_ALIGN_MAX_MM / 10
        );
        let rows = alloc::vec![
            Row::action("Auto-align scaled peds in intimacy")
                .detail(auto_detail)
                .description("ON: detects live Pelvis<->Pelvis, Oral (Head<->Pelvis), and Hand<->Pelvis contact in vanilla space and smoothly aligns scaled characters (up to +/-120 cm). Stacks with manual X/Y/Z fine-tune below!"),
            Row::action("Auto-align contact mode")
                .detail(mode_lbl)
                .description("Cycles contact anchor detection: Auto (Pelvis / Oral / Hand), Pelvis<->Pelvis, Oral (Mouth<->Pelvis), or Hand<->Pelvis."),
            Row::action("Auto-reset manual alignment on scene end")
                .detail(auto_reset_lbl)
                .description("ON (default): automatically clears manual X/Y/Z alignment back to 0 cm when walking > 1.25 m away after a scene, entering a vehicle, or opening the Wardrobe so you never stay stuck clipping into the ground."),
            Row::action("Targeting & diagnostic HUD")
                .detail(hud_lbl)
                .description("Shows a live on-screen readout of active auto-align target, partner distance, bone gap (dx/dy/dz mm), applied auto-align offset vs max limit (with [CLAMPED!] indicator), and manual offset."),
            Row::action("Height Up +2 cm (Z+)").detail(txt.clone()).description(desc.clone()),
            Row::action("Height Down -2 cm (Z-)").detail(txt.clone()).description(desc.clone()),
            Row::action("Height Up +5 cm (fast)").detail(txt.clone()).description(desc.clone()),
            Row::action("Height Down -5 cm (fast)").detail(txt.clone()).description(desc.clone()),
            Row::action("Height Up +15 cm (large)").detail(txt.clone()).description(desc.clone()),
            Row::action("Height Down -15 cm (large)").detail(txt.clone()).description(desc.clone()),
            Row::action("Forward +2 cm (Y+)").detail(txt.clone()).description(desc.clone()),
            Row::action("Back -2 cm (Y-)").detail(txt.clone()).description(desc.clone()),
            Row::action("Right +2 cm (X+)").detail(txt.clone()).description(desc.clone()),
            Row::action("Left -2 cm (X-)").detail(txt.clone()).description(desc.clone()),
            Row::action("Reset Manual Alignment to 0 cm")
                .detail(if mm == [0, 0, 0] { String::from("Active") } else { txt })
                .description(format!("Clears all manual X/Y/Z alignment offsets for {who}.")),
        ];
        page(ALIGN_EDIT, &format!("Scene alignment: {who}"), rows)
    }

    fn align_edit_event(&mut self, g: &Game<'_>, menu: &mut Menu, row: usize) {
        match row {
            0 => {
                self.sliders.auto_align_intimacy = !self.sliders.auto_align_intimacy;
                self.sliders.sync_atomics();
                self.write_sliders(g);
                let slot = self.slider_slot(g);
                let desired = self.effective_scales(slot).0;
                viper::log!(
                    "height: auto_align diag (enabled={}, yield_in_intimacy={}, mode={}, slot={}, scale={desired:.2}x, in_wardrobe_flag={}, shop_menu_ui={})",
                    self.sliders.auto_align_intimacy,
                    self.sliders.yield_scale_in_intimacy,
                    self.sliders.align_contact_mode.label(),
                    slot,
                    wardrobe_native::is_in_wardrobe(),
                    height::is_shop_menu_active(),
                );
                say(
                    g,
                    if self.sliders.auto_align_intimacy {
                        "Auto-align scaled peds in intimacy: ON"
                    } else {
                        "Auto-align scaled peds in intimacy: OFF"
                    },
                );
            }
            1 => {
                self.sliders.align_contact_mode = self.sliders.align_contact_mode.next();
                self.sliders.sync_atomics();
                self.write_sliders(g);
                let slot = self.slider_slot(g);
                let desired = self.effective_scales(slot).0;
                viper::log!(
                    "height: auto_align diag (enabled={}, yield_in_intimacy={}, mode={}, slot={}, scale={desired:.2}x, in_wardrobe_flag={}, shop_menu_ui={})",
                    self.sliders.auto_align_intimacy,
                    self.sliders.yield_scale_in_intimacy,
                    self.sliders.align_contact_mode.label(),
                    slot,
                    wardrobe_native::is_in_wardrobe(),
                    height::is_shop_menu_active(),
                );
                say(g, &format!("Auto-align contact mode: {}", self.sliders.align_contact_mode.label()));
            }
            2 => {
                self.sliders.auto_reset_align_on_exit = !self.sliders.auto_reset_align_on_exit;
                self.write_sliders(g);
                say(
                    g,
                    if self.sliders.auto_reset_align_on_exit {
                        "Auto-reset alignment on scene end: ON"
                    } else {
                        "Auto-reset alignment on scene end: OFF"
                    },
                );
            }
            3 => {
                self.align_hud = !self.align_hud;
                self.align_hud_last_ms = 0;
                say(
                    g,
                    if self.align_hud {
                        "Auto-align targeting HUD: ON"
                    } else {
                        "Auto-align targeting HUD: OFF"
                    },
                );
            }
            4 => self.nudge_scene_align(g, 2, 20),
            5 => self.nudge_scene_align(g, 2, -20),
            6 => self.nudge_scene_align(g, 2, 50),
            7 => self.nudge_scene_align(g, 2, -50),
            8 => self.nudge_scene_align(g, 2, 150),
            9 => self.nudge_scene_align(g, 2, -150),
            10 => self.nudge_scene_align(g, 1, 20),
            11 => self.nudge_scene_align(g, 1, -20),
            12 => self.nudge_scene_align(g, 0, 20),
            13 => self.nudge_scene_align(g, 0, -20),
            14 => self.reset_scene_align(g),
            _ => return,
        }
        let updated = self.align_edit_page(g);
        if let Some(p) = menu.page_mut() {
            p.set_rows(updated.rows);
        }
    }

    // --- Native Safehouse Wardrobe Integration -----------------------------------------------

    /// Returns all live same-model Safehouse Wardrobe preview/clone ped handles within 100 m of
    /// `player_handle` (excluding `player_handle` itself). GTA VI's native Safehouse Wardrobe
    /// renders a separate clone ped in front of the mirror camera, so previews, equips, shaves,
    /// and presets inside the Wardrobe must target BOTH `player_ped` and its clone ped(s).
    fn wardrobe_clone_peds(&self, g: &Game<'_>, player_handle: ScriptHandle) -> Vec<ScriptHandle> {
        let Ok(me) = g.player() else { return Vec::new() };
        if me.entity().handle().ok() != Some(player_handle) {
            return Vec::new();
        }
        let Ok(player_model) = me.model() else { return Vec::new() };
        let player_pos = me.position().ok();
        let mut out = Vec::new();
        for ped in g.peds() {
            if !ped.is_alive() {
                continue;
            }
            let Ok(h) = ped.entity().handle() else { continue };
            if h == player_handle || out.contains(&h) {
                continue;
            }
            if ped.model().ok() != Some(player_model) {
                continue;
            }
            let near = match (player_pos, ped.position().ok()) {
                (Some(a), Some(b)) => {
                    let dx = a.x - b.x;
                    let dy = a.y - b.y;
                    let dz = a.z - b.z;
                    dx * dx + dy * dy + dz * dz <= 100.0 * 100.0
                }
                _ => true,
            };
            if near {
                out.push(h);
            }
        }
        out
    }

    /// Collects browsable catalog pieces for a native Wardrobe category submenu, prioritizing
    /// exact gender matches (`p.who == me_who`) before `Who::Anyone`, tagging currently worn
    /// clothing items with `[Worn]` (click again to take off!), and excluding CBBE-protected
    /// body meshes/morphs when CBBE compat is yielding.
    fn collect_native_pieces<F>(
        &self,
        me_who: Who,
        cbbe_yielding: bool,
        worn_hashes: &BTreeSet<u32>,
        max_items: usize,
        mut predicate: F,
    ) -> Vec<wardrobe_native::NativeEntry>
    where
        F: FnMut(&Piece) -> bool,
    {
        let mut exact: Vec<usize> = Vec::new();
        let mut shared: Vec<usize> = Vec::new();
        for (idx, p) in self.pieces.iter().enumerate() {
            let compatible = me_who == Who::Anyone || p.who == Who::Anyone || p.who == me_who;
            if p.variants.is_empty() || !compatible {
                continue;
            }
            if cbbe_yielding && sliders::is_cbbe_protected_kind(p.kind_hash, is_body_shape_kind(p.kind_hash)) {
                continue;
            }
            if !predicate(p) {
                continue;
            }
            if p.who == me_who && me_who != Who::Anyone {
                exact.push(idx);
            } else {
                shared.push(idx);
            }
        }
        let mut out = Vec::with_capacity(max_items.min(exact.len() + shared.len()));
        for idx in exact.into_iter().chain(shared.into_iter()).take(max_items) {
            let p = &self.pieces[idx];
            let worn_tag = if !p.body && worn_hashes.contains(&p.hash) { "[Worn] " } else { "" };
            let label = if p.variants.len() > 1 {
                wardrobe_native::format_row_label("", &format!("{worn_tag}{} ({} styles)", p.label, p.variants.len()))
            } else {
                wardrobe_native::format_row_label("", &format!("{worn_tag}{}", p.label))
            };
            out.push(wardrobe_native::NativeEntry::Piece {
                label,
                piece_idx: idx,
                variant: p.variants[0],
            });
        }
        out
    }

    /// Rebuilds the browsable category submenus inside GTA VI's native safehouse wardrobe
    /// `"Appearance Menu"` tab: Worn Pieces (Remove), Body & Genital Hair, Height Scale,
    /// Head Size Scale, Breast Jiggle Physics, Head Hair, Eyebrows/Lashes/Eyes, Makeup & Nails,
    /// Tattoos/Piercings/Marks, Tops/Jackets/Bras, Bottoms/Dresses/Shoes, Saved Presets,
    /// CBBE-safe Favorites, NPC Outfits, and Worn Variants & Tools.
    pub(crate) fn sync_native_wardrobe(&mut self, g: &Game<'_>) {
        let mut categories: Vec<wardrobe_native::NativeCategory> = Vec::new();
        let active_model = g
            .player()
            .ok()
            .and_then(|p| p.model().ok())
            .map(|m| m.hash())
            .unwrap_or(0);
        self.native_last_model = active_model;
        let me_who = self.me(g);
        let cbbe_yielding = self.sliders.cbbe_yielding();
        let cap = wardrobe_native::MAX_LEAVES_PER_CAT;
        let worn_now: Vec<Item> = self.current(g).map(|(_, items)| items).unwrap_or_default();
        let worn_hashes: BTreeSet<u32> = worn_now.iter().map(|i| i.hash).collect();
        let worn_vec: Vec<u32> = worn_hashes.iter().copied().collect();
        wardrobe_native::set_worn_hashes(&worn_vec);

        // 1. Worn Pieces (Remove): select any worn clothing/accessory item to take it off cleanly!
        {
            let mut entries = Vec::new();
            for it in &worn_now {
                if entries.len() >= cap - 1 {
                    break;
                }
                if let Some(&pi) = self.by_hash.get(&it.hash) {
                    let p = &self.pieces[pi];
                    if !p.body {
                        entries.push(wardrobe_native::NativeEntry::RemovePiece {
                            label: wardrobe_native::format_row_label("Remove", &p.label),
                            hash: it.hash,
                        });
                    }
                }
            }
            entries.push(wardrobe_native::NativeEntry::NakedOutfit {
                label: String::from("Naked (Keep on Wardrobe Exit)"),
            });
            entries.push(wardrobe_native::NativeEntry::StripAllClothing {
                label: String::from("Strip All Clothing (Naked)"),
            });
            categories.push(wardrobe_native::NativeCategory {
                label: String::from("Worn Pieces (Remove)"),
                entries,
            });
        }

        // 1b. Standalone TOP-LEVEL `Body Studio` tab (1:1 `VICBBE` single-row horizontal L/R
        //     sliders `[====----] +50%`, Preset Cycle, Save New/Save, Skin Normals, Uncapped, Reset)
        //     for BOTH Lucia/Mandy/Vicki and Jason when external `vi_body.dll` is NOT installed!
        let mut bs_entries = Vec::new();
        if !sliders::external_body_mod_detected() {
            self.load_vicbbe_presets(g);
            let is_male = active_model == LEAD_MAN.hash();
            let slot = if is_male { 0 } else { 1 };
            let lead_sl = &self.sliders.leads[slot];
            let uncapped = self.sliders.uncapped;
            let active_preset = if lead_sl.active_preset.is_empty() {
                "Vanilla Stock"
            } else {
                lead_sl.active_preset.as_str()
            };
            bs_entries.push(wardrobe_native::NativeEntry::BodyPresetCycle {
                label: format!("Preset: {active_preset} (L/R)"),
            });
            bs_entries.push(wardrobe_native::NativeEntry::SaveNewBodyPreset {
                label: String::from("Save New Preset"),
            });
            bs_entries.push(wardrobe_native::NativeEntry::SaveBodyPreset {
                label: format!("Save Preset: {active_preset}"),
            });
            // ONE horizontal slider row per gender-matched morph channel (ZERO +/- buttons!)
            let bs_cap = wardrobe_native::MAX_FLAT_TAB_LEAVES;
            for (ci, ch) in sliders::CHANNELS.iter().enumerate() {
                if bs_entries.len() + 3 >= bs_cap {
                    break;
                }
                if (is_male && !ch.male) || (!is_male && !ch.female) {
                    continue;
                }
                let (lo, hi) = ch.range(uncapped);
                let v = lead_sl.get(ch.id).clamp(lo, hi);
                let bar = wardrobe_native::slider_bar(v, lo, hi);
                bs_entries.push(wardrobe_native::NativeEntry::BodySlider {
                    label: format!("{}: {bar} {:+.0}%", ch.label, v * 100.0),
                    channel_idx: ci,
                });
            }
            bs_entries.push(wardrobe_native::NativeEntry::BodyNormalTierCycle {
                label: format!("Skin Normals: {} (L/R)", lead_sl.normal_tier.label()),
            });
            bs_entries.push(wardrobe_native::NativeEntry::BodyUncappedToggle {
                label: format!("Uncapped Range: {} (L/R)", if uncapped { "ON" } else { "OFF" }),
            });
            bs_entries.push(wardrobe_native::NativeEntry::ResetBodyStock {
                label: String::from("Reset All Sliders to Stock"),
            });
        }

        // 1c. Standalone TOP-LEVEL `Mandy and Vicki` tab (1:1 `bbc-mods`: ONLY the 33 Mandy & Vicki
        //     mix-and-match outfits & pieces — Character Swap lives in Pause Menu -> Mod Settings!).
        let mut mv_entries = Vec::new();
        if !wardrobe_native::external_wardrobe_detected() && active_model != LEAD_MAN.hash() {
            for (idx, e) in mandy_vicki::MV_CATALOG.iter().enumerate() {
                mv_entries.push(wardrobe_native::NativeEntry::MandyVicki {
                    label: String::from(e.label),
                    idx,
                });
            }
        }

        // 2. Body & Genital Hair (Shave All + individual browsable styles & colors!).
        {
            let mut entries = Vec::new();
            entries.push(wardrobe_native::NativeEntry::ShaveBodyHair {
                label: String::from("Shave / Remove All Body & Genital Hair"),
            });
            if !self.pieces.is_empty() {
                entries.extend(self.collect_native_pieces(me_who, false, &worn_hashes, cap - 1, |p| {
                    body_hair::is_body_hair_kind(p.kind_hash)
                }));
            }
            categories.push(wardrobe_native::NativeCategory {
                label: String::from("Body & Genital Hair"),
                entries,
            });
        }

        // 3. Height Scale (0.50x to 2.00x + Restore to Vanilla 1.00x + Intimacy yield toggle).
        {
            let mut entries: Vec<wardrobe_native::NativeEntry> = height::WARDROBE_PRESETS
                .iter()
                .map(|&(scale_x100, label)| wardrobe_native::NativeEntry::HeightScale {
                    label: String::from(label),
                    scale_x100,
                })
                .collect();
            let yield_lbl = if self.sliders.yield_scale_in_intimacy {
                "Reset Scale in Intimacy: ON (click to Keep)"
            } else {
                "Reset Scale in Intimacy: OFF (Keeping Scale)"
            };
            entries.push(wardrobe_native::NativeEntry::ToggleYieldIntimacy {
                label: String::from(yield_lbl),
            });
            categories.push(wardrobe_native::NativeCategory {
                label: String::from("Height Scale"),
                entries,
            });
        }

        // 4. Head Size Scale (25% Pinhead .. 300% Donkey Kong Mode + Restore to Vanilla 100%).
        {
            let entries: Vec<wardrobe_native::NativeEntry> = height::HEAD_WARDROBE_PRESETS
                .iter()
                .map(|&(scale_x100, label)| wardrobe_native::NativeEntry::HeadScale {
                    label: String::from(label),
                    scale_x100,
                })
                .collect();
            categories.push(wardrobe_native::NativeCategory {
                label: String::from("Head Size Scale"),
                entries,
            });
        }

        // 5. Face Sculptor (live hover preview of curated facial bone presets + Restore to Vanilla).
        {
            let entries: Vec<wardrobe_native::NativeEntry> = face_sculpt::PRESETS
                .iter()
                .enumerate()
                .map(|(preset_idx, p)| wardrobe_native::NativeEntry::FacePreset {
                    label: String::from(p.name),
                    preset_idx,
                })
                .collect();
            categories.push(wardrobe_native::NativeCategory {
                label: String::from("Face Sculptor"),
                entries,
            });
        }

        // 5. Breast Jiggle Physics (0% Off .. 250% Max + Restore to Vanilla 100%).
        {
            let entries: Vec<wardrobe_native::NativeEntry> = height::JIGGLE_PRESETS
                .iter()
                .map(|&(scale_x100, label)| wardrobe_native::NativeEntry::BreastJiggle {
                    label: String::from(label),
                    scale_x100,
                })
                .collect();
            categories.push(wardrobe_native::NativeCategory {
                label: String::from("Breast Jiggle Physics"),
                entries,
            });
        }

        // 6. Head Hair & Colors (plus facial hair for male characters).
        if !self.pieces.is_empty() {
            let entries = self.collect_native_pieces(me_who, cbbe_yielding, &worn_hashes, cap, |p| {
                p.body
                    && !body_hair::is_body_hair_kind(p.kind_hash)
                    && (p.kind.starts_with("Hair / Head hair")
                        || p.kind.starts_with("Hair / Facial hair")
                        || p.kind.starts_with("Hair / Beard")
                        || p.kind_hash == 0x864B_03AE
                        || p.kind_hash == 0x83BC_550A)
            });
            if !entries.is_empty() {
                categories.push(wardrobe_native::NativeCategory {
                    label: String::from("Head Hair & Colors"),
                    entries,
                });
            }
        }

        // 7. Eyebrows, Lashes & Eyes (100% CBBE-safe!).
        if !self.pieces.is_empty() {
            let entries = self.collect_native_pieces(me_who, cbbe_yielding, &worn_hashes, cap, |p| {
                p.body
                    && (p.kind.starts_with("Hair / Eyebrows")
                        || p.kind.starts_with("Hair / Eyelashes")
                        || p.kind.starts_with("Face / Eyes")
                        || p.kind.starts_with("Eyes")
                        || matches!(p.kind_hash, 0x7C50_AD43 | 0x83A6_64E7 | 0xEA24_B45E))
            });
            if !entries.is_empty() {
                categories.push(wardrobe_native::NativeCategory {
                    label: String::from("Eyebrows, Lashes & Eyes"),
                    entries,
                });
            }
        }

        // 8. Makeup & Nails (100% CBBE-safe!).
        if !self.pieces.is_empty() {
            let entries = self.collect_native_pieces(me_who, cbbe_yielding, &worn_hashes, cap, |p| {
                p.slot == Slot::Nails
                    || p.kind.starts_with("Makeup")
                    || p.kind.starts_with("Nails")
                    || p.kind_hash == 0x9F7C_E58F
            });
            if !entries.is_empty() {
                categories.push(wardrobe_native::NativeCategory {
                    label: String::from("Makeup & Nails"),
                    entries,
                });
            }
        }

        // 9. Tattoos, Piercings & Marks (100% CBBE-safe!).
        if !self.pieces.is_empty() {
            let entries = self.collect_native_pieces(me_who, cbbe_yielding, &worn_hashes, cap, |p| {
                p.slot == Slot::Piercing
                    || p.kind.starts_with("Tattoos")
                    || p.kind.starts_with("Piercings")
                    || p.kind.starts_with("Marks")
                    || p.kind.starts_with("Scars")
            });
            if !entries.is_empty() {
                categories.push(wardrobe_native::NativeCategory {
                    label: String::from("Tattoos, Piercings & Marks"),
                    entries,
                });
            }
        }

        // 10. Tops, Jackets & Bras (named clothing first, then extra NPC pieces; click worn item to remove!).
        if !self.pieces.is_empty() {
            let mut entries = self.collect_native_pieces(me_who, cbbe_yielding, &worn_hashes, cap, |p| {
                !p.body
                    && !p.raw.is_empty()
                    && matches!(p.slot, Slot::Top | Slot::Jacket | Slot::BaseTop | Slot::Bra)
            });
            if entries.len() < cap {
                let rem = cap - entries.len();
                entries.extend(self.collect_native_pieces(me_who, cbbe_yielding, &worn_hashes, rem, |p| {
                    !p.body
                        && p.raw.is_empty()
                        && matches!(p.slot, Slot::Top | Slot::Jacket | Slot::BaseTop | Slot::Bra)
                }));
            }
            if !entries.is_empty() {
                categories.push(wardrobe_native::NativeCategory {
                    label: String::from("Tops, Jackets & Bras"),
                    entries,
                });
            }
        }

        // 11. Bottoms, Dresses & Shoes (click worn item to remove!).
        if !self.pieces.is_empty() {
            let mut entries = self.collect_native_pieces(me_who, cbbe_yielding, &worn_hashes, cap, |p| {
                !p.body
                    && !p.raw.is_empty()
                    && matches!(
                        p.slot,
                        Slot::Bottom | Slot::BaseBottom | Slot::Full | Slot::Undies | Slot::Socks | Slot::Feet
                    )
            });
            if entries.len() < cap {
                let rem = cap - entries.len();
                entries.extend(self.collect_native_pieces(me_who, cbbe_yielding, &worn_hashes, rem, |p| {
                    !p.body
                        && p.raw.is_empty()
                        && matches!(
                            p.slot,
                            Slot::Bottom | Slot::BaseBottom | Slot::Full | Slot::Undies | Slot::Socks | Slot::Feet
                        )
                }));
            }
            if !entries.is_empty() {
                categories.push(wardrobe_native::NativeCategory {
                    label: String::from("Bottoms, Dresses & Shoes"),
                    entries,
                });
            }
        }

        // 8. Saved Presets (file + launcher presets for this character).
        {
            let mut entries = Vec::new();
            for path in presets::all_preset_paths(g) {
                if entries.len() >= cap {
                    break;
                }
                if let Some(p) = self.preset(g, &path) {
                    if active_model != 0 && p.model != 0 && p.model != active_model {
                        continue;
                    }
                    entries.push(wardrobe_native::NativeEntry::Preset {
                        label: wardrobe_native::format_row_label("", &p.name),
                        path,
                        launcher_idx: None,
                    });
                }
            }
            for (idx, p) in self.presets.iter().enumerate() {
                if entries.len() >= cap {
                    break;
                }
                if active_model != 0 && p.model != 0 && p.model != active_model {
                    continue;
                }
                entries.push(wardrobe_native::NativeEntry::Preset {
                    label: wardrobe_native::format_row_label("", &p.name),
                    path: p.path.clone(),
                    launcher_idx: Some(idx),
                });
            }
            if !entries.is_empty() {
                categories.push(wardrobe_native::NativeCategory {
                    label: String::from("Saved Presets"),
                    entries,
                });
            }
        }

        // 9. Favorites (up to 96 CBBE-safe starred clothing, hair, makeup, tattoos & piercings).
        if active_model != 0 {
            let mut entries = Vec::new();
            let favs = self.favorites.list(active_model);
            for fav in favs {
                if entries.len() >= cap {
                    break;
                }
                if cbbe_yielding {
                    if let Some(kh) = self.piece_kind_of(fav.hash) {
                        if sliders::is_cbbe_protected_kind(kh, is_body_shape_kind(kh)) {
                            continue;
                        }
                    }
                }
                let name = self
                    .by_hash
                    .get(&fav.hash)
                    .map(|&i| self.pieces[i].label.clone())
                    .unwrap_or_else(|| format!("{:08X}", fav.hash));
                let variant = if fav.variant != 0 {
                    fav.variant
                } else {
                    self.by_hash
                        .get(&fav.hash)
                        .and_then(|&i| self.pieces[i].variants.first().copied())
                        .unwrap_or(0)
                };
                if variant != 0 {
                    entries.push(wardrobe_native::NativeEntry::FavoriteItem {
                        label: wardrobe_native::format_row_label("", &name),
                        item: Item { hash: fav.hash, variant },
                    });
                }
            }
            if !entries.is_empty() {
                categories.push(wardrobe_native::NativeCategory {
                    label: String::from("Favorites"),
                    entries,
                });
            }
        }

        // 10. Curated NPC Outfits matching this character.
        if !self.sets.is_empty() {
            let mut entries = Vec::new();
            for (idx, set) in self.sets.iter().enumerate() {
                if entries.len() >= cap {
                    break;
                }
                let compatible = me_who == Who::Anyone || set.who == Who::Anyone || set.who == me_who;
                if set.items.is_empty() || set.label.is_empty() || !compatible {
                    continue;
                }
                entries.push(wardrobe_native::NativeEntry::NpcSet {
                    label: wardrobe_native::format_row_label("", &set.label),
                    set_idx: idx,
                });
            }
            if !entries.is_empty() {
                categories.push(wardrobe_native::NativeCategory {
                    label: String::from("NPC Outfits"),
                    entries,
                });
            }
        }

        // 11. Worn Variants & Tools (always present: CBBE cleanup, Shave, worn variant cycling, Restore).
        {
            let mut entries = Vec::new();
            if cbbe_yielding {
                entries.push(wardrobe_native::NativeEntry::ClearBodyShapeMorphs {
                    label: String::from("CBBE: Clear Old Body Shape Morphs"),
                });
            }
            entries.push(wardrobe_native::NativeEntry::ShaveBodyHair {
                label: String::from("Body Hair: Shave / Remove All"),
            });
            // Add one direct variant-cycle row per currently worn multi-variant clothing piece.
            if let Ok((_, worn_now)) = self.current(g) {
                for it in &worn_now {
                    if entries.len() >= cap - 2 {
                        break;
                    }
                    if let Some(&pi) = self.by_hash.get(&it.hash) {
                        let p = &self.pieces[pi];
                        if !p.body && p.variants.len() > 1 {
                            entries.push(wardrobe_native::NativeEntry::CyclePieceVariant {
                                label: wardrobe_native::format_row_label("Variant", &p.label),
                                hash: it.hash,
                            });
                        }
                    }
                }
            }
            entries.push(wardrobe_native::NativeEntry::CyclePieceVariant {
                label: String::from("Clothing: Cycle Next Worn Variant"),
                hash: 0,
            });
            entries.push(wardrobe_native::NativeEntry::RestoreOriginal {
                label: String::from("Restore Original Outfit"),
            });
            categories.push(wardrobe_native::NativeCategory {
                label: String::from("Worn Variants & Tools"),
                entries,
            });
        }

        categories.truncate(wardrobe_native::MAX_AM_CATS);
        self.native_categories = categories;
        self.native_bs_entries = bs_entries;
        self.native_mv_entries = mv_entries;
        let show_naked = !sliders::external_body_mod_detected();
        wardrobe_native::sync_standalone_tabs(
            &self.native_bs_entries,
            &self.native_mv_entries,
            show_naked,
        );
        wardrobe_native::sync_categories(&self.native_categories);
    }

    pub(crate) fn sync_native_wardrobe_if_model_changed(&mut self, g: &Game<'_>) {
        if !self.sliders.native_wardrobe || !wardrobe_native::is_installed() {
            return;
        }
        let cur = g
            .player()
            .ok()
            .and_then(|p| p.model().ok())
            .map(|m| m.hash())
            .unwrap_or(0);
        if cur != 0 && cur != self.native_last_model {
            self.sync_native_wardrobe(g);
            self.sync_pause_mod_settings_state(g);
        }
    }

    /// Cycles the color/style variant of `target_hash` (or the first multi-variant worn clothing
    /// piece if `target_hash == 0`), mirroring cleanly onto the Wardrobe preview/clone ped.
    fn cycle_worn_clothing_variant(&mut self, g: &Game<'_>, target_hash: u32) {
        let Ok((who, now)) = self.current(g) else { return };
        let model = g
            .ped_from_handle(who)
            .and_then(|p| p.model().ok())
            .map(|m| m.hash())
            .unwrap_or(0);
        for (idx, it) in now.iter().enumerate() {
            if target_hash != 0 && it.hash != target_hash {
                continue;
            }
            let Some(&pi) = self.by_hash.get(&it.hash) else { continue };
            let p = &self.pieces[pi];
            if p.body || p.variants.len() < 2 {
                continue;
            }
            let vpos = p.variants.iter().position(|&v| v == it.variant).unwrap_or(0);
            let next_idx = (vpos + 1) % p.variants.len();
            let next_v = p.variants[next_idx];
            let mut items = now.clone();
            items[idx].variant = next_v;
            let style_nm = self.style_name(g, p, next_idx);
            let what = format!("Wardrobe: {} ({style_nm})", p.label);
            if wardrobe_native::is_in_wardrobe() {
                self.native_preview_base = Some((who, items.clone()));
                if model != 0 {
                    self.native_committed = Some((model, items.clone()));
                }
            }
            let _ = self.change_to(g, who, &now, items, what, None);
            return;
        }
        say(g, "No worn clothing piece has alternate variants");
    }

    /// One-shot body/genital hair sync right after entering the Safehouse Wardrobe: checks BOTH
    /// `player_ped` AND the newly spawned Wardrobe preview/clone ped so shaved/custom genital hair
    /// (`body_hair.txt`) stays respected inside the Wardrobe mirror with zero looping.
    fn apply_wardrobe_open_hair_once(&mut self, g: &Game<'_>) {
        if !wardrobe_native::is_in_wardrobe()
            || !self.sliders.persist_body_hair
            || self.menu_open
            || self.npc_swapping
            || self.native_preview_base.is_some()
        {
            return;
        }
        let Ok(me) = g.player() else { return };
        let Ok(who) = me.entity().handle() else { return };
        let Ok(model) = me.model() else { return };
        self.read_body_hair(g);
        let Some(saved_hair) = self.body_hair.get(model.hash()).cloned() else { return };
        if self.pieces.is_empty() && self.load(g).is_err() {
            return;
        }
        let Ok(o) = Outfit::of(g, &me) else { return };
        let player_items = o.items(g);
        o.release(g);
        if player_items.len() <= 1 {
            return;
        }
        let refused: &[Item] = self.refused.iter().find(|r| r.0 == who).map_or(&[], |r| r.1.as_slice());
        let player_target =
            body_hair::apply_to_items(&player_items, &saved_hair, |h| self.piece_kind_of(h), refused);
        let clone_dirty = self.wardrobe_clone_peds(g, who).into_iter().any(|ch| {
            g.ped_from_handle(ch)
                .and_then(|p| Outfit::of(g, &p).ok())
                .is_some_and(|co| {
                    let ci = co.items(g);
                    co.release(g);
                    body_hair::apply_to_items(&ci, &saved_hair, |h| self.piece_kind_of(h), refused)
                        .is_some()
                })
        });
        let Some(target) = player_target.or_else(|| clone_dirty.then(|| player_items.clone())) else {
            return;
        };
        viper::log!(
            "wardrobe_native: syncing persisted body/genital hair onto Wardrobe ped(s) for {:016X} ({} kind(s), clone_dirty={clone_dirty})",
            model.hash(),
            saved_hair.len(),
        );
        let _ = self.change_from_restore_silent(
            g,
            who,
            &player_items,
            target,
            String::from("Wardrobe body/genital hair synced"),
            None,
        );
    }

    /// One-shot post-exit check right after leaving the Safehouse Wardrobe: if GTA VI's Wardrobe
    /// exit script overwrote edits committed from our `"Appearance Menu"` tab (or re-added default
    /// genital hair), re-apply cleanly ONCE.
    fn verify_wardrobe_exit_once(&mut self, g: &Game<'_>) {
        if wardrobe_native::is_in_wardrobe() || self.menu_open || self.npc_swapping {
            return;
        }
        let Ok(me) = g.player() else { return };
        let Ok(who) = me.entity().handle() else { return };
        let Ok(model) = me.model() else { return };
        let Ok(o) = Outfit::of(g, &me) else { return };
        let now = o.items(g);
        o.release(g);
        if now.len() <= 1 {
            return;
        }
        if wardrobe_native::take_external_commit() {
            self.native_committed = None;
            self.native_preview_base = None;
        }
        if let Some((comm_model, committed)) = self.native_committed.take() {
            if comm_model == model.hash() && !committed.is_empty() {
                let mut a: Vec<(u32, u32)> = now.iter().map(|i| (i.hash, i.variant)).collect();
                let mut b: Vec<(u32, u32)> = committed.iter().map(|i| (i.hash, i.variant)).collect();
                a.sort_unstable();
                b.sort_unstable();
                if a != b {
                    viper::log!(
                        "wardrobe_native: preserving committed Appearance Menu Wardrobe edits after exit ({} items)",
                        committed.len()
                    );
                    let _ = self.change_from_restore_silent(
                        g,
                        who,
                        &now,
                        committed,
                        String::from("Preserved Wardrobe Appearance Menu edits"),
                        None,
                    );
                    return;
                }
            }
        }
        // Even if the player only browsed native tabs, ensure shaved/custom body & genital hair holds on exit.
        if self.sliders.persist_body_hair {
            self.read_body_hair(g);
            if let Some(saved_hair) = self.body_hair.get(model.hash()).cloned() {
                let refused: &[Item] = self.refused.iter().find(|r| r.0 == who).map_or(&[], |r| r.1.as_slice());
                if let Some(target) =
                    body_hair::apply_to_items(&now, &saved_hair, |h| self.piece_kind_of(h), refused)
                {
                    let _ = self.change_from_restore_silent(
                        g,
                        who,
                        &now,
                        target,
                        String::from("Preserved body/genital hair after Wardrobe"),
                        None,
                    );
                }
            }
        }
    }

    /// Equips, toggles off, or previews a single item (`item`) onto `base`.
    /// - For clothing items (`!p.body`): clicking an already-worn piece (`commit`) **removes** it
    ///   cleanly (use `Worn Variants & Tools` to cycle color/style variants).
    /// - For body/hair items (`p.body`): clicking an already-worn multi-variant item cycles its style.
    fn apply_native_single_item(
        &mut self,
        g: &Game<'_>,
        cat: usize,
        idx: usize,
        who: ScriptHandle,
        base: &[Item],
        label: &str,
        mut item: Item,
        commit: bool,
    ) {
        let model = g
            .ped_from_handle(who)
            .and_then(|p| p.model().ok())
            .map(|m| m.hash())
            .unwrap_or(0);
        let is_body_piece = self
            .by_hash
            .get(&item.hash)
            .is_some_and(|&pi| self.pieces[pi].body);
        // Check BOTH `base` AND the actual live ped `Outfit` so fallback outfit pieces and items
        // worn prior to re-entering the Wardrobe ALWAYS match and toggle OFF reliably on Select!
        let live_items: Vec<Item> = g
            .ped_from_handle(who)
            .and_then(|p| Outfit::of(g, &p).ok())
            .map(|o| {
                let items = o.items(g);
                o.release(g);
                items
            })
            .unwrap_or_default();
        let effective_base: &[Item] = if !base.is_empty() && (base.iter().any(|it| it.hash == item.hash) || !live_items.iter().any(|it| it.hash == item.hash)) {
            base
        } else if !live_items.is_empty() {
            &live_items
        } else {
            base
        };
        let already_worn = effective_base.iter().any(|it| it.hash == item.hash);

        // Selecting an already-worn clothing/accessory piece takes it off cleanly!
        if commit && !is_body_piece && already_worn {
            let items: Vec<Item> = effective_base
                .iter()
                .copied()
                .filter(|old| old.hash != item.hash)
                .collect();
            let filtered = self.apply_cbbe_compat_filter(effective_base, items);
            let clean_lbl = label.strip_prefix("[Worn] ").unwrap_or(label);
            let what = format!("Wardrobe: removed {clean_lbl}");
            self.native_preview_base = Some((who, filtered.clone()));
            if model != 0 {
                self.native_committed = Some((model, filtered.clone()));
            }
            wardrobe_native::set_label(wardrobe_native::leaf_hash(cat, idx), clean_lbl);
            let _ = self.change(g, who, effective_base, filtered, what);
            return;
        }

        // For body/hair pieces with multiple variants, selecting again cycles its style/color.
        let mut style_suffix = String::new();
        if commit {
            if let Some(cur_item) = effective_base.iter().find(|it| it.hash == item.hash) {
                if let Some(&pi) = self.by_hash.get(&item.hash) {
                    let p = &self.pieces[pi];
                    if p.variants.len() > 1 {
                        let vpos = p.variants.iter().position(|&v| v == cur_item.variant).unwrap_or(0);
                        let next_idx = (vpos + 1) % p.variants.len();
                        item.variant = p.variants[next_idx];
                        style_suffix = format!(" ({})", self.style_name(g, p, next_idx));
                    }
                }
            }
        }
        let mut items = effective_base.to_vec();
        if let Some(&pi) = self.by_hash.get(&item.hash) {
            let new_p = &self.pieces[pi];
            let kind_hash = new_p.kind_hash;
            if self.replace || new_p.body {
                items.retain(|old| {
                    old.hash != item.hash
                        && self
                            .by_hash
                            .get(&old.hash)
                            .is_none_or(|&oi| !Self::replaces(new_p, &self.pieces[oi]))
                        && !(new_p.body && self.piece_kind_of(old.hash) == Some(kind_hash))
                });
            } else {
                items.retain(|old| old.hash != item.hash);
            }
        } else {
            items.retain(|old| old.hash != item.hash);
        }
        items.push(item);
        let filtered = self.apply_cbbe_compat_filter(effective_base, items);
        let clean_lbl = label.strip_prefix("[Worn] ").unwrap_or(label);
        let what = format!("Wardrobe: {clean_lbl}{style_suffix}");
        if commit {
            self.native_preview_base = Some((who, filtered.clone()));
            if model != 0 {
                self.native_committed = Some((model, filtered.clone()));
            }
            if !is_body_piece {
                let worn_lbl = wardrobe_native::format_row_label("", &format!("[Worn] {clean_lbl}"));
                wardrobe_native::set_label(wardrobe_native::leaf_hash(cat, idx), &worn_lbl);
            }
            let _ = self.change(g, who, effective_base, filtered, what);
        } else {
            let _ = self.change_from_restore_silent(g, who, effective_base, filtered, what, None);
        }
    }

    /// Executes pending commands posted by `wardrobe_native` safely on VIper's script thread.
    fn refresh_all_bs_slider_labels(&self, slot: usize) {
        let lead = &self.sliders.leads[slot];
        let uncapped = self.sliders.uncapped;
        let active_preset = if lead.active_preset.is_empty() {
            "Vanilla Stock"
        } else {
            lead.active_preset.as_str()
        };
        for (i, entry) in self.native_bs_entries.iter().enumerate() {
            let text = match entry {
                wardrobe_native::NativeEntry::BodyPresetCycle { .. } => {
                    format!("Preset: {active_preset} (L/R)")
                }
                wardrobe_native::NativeEntry::SaveBodyPreset { .. } => {
                    format!("Save Preset: {active_preset}")
                }
                wardrobe_native::NativeEntry::BodySlider { channel_idx, .. } => {
                    if let Some(ch) = sliders::CHANNELS.get(*channel_idx) {
                        let (lo, hi) = ch.range(uncapped);
                        let v = lead.get(ch.id).clamp(lo, hi);
                        let bar = wardrobe_native::slider_bar(v, lo, hi);
                        format!("{}: {bar} {:+.0}%", ch.label, v * 100.0)
                    } else {
                        continue;
                    }
                }
                wardrobe_native::NativeEntry::BodyNormalTierCycle { .. } => {
                    format!("Skin Normals: {} (L/R)", lead.normal_tier.label())
                }
                wardrobe_native::NativeEntry::BodyUncappedToggle { .. } => {
                    format!("Uncapped Range: {} (L/R)", if uncapped { "ON" } else { "OFF" })
                }
                _ => continue,
            };
            wardrobe_native::update_bs_row_label_live(i, &text);
        }
    }

    fn handle_body_studio_step(&mut self, g: &Game<'_>, row: usize, right: bool, fine: bool) {
        let Some(entry) = self.native_bs_entries.get(row).cloned() else {
            return;
        };
        let is_male = upstream_rva::local_player_is_male().unwrap_or_else(|| {
            g.player()
                .ok()
                .and_then(|p| p.model().ok())
                .is_some_and(|m| m.hash() == LEAD_MAN.hash())
        });
        let slot = if is_male { 0 } else { 1 };
        match entry {
            wardrobe_native::NativeEntry::BodyPresetCycle { .. } => {
                let presets = self.obody_preset_entries(is_male);
                if presets.is_empty() {
                    return;
                }
                let cur_name = &self.sliders.leads[slot].active_preset;
                let cur_idx = presets
                    .iter()
                    .position(|(_, name, _, _)| name.eq_ignore_ascii_case(cur_name));
                let next_idx = match cur_idx {
                    Some(i) if right => (i + 1) % presets.len(),
                    Some(i) => (i + presets.len() - 1) % presets.len(),
                    None => 0,
                };
                let (_, name, is_starter, raw_idx) = presets[next_idx].clone();
                if is_starter {
                    if let Some(st) = sliders::STARTER_PRESETS.get(raw_idx) {
                        self.sliders.leads[slot].apply_starter(st);
                        if st.uncapped {
                            self.sliders.uncapped = true;
                        }
                    }
                } else if let Some(vp) = self.vicbbe_presets.get(raw_idx).cloned() {
                    self.sliders.leads[slot].apply_vicbbe_preset(&vp);
                    if vp.uncapped {
                        self.sliders.uncapped = true;
                    }
                }
                self.sliders.leads[slot].active_preset = name;
                self.sliders.sync_atomics();
                self.write_sliders(g);
                if let Ok(me) = g.player() {
                    let _ = sliders::apply_to_ped(
                        me.entity().address(),
                        is_male,
                        self.sliders.uncapped,
                        &self.sliders.leads[slot],
                    );
                }
                self.refresh_all_bs_slider_labels(slot);
                self.sync_pause_mod_settings_state(g);
            }
            wardrobe_native::NativeEntry::BodySlider { channel_idx, .. } => {
                let Some(ch) = sliders::CHANNELS.get(channel_idx) else {
                    return;
                };
                let (lo, hi) = ch.range(self.sliders.uncapped);
                let cur = self.sliders.leads[slot].get(ch.id);
                let mag = if fine { 0.02 } else { 0.10 };
                let step = if right { mag } else { -mag };
                let next = (cur + step).clamp(lo, hi);
                self.sliders.leads[slot].set(ch.id, next);
                self.sliders.sync_atomics();
                self.write_sliders(g);
                if let Ok(me) = g.player() {
                    let _ = sliders::apply_to_ped(
                        me.entity().address(),
                        is_male,
                        self.sliders.uncapped,
                        &self.sliders.leads[slot],
                    );
                }
                let bar = wardrobe_native::slider_bar(next, lo, hi);
                wardrobe_native::update_bs_row_label_live(
                    row,
                    &format!("{}: {bar} {:+.0}%", ch.label, next * 100.0),
                );
            }
            wardrobe_native::NativeEntry::BodyNormalTierCycle { .. } => {
                let tiers = [
                    sliders::NormalTier::Auto,
                    sliders::NormalTier::Smooth,
                    sliders::NormalTier::Athletic,
                    sliders::NormalTier::SixPackAbs,
                    sliders::NormalTier::Heavy,
                ];
                let cur = self.sliders.leads[slot].normal_tier;
                let idx = tiers.iter().position(|&t| t == cur).unwrap_or(0);
                let next = if right {
                    tiers[(idx + 1) % tiers.len()]
                } else {
                    tiers[(idx + tiers.len() - 1) % tiers.len()]
                };
                self.sliders.leads[slot].normal_tier = next;
                self.sliders.sync_atomics();
                self.write_sliders(g);
                wardrobe_native::update_bs_row_label_live(
                    row,
                    &format!("Skin Normals: {} (L/R)", next.label()),
                );
                self.sync_pause_mod_settings_state(g);
            }
            wardrobe_native::NativeEntry::BodyUncappedToggle { .. } => {
                self.sliders.uncapped = !self.sliders.uncapped;
                self.sliders.sync_atomics();
                self.write_sliders(g);
                self.refresh_all_bs_slider_labels(slot);
                self.sync_pause_mod_settings_state(g);
            }
            _ => {}
        }
    }

    fn handle_body_studio_reset_row(&mut self, g: &Game<'_>, row: usize) {
        let Some(entry) = self.native_bs_entries.get(row).cloned() else {
            return;
        };
        let is_male = upstream_rva::local_player_is_male().unwrap_or_else(|| {
            g.player()
                .ok()
                .and_then(|p| p.model().ok())
                .is_some_and(|m| m.hash() == LEAD_MAN.hash())
        });
        let slot = if is_male { 0 } else { 1 };
        match entry {
            wardrobe_native::NativeEntry::BodySlider { channel_idx, .. } => {
                if let Some(ch) = sliders::CHANNELS.get(channel_idx) {
                    let (lo, hi) = ch.range(self.sliders.uncapped);
                    self.sliders.leads[slot].set(ch.id, 0.0);
                    self.sliders.sync_atomics();
                    self.write_sliders(g);
                    if let Ok(me) = g.player() {
                        let _ = sliders::apply_to_ped(
                            me.entity().address(),
                            is_male,
                            self.sliders.uncapped,
                            &self.sliders.leads[slot],
                        );
                    }
                    let bar = wardrobe_native::slider_bar(0.0, lo, hi);
                    wardrobe_native::update_bs_row_label_live(
                        row,
                        &format!("{}: {bar} +0%", ch.label),
                    );
                }
            }
            wardrobe_native::NativeEntry::BodyNormalTierCycle { .. } => {
                self.sliders.leads[slot].normal_tier = sliders::NormalTier::Auto;
                self.sliders.sync_atomics();
                self.write_sliders(g);
                wardrobe_native::update_bs_row_label_live(row, "Skin Normals: Auto (L/R)");
            }
            _ => {}
        }
    }

    pub(crate) fn tick_native_wardrobe(&mut self, g: &Game<'_>) {
        if wardrobe_native::take_external_commit() {
            self.native_committed = None;
            self.native_preview_base = None;
        }
        while let Some(cmd) = wardrobe_native::poll_command(g.now_ms()) {
            if self.menu_open || self.npc_swapping {
                return;
            }
            match cmd {
                wardrobe_native::PendingCommand::WardrobeOpened => {
                    self.native_preview_base = None;
                    self.native_committed = None;
                    self.native_height_preview = None;
                    self.native_head_preview = None;
                    self.native_jiggle_preview = None;
                    self.native_face_preview = None;
                    let _ = self.load(g);
                    self.sync_native_wardrobe(g);
                    // Sync saved shaved/custom body & genital hair + custom scales ONCE onto both
                    // `player_ped` and the newly spawned Wardrobe preview/clone ped.
                    let this1 = self.this.clone();
                    g.after(350, move |g| {
                        if let Some(t) = this1.upgrade() {
                            if let Ok(mut w) = t.try_borrow_mut() {
                                w.apply_wardrobe_open_hair_once(g);
                                w.tick_live_heights(g);
                            }
                        }
                        Ok(())
                    });
                    let this2 = self.this.clone();
                    g.after(1050, move |g| {
                        if let Some(t) = this2.upgrade() {
                            if let Ok(mut w) = t.try_borrow_mut() {
                                w.apply_wardrobe_open_hair_once(g);
                                w.tick_live_heights(g);
                            }
                        }
                        Ok(())
                    });
                }
                wardrobe_native::PendingCommand::WardrobeExited => {
                    self.native_preview_base = None;
                    let mut restore_slots = [false; 2];
                    if let Some((slot, _)) = self.native_height_preview.take() {
                        restore_slots[slot.min(1)] = true;
                    }
                    if let Some((slot, _)) = self.native_head_preview.take() {
                        restore_slots[slot.min(1)] = true;
                    }
                    if let Some((slot, _)) = self.native_jiggle_preview.take() {
                        restore_slots[slot.min(1)] = true;
                    }
                    if let Some((slot, _)) = self.native_face_preview.take() {
                        let sl = slot.min(1);
                        face_sculpt::publish_slot(sl, &self.sliders.leads[sl].face);
                        restore_slots[sl] = true;
                    }
                    for slot in 0..2 {
                        if restore_slots[slot] {
                            let (h, head, jig) = self.effective_scales(slot);
                            let _ = self.apply_scales_now(g, slot, h, head, jig, true);
                        }
                    }
                    self.hair_guard.reset();
                    let this = self.this.clone();
                    g.after(450, move |g| {
                        if let Some(t) = this.upgrade() {
                            if let Ok(mut w) = t.try_borrow_mut() {
                                w.verify_wardrobe_exit_once(g);
                                w.tick_live_heights(g);
                            }
                        }
                        Ok(())
                    });
                }
                wardrobe_native::PendingCommand::EnteredAmTab => {
                    // Refresh `Worn Pieces (Remove)` and `[Worn]` tags live whenever the player
                    // enters the Appearance Menu tab or returns from a submenu so pieces equipped
                    // in vanilla Wardrobe tabs or `Mandy and Vicki` appear immediately!
                    self.sync_native_wardrobe(g);
                }
                wardrobe_native::PendingCommand::RestorePreview => {
                    let mut restore_slots = [false; 2];
                    if let Some((slot, _)) = self.native_height_preview.take() {
                        restore_slots[slot.min(1)] = true;
                    }
                    if let Some((slot, _)) = self.native_head_preview.take() {
                        restore_slots[slot.min(1)] = true;
                    }
                    if let Some((slot, _)) = self.native_jiggle_preview.take() {
                        restore_slots[slot.min(1)] = true;
                    }
                    if let Some((slot, _)) = self.native_face_preview.take() {
                        let sl = slot.min(1);
                        face_sculpt::publish_slot(sl, &self.sliders.leads[sl].face);
                        restore_slots[sl] = true;
                    }
                    for slot in 0..2 {
                        if restore_slots[slot] {
                            let (h, head, jig) = self.effective_scales(slot);
                            let _ = self.apply_scales_now(g, slot, h, head, jig, true);
                        }
                    }
                    if let Some((who, base)) = self.native_preview_base.take() {
                        let cur = g
                            .ped_from_handle(who)
                            .and_then(|p| Outfit::of(g, &p).ok())
                            .map(|o| {
                                let items = o.items(g);
                                o.release(g);
                                items
                            })
                            .unwrap_or_default();
                        let _ = self.change_from_restore_silent(
                            g,
                            who,
                            &cur,
                            base,
                            String::from("Wardrobe preview restored"),
                            None,
                        );
                    }
                }
                wardrobe_native::PendingCommand::BodyStudioStep { row, right, fine } => {
                    self.handle_body_studio_step(g, row, right, fine);
                }
                wardrobe_native::PendingCommand::BodyStudioQuickSave => {
                    let slot = self.slider_slot(g);
                    self.sliders.sync_atomics();
                    self.write_sliders(g);
                    self.sync_pause_mod_settings_state(g);
                    let who = if slot == 0 { "Jason" } else { "Lucia" };
                    say(g, &format!("Body Studio: saved {who}'s sliders"));
                }
                wardrobe_native::PendingCommand::BodyStudioResetRow { row } => {
                    self.handle_body_studio_reset_row(g, row);
                }
                wardrobe_native::PendingCommand::EquipNaked => {
                    if let Ok((who, base)) = self.current(g) {
                        let model = g
                            .player()
                            .ok()
                            .and_then(|p| p.model().ok())
                            .map(|m| m.hash())
                            .unwrap_or(0);
                        let items: Vec<Item> = base
                            .iter()
                            .copied()
                            .filter(|old| {
                                self.by_hash
                                    .get(&old.hash)
                                    .is_none_or(|&pi| self.pieces[pi].body)
                            })
                            .collect();
                        let filtered = self.apply_cbbe_compat_filter(&base, items);
                        self.native_preview_base = Some((who, filtered.clone()));
                        if model != 0 {
                            self.native_committed = Some((model, filtered.clone()));
                        }
                        let _ = self.change(
                            g,
                            who,
                            &base,
                            filtered,
                            String::from("Outfits -> Naked equipped (keep-on-exit armed)"),
                        );
                    }
                }
                wardrobe_native::PendingCommand::Preview { cat, idx }
                | wardrobe_native::PendingCommand::Commit { cat, idx } => {
                    let commit = matches!(cmd, wardrobe_native::PendingCommand::Commit { .. });
                    let Some(entry) = (if cat == wardrobe_native::CAT_IDX_BS {
                        self.native_bs_entries.get(idx).cloned()
                    } else if cat == wardrobe_native::CAT_IDX_MV {
                        self.native_mv_entries.get(idx).cloned()
                    } else {
                        self.native_categories
                            .get(cat)
                            .and_then(|c| c.entries.get(idx))
                            .cloned()
                    }) else {
                        continue;
                    };
                    if !commit && !entry.preview_on_hover() {
                        continue;
                    }
                    // HeightScale / HeadScale / BreastJiggle / ToggleYieldIntimacy operate with
                    // ZERO outfit rebuild — handle before capturing `native_preview_base`!
                    match &entry {
                        wardrobe_native::NativeEntry::HeightScale { scale_x100, .. } => {
                            let slot = self.slider_slot(g);
                            let mult = height::from_x100(*scale_x100);
                            self.height_lock_guards[slot].reset();
                            height::set_slot_yielding(slot, false);
                            let (_, head_m, jig_m) = self.effective_scales(slot);
                            if commit {
                                self.native_height_preview = None;
                                self.sliders.leads[slot].set_height(mult);
                                self.write_sliders(g);
                                let _ = self.apply_scales_now(g, slot, mult, head_m, jig_m, true);
                                let who_name = if slot == 0 { "Jason" } else { "Lucia" };
                                if height::is_vanilla(mult) {
                                    if !self.sliders.leads[slot].has_any_scale_override() {
                                        self.height_apply_logged[slot] = false;
                                    }
                                    say(g, &format!("Wardrobe: restored {who_name}'s height to Vanilla (1.00x)"));
                                } else {
                                    say(g, &format!("Wardrobe: {who_name} height set to {mult:.2}x"));
                                }
                            } else {
                                self.native_height_preview = Some((slot, mult));
                                let _ = self.apply_scales_now(g, slot, mult, head_m, jig_m, true);
                            }
                            continue;
                        }
                        wardrobe_native::NativeEntry::HeadScale { scale_x100, .. } => {
                            let slot = self.slider_slot(g);
                            let hmult = height::head_from_x100(*scale_x100);
                            let (body_m, _, jig_m) = self.effective_scales(slot);
                            if commit {
                                self.native_head_preview = None;
                                self.sliders.leads[slot].set_head_scale(hmult);
                                self.write_sliders(g);
                                let _ = self.apply_scales_now(g, slot, body_m, hmult, jig_m, true);
                                let who_name = if slot == 0 { "Jason" } else { "Lucia" };
                                if height::is_vanilla_head(hmult) {
                                    if !self.sliders.leads[slot].has_any_scale_override() {
                                        self.height_apply_logged[slot] = false;
                                    }
                                    say(g, &format!("Wardrobe: restored {who_name}'s head size to Vanilla (100%)"));
                                } else {
                                    say(
                                        g,
                                        &format!(
                                            "Wardrobe: {who_name} head size set to {}%",
                                            height::head_to_x100(hmult)
                                        ),
                                    );
                                }
                            } else {
                                self.native_head_preview = Some((slot, hmult));
                                let _ = self.apply_scales_now(g, slot, body_m, hmult, jig_m, true);
                            }
                            continue;
                        }
                        wardrobe_native::NativeEntry::BreastJiggle { scale_x100, .. } => {
                            let slot = self.slider_slot(g);
                            let jmult = height::jiggle_from_x100(*scale_x100);
                            let (body_m, head_m, _) = self.effective_scales(slot);
                            if commit {
                                self.native_jiggle_preview = None;
                                self.sliders.leads[slot].set_breast_jiggle(jmult);
                                self.sliders.sync_atomics();
                                self.write_sliders(g);
                                let _ = self.apply_scales_now(g, slot, body_m, head_m, jmult, true);
                                self.sync_pause_mod_settings_state(g);
                                let who_name = if slot == 0 { "Jason" } else { "Lucia" };
                                if height::is_vanilla_jiggle(jmult) {
                                    if !self.sliders.leads[slot].has_any_scale_override() {
                                        self.height_apply_logged[slot] = false;
                                    }
                                    say(g, &format!("Wardrobe: restored {who_name}'s breast jiggle to Vanilla (100%)"));
                                } else {
                                    say(
                                        g,
                                        &format!(
                                            "Wardrobe: {who_name} breast jiggle set to {}%",
                                            height::jiggle_to_x100(jmult)
                                        ),
                                    );
                                }
                            } else {
                                self.native_jiggle_preview = Some((slot, jmult));
                                let _ = self.apply_scales_now(g, slot, body_m, head_m, jmult, true);
                            }
                            continue;
                        }
                        wardrobe_native::NativeEntry::FacePreset { preset_idx, .. } => {
                            if let Some(preset) = face_sculpt::PRESETS.get(*preset_idx) {
                                let slot = self.slider_slot(g);
                                let mut face = face_sculpt::CharacterFace::default();
                                face.apply_preset(preset);
                                let (body_m, head_m, jig_m) = self.effective_scales(slot);
                                if commit {
                                    self.native_face_preview = None;
                                    self.sliders.leads[slot].face = face;
                                    self.sliders.sync_atomics();
                                    self.write_sliders(g);
                                    let _ = self.apply_scales_now(g, slot, body_m, head_m, jig_m, true);
                                    let who_name = if slot == 0 { "Jason" } else { "Lucia" };
                                    say(g, &format!("Wardrobe: {who_name} face set to {}", preset.name));
                                } else {
                                    self.native_face_preview = Some((slot, face));
                                    face_sculpt::publish_slot(slot, &face);
                                    let _ = self.apply_scales_now(g, slot, body_m, head_m, jig_m, true);
                                }
                            }
                            continue;
                        }
                        wardrobe_native::NativeEntry::ToggleYieldIntimacy { .. } => {
                            if commit {
                                let next_on = !self.sliders.yield_scale_in_intimacy;
                                self.sliders.yield_scale_in_intimacy = next_on;
                                self.sliders.sync_atomics();
                                if !next_on {
                                    for sl in 0..2 {
                                        self.height_lock_guards[sl].reset();
                                        height::set_slot_yielding(sl, false);
                                    }
                                }
                                self.write_sliders(g);
                                self.sync_native_wardrobe(g);
                                say(
                                    g,
                                    if next_on {
                                        "Wardrobe: Reset scale during intimacy ON"
                                    } else {
                                        "Wardrobe: Reset scale during intimacy OFF (keeps custom scale)"
                                    },
                                );
                            }
                            continue;
                        }
                        _ => {}
                    }
                    let _ = self.load(g);
                    // Capture clean preview base ONCE on first hover so scrolling across items
                    // previews each choice cleanly without stacking previous hovered items!
                    if self.native_preview_base.is_none() {
                        if let Ok((who, base)) = self.current(g) {
                            if !base.is_empty() {
                                self.native_preview_base = Some((who, base));
                            }
                        }
                    }
                    let (who, base) = match self.native_preview_base.clone() {
                        Some((w, b)) => (w, b),
                        None => match self.current(g) {
                            Ok(pair) => pair,
                            Err(_) => continue,
                        },
                    };
                    let model = g
                        .ped_from_handle(who)
                        .and_then(|p| p.model().ok())
                        .map(|m| m.hash())
                        .unwrap_or(0);

                    match entry {
                        wardrobe_native::NativeEntry::RemovePiece { label, hash } => {
                            if commit {
                                let live_items: Vec<Item> = g
                                    .ped_from_handle(who)
                                    .and_then(|p| Outfit::of(g, &p).ok())
                                    .map(|o| {
                                        let items = o.items(g);
                                        o.release(g);
                                        items
                                    })
                                    .unwrap_or_default();
                                let src: &[Item] = if base.iter().any(|old| old.hash == hash) || live_items.is_empty() {
                                    &base
                                } else {
                                    &live_items
                                };
                                let items: Vec<Item> =
                                    src.iter().copied().filter(|old| old.hash != hash).collect();
                                let filtered = self.apply_cbbe_compat_filter(src, items);
                                let clean = label.strip_prefix("Remove: ").unwrap_or(&label);
                                let what = format!("Wardrobe: removed {clean}");
                                self.native_preview_base = Some((who, filtered.clone()));
                                if model != 0 {
                                    self.native_committed = Some((model, filtered.clone()));
                                }
                                let done_lbl = wardrobe_native::format_row_label("Removed", clean);
                                wardrobe_native::set_label(wardrobe_native::leaf_hash(cat, idx), &done_lbl);
                                let _ = self.change(g, who, src, filtered, what);
                            }
                        }
                        wardrobe_native::NativeEntry::StripAllClothing { .. }
                        | wardrobe_native::NativeEntry::NakedOutfit { .. } => {
                            if commit {
                                let items: Vec<Item> = base
                                    .iter()
                                    .copied()
                                    .filter(|old| {
                                        self.by_hash
                                            .get(&old.hash)
                                            .is_none_or(|&pi| self.pieces[pi].body)
                                    })
                                    .collect();
                                let filtered = self.apply_cbbe_compat_filter(&base, items);
                                self.native_preview_base = Some((who, filtered.clone()));
                                if model != 0 {
                                    self.native_committed = Some((model, filtered.clone()));
                                }
                                let _ = self.change(
                                    g,
                                    who,
                                    &base,
                                    filtered,
                                    String::from("Wardrobe: Naked equipped (keep-on-exit armed)"),
                                );
                            }
                        }
                        wardrobe_native::NativeEntry::BodyPreset { preset_idx, .. } => {
                            if let Some(preset) = sliders::STARTER_PRESETS.get(preset_idx) {
                                let slot = if model == LEAD_MAN.hash() { 0 } else { 1 };
                                let mut preview = self.sliders.leads[slot].clone();
                                preview.apply_starter(preset);
                                let uncapped = self.sliders.uncapped || preset.uncapped;
                                if let Ok(me) = g.player() {
                                    let _ = sliders::apply_to_ped(
                                        me.entity().address(),
                                        slot == 0,
                                        uncapped,
                                        &preview,
                                    );
                                }
                                if commit {
                                    if preset.uncapped {
                                        self.sliders.uncapped = true;
                                    }
                                    self.sliders.leads[slot] = preview;
                                    self.sliders.sync_atomics();
                                    self.write_sliders(g);
                                    say(g, &format!("Body Studio: applied {}", preset.name));
                                }
                            }
                        }
                        wardrobe_native::NativeEntry::VicbbePreset { idx, .. } => {
                            if let Some(vp) = self.vicbbe_presets.get(idx).cloned() {
                                let slot = if model == LEAD_MAN.hash() { 0 } else { 1 };
                                let mut preview = self.sliders.leads[slot].clone();
                                preview.apply_vicbbe_preset(&vp);
                                let uncapped = self.sliders.uncapped || vp.uncapped;
                                if let Ok(me) = g.player() {
                                    let _ = sliders::apply_to_ped(
                                        me.entity().address(),
                                        slot == 0,
                                        uncapped,
                                        &preview,
                                    );
                                }
                                if commit {
                                    if vp.uncapped {
                                        self.sliders.uncapped = true;
                                    }
                                    self.sliders.leads[slot] = preview;
                                    self.sliders.sync_atomics();
                                    self.write_sliders(g);
                                    say(g, &format!("Body Studio: applied {}", vp.name));
                                }
                            }
                        }
                        wardrobe_native::NativeEntry::NormalTier { tier, .. } => {
                            if commit {
                                let slot = if model == LEAD_MAN.hash() { 0 } else { 1 };
                                self.sliders.leads[slot].normal_tier = tier;
                                self.sliders.sync_atomics();
                                self.write_sliders(g);
                                say(g, &format!("Skin Normals: {}", tier.label()));
                            }
                        }
                        wardrobe_native::NativeEntry::BodyPresetCycle { .. } => {
                            if commit {
                                self.handle_body_studio_step(g, idx, true, false);
                            }
                        }
                        wardrobe_native::NativeEntry::BodySlider { .. } => {
                            if commit {
                                self.handle_body_studio_step(g, idx, true, false);
                            }
                        }
                        wardrobe_native::NativeEntry::BodyNormalTierCycle { .. } => {
                            if commit {
                                self.handle_body_studio_step(g, idx, true, false);
                            }
                        }
                        wardrobe_native::NativeEntry::BodyUncappedToggle { .. } => {
                            if commit {
                                self.handle_body_studio_step(g, idx, true, false);
                            }
                        }
                        wardrobe_native::NativeEntry::SaveNewBodyPreset { .. }
                        | wardrobe_native::NativeEntry::SaveBodyPreset { .. } => {
                            if commit {
                                let slot = if model == LEAD_MAN.hash() { 0 } else { 1 };
                                let is_male = slot == 0;
                                let who = if is_male { "jason" } else { "lucia" };
                                let n = self.vicbbe_presets.len() + 1;
                                let name = format!("{} Custom #{n}", if is_male { "Jason" } else { "Lucia" });
                                let filename = format!("cbbe_presets/custom_{who}_{n}.json");
                                let json = sliders::serialize_vicbbe_json(
                                    &name,
                                    is_male,
                                    self.sliders.uncapped,
                                    &self.sliders.leads[slot],
                                );
                                if g.write_mod_file(&filename, json.as_bytes()).is_ok() {
                                    self.sliders.leads[slot].active_preset = name.clone();
                                    self.write_sliders(g);
                                    self.load_vicbbe_presets(g);
                                    wardrobe_native::update_bs_row_label_live(
                                        idx,
                                        &format!("SAVED: {name}!"),
                                    );
                                    say(g, &format!("Body Studio: saved {name}"));
                                }
                            }
                        }
                        wardrobe_native::NativeEntry::ResetBodyStock { .. } => {
                            if commit {
                                let slot = if model == LEAD_MAN.hash() { 0 } else { 1 };
                                self.sliders.leads[slot].clear();
                                self.sliders.sync_atomics();
                                self.write_sliders(g);
                                if let Ok(me) = g.player() {
                                    let _ = sliders::apply_to_ped(
                                        me.entity().address(),
                                        slot == 0,
                                        self.sliders.uncapped,
                                        &self.sliders.leads[slot],
                                    );
                                }
                                self.refresh_all_bs_slider_labels(slot);
                                say(g, "Body Studio: reset sliders to Stock");
                            }
                        }
                        wardrobe_native::NativeEntry::CharacterSwap { target, .. } => {
                            if commit {
                                self.swap_female_character(g, target);
                            }
                        }
                        wardrobe_native::NativeEntry::MandyVicki { idx, .. } => {
                            // On Windows runtime, `wardrobe_native` dispatches `Mandy and Vicki`
                            // focus/select directly into verbatim `mandy_vicki::on_mv_focus/select`
                            // (atomic clothing composer + `char_swap::load_wardrobe_pack` on
                            // `scrThread::UpdateAll`). Skip duplicate `self.change` to prevent fighting!
                            #[cfg(not(all(not(test), target_os = "windows", target_arch = "x86_64")))]
                            if let Some(mv) = mandy_vicki::MV_CATALOG.get(idx) {
                                let is_full = mv.strip_slots.len() == wardrobe_naked::FULL_NAKED_STRIP.len();
                                let mut items: Vec<Item> = if is_full {
                                    base.iter()
                                        .copied()
                                        .filter(|old| {
                                            self.by_hash
                                                .get(&old.hash)
                                                .is_none_or(|&pi| self.pieces[pi].body)
                                        })
                                        .collect()
                                } else {
                                    base.clone()
                                };
                                for &(h, _slot) in mv.pieces {
                                    items.retain(|it| it.hash != h);
                                    items.push(Item {
                                        hash: h,
                                        variant: wardrobe_naked::BASE_VARIANT,
                                    });
                                }
                                let filtered = self.apply_cbbe_compat_filter(&base, items);
                                if commit {
                                    self.native_preview_base = Some((who, filtered.clone()));
                                    if model != 0 {
                                        self.native_committed = Some((model, filtered.clone()));
                                    }
                                }
                                let _ = self.change(
                                    g,
                                    who,
                                    &base,
                                    filtered,
                                    format!("Wardrobe: {}", mv.label),
                                );
                            }
                            let _ = idx;
                        }
                        wardrobe_native::NativeEntry::ClearBodyShapeMorphs { .. } => {
                            if commit {
                                self.clear_body_shape_morphs(g);
                                if let Ok((w, after)) = self.current(g) {
                                    self.native_preview_base = Some((w, after.clone()));
                                    if model != 0 {
                                        self.native_committed = Some((model, after));
                                    }
                                }
                            }
                        }
                        wardrobe_native::NativeEntry::ShaveBodyHair { .. } => {
                            if commit {
                                self.shave_body_and_genital_hair(g);
                            }
                        }
                        wardrobe_native::NativeEntry::CyclePieceVariant { hash, .. } => {
                            if commit {
                                self.cycle_worn_clothing_variant(g, hash);
                            }
                        }
                        wardrobe_native::NativeEntry::Piece { label, piece_idx, variant } => {
                            if let Some(p) = self.pieces.get(piece_idx) {
                                let item = Item { hash: p.hash, variant };
                                self.apply_native_single_item(g, cat, idx, who, &base, &label, item, commit);
                            }
                        }
                        wardrobe_native::NativeEntry::FavoriteItem { label, item } => {
                            self.apply_native_single_item(g, cat, idx, who, &base, &label, item, commit);
                        }
                        wardrobe_native::NativeEntry::Preset { path, launcher_idx, .. } => {
                            let preset = launcher_idx
                                .and_then(|i| self.presets.get(i).cloned())
                                .or_else(|| self.preset(g, &path));
                            if let Some(p) = preset {
                                if commit {
                                    let _ = self.wear(g, p);
                                    if let Some((w, items)) = self.worn_by.iter().find(|x| x.0 == who).cloned() {
                                        self.native_preview_base = Some((w, items.clone()));
                                        if model != 0 {
                                            self.native_committed = Some((model, items));
                                        }
                                    }
                                } else {
                                    // Pure non-destructive hover preview (does not overwrite body_hair.txt or current preset!).
                                    let mut items = match self.preset_mode {
                                        PresetMode::ClothingOnly if self.has_identity_items(&base) => {
                                            self.merge_preset_clothing_only(&base, &p.items)
                                        }
                                        PresetMode::BodyOnly => self.merge_preset_body_only(&base, &p.items),
                                        _ => self.redress(&base, &p.items),
                                    };
                                    if let Some(saved_hair) = self.body_hair.get(model).cloned() {
                                        if let Some(updated) = body_hair::apply_to_items(
                                            &items,
                                            &saved_hair,
                                            |h| self.piece_kind_of(h),
                                            &[],
                                        ) {
                                            items = updated;
                                        }
                                    }
                                    let filtered = self.apply_cbbe_compat_filter(&base, items);
                                    let _ = self.change_from_restore_silent(
                                        g,
                                        who,
                                        &base,
                                        filtered,
                                        format!("Wardrobe preview: {}", p.name),
                                        None,
                                    );
                                }
                            }
                        }
                        wardrobe_native::NativeEntry::NpcSet { label, set_idx } => {
                            if let Some(set) = self.sets.get(set_idx) {
                                let set_items: Vec<Item> = set
                                    .items
                                    .iter()
                                    .map(|&(hash, variant)| Item { hash, variant })
                                    .collect();
                                let merged = self.merge_preset_clothing_only(&base, &set_items);
                                let filtered = self.apply_cbbe_compat_filter(&base, merged);
                                let what = format!("Wardrobe: {label}");
                                if commit {
                                    self.native_preview_base = Some((who, filtered.clone()));
                                    if model != 0 {
                                        self.native_committed = Some((model, filtered.clone()));
                                    }
                                    let _ = self.change_to(g, who, &base, filtered, what, None);
                                } else {
                                    let _ = self.change_from_restore_silent(
                                        g,
                                        who,
                                        &base,
                                        filtered,
                                        what,
                                        None,
                                    );
                                }
                            }
                        }
                        wardrobe_native::NativeEntry::HeightScale { .. }
                        | wardrobe_native::NativeEntry::HeadScale { .. }
                        | wardrobe_native::NativeEntry::FacePreset { .. }
                        | wardrobe_native::NativeEntry::BreastJiggle { .. }
                        | wardrobe_native::NativeEntry::ToggleYieldIntimacy { .. } => {}
                        wardrobe_native::NativeEntry::RestoreOriginal { .. } => {
                            if commit {
                                self.native_preview_base = None;
                                self.native_committed = None;
                                let _ = self.put_back(g);
                            }
                        }
                    }
                }
            }
        }
    }
}

impl MenuHandler for Wardrobe {
    fn open(&mut self, g: &Game<'_>) -> Result<Page> {
        if let Err(why) = self.load(g) {
            say(g, &format!("Appearance Menu: {why}"));
            return Err(Error::Refused(why));
        }
        self.refresh(g, false);
        self.read_presets(g);
        self.read_favorites(g);
        self.read_body_hair(g);
        self.read_profiles(g);
        self.read_sliders(g);
        self.sync_native_wardrobe(g);
        if self.target != TargetCharacter::CurrentPlayer {
            self.apply_target(g);
        } else {
            self.offline_slot = None;
            self.fav_model = self.subject_model(g);
            // Keep active protagonist's last_seen fresh for later offline inspection.
            if let Ok(me) = self.subject(g) {
                if let Some(slot) = me.model().ok().and_then(|m| self.active_lead_slot(m)) {
                    if let Ok((_, items)) = self.current(g) {
                        if !items.is_empty() {
                            self.profiles.leads[slot].last_seen = items;
                        }
                    }
                }
            }
        }
        Ok(self.build_main_page(g))
    }

    fn event(&mut self, g: &Game<'_>, menu: &mut Menu, event: Event) -> Result<()> {
        match event {
            Event::Selected { page, row } if branch(page).is_some() => {
                if let Some(&(go, ..)) = branch(page).and_then(|b| b.get(row)) {
                    self.go(g, menu, go, false)?;
                }
            }
            Event::Toggled { page: at, row, on } if (presets::PAGES..presets::PAGES + presets::LEVELS).contains(&at) => {
                self.folder_toggle(g, menu, (at - presets::PAGES) as usize, row, on)?;
            }
            Event::Toggled { page: BODY_SLIDERS, row: 1, on } => {
                self.sliders.uncapped = on;
                self.sliders.sync_atomics();
                self.write_sliders(g);
                let slot = self.slider_slot(g);
                let _ = self.apply_sliders_now(g, slot);
            }
            Event::Toggled { page, row, on } => {
                if let Some(&(go, ..)) = branch(page).and_then(|b| b.get(row)) {
                    self.go(g, menu, go, on)?;
                }
            }
            Event::Selected { page: BODY_SLIDERS, row } => self.body_sliders_event(g, menu, row)?,
            Event::Selected { page: SLIDER_PRESETS, row } => self.slider_presets_event(g, menu, row)?,
            Event::Selected { page: SLIDER_CAT, row } => {
                if let Some(&idx) = self.slider_channels.get(row) {
                    self.slider_open_idx = idx;
                    menu.push(self.slider_edit_page(g, idx));
                }
            }
            Event::Selected { page: SLIDER_EDIT, row } => self.slider_edit_event(g, menu, row),
            Event::Selected { page: HEIGHT_EDIT, row } => self.height_edit_event(g, menu, row),
            Event::Selected { page: HEAD_SCALE_EDIT, row } => self.head_scale_edit_event(g, menu, row),
            Event::Selected { page: JIGGLE_EDIT, row } => self.jiggle_edit_event(g, menu, row),
            Event::Selected { page: ALIGN_EDIT, row } => self.align_edit_event(g, menu, row),
            Event::Selected { page: FACE_SCULPT, row } => self.face_sculpt_event(g, menu, row),
            Event::Selected { page: FACE_SCULPT_EDIT, row } => self.face_sculpt_edit_event(g, menu, row),
            Event::Selected { page: OBODY_LIVE, row } => self.obody_live_event(g, menu, row),
            Event::Moved { page: OBODY_LIVE, row } => self.obody_live_moved(g, row),
            Event::Left { page: OBODY_LIVE } => self.close_obody_session(g),
            Event::Selected { page: OBODY_SETTINGS, row } => self.obody_settings_event(g, menu, row),
            Event::Moved { page: OBODY_SLIDERS, row } => {
                if let Some(&idx) = self.obody_slider_channels.get(row) {
                    self.obody_slider_idx = idx;
                }
            }
            Event::Side { page: OBODY_SLIDERS, right } => self.obody_sliders_side(g, menu, right),
            Event::Selected { page: OBODY_SLIDERS, row } => {
                if let (Some(t), Some(&idx)) = (self.obody_target.clone(), self.obody_slider_channels.get(row)) {
                    self.obody_slider_idx = idx;
                    menu.push(self.obody_slider_edit_page(&t, idx));
                }
            }
            Event::Selected { page: OBODY_SLIDER_EDIT, row } => self.obody_slider_edit_event(g, menu, row),
            Event::Selected { page: at, row } if (CUSTOM..CUSTOM_END).contains(&at) => {
                self.custom_event(g, menu, (at - CUSTOM) as usize, row)?;
            }
            Event::Selected { page: at, row } if (TREE..TREE_END).contains(&at) => {
                self.tree_event(g, menu, (at - TREE) as usize, row);
            }
            Event::Selected { page: NPC_SECTIONS, row: 0 } => {
                let all = (0..self.npcs.len()).filter(|&i| self.npcs[i].2 == self.npc_group).collect();
                self.become_random(g, all)?;
            }
            Event::Selected { page: NPC_SECTIONS, row } => {
                if let Some(&n) = self.npc_sections.get(row - 1) {
                    self.npc_section = n;
                    menu.push(page(NPC_LIST, n, self.npc_rows("")).with_search());
                }
            }
            Event::Search { page: NPC_LIST, text } => {
                let rows = self.npc_rows(&text);
                if let Some(p) = menu.page_mut() {
                    p.set_rows(rows);
                }
            }
            Event::Selected { page: NPC_LIST, row: 0 } => {
                let all = self.npcs_shown.clone();
                self.become_random(g, all)?;
            }
            Event::Selected { page: NPC_LIST, row } => {
                if let Some(&i) = self.npcs_shown.get(row - 1) {
                    let model = self.npcs[i].0;
                    self.become_npc(g, model, None)?;
                }
            }
            Event::Selected { page: IDS, row: 0 } => {
                // The menu makes way for the text field.
                menu.close();
                self.ask_id(g)?;
            }
            Event::Selected { page: IDS, .. } => {
                (self.kind, self.group) = (None, Group::Ids);
                menu.push(page(LIST, "All IDs", self.list_rows(g, "")).with_search());
            }
            Event::Selected { page: at, row } if (presets::PAGES..presets::PAGES + presets::LEVELS).contains(&at) => {
                self.folder_event(g, menu, (at - presets::PAGES) as usize, row)?;
            }
            Event::Search { page: at, text } if (presets::PAGES..presets::PAGES + presets::LEVELS).contains(&at) => {
                self.folder_search(g, menu, (at - presets::PAGES) as usize, &text);
            }
            Event::Selected { page: PRESET_MOVE, row } => self.move_event(g, menu, row)?,
            Event::Selected { page: PRESET, row } => self.preset_event(g, menu, row)?,
            Event::Selected { page: SHOP, .. }
            | Event::Search { page: SHOP, .. }
            | Event::Moved { page: SHOP, .. }
            | Event::Side { page: SHOP, .. } => self.shop_event(g, menu, event),
            Event::Left { page: SHOP } => {
                self.leave_shop(g);
                if menu.page().is_some_and(|p| p.id == FAVORITES) {
                    let updated = self.favorites_page(g);
                    if let Some(p) = menu.page_mut() {
                        p.set_rows(updated.rows);
                    }
                }
            }
            Event::Selected { page: FAVORITES, row } => self.favorites_event(g, menu, row)?,
            Event::Selected { page: FAV_WORN, row } => {
                if let Some(&item) = self.fav_worn_items.get(row) {
                    self.toggle_favorite(g, item.hash, item.variant);
                    let rows = self.fav_worn_rows();
                    if let Some(p) = menu.page_mut() {
                        p.set_rows(rows);
                    }
                }
            }
            Event::Search { page: FAV_REMOVE, text } => {
                let rows = self.fav_remove_rows(&text);
                if let Some(p) = menu.page_mut() {
                    p.set_rows(rows);
                }
            }
            Event::Selected { page: FAV_REMOVE, row } => {
                if let Some(&hash) = self.fav_remove_shown.get(row) {
                    self.toggle_favorite(g, hash, 0);
                    let q = menu.page().and_then(|p| p.search.clone()).unwrap_or_default();
                    let rows = self.fav_remove_rows(&q);
                    if let Some(p) = menu.page_mut() {
                        p.set_rows(rows);
                    }
                }
            }
            Event::Selected { page: PREVIEW, row } => self.preview_event(g, menu, row),
            Event::Search { page: LIST, text } => {
                let rows = self.list_rows(g, &text);
                if let Some(p) = menu.page_mut() {
                    p.set_rows(rows);
                }
            }
            Event::Search { page: SETS, text } => {
                let rows = self.set_rows(g, &text);
                if let Some(p) = menu.page_mut() {
                    p.set_rows(rows);
                }
            }
            Event::Selected { page: LIST, row } => {
                if let Some(&i) = self.shown.get(row) {
                    if self.preview_on || self.pieces[i].variants.len() == 1 || self.group == Group::Favorites {
                        let fav_group = self.group == Group::Favorites;
                        let list = self
                            .shown
                            .iter()
                            .map(|&j| Choice::Piece(j, if fav_group { self.fav_style_idx(&self.pieces[j]) } else { 0 }))
                            .collect();
                        self.choose(g, menu, list, row)?;
                    } else {
                        self.styles_of = i;
                        menu.push(self.styles_page(g));
                    }
                }
            }
            Event::Selected { page: STYLES, row } => {
                let n = self.pieces.get(self.styles_of).map_or(0, |p| p.variants.len());
                if row < n {
                    let list = (0..n).map(|v| Choice::Piece(self.styles_of, v)).collect();
                    self.choose(g, menu, list, row)?;
                } else if row == n {
                    if let Some(piece) = self.pieces.get(self.styles_of) {
                        let (hash, variant) = (piece.hash, piece.variants.first().copied().unwrap_or(0));
                        self.toggle_favorite(g, hash, variant);
                        let updated = self.styles_page(g);
                        if let Some(p) = menu.page_mut() {
                            p.set_rows(updated.rows);
                        }
                    }
                }
            }
            Event::Selected { page: SETS, row } => {
                if row < self.sets_shown.len() {
                    let list = self.sets_shown.iter().map(|&i| Choice::Set(i)).collect();
                    self.choose(g, menu, list, row)?;
                }
            }
            Event::Selected { page: WORN, row } if row == self.worn.len() => {
                menu.push(self.branch_page(BODY_MENU, "Body editor"));
            }
            Event::Selected { page: WORN, row } if row == self.worn.len() + 1 => {
                let p = self.moved_from_body_page();
                menu.push(p);
            }
            Event::Selected { page: MOVED_FROM_BODY, row } => {
                if !self.moved_kinds.is_empty() {
                    if row == 0 {
                        self.revert_all_moved_kinds(g);
                    } else if let Some(&kind) = self.moved_kinds.get(row - 1) {
                        self.revert_moved_kind(g, kind);
                    }
                    let updated = self.moved_from_body_page();
                    if let Some(p) = menu.page_mut() {
                        p.set_rows(updated.rows);
                    }
                }
            }
            Event::Selected { page: BODY_EDITOR, row } => {
                self.body_open = row;
                if let Some(p) = self.body_piece_page() {
                    menu.push(p);
                }
            }
            Event::Selected { page: BODY_PIECE, row } => self.body_event(g, menu, row)?,
            Event::Selected { page: WORN, row } => {
                if let Some(&item) = self.worn.get(row) {
                    let label = self.pieces[self.by_hash[&item.hash]].label.clone();
                    if let Some(slot) = self.offline_slot {
                        self.stage_remove_for_offline(g, slot, item.hash, &label);
                        self.worn.remove(row);
                        if let Some(p) = menu.page_mut() {
                            let mut rows = p.rows.clone();
                            rows.remove(row);
                            p.set_rows(rows);
                        }
                    } else {
                        let what = format!("Took off: {label}");
                        let (who, now) = self.current(g)?;
                        let items: Vec<Item> = now.iter().copied().filter(|i| i.hash != item.hash).collect();
                        if self.change(g, who, &now, items, what) {
                            self.worn.remove(row);
                            if let Some(p) = menu.page_mut() {
                                let mut rows = p.rows.clone();
                                rows.remove(row);
                                p.set_rows(rows);
                            }
                        }
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    #[test]
    fn phone_clothes_categories_render_before_the_first_piece_and_restore_on_back() {
        let mut menu = Menu::new();
        menu.open(page(MAIN, "Appearance", vec![Row::submenu("Clothes")]));
        let rows = CLOTHES_ROWS.iter().map(|(_, label, _)| Row::submenu(*label)).collect();
        menu.push(page(CLOTHES, "Clothes", rows));
        assert!(clothes_page(CLOTHES, Group::All));
        claim_clothes_page(menu.page_mut().unwrap());
        assert!(menu.view().is_none());
        for row in 1..=3 {
            assert_eq!(menu.input(Input::Down), Some(Event::Moved { page: CLOTHES, row }));
        }
        let p = menu.page_mut().unwrap();
        assert!(clothes_view(p).rows.lines().nth(3).unwrap().starts_with("All clothing\t"));
        restore_phone_page(p);
        assert_eq!(menu.view().unwrap().position, 4);
        assert!(clothes_page(TREE, Group::Components));
        let mut tree = page(TREE, "Clothing", (0..20).map(|i| Row::submenu(format!("Item {i}"))).collect());
        tree.select(19);
        let view = clothes_view(&tree);
        assert_eq!(view.highlighted, screen::ROWS as i32 - 1);
        assert_eq!(view.rows.lines().count(), screen::ROWS);
        menu.push(tree.drawn_by_mod());
        assert_eq!(menu.input(Input::Back), Some(Event::Left { page: TREE }));
        assert_eq!(menu.page().unwrap().selected(), 3);
        claim_clothes_page(menu.page_mut().unwrap());
        assert_eq!(menu.input(Input::Back), Some(Event::Left { page: CLOTHES }));
        assert!(menu.view().is_some());
        assert!(!clothes_page(MAIN, Group::Components));
        assert!(!clothes_page(SHOP, Group::Components));
        assert!(clothes_page(TREE, Group::Body));
        assert!(clothes_page(TREE, Group::BodyShape));
        assert!(clothes_page(BODY_MENU, Group::All));
        assert!(clothes_page(HEIGHT_EDIT, Group::All));
        assert!(clothes_page(HEAD_SCALE_EDIT, Group::All));
        assert!(clothes_page(FACE_SCULPT, Group::All));
        assert!(clothes_page(ALIGN_EDIT, Group::All));
        assert!(clothes_page(WORN, Group::All));
        assert!(clothes_page(SETS, Group::All));
        assert!(clothes_page(IDS, Group::All));
        assert!(clothes_page(LIST, Group::All));
        assert!(clothes_page(LIST, Group::Ids));
        assert!(clothes_page(LIST, Group::Body));
        let mut search_page = page(SETS, "Outfits", vec![Row::action("Suit"), Row::toggle("Uncapped", true)]).with_search();
        search_page.search = Some("su".into());
        let sv = clothes_view(&search_page);
        assert_eq!(sv.search, "su");
        assert!(sv.hints.contains("Type to search"));
        assert!(sv.rows.lines().nth(1).unwrap().starts_with("Uncapped\tON\t"));
    }

    fn piece(hash: u32, kind_hash: u32, body: bool, slot: Slot) -> Piece {
        Piece {
            hash,
            label: String::new(),
            raw: String::new(),
            haystack: String::new(),
            kind: if body { "Body shape / Hips / Weight width" } else { "Tops / T-shirts" },
            kind_hash,
            slot,
            ty: String::new(),
            who: Who::Anyone,
            variants: vec![0],
            look: Vec::new(),
            body,
            source: None,
        }
    }

    #[test]
    fn preset_body_shape_replaces_the_same_setting() {
        const HIPS: u32 = 0x6DD0_C267;
        const CHEST: u32 = 0x7BEA_1930;
        let mut w = Wardrobe::default();
        w.pieces = vec![
            piece(1, HIPS, true, Slot::Body),
            piece(2, HIPS, true, Slot::Body),
            piece(3, CHEST, true, Slot::Body),
            piece(4, 0x1234, false, Slot::Top),
        ];
        w.by_hash = w.pieces.iter().enumerate().map(|(i, p)| (p.hash, i)).collect();
        let it = |hash| Item { hash, variant: 0 };
        // The body has hips preset 1 and chest preset 3; the preset brings hips preset 2.
        let out = w.redress(&[it(1), it(3), it(4)], &[it(2)]);
        let hashes: Vec<u32> = out.iter().map(|i| i.hash).collect();
        assert_eq!(hashes, vec![3, 4, 2]);
    }

    #[test]
    fn identity_sections_exclude_hair_skin_face_body_makeup_tattoos() {
        let excluded = [
            "Body parts / Head",
            "Body parts / Upper body",
            "Body parts / Lower body",
            "Body parts / Eyes",
            "Body parts / Teeth",
            "Body parts / Nipples / Skin",
            "Body parts / Genitals / Shape",
            "Body shape / Overall / Weight",
            "Body shape / Overall / Muscle",
            "Hair / Head hair / Style",
            "Hair / Head hair / Old hair",
            "Hair / Beard / Style",
            "Hair / Beard / Color",
            "Hair / Stubble / Style",
            "Hair / Mustache / Style",
            "Hair / Eyebrows / Makeup",
            "Hair / Body hair / Color",
            "Makeup / Eyes / Eyeliner",
            "Skin / Skin tone",
            "Skin / Tan / Suntan / Head",
            "Skin / Pigment / Freckles / Legs",
            "Skin / Other marks / Set 1 / Head",
            "Marks / Scars / Head",
            "Marks / Bruise / Body",
            "Marks / Blood / Head",
            "Tattoos / Arms / Sleeve / Left",
            "Tattoos / Face / Forehead / Whole",
            "Tattoos / Back / Full",
            "Tattoos / Torso / Chest / Center",
            "Piercings / Face / Lip",
            "Piercings / Ears / Upper left ear",
            "Special / Wounds / Head",
            "Special / Mannequin / Head",
            "Special / Presets / Old body presets",
            "Special / Presets / Character presets",
            "Special / Presets / Face damage presets",
            "Special / Presets / Personality presets",
            "Special / Presets / Spine stretch presets",
        ];
        for place in excluded {
            assert!(is_identity_section(place), "expected identity section to be excluded: {place}");
            assert!(is_identity_piece(false, Slot::Other, place), "expected identity piece: {place}");
        }
    }

    #[test]
    fn clothing_sections_and_slots_are_preserved() {
        let preserved = [
            (Slot::Top, "Tops / T-shirts"),
            (Slot::BaseTop, "Tops / Base layer tops"),
            (Slot::Jacket, "Outerwear / Jackets"),
            (Slot::Jacket, "Outerwear / Vests"),
            (Slot::Bottom, "Bottoms / Pants"),
            (Slot::BaseBottom, "Bottoms / Leggings & tights"),
            (Slot::Full, "Full outfits / Dresses"),
            (Slot::Bra, "Underwear / Bras"),
            (Slot::Undies, "Underwear / Underwear"),
            (Slot::Socks, "Underwear / Socks"),
            (Slot::Feet, "Footwear / Shoes"),
            (Slot::Armor, "Armor / Torso"),
            (Slot::Head, "Headwear / Hats"),
            (Slot::Head, "Headwear / Helmets"),
            (Slot::Head, "Headwear / Wigs"),
            (Slot::Ears, "Headwear / Headphones"),
            (Slot::Eyes, "Eyewear / Sunglasses"),
            (Slot::Mask, "Face wear / Masks"),
            (Slot::Hands, "Hands / Gloves"),
            (Slot::Watch, "Jewelry / Watches"),
            (Slot::Wrist, "Jewelry / Bracelets"),
            (Slot::Neck, "Jewelry / Necklaces"),
            (Slot::Rings, "Jewelry / Rings"),
            (Slot::Other, "Bags / Straps"),
            (Slot::Other, "Belts / Buckles"),
            (Slot::Other, "Gear / Cameras"),
            (Slot::Other, "Extras / Badges"),
            (Slot::Other, "Special / Presets / Hoodie presets"),
            (Slot::Other, "Special / Presets / Hat presets"),
            (Slot::Other, "Special / Fitted"),
        ];
        for (slot, place) in preserved {
            assert!(!is_identity_section(place), "clothing section wrongly marked identity: {place}");
            assert!(!is_identity_piece(false, slot, place), "clothing piece wrongly excluded: {place}");
        }
    }

    #[test]
    fn body_flag_and_body_slots_always_excluded() {
        assert!(is_identity_piece(true, Slot::Top, "Tops / T-shirts"));
        assert!(is_identity_piece(false, Slot::Body, "Other / Custom"));
        assert!(is_identity_piece(false, Slot::Nails, "Hands / Fingernails"));
        assert!(is_identity_piece(false, Slot::Piercing, "Jewelry / Piercings"));
    }

    #[test]
    fn kinds_table_entries_classify_accurately() {
        // Real GTA VI kind hashes from kinds::KINDS:
        let identity_kinds = [
            0x378A_D10C, // heads -> Body parts / Head
            0x3817_131D, // bodyuppers -> Body parts / Upper body
            0x4492_5BFD, // bodylowers -> Body parts / Lower body
            0x2B7F_9BC8, // skintone -> Skin / Skin tone
            0x44D2_709F, // beard -> Hair / Beard / Style
            0x129C_4311, // stubble -> Hair / Stubble / Style
            0x0242_A48F, // makeupbrows -> Hair / Eyebrows / Makeup
            0x424F_80A0, // makeupeyeliner -> Makeup / Eyes / Eyeliner
            0x006F_ABE3, // tattooarmlwrltinn -> Tattoos / Arms / Lower / Left inner
            0x0D1F_1B4D, // tattoobackfull -> Tattoos / Back / Full
            0x0F32_7CC6, // piercinginvlip -> Piercings / Face / Lip
            0x3D1D_8833, // gorehead -> Special / Wounds / Head
        ];
        for kh in identity_kinds {
            let (_, place) = kinds::find(kh).expect("known identity kind hash");
            assert!(is_identity_section(place), "kind {kh:08X} ({place}) should be excluded");
        }

        let clothing_kinds = [
            0x1B3E_549C, // shirts
            0x1D4C_528A, // pants
            0x119F_1244, // helmets
            0x1FA3_2872, // swimsuit
            0x485E_E834, // vests -> Outerwear / Vests
            0x2BBA_24D3, // beltbuckles -> Belts / Buckles
            0x36F7_8B53, // bagstraps -> Bags / Straps
            0x3F7F_3587, // badges -> Extras / Badges
            0x50FA_3613, // wigs -> Headwear / Wigs
        ];
        for kh in clothing_kinds {
            let (_, place) = kinds::find(kh).expect("known clothing kind hash");
            assert!(!is_identity_section(place), "kind {kh:08X} ({place}) should be preserved");
        }
    }

    #[test]
    fn merge_clothing_only_preserves_current_identity_and_applies_preset_clothes() {
        const CUR_HEAD: u32 = 0x1001;
        const CUR_HAIR: u32 = 0x1002;
        const CUR_SKIN: u32 = 0x1003;
        const CUR_TATTOO: u32 = 0x1004;
        const CUR_SHIRT: u32 = 0x2001;
        const CUR_PANTS: u32 = 0x2002;

        const PRE_HEAD: u32 = 0x1011;
        const PRE_HAIR: u32 = 0x1012;
        const PRE_TATTOO: u32 = 0x1014;
        const PRE_JACKET: u32 = 0x2011;
        const PRE_SHOES: u32 = 0x2012;
        const PRE_HAT: u32 = 0x2013;

        let is_identity = |h: u32| (h & 0xF000) == 0x1000;

        let current = vec![
            Item { hash: CUR_HEAD, variant: 1 },
            Item { hash: CUR_HAIR, variant: 2 },
            Item { hash: CUR_SKIN, variant: 3 },
            Item { hash: CUR_TATTOO, variant: 4 },
            Item { hash: CUR_SHIRT, variant: 5 },
            Item { hash: CUR_PANTS, variant: 6 },
        ];
        let preset = vec![
            Item { hash: PRE_HEAD, variant: 10 },
            Item { hash: PRE_HAIR, variant: 11 },
            Item { hash: PRE_TATTOO, variant: 12 },
            Item { hash: PRE_JACKET, variant: 20 },
            Item { hash: PRE_SHOES, variant: 21 },
            Item { hash: PRE_HAT, variant: 22 },
        ];

        let merged = merge_clothing_only(&current, &preset, is_identity);
        let hashes: Vec<u32> = merged.iter().map(|i| i.hash).collect();
        assert_eq!(hashes, vec![CUR_HEAD, CUR_HAIR, CUR_SKIN, CUR_TATTOO, PRE_JACKET, PRE_SHOES, PRE_HAT]);

        // Idempotence: applying the same preset again on the already-dressed ped yields identical items.
        let again = merge_clothing_only(&merged, &preset, is_identity);
        assert_eq!(again.len(), merged.len());
        for (a, b) in again.iter().zip(merged.iter()) {
            assert_eq!((a.hash, a.variant), (b.hash, b.variant));
        }
    }

    #[test]
    fn merge_body_only_preserves_regular_wardrobe_clothes_and_applies_body_morphs_and_hair() {
        const CUR_MORPH: u32 = 0x1001;
        const CUR_BODY_HAIR: u32 = 0x1002;
        const CUR_WARDROBE_SHIRT: u32 = 0x2001;
        const CUR_WARDROBE_PANTS: u32 = 0x2002;

        const SAVED_MORPH: u32 = 0x1010;
        const SAVED_GENITAL_HAIR: u32 = 0x1011;
        const SAVED_BODY_HAIR: u32 = 0x1012;
        const OLD_PRESET_JACKET: u32 = 0x2010;

        let is_identity = |h: u32| (h & 0xF000) == 0x1000;

        let current = vec![
            Item { hash: CUR_MORPH, variant: 0 },
            Item { hash: CUR_BODY_HAIR, variant: 0 },
            Item { hash: CUR_WARDROBE_SHIRT, variant: 3 },
            Item { hash: CUR_WARDROBE_PANTS, variant: 7 },
        ];
        let preset = vec![
            Item { hash: SAVED_MORPH, variant: 1 },
            Item { hash: SAVED_GENITAL_HAIR, variant: 2 },
            Item { hash: SAVED_BODY_HAIR, variant: 4 },
            Item { hash: OLD_PRESET_JACKET, variant: 9 },
        ];

        let merged = merge_body_only(&current, &preset, is_identity);
        let hashes: Vec<u32> = merged.iter().map(|i| i.hash).collect();
        assert_eq!(
            hashes,
            vec![CUR_WARDROBE_SHIRT, CUR_WARDROBE_PANTS, SAVED_MORPH, SAVED_GENITAL_HAIR, SAVED_BODY_HAIR]
        );
        // Idempotent on second merge.
        let again = merge_body_only(&merged, &preset, is_identity);
        assert_eq!(again, merged);
    }

    #[test]
    fn target_character_selector_is_first_row_of_main_menu() {
        assert_eq!(MAIN_ROWS[0].0, Go::Target);
        assert_eq!(MAIN_ROWS[0].1, "Target character");
        assert!(SETTINGS_ROWS.iter().any(|r| r.0 == Go::CyclePresetMode));
    }

    #[test]
    fn preset_options_persistence_and_toml_resolution() {
        // Default Full when neither TOML nor file is set.
        assert_eq!(presets::resolve_preset_mode(None, None), (PresetMode::Full, false));
        // TOML BodyOnly with no file -> BodyOnly.
        assert_eq!(
            presets::resolve_preset_mode(Some(PresetMode::BodyOnly), None),
            (PresetMode::BodyOnly, false)
        );

        // Legacy preset_options.txt with only `clothing_only=true` resolves cleanly as ClothingOnly.
        assert_eq!(
            presets::resolve_preset_mode(None, Some("clothing_only=true\ntoml=none\n")),
            (PresetMode::ClothingOnly, false)
        );

        // In-game BodyOnly choice persisted with no TOML key -> persists across restarts.
        let saved = presets::format_preset_options(PresetMode::BodyOnly, None);
        assert_eq!(presets::resolve_preset_mode(None, Some(&saved)), (PresetMode::BodyOnly, false));

        // User subsequently changes TOML to Full -> TOML takes effect and triggers rewrite.
        assert_eq!(
            presets::resolve_preset_mode(Some(PresetMode::Full), Some(&saved)),
            (PresetMode::Full, true)
        );

        // User cycles to BodyOnly in-game while TOML stays Full -> in-game choice persists.
        let saved_after = presets::format_preset_options(PresetMode::BodyOnly, Some(PresetMode::Full));
        assert_eq!(
            presets::resolve_preset_mode(Some(PresetMode::Full), Some(&saved_after)),
            (PresetMode::BodyOnly, false)
        );
    }

    #[test]
    fn body_shape_kinds_are_all_named_hashed_and_grouped() {
        let mut regions: BTreeSet<&str> = BTreeSet::new();
        let mut count = 0usize;
        for &(hash, game, place) in kinds::KINDS {
            if !under(place, BODY_SHAPE) {
                continue;
            }
            count += 1;
            assert!(!game.is_empty() && game != "unnamed", "body shape kind {hash:08X} missing game name: {place}");
            assert_eq!(catalog::name_hash(game), hash, "hash mismatch for {game} ({place})");
            let steps: Vec<&str> = place.split(SEP).collect();
            assert_eq!(steps.len(), 3, "expected 3 levels (Body shape / Region / Category): {place}");
            assert_ne!(steps[1], "Other", "no Body shape / Other allowed: {place}");
            regions.insert(steps[1]);
            assert!(is_identity_section(place), "body shape kind must be identity section: {place}");
        }
        assert_eq!(count, 40, "expected all 40 bodyshape* kinds");
        assert_eq!(regions.len(), 13, "expected 13 body shape regions");
        assert!(regions.contains("Breast & chest"));
        assert!(regions.contains("Butt"));
        assert!(regions.contains("Obliques"));
        assert!(regions.contains("Thighs"));
    }

    #[test]
    fn body_shape_has_single_entry_point_without_duplication() {
        let mut w = Wardrobe::default();
        let mut shape = piece(1, 0x1F4B_44FB, true, Slot::Body);
        shape.kind = "Body shape / Breast & chest / Cosmetic volume";
        let mut head = piece(2, 0x378A_D10C, true, Slot::Body);
        head.kind = "Body parts / Head";
        w.own.insert(shape.kind_hash);
        w.own.insert(head.kind_hash);

        w.group = Group::BodyShape;
        assert!(w.fits(&shape, Who::Anyone));
        assert!(!w.fits(&head, Who::Anyone));

        w.group = Group::Body;
        assert!(!w.fits(&shape, Who::Anyone));
        assert!(w.fits(&head, Who::Anyone));

        w.group = Group::OwnBody;
        assert!(!w.fits(&shape, Who::Anyone));
        assert!(w.fits(&head, Who::Anyone));
    }

    #[test]
    fn body_shape_ignores_legacy_custom_names_clothes_overrides() {
        // Exact legacy custom_names.txt that moved 16 built-in bodyshape* kinds (including 6/7
        // Breast & chest categories, all 3 Thighs categories, Butt Weight/Muscle, Hips, Belly
        // Weight, and Obliques Weight) into `Extras / Moved from the body`.
        const LEGACY_CUSTOM_NAMES: &str = "\
127BFC6A||clothes
19E080D1||clothes
1BF7ABF8||clothes
5CD3731A||clothes
6DD0C267||clothes
767601EE||clothes
79E3B7FC||clothes
7BEA1930||clothes
90DCC65A||clothes
A0247E2D||clothes
AF401FA6||clothes
BC5D1108||clothes
C8BC4E01||clothes
E52A2D00||clothes
E6DDD8D7||clothes
E740422F||clothes
F40F8855||clothes
FC5DB08D||clothes
1F4B44FB|Custom Renamed|body
";
        // Exact per-kind preset counts from GTA VI 1.0.2.1 (sum = 539 across 40 kinds).
        const COUNTS: &[(u32, usize)] = &[
            (0x06AC_E83B, 21),
            (0x0D1E_1E17, 6),
            (0x0FB7_213C, 11),
            (0x127B_FC6A, 6),
            (0x1760_2C9C, 21),
            (0x19E0_80D1, 6),
            (0x1A1D_2A69, 6),
            (0x1BF7_ABF8, 11),
            (0x1E04_7664, 25),
            (0x1F4B_44FB, 11),
            (0x209F_6D73, 6),
            (0x2F4A_4518, 21),
            (0x3CB6_69D0, 6),
            (0x3D02_1A99, 6),
            (0x4267_DD15, 6),
            (0x455C_2057, 21),
            (0x472D_14AF, 21),
            (0x5CD3_731A, 21),
            (0x6A11_0F78, 21),
            (0x6DD0_C267, 21),
            (0x7676_01EE, 21),
            (0x79E3_B7FC, 21),
            (0x7ADB_761F, 6),
            (0x7AE5_DD5E, 1),
            (0x7BEA_1930, 21),
            (0x8908_2BAE, 6),
            (0x8B6E_D8A8, 6),
            (0x90DC_C65A, 6),
            (0xA024_7E2D, 21),
            (0xAF40_1FA6, 21),
            (0xB9CB_66E9, 21),
            (0xBD8B_3095, 21),
            (0xC3F0_FF7D, 11),
            (0xE52A_2D00, 21),
            (0xE6DD_D8D7, 21),
            (0xE740_422F, 11),
            (0xF40F_8855, 6),
            (0xFABD_7980, 6),
            (0xFC5D_B08D, 11),
            (0xFEC9_C3CD, 6),
        ];

        let mut w = Wardrobe::default();
        w.labels = parse_labels(LEGACY_CUSTOM_NAMES);
        let mut next_hash = 1u32;
        for &(kind_hash, n) in COUNTS {
            for _ in 0..n {
                let mut p = piece(next_hash, kind_hash, true, Slot::Body);
                p.kind = UNNAMED_BODY;
                w.pieces.push(p);
                next_hash += 1;
            }
        }
        // Include non-body-shape entries from the same file to confirm their override still works.
        let mut genitals = piece(next_hash, 0xC8BC_4E01, true, Slot::Body);
        genitals.kind = UNNAMED_BODY;
        w.pieces.push(genitals);
        next_hash += 1;
        let mut brows = piece(next_hash, 0xBC5D_1108, true, Slot::Body);
        brows.kind = UNNAMED_BODY;
        w.pieces.push(brows);

        w.name_unnamed();

        w.group = Group::BodyShape;
        let mut by_region: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
        let mut by_region_count: BTreeMap<&str, usize> = BTreeMap::new();
        let mut kinds_seen: BTreeSet<u32> = BTreeSet::new();
        let mut total_presets = 0usize;
        for p in &w.pieces {
            if w.fits(p, Who::Anyone) {
                assert!(p.body, "body shape piece {:08X} must keep body=true", p.kind_hash);
                assert!(p.slot == Slot::Body);
                total_presets += 1;
                kinds_seen.insert(p.kind_hash);
                let steps: Vec<&str> = p.kind.split(SEP).collect();
                assert_eq!(steps.len(), 3, "unexpected body shape path: {}", p.kind);
                assert_eq!(steps[0], BODY_SHAPE);
                by_region.entry(steps[1]).or_default().insert(steps[2]);
                *by_region_count.entry(steps[1]).or_default() += 1;
            }
        }
        assert_eq!(total_presets, 539);
        assert_eq!(kinds_seen.len(), 40);
        assert_eq!(by_region.len(), 13);
        assert_eq!(by_region["Breast & chest"].len(), 7);
        assert_eq!(by_region_count["Breast & chest"], 112);
        assert_eq!(by_region["Thighs"].len(), 3);
        assert_eq!(by_region_count["Thighs"], 38);
        assert_eq!(by_region["Butt"].len(), 4);
        assert_eq!(by_region_count["Butt"], 39);
        assert_eq!(by_region["Hips"].len(), 3);
        assert_eq!(by_region_count["Hips"], 38);

        // Non-body-shape `|clothes` entries still move to Extras as before.
        let genitals_piece = w.pieces.iter().find(|p| p.kind_hash == 0xC8BC_4E01).unwrap();
        assert!(!genitals_piece.body);
        assert_eq!(genitals_piece.kind, "Extras / Moved from the body");

        assert_eq!(
            w.body_shape_summary(),
            "appearance: body shape: 539 presets across 40/40 categories in 13 regions; missing=[] (ignored 17 stale custom_names.txt overrides)"
        );
    }

    #[test]
    fn body_piece_page_hides_clothes_move_for_body_shape_kinds() {
        let mut w = Wardrobe::default();
        let mut shape = piece(10, 0xE52A_2D00, true, Slot::Body);
        shape.kind = "Body shape / Breast & chest / Volume";
        let mut head = piece(20, 0x378A_D10C, true, Slot::Body);
        head.kind = "Body parts / Head";
        w.pieces = vec![shape, head];
        w.by_hash = w.pieces.iter().enumerate().map(|(i, p)| (p.hash, i)).collect();

        w.body_items = vec![Item { hash: 10, variant: 0 }, Item { hash: 20, variant: 0 }];
        w.body_open = 0;
        let shape_page = w.body_piece_page().unwrap();
        assert_eq!(shape_page.rows.len(), 5);
        assert!(shape_page.rows.iter().any(|r| r.label == "Add to Favorites"));
        assert!(!shape_page.rows.iter().any(|r| r.label == "This is clothes" || r.label == "Set custom name..."));

        w.body_open = 1;
        let head_page = w.body_piece_page().unwrap();
        assert_eq!(head_page.rows.len(), 7);
        assert!(head_page.rows.iter().any(|r| r.label == "Add to Favorites"));
        assert!(head_page.rows.iter().any(|r| r.label == "This is clothes"));
    }

    #[test]
    fn favorites_group_filters_per_character_across_all_categories() {
        let mut w = Wardrobe::default();
        let mut jacket = piece(0x1001, 0xAAAA, false, Slot::Jacket);
        jacket.kind = "Outerwear / Jackets";
        let mut morph = piece(0x2002, 0xE52A_2D00, true, Slot::Body);
        morph.kind = "Body shape / Breast & chest / Volume";
        let mut hair = piece(0x3003, 0xBBBB, true, Slot::Body);
        hair.kind = "Hair / Head hair / Style";

        w.favorites.add(LEAD_MAN.hash(), jacket.hash, 0x11);
        w.favorites.add(LEAD_WOMAN.hash(), morph.hash, 0x22);
        w.favorites.add(LEAD_WOMAN.hash(), hair.hash, 0x33);

        w.group = Group::Favorites;
        w.fav_model = LEAD_MAN.hash();
        assert!(w.fits(&jacket, Who::Man));
        assert!(!w.fits(&morph, Who::Man));
        assert!(!w.fits(&hair, Who::Man));

        w.fav_model = LEAD_WOMAN.hash();
        assert!(!w.fits(&jacket, Who::Woman));
        assert!(w.fits(&morph, Who::Woman));
        assert!(w.fits(&hair, Who::Woman));
    }

    #[test]
    fn preset_round_trip_preserves_body_and_genital_hair_and_stays_backward_compatible() {
        // Legacy preset line (pre-0.1.20, no BH tokens) parses cleanly with empty body_hair map.
        let legacy = "Old Look|0000000012345678|AABBCCDD:00000001,11223344:00000002,NPC";
        let p_old = parse_preset(legacy, false).expect("legacy preset parses");
        assert_eq!(p_old.name, "Old Look");
        assert_eq!(p_old.model, 0x1234_5678);
        assert!(p_old.npc);
        assert_eq!(p_old.items.len(), 2);
        assert!(p_old.body_hair.is_empty());

        // New preset with explicit genital hair + color + removed body hair round-trips identically.
        let mut bh = body_hair::BodyHairMap::new();
        bh.insert(0x8C8F_5410, body_hair::HairSlot::Items(vec![Item { hash: 0x0C3E_F4A5, variant: 0x0000_0003 }]));
        bh.insert(0xCEAA_17C8, body_hair::HairSlot::Items(vec![Item { hash: 0x2233_4455, variant: 0x0000_0007 }]));
        bh.insert(0xA228_CC57, body_hair::HairSlot::Removed);

        let p_new = Preset {
            name: "Lucia Custom".into(),
            model: LEAD_WOMAN.hash(),
            items: vec![
                Item { hash: 0xAAAA_0001, variant: 1 },
                Item { hash: 0x0C3E_F4A5, variant: 3 },
                Item { hash: 0x2233_4455, variant: 7 },
            ],
            body_hair: bh.clone(),
            launcher: false,
            npc: true,
            path: String::new(),
        };
        let encoded = format_preset(&p_new);
        assert_eq!(encoded.split('|').count(), 3, "must keep 3 pipe-separated fields for launcher compatibility");
        assert!(encoded.contains("BH=8C8F5410=0C3EF4A5=00000003"));
        assert!(encoded.contains("BH=CEAA17C8=22334455=00000007"));
        assert!(encoded.contains("BH-A228CC57"));

        let decoded = parse_preset(&encoded, false).expect("encoded preset parses");
        assert_eq!(decoded.name, p_new.name);
        assert_eq!(decoded.model, p_new.model);
        assert_eq!(decoded.items, p_new.items);
        assert_eq!(decoded.body_hair, bh);
        assert!(decoded.npc);
    }

    #[test]
    fn all_body_hair_kinds_exist_in_kinds_table_and_classify_as_identity() {
        for &kind in &body_hair::BODY_HAIR_KINDS {
            let (game, place) = kinds::find(kind).expect("body/genital hair kind must be in kinds::KINDS");
            assert!(!game.is_empty() && !place.is_empty());
            assert!(is_identity_section(place), "kind {game} ({place}) must be an identity section");
        }
    }

    #[test]
    fn character_switch_and_clothing_only_preserve_independent_jason_and_lucia_body_hair() {
        let mut w = Wardrobe::default();
        let mut shirt = piece(0x1001, 0x2F44_5C6B, false, Slot::Top);
        shirt.kind = "Tops / T-shirts";
        let mut j_body_hair = piece(0x2001, 0xA228_CC57, true, Slot::Body);
        j_body_hair.kind = "Hair / Body hair / Style";
        let mut j_chest_hair = piece(0x2002, 0x7751_84B7, true, Slot::Body);
        j_chest_hair.kind = "Hair / Chest hair / Style";
        let mut l_genital_hair = piece(0x3001, 0x8C8F_5410, true, Slot::Body);
        l_genital_hair.kind = "Body parts / Genitals / Hair";
        let mut l_genital_default = piece(0x3002, 0x8C8F_5410, true, Slot::Body);
        l_genital_default.kind = "Body parts / Genitals / Hair";
        w.pieces = vec![shirt, j_body_hair, j_chest_hair, l_genital_hair, l_genital_default];
        w.by_hash = w.pieces.iter().enumerate().map(|(i, p)| (p.hash, i)).collect();

        // Jason chooses chest hair 0x2002:4 and hides body hair 0x2001.
        let (by_hash, pieces) = (&w.by_hash, &w.pieces);
        let kind_of = |h: u32| by_hash.get(&h).map(|&k| pieces[k].kind_hash);
        assert!(w.body_hair.record_diff(
            LEAD_MAN.hash(),
            &[Item { hash: 0x1001, variant: 0 }, Item { hash: 0x2001, variant: 1 }],
            &[Item { hash: 0x1001, variant: 0 }, Item { hash: 0x2002, variant: 4 }],
            kind_of,
        ));
        // Lucia chooses genital hair 0x3001:2.
        assert!(w.body_hair.record_diff(
            LEAD_WOMAN.hash(),
            &[Item { hash: 0x1001, variant: 0 }, Item { hash: 0x3002, variant: 0 }],
            &[Item { hash: 0x1001, variant: 0 }, Item { hash: 0x3001, variant: 2 }],
            kind_of,
        ));

        // Simulate restart: serialize & reload body_hair.txt.
        let reloaded = body_hair::Store::parse(&w.body_hair.format());

        // Switch to Jason after save load (game reverted Jason to default body hair 0x2001:1, no chest hair).
        let jason_reverted = vec![Item { hash: 0x1001, variant: 9 }, Item { hash: 0x2001, variant: 1 }];
        let jason_restored = body_hair::apply_to_items(
            &jason_reverted,
            reloaded.get(LEAD_MAN.hash()).unwrap(),
            |h| w.piece_kind_of(h),
            &[],
        )
        .expect("Jason should restore");
        assert!(jason_restored.contains(&Item { hash: 0x1001, variant: 9 })); // shirt untouched
        assert!(jason_restored.contains(&Item { hash: 0x2002, variant: 4 })); // chest hair restored
        assert!(!jason_restored.iter().any(|i| i.hash == 0x2001)); // hidden body hair stays removed
        assert!(!jason_restored.iter().any(|i| i.hash == 0x3001)); // Lucia's hair never leaks to Jason

        // Switch to Lucia (game reverted Lucia to default genital hair 0x3002:0).
        let lucia_reverted = vec![Item { hash: 0x1001, variant: 5 }, Item { hash: 0x3002, variant: 0 }];
        let lucia_restored = body_hair::apply_to_items(
            &lucia_reverted,
            reloaded.get(LEAD_WOMAN.hash()).unwrap(),
            |h| w.piece_kind_of(h),
            &[],
        )
        .expect("Lucia should restore");
        assert!(lucia_restored.contains(&Item { hash: 0x1001, variant: 5 }));
        assert!(lucia_restored.contains(&Item { hash: 0x3001, variant: 2 }));
        assert!(!lucia_restored.iter().any(|i| i.hash == 0x3002));
        assert!(!lucia_restored.iter().any(|i| i.hash == 0x2002)); // Jason's hair never leaks to Lucia
    }

    #[test]
    fn cbbe_compat_filter_preserves_external_body_meshes_and_morphs_while_applying_clothes() {
        let mut w = Wardrobe::default();
        // Clothing piece (pants), CBBE/base body upper, CBBE/base body lower, body shape morph.
        let pants_old = piece(0xA001, 0x1D4C_528A, false, Slot::Bottom);
        let pants_new = piece(0xA002, 0x1D4C_528A, false, Slot::Bottom);
        let cbbe_upper = piece(0xB001, 0xC8F7_2E9C, true, Slot::Body);
        let preset_upper = piece(0xB002, 0xC8F7_2E9C, true, Slot::Body);
        let cbbe_lower = piece(0xB003, 0x70E7_77E7, true, Slot::Body);
        let preset_morph = piece(0xC001, 0x1F4B_44FB, true, Slot::Body); // bodyshapebreastcosmeticvolume
        let current_morph = piece(0xC002, 0x1F4B_44FB, true, Slot::Body);
        let hair_new = piece(0xD001, 0x0584_41A5, true, Slot::Body);
        for (i, p) in [
            pants_old,
            pants_new,
            cbbe_upper,
            preset_upper,
            cbbe_lower,
            preset_morph,
            current_morph,
            hair_new,
        ]
        .into_iter()
        .enumerate()
        {
            w.by_hash.insert(p.hash, i);
            w.pieces.push(p);
        }

        let current = vec![
            Item { hash: 0xA001, variant: 1 },
            Item { hash: 0xB001, variant: 1 },
            Item { hash: 0xB003, variant: 1 },
            Item { hash: 0xC002, variant: 1 },
        ];
        let target = vec![
            Item { hash: 0xA002, variant: 2 },
            Item { hash: 0xB002, variant: 2 },
            Item { hash: 0xC001, variant: 2 },
            Item { hash: 0xD001, variant: 3 },
        ];

        // When CBBE compat is On (yielding), external body meshes + body morphs stay untouched,
        // while clothing & hair from the preset apply normally.
        w.sliders.cbbe_compat = sliders::CbbeCompatMode::On;
        let out = w.apply_cbbe_compat_filter(&current, target.clone());
        assert!(out.contains(&Item { hash: 0xB001, variant: 1 })); // kept CBBE upper
        assert!(out.contains(&Item { hash: 0xB003, variant: 1 })); // kept CBBE lower
        assert!(out.contains(&Item { hash: 0xC002, variant: 1 })); // kept current body morph
        assert!(out.contains(&Item { hash: 0xA002, variant: 2 })); // new pants applied
        assert!(out.contains(&Item { hash: 0xD001, variant: 3 })); // new hair applied
        assert!(!out.iter().any(|i| i.hash == 0xB002)); // preset upper skipped
        assert!(!out.iter().any(|i| i.hash == 0xC001)); // preset morph skipped
        assert!(!out.iter().any(|i| i.hash == 0xA001)); // old pants replaced

        // When Off, target passes through verbatim.
        w.sliders.cbbe_compat = sliders::CbbeCompatMode::Off;
        let raw = w.apply_cbbe_compat_filter(&current, target.clone());
        assert_eq!(raw, target);
    }

    #[test]
    fn bbc_wardrobe_naked_pubic_hair_override_is_undone_even_without_catalog_entry() {
        // Simulate Lucia choosing shaved/bare bodyhair (0xA228_CC57 -> Removed) and custom genital
        // hair (0x8C8F_5410 -> 0x3001:2), then bbc-mods wardrobe_naked forcing ITEM_FR1_PUBIC_HAIR
        // (0x1058_A252) onto Lucia even when 0x1058_A252 is NOT present in by_hash.
        let mut store = body_hair::Store::default();
        let lucia = LEAD_WOMAN.hash();
        let kind_of = |h: u32| match h {
            0x3001 => Some(0x8C8F_5410), // genitalhair
            0x4001 => Some(0xA228_CC57), // bodyhair
            _ => None, // note: 0x1058_A252 intentionally absent from catalog map!
        };
        // User shaves bodyhair (removes 0x4001) and equips genital hair 0x3001:2.
        assert!(store.record_diff(
            lucia,
            &[Item { hash: 0x4001, variant: 1 }],
            &[Item { hash: 0x3001, variant: 2 }],
            kind_of,
        ));
        // Now bbc-mods wardrobe_naked strips clothes and injects 0x1058_A252 + drops 0x3001.
        let naked_ped = vec![
            Item { hash: 0xB001, variant: 1 }, // CBBE body
            Item { hash: 0x1058_A252, variant: 0x44E2_1C90 }, // forced by wardrobe_naked
        ];
        let restored = body_hair::apply_to_items(&naked_ped, store.get(lucia).unwrap(), kind_of, &[])
            .expect("saved hair must override wardrobe_naked");
        assert!(restored.contains(&Item { hash: 0xB001, variant: 1 })); // CBBE body untouched!
        assert!(restored.contains(&Item { hash: 0x3001, variant: 2 })); // custom genital hair restored!
        assert!(
            !restored.iter().any(|i| i.hash == 0x1058_A252),
            "forced ITEM_FR1_PUBIC_HAIR must be stripped when bodyhair is shaved"
        );
    }

    #[test]
    fn moved_from_body_bodyhair_is_immune_and_other_moved_kinds_revert_cleanly() {
        let mut w = Wardrobe::default();
        // Exact legacy custom_names.txt scenario:
        // - `A228CC57||clothes` trapped Lucia's default genital hair (`1058A252`) as "Moved from the body 1"
        // - `C8BC4E01||clothes` moved genitals to clothes
        // - `0458B227|My Custom Name|body` is a pure custom rename (NOT moved to clothes)
        w.labels = parse_labels("A228CC57||clothes\nC8BC4E01||clothes\n0458B227|My Custom Name|body\n");

        w.pieces.push(piece(0x1058_A252, 0xA228_CC57, true, Slot::Body));
        w.pieces.push(piece(0x5BA5_864B, 0xC8BC_4E01, true, Slot::Body));
        w.name_unnamed();

        // 1. Body hair (`A228CC57`) is automatically immune to `|clothes` overrides!
        let hair = w.pieces.iter().find(|p| p.hash == 0x1058_A252).unwrap();
        assert!(hair.body, "bodyhair 0xA228CC57 must stay body=true even if custom_names.txt had |clothes");
        assert!(hair.slot == Slot::Body);
        assert_eq!(hair.kind, "Hair / Body hair / Style");

        // 2. Non-bodyhair kind (`C8BC4E01`) moved to clothes is listed in `moved_from_body_count()`
        //    alongside the stale `A228CC57` entry so the user can clean custom_names.txt in one click.
        let gen = w.pieces.iter().find(|p| p.hash == 0x5BA5_864B).unwrap();
        assert!(!gen.body);
        assert_eq!(gen.kind, "Extras / Moved from the body");
        assert_eq!(w.moved_from_body_count(), 2);

        // 3. Reverting one kind clears only that kind and removes empty entry cleanly.
        assert!(w.clear_moved_flag_for(0xC8BC_4E01));
        assert!(!w.labels.contains_key(&0xC8BC_4E01));
        assert_eq!(w.moved_from_body_count(), 1);

        // 4. Reverting ALL clears remaining moved kinds while preserving non-moved custom names.
        assert_eq!(w.clear_all_moved_flags(), 1);
        assert_eq!(w.moved_from_body_count(), 0);
        assert_eq!(w.labels.get(&0x0458_B227), Some(&(String::from("My Custom Name"), false)));

        // 5. Verify Body editor & Settings menu entries exist.
        assert!(BODY_ROWS.iter().any(|r| r.0 == Go::HeightScale));
        assert!(BODY_ROWS.iter().any(|r| r.0 == Go::ShaveBodyHair));
        assert!(BODY_ROWS.iter().any(|r| r.0 == Go::MovedFromBody));
        assert!(BODY_ROWS.iter().any(|r| r.0 == Go::ClearBodyShapeMorphs));
        assert!(SETTINGS_ROWS.iter().any(|r| r.0 == Go::MovedFromBody));
        assert!(SETTINGS_ROWS.iter().any(|r| r.0 == Go::ClearBodyShapeMorphs));
    }

    #[test]
    fn strip_body_shape_items_clears_all_morphs_for_cbbe_while_keeping_clothes_and_body() {
        let mut w = Wardrobe::default();
        for (i, p) in [
            piece(0x9D40_F390, 0x1E04_7664, true, Slot::Body), // Body shape / Overall / Override
            piece(0xB001, 0x7BEA_1930, true, Slot::Body),      // Body shape / Breast & chest / Volume
            piece(0xA001, 0x1D4C_528A, false, Slot::Bottom),   // Pants
            piece(0xC001, 0x3817_131D, true, Slot::Body),      // Upper body
            piece(0xD001, 0x864B_03AE, true, Slot::Body),      // Head hair
        ]
        .into_iter()
        .enumerate()
        {
            w.by_hash.insert(p.hash, i);
            w.pieces.push(p);
        }
        let worn = vec![
            Item { hash: 0x9D40_F390, variant: 1 },
            Item { hash: 0xB001, variant: 1 },
            Item { hash: 0xA001, variant: 1 },
            Item { hash: 0xC001, variant: 1 },
            Item { hash: 0xD001, variant: 1 },
        ];
        let (cleaned, removed) = w.strip_body_shape_items(&worn);
        assert_eq!(removed, 2);
        assert_eq!(cleaned.len(), 3);
        assert!(!cleaned.iter().any(|i| i.hash == 0x9D40_F390 || i.hash == 0xB001));
        assert!(cleaned.iter().any(|i| i.hash == 0xA001));
        assert!(cleaned.iter().any(|i| i.hash == 0xC001));
        assert!(cleaned.iter().any(|i| i.hash == 0xD001));
    }

    #[test]
    fn sanitize_labels_auto_cleans_stale_body_hair_and_body_shape_clothes_flags() {
        let mut labels = parse_labels(
            "A228CC57||clothes\n\
             8C8F5410|Custom Pubic|clothes\n\
             1BF7ABF8||clothes\n\
             C8BC4E01||clothes\n\
             0458B227|Keep Rename|body\n",
        );
        let cleaned = sanitize_labels(&mut labels);
        // Cleaned: A228CC57 (bodyhair), 8C8F5410 (genitalhair), 1BF7ABF8 (bodyshapeupperthighwidth).
        assert_eq!(cleaned, 3);
        // Empty-name protected kinds removed completely so Moved from the body shows 0 for them.
        assert!(!labels.contains_key(&0xA228_CC57));
        assert!(!labels.contains_key(&0x1BF7_ABF8));
        // Named protected kind keeps its custom name but clears `clothes = false`.
        assert_eq!(labels.get(&0x8C8F_5410), Some(&(String::from("Custom Pubic"), false)));
        // Unrelated user-moved kind (`C8BC4E01`) and pure custom rename stay untouched.
        assert_eq!(labels.get(&0xC8BC_4E01), Some(&(String::new(), true)));
        assert_eq!(labels.get(&0x0458_B227), Some(&(String::from("Keep Rename"), false)));
    }

    #[test]
    fn collect_native_pieces_prioritizes_exact_gender_and_respects_cbbe_yield() {
        let mut w = Wardrobe::default();
        let mut p_shared = piece(0x1001, body_hair::KIND_BODY_HAIR, true, Slot::Body);
        p_shared.who = Who::Anyone;
        p_shared.label = String::from("Shared Body Hair");
        p_shared.variants = vec![1];

        let mut p_woman = piece(0x1002, body_hair::KIND_GENITAL_HAIR, true, Slot::Body);
        p_woman.who = Who::Woman;
        p_woman.label = String::from("Lucia Genital Hair");
        p_woman.variants = vec![1, 2, 3];

        let mut p_man = piece(0x1003, body_hair::KIND_GENITAL_HAIR, true, Slot::Body);
        p_man.who = Who::Man;
        p_man.label = String::from("Jason Genital Hair");
        p_man.variants = vec![1];

        let mut p_morph = piece(0x1004, 0x7BEA_1930, true, Slot::Body); // breast volume morph
        p_morph.who = Who::Woman;
        p_morph.label = String::from("Breast Morph");
        p_morph.variants = vec![1];

        w.pieces = vec![p_shared, p_woman, p_man, p_morph];

        let list = w.collect_native_pieces(Who::Woman, true, &BTreeSet::new(), 16, |_| true);
        // Exact-gender woman piece MUST come before Who::Anyone; man piece & CBBE morph excluded!
        assert_eq!(list.len(), 2);
        match &list[0] {
            wardrobe_native::NativeEntry::Piece { label, piece_idx, variant } => {
                assert_eq!(label, "Lucia Genital Hair (3 styles)");
                assert_eq!(*piece_idx, 1);
                assert_eq!(*variant, 1);
            }
            other => panic!("expected Piece first, got {other:?}"),
        }
        match &list[1] {
            wardrobe_native::NativeEntry::Piece { label, piece_idx, .. } => {
                assert_eq!(label, "Shared Body Hair");
                assert_eq!(*piece_idx, 0);
            }
            other => panic!("expected Piece second, got {other:?}"),
        }
    }

    #[test]
    fn obody_pad_button_parser_supports_xbox_and_ps_aliases() {
        assert_eq!(obody::parse_pad_button("LB"), viper::pad::BTN_LB);
        assert_eq!(obody::parse_pad_button("l1"), viper::pad::BTN_LB);
        assert_eq!(obody::parse_pad_button("DPAD_DOWN"), viper::pad::BTN_DPAD_DOWN);
        assert_eq!(obody::parse_pad_button("Triangle"), viper::pad::BTN_Y);
        assert_eq!(obody::parse_pad_button("Cross"), viper::pad::BTN_A);
        assert_eq!(obody::parse_pad_button("none"), 0);
        assert_eq!(obody::parse_pad_button(""), 0);
    }
}
