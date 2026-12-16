//! 1:1 `no_std` port of `fxceless/bbc-mods` (`src/pause_entries.rs`, GPL-3.0-or-later).
//!
//! Injects a native **Mod Settings** entry into GTA VI's Pause Menu sidebar directly below
//! Rockstar's stock **Settings** entry. Selecting it opens Rockstar's own Settings screen
//! filled by [`super::native_screen`] with Appearance Menu's tabs (Character Swap, Body Studio,
//! OBody NPC Switcher, etc.).
//!
//! Auto-yields cleanly if `bbc_mods.dll` (or any other mod) has already hooked the Pause Menu
//! vtable slots.

use alloc::vec::Vec;
use core::ffi::c_void;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};

use crate::upstream_rva::SyncMutex as Mutex;

use super::{native_screen, switches};

const RVA_PATH_KEY: usize = 0x01A3_F210;
const VT_SP_FOCUS_GROUP: usize = 0x061B_9F10;
const RVA_FOCUSABLE_SET_FOCUSED: usize = 0x0230_B020;

const SLOT_PAGE_HOST_ENTER: u32 = 0x062F_6DA8;
const EXP_PAGE_HOST_ENTER: usize = 0x057E_5680;
const SLOT_PAGE_HOST_EXIT: u32 = 0x062F_6DB0;
const EXP_PAGE_HOST_EXIT: usize = 0x057E_5970;
const SLOT_LAUNCH_NODE_EXEC: u32 = 0x0658_E8D0;
const EXP_LAUNCH_NODE_EXEC: usize = 0x0403_20F0;

const RVA_RESOLVE_HASH: usize = 0x0001_9DA0;
const RVA_LOOKUP_UIVIEW: usize = 0x0169_DA90;
const RVA_AS_CONTAINER: usize = 0x0059_3240;
const RVA_CLONE_REGISTRY: usize = 0x0697_35F0;
const RVA_DEEP_CLONE: usize = 0x019D_49E0;
const RVA_INIT_WIDGET: usize = 0x0195_C2C0;
const RVA_ASSIGN_UNIQUE_ID: usize = 0x0066_BD60;
const RVA_INSERT_CHILD: usize = 0x0199_8580;
const RVA_DESTROY_WIDGET: usize = 0x006B_9A90;
const RVA_UITEXT_REFRESH: usize = 0x00B8_51E0;

const VT_LIST_PANEL: usize = 0x0631_AD00;
const VT_SIDEBAR_BUTTON: usize = 0x0631_0470;
const VT_TEXT: usize = 0x061A_2C90;
const VT_FOCUSABLE_BEH: usize = 0x061B_9AE0;
const VT_BUTTON_ACTION_BEH: usize = 0x061B_ED90;
const PAUSE_LANDING_PAGE_KEY: u32 = 0xEC21_20BE;
const SIDEBAR_STACK_PANEL_ID: u32 = 0x2482_E34C;
const HASH_SETTINGS_LABEL: u32 = 0x2226_FB22;
const APP_HASH_SETTINGS_MENU: u32 = 0x7241_7E17;

const HASH_MODS: u32 = native_screen::HASH_SIDEBAR_MODS;
const APP_MODS: u32 = 0xA99E_40A2;

const ENTRIES: [(u32, u32); 1] = [(HASH_MODS, APP_MODS)];
const INJECT_MAX_TRIES: u32 = 240;

static IMAGE_BASE: AtomicUsize = AtomicUsize::new(0);
static ORIG_PAGE_HOST_ENTER: AtomicUsize = AtomicUsize::new(0);
static ORIG_PAGE_HOST_EXIT: AtomicUsize = AtomicUsize::new(0);
static ORIG_LAUNCH_NODE_EXEC: AtomicUsize = AtomicUsize::new(0);
static INSTALLED: AtomicBool = AtomicBool::new(false);

const MAX_BEHS: usize = 48;
static ENTRY_BEHS: [[AtomicUsize; MAX_BEHS]; 1] =
    [const { [const { AtomicUsize::new(0) }; MAX_BEHS] }; 1];
static SETTINGS_BEHS: [AtomicUsize; MAX_BEHS] = [const { AtomicUsize::new(0) }; MAX_BEHS];
static LAST_FOCUS: AtomicU32 = AtomicU32::new(0);
static FOCUS_GROUP: AtomicUsize = AtomicUsize::new(0);
static BUTTONS: [AtomicUsize; 2] = [const { AtomicUsize::new(0) }; 2];
static KEYS: Mutex<[Vec<(u32, u32)>; 2]> = Mutex::new([Vec::new(), Vec::new()]);
static LAST_FOCUS_MS: AtomicU64 = AtomicU64::new(0);

static PAUSE_LANDING_ACTIVE: AtomicBool = AtomicBool::new(false);
static INJECT_DONE: AtomicBool = AtomicBool::new(false);
static INJECT_TRIES: AtomicU32 = AtomicU32::new(0);
static INJECT_DISABLED: AtomicBool = AtomicBool::new(false);

fn now_ms() -> u64 {
    viper_rt::sys::now_ms()
}

#[inline]
unsafe fn read_slot(addr: usize) -> usize {
    unsafe { *(addr as *const usize) }
}

unsafe fn write_slot(addr: usize, value: usize) -> Result<(), &'static str> {
    #[cfg(target_os = "windows")]
    {
        const PAGE_READWRITE: u32 = 0x04;
        let Some(api) = viper_rt::win32::api() else {
            return Err("win32 api unavailable");
        };
        let vp = api.virtual_protect;
        let mut old: u32 = 0;
        let ok = unsafe { vp(addr as *mut c_void, core::mem::size_of::<usize>(), PAGE_READWRITE, &mut old) };
        if ok == 0 {
            return Err("VirtualProtect RW failed");
        }
        unsafe { (addr as *mut usize).write_volatile(value) };
        let mut dummy: u32 = 0;
        let _ = unsafe { vp(addr as *mut c_void, core::mem::size_of::<usize>(), old, &mut dummy) };
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (addr, value);
        Err("non-windows")
    }
}

unsafe fn lookup_live_pause_view(base: usize) -> *mut c_void {
    type ResolveHash = unsafe extern "system" fn(u32, *mut u32);
    type LookupView = unsafe extern "system" fn(u32) -> *mut c_void;
    let resolve: ResolveHash = unsafe { core::mem::transmute(base + RVA_RESOLVE_HASH) };
    let lookup: LookupView = unsafe { core::mem::transmute(base + RVA_LOOKUP_UIVIEW) };
    let mut resolved = 0u32;
    unsafe { resolve(PAUSE_LANDING_PAGE_KEY, &mut resolved) };
    if resolved == 0 {
        return core::ptr::null_mut();
    }
    unsafe { lookup(resolved) }
}

unsafe fn as_container(base: usize, widget: *mut c_void) -> *mut c_void {
    if widget.is_null() {
        return core::ptr::null_mut();
    }
    type AsContainer = unsafe extern "system" fn(*mut c_void) -> *mut c_void;
    let f: AsContainer = unsafe { core::mem::transmute(base + RVA_AS_CONTAINER) };
    unsafe { f(widget) }
}

unsafe fn container_children(base: usize, widget: *mut c_void) -> Option<(u32, *mut *mut c_void)> {
    let container = unsafe { as_container(base, widget) };
    if container.is_null() {
        return None;
    }
    let count = unsafe { *((container as usize + 0x16C) as *const u32) };
    let ptr = unsafe { *((container as usize + 0x170) as *const *mut *mut c_void) };
    if count == 0 || count > 256 || ptr.is_null() {
        return None;
    }
    Some((count, ptr))
}

unsafe fn find_sidebar_stack_panel(base: usize, node: *mut c_void, depth: u32) -> *mut c_void {
    if node.is_null() || depth > 16 {
        return core::ptr::null_mut();
    }
    let vt = unsafe { *(node as *const usize) };
    if vt == base + VT_LIST_PANEL {
        let id = unsafe { *((node as usize + 0x134) as *const u32) };
        if id == SIDEBAR_STACK_PANEL_ID {
            return node;
        }
    }
    let Some((count, children)) = (unsafe { container_children(base, node) }) else {
        return core::ptr::null_mut();
    };
    for i in 0..count as usize {
        let found = unsafe { find_sidebar_stack_panel(base, *children.add(i), depth + 1) };
        if !found.is_null() {
            return found;
        }
    }
    core::ptr::null_mut()
}

unsafe fn find_button_uitext(base: usize, node: *mut c_void, depth: u32) -> *mut c_void {
    if node.is_null() || depth > 8 {
        return core::ptr::null_mut();
    }
    let vt = unsafe { *(node as *const usize) };
    if vt == base + VT_TEXT {
        return node;
    }
    let Some((count, children)) = (unsafe { container_children(base, node) }) else {
        return core::ptr::null_mut();
    };
    for i in 0..count as usize {
        let found = unsafe { find_button_uitext(base, *children.add(i), depth + 1) };
        if !found.is_null() {
            return found;
        }
    }
    core::ptr::null_mut()
}

unsafe fn button_behaviours(base: usize, button: *mut c_void) -> (usize, usize) {
    let bset = unsafe { *((button as usize + 0x78) as *const *const c_void) };
    if bset.is_null() {
        return (0, 0);
    }
    let arr = unsafe { *(bset as *const *const usize) };
    let count = usize::from(unsafe { *((bset as usize + 8) as *const u16) }).min(16);
    if arr.is_null() {
        return (0, 0);
    }
    let (mut action, mut focus) = (0usize, 0usize);
    for i in 0..count {
        let b = unsafe { *arr.add(i) };
        if b == 0 {
            continue;
        }
        let vt = unsafe { *(b as *const usize) };
        if vt == base + VT_BUTTON_ACTION_BEH && action == 0 {
            action = b;
        } else if vt == base + VT_FOCUSABLE_BEH && focus == 0 {
            focus = b;
        }
    }
    (action, focus)
}

const OWNED_WIDGET_FIELDS: [usize; 8] = [0x78, 0x90, 0xB8, 0xE8, 0xF0, 0xF8, 0x100, 0x140];
const OWNED_CONTAINER_FIELDS: [usize; 3] = [0x160, 0x170, 0x1B0];
const OWNED_TEXT_FIELDS: [usize; 2] = [0x168, 0x1B8];

#[derive(Clone, Copy)]
enum Owned {
    Clear,
    Reject,
}

const OWNED_BEHAVIOUR_FIELDS: &[(usize, &[(usize, Owned)])] = &[
    (
        0x061B_ED90,
        &[
            (0x80, Owned::Clear),
            (0x60, Owned::Reject),
            (0x68, Owned::Reject),
            (0x70, Owned::Reject),
        ],
    ),
    (
        0x061B_D1E0,
        &[
            (0x80, Owned::Clear),
            (0x1C0, Owned::Clear),
            (0xB8, Owned::Reject),
        ],
    ),
    (0x061B_0380, &[(0x50, Owned::Clear)]),
    (0x061A_9EF0, &[(0x70, Owned::Reject)]),
    (0x061B_3B00, &[(0x150, Owned::Clear)]),
];

const OWNED_WIDGET_CLASS_FIELDS: &[(usize, &[(usize, usize)])] = &[
    (0x0631_00A0, &[(0x1C8, 0x1C0), (0x1D8, 0x1D0)]),
    (0x061A_0F90, &[(0x178, 0), (0x170, 0), (0x168, 0)]),
    (0x061A_7660, &[(0x170, 0), (0x168, 0)]),
];

fn widget_class_fields(base: usize, vt: usize) -> &'static [(usize, usize)] {
    OWNED_WIDGET_CLASS_FIELDS
        .iter()
        .find(|(v, _)| base + v == vt)
        .map_or(&[], |(_, f)| *f)
}

unsafe fn empty_field(node: *mut c_void, off: usize, count_at: usize) {
    unsafe { *((node as usize + off) as *mut usize) = 0 };
    if count_at != 0 {
        unsafe { *((node as usize + count_at) as *mut u64) = 0 };
    }
}

fn owned_fields(base: usize, vt: usize) -> &'static [(usize, Owned)] {
    OWNED_BEHAVIOUR_FIELDS
        .iter()
        .find(|(v, _)| base + v == vt)
        .map_or(&[], |(_, f)| *f)
}

unsafe fn collect_own_behaviours(node: *mut c_void, out: &mut Vec<usize>) {
    let bset = unsafe { *((node as usize + 0x78) as *const usize) };
    if bset == 0 {
        return;
    }
    let arr = unsafe { *(bset as *const usize) };
    let count = usize::from(unsafe { *((bset + 8) as *const u16) }).min(16);
    if arr == 0 {
        return;
    }
    for i in 0..count {
        let b = unsafe { *((arr + i * 8) as *const usize) };
        if b != 0 {
            out.push(b);
        }
    }
}

unsafe fn behaviour_alias_check(
    base: usize,
    src: *mut c_void,
    clone: *mut c_void,
    depth: u32,
) -> Option<(u32, usize)> {
    let mut sb = Vec::new();
    let mut cb = Vec::new();
    unsafe { collect_own_behaviours(src, &mut sb) };
    unsafe { collect_own_behaviours(clone, &mut cb) };
    if sb.len() != cb.len() {
        return None;
    }
    for (&s, &c) in sb.iter().zip(&cb) {
        if s == c {
            return Some((depth, 0x78));
        }
        let svt = unsafe { *(s as *const usize) };
        let cvt = unsafe { *(c as *const usize) };
        if svt != cvt {
            continue;
        }
        let read = |p: usize, off: usize| unsafe { *((p + off) as *const usize) };
        for &(off, policy) in owned_fields(base, svt) {
            let v = read(c, off);
            if v == 0 || v != read(s, off) {
                continue;
            }
            match policy {
                Owned::Clear => unsafe { *((c + off) as *mut usize) = 0 },
                Owned::Reject => return Some((depth, off)),
            }
        }
    }
    None
}

unsafe fn clone_alias_check(
    base: usize,
    src: *mut c_void,
    clone: *mut c_void,
    depth: u32,
) -> Option<(u32, usize)> {
    if src.is_null() || clone.is_null() || depth > 8 {
        return None;
    }
    let read = |p: *mut c_void, off: usize| unsafe { *((p as usize + off) as *const usize) };
    for off in OWNED_WIDGET_FIELDS {
        let v = read(clone, off);
        if v != 0 && v == read(src, off) {
            return Some((depth, off));
        }
    }
    let key = read(clone, 0x80);
    if key != 0 && key == read(src, 0x80) {
        unsafe { *((clone as usize + 0x80) as *mut usize) = 0 };
    }
    if let Some(hit) = unsafe { behaviour_alias_check(base, src, clone, depth) } {
        return Some(hit);
    }
    let src_vt = unsafe { *(src as *const usize) };
    let clone_vt = unsafe { *(clone as *const usize) };
    if src_vt != clone_vt {
        return Some((depth, 0));
    }
    for &(off, count_at) in widget_class_fields(base, src_vt) {
        let v = read(clone, off);
        if v != 0 && v == read(src, off) {
            unsafe { empty_field(clone, off, count_at) };
        }
    }
    if src_vt == base + VT_TEXT {
        for off in OWNED_TEXT_FIELDS {
            let v = read(clone, off);
            if v != 0 && v == read(src, off) {
                return Some((depth, off));
            }
        }
        return None;
    }
    let sc = unsafe { as_container(base, src) };
    let cc = unsafe { as_container(base, clone) };
    if sc.is_null() || cc.is_null() {
        return None;
    }
    for off in OWNED_CONTAINER_FIELDS {
        let v = read(cc, off);
        if v != 0 && v == read(sc, off) {
            return Some((depth, off));
        }
    }
    let (Some((sn, sp)), Some((cn, cp))) = (
        unsafe { container_children(base, src) },
        unsafe { container_children(base, clone) },
    ) else {
        return None;
    };
    for i in 0..sn.min(cn) as usize {
        if let Some(hit) = unsafe { clone_alias_check(base, *sp.add(i), *cp.add(i), depth + 1) } {
            return Some(hit);
        }
    }
    None
}

unsafe fn destroy_after_unshare(base: usize, src: *mut c_void, clone: *mut c_void) {
    unsafe fn unshare(base: usize, src: *mut c_void, clone: *mut c_void, depth: u32) {
        if src.is_null() || clone.is_null() || depth > 8 {
            return;
        }
        let zero_if_shared = |s: *mut c_void, c: *mut c_void, off: usize| unsafe {
            let cp = (c as usize + off) as *mut usize;
            if cp.read() != 0 && cp.read() == *((s as usize + off) as *const usize) {
                cp.write(0);
            }
        };
        for off in OWNED_WIDGET_FIELDS {
            zero_if_shared(src, clone, off);
        }
        let node_vt = unsafe { *(clone as *const usize) };
        if node_vt == unsafe { *(src as *const usize) } {
            for &(off, count_at) in widget_class_fields(base, node_vt) {
                let (c, sv) = unsafe {
                    (
                        *((clone as usize + off) as *const usize),
                        *((src as usize + off) as *const usize),
                    )
                };
                if c != 0 && c == sv {
                    unsafe { empty_field(clone, off, count_at) };
                }
            }
        }
        let (cset, sset) = unsafe {
            (
                *((clone as usize + 0x78) as *const usize),
                *((src as usize + 0x78) as *const usize),
            )
        };
        if cset != 0 && sset != 0 && cset != sset {
            let (carr, sarr) = unsafe { (*(cset as *const usize), *(sset as *const usize)) };
            let n = usize::from(unsafe { *((cset + 8) as *const u16) })
                .min(usize::from(unsafe { *((sset + 8) as *const u16) }))
                .min(16);
            if carr != 0 && sarr != 0 && carr != sarr {
                for i in 0..n {
                    let (c, sb) = unsafe {
                        (
                            *((carr + i * 8) as *const usize),
                            *((sarr + i * 8) as *const usize),
                        )
                    };
                    if c == 0 {
                        continue;
                    }
                    if c == sb {
                        unsafe { *((carr + i * 8) as *mut usize) = 0 };
                        continue;
                    }
                    let cvt = unsafe { *(c as *const usize) };
                    if sb != 0 && unsafe { *(sb as *const usize) } == cvt {
                        for &(off, _) in owned_fields(base, cvt) {
                            let cp = (c + off) as *mut usize;
                            if unsafe { cp.read() } != 0
                                && unsafe { cp.read() } == unsafe { *((sb + off) as *const usize) }
                            {
                                unsafe { cp.write(0) };
                            }
                        }
                    }
                }
            }
        }
        let src_vt = unsafe { *(src as *const usize) };
        if src_vt == base + VT_TEXT {
            for off in OWNED_TEXT_FIELDS {
                zero_if_shared(src, clone, off);
            }
            return;
        }
        let sc = unsafe { as_container(base, src) };
        let cc = unsafe { as_container(base, clone) };
        if sc.is_null() || cc.is_null() {
            return;
        }
        let kids = (
            unsafe { container_children(base, src) },
            unsafe { container_children(base, clone) },
        );
        if let (Some((sn, sp)), Some((cn, cp))) = kids {
            for i in 0..sn.min(cn) as usize {
                unsafe { unshare(base, *sp.add(i), *cp.add(i), depth + 1) };
            }
        }
        for off in OWNED_CONTAINER_FIELDS {
            zero_if_shared(sc, cc, off);
        }
    }
    unsafe { unshare(base, src, clone, 0) };
    type DestroyWidget = unsafe extern "system" fn(*mut c_void);
    let destroy_widget: DestroyWidget = unsafe { core::mem::transmute(base + RVA_DESTROY_WIDGET) };
    unsafe { destroy_widget(clone) };
}

unsafe fn clone_settings_button(
    base: usize,
    stack_panel: *mut c_void,
    settings_btn: *mut c_void,
    settings_text: *mut c_void,
    label_hash: u32,
    dst_idx: u32,
) -> *mut c_void {
    type GetCloneDesc = unsafe extern "system" fn(*mut c_void) -> *mut c_void;
    type DeepCloneFn =
        unsafe extern "system" fn(*mut c_void, *mut c_void, *mut *mut c_void, *mut c_void) -> u8;
    type InitWidgetFn = unsafe extern "system" fn(*mut c_void);
    type AssignIdFn = unsafe extern "system" fn(*mut c_void, *mut c_void, u32);
    type InsertChildFn = unsafe extern "system" fn(*mut c_void, *mut c_void, i32) -> u8;
    type DestroyWidget = unsafe extern "system" fn(*mut c_void);
    type RefreshText = unsafe extern "system" fn(*mut c_void) -> u8;
    type SetFocused = unsafe extern "system" fn(*mut c_void, u8) -> u8;

    let btn_vt = unsafe { *(settings_btn as *const *const usize) };
    if btn_vt.is_null() {
        return core::ptr::null_mut();
    }
    let get_clone_desc: GetCloneDesc = unsafe { core::mem::transmute(*btn_vt.add(2)) };
    let clone_desc = unsafe { get_clone_desc(settings_btn) };
    let clone_registry = unsafe { *((base + RVA_CLONE_REGISTRY) as *const *mut c_void) };
    if clone_desc.is_null() || clone_registry.is_null() {
        return core::ptr::null_mut();
    }
    let deep_clone: DeepCloneFn = unsafe { core::mem::transmute(base + RVA_DEEP_CLONE) };
    let init_widget: InitWidgetFn = unsafe { core::mem::transmute(base + RVA_INIT_WIDGET) };
    let assign_unique_id: AssignIdFn =
        unsafe { core::mem::transmute(base + RVA_ASSIGN_UNIQUE_ID) };
    let insert_child: InsertChildFn = unsafe { core::mem::transmute(base + RVA_INSERT_CHILD) };
    let destroy_widget: DestroyWidget = unsafe { core::mem::transmute(base + RVA_DESTROY_WIDGET) };
    let refresh_text: RefreshText = unsafe { core::mem::transmute(base + RVA_UITEXT_REFRESH) };

    let mut cloned: *mut c_void = core::ptr::null_mut();
    let ok = unsafe { deep_clone(settings_btn, clone_desc, &mut cloned, clone_registry) };
    if ok == 0 || cloned.is_null() {
        return core::ptr::null_mut();
    }
    unsafe { init_widget(cloned) };

    let cloned_text = unsafe { find_button_uitext(base, cloned, 0) };
    if cloned_text.is_null() {
        unsafe { destroy_widget(cloned) };
        return core::ptr::null_mut();
    }

    unsafe {
        let orig_190 = *((settings_text as usize + 0x190) as *const usize);
        let orig_1b0 = *((settings_text as usize + 0x1B0) as *const usize);
        let c190 = (cloned_text as usize + 0x190) as *mut usize;
        let c1b0 = (cloned_text as usize + 0x1B0) as *mut usize;
        if c190.read() != 0 && (c190.read() == orig_190 || orig_190 == 0) {
            c190.write(0);
        }
        if c1b0.read() != 0 && c1b0.read() == orig_1b0 {
            c1b0.write(0);
        }
    }

    if let Some((depth, off)) = unsafe { clone_alias_check(base, settings_btn, cloned, 0) } {
        viper::log!(
            "pause_mod_settings: clone shares owned pointer (depth={} off={:#x}); disabled",
            depth,
            off
        );
        unsafe { destroy_after_unshare(base, settings_btn, cloned) };
        INJECT_DISABLED.store(true, Ordering::Release);
        return core::ptr::null_mut();
    }

    unsafe {
        *((cloned_text as usize + 0x198) as *mut u32) = label_hash;
    }
    let Some((count_now, _)) = (unsafe { container_children(base, stack_panel) }) else {
        unsafe { destroy_widget(cloned) };
        return core::ptr::null_mut();
    };
    unsafe { assign_unique_id(stack_panel, cloned, count_now) };
    let inserted = unsafe { insert_child(stack_panel, cloned, dst_idx as i32) };
    if inserted == 0 {
        unsafe { destroy_widget(cloned) };
        return core::ptr::null_mut();
    }
    let _ = unsafe { refresh_text(cloned_text) };

    let (_, focus) = unsafe { button_behaviours(base, cloned) };
    if focus != 0 && unsafe { *((focus + 0x40) as *const u8) } != 0 {
        let set_focused: SetFocused =
            unsafe { core::mem::transmute(base + RVA_FOCUSABLE_SET_FOCUSED) };
        let _ = unsafe { set_focused(focus as *mut c_void, 0) };
    }
    cloned
}

unsafe fn collect_behaviours(base: usize, node: *mut c_void, depth: u32, out: &mut Vec<usize>) {
    if node.is_null() || depth > 8 || out.len() >= MAX_BEHS {
        return;
    }
    let bset = unsafe { *((node as usize + 0x78) as *const usize) };
    if bset != 0 {
        let arr = unsafe { *(bset as *const usize) };
        let count = usize::from(unsafe { *((bset + 8) as *const u16) }).min(16);
        if arr != 0 {
            for i in 0..count {
                let b = unsafe { *((arr + i * 8) as *const usize) };
                if b != 0 && out.len() < MAX_BEHS && !out.contains(&b) {
                    out.push(b);
                }
            }
        }
    }
    if let Some((n, kids)) = unsafe { container_children(base, node) } {
        for i in 0..n as usize {
            unsafe { collect_behaviours(base, *kids.add(i), depth + 1, out) };
        }
    }
}

unsafe fn collect_keys(base: usize, node: *mut c_void, depth: u32, out: &mut Vec<(u32, u32)>) {
    if node.is_null() || depth > 8 || out.len() >= 64 {
        return;
    }
    let a = unsafe { *((node as usize + 0x80) as *const u32) };
    let b = unsafe { *((node as usize + 0x84) as *const u32) };
    if a != 0 {
        out.push((a, b));
    }
    if let Some((n, kids)) = unsafe { container_children(base, node) } {
        for i in 0..n as usize {
            unsafe { collect_keys(base, *kids.add(i), depth + 1, out) };
        }
    }
}

unsafe fn focused_button(base: usize) -> u32 {
    let group = FOCUS_GROUP.load(Ordering::Acquire);
    if group == 0 || unsafe { *(group as *const usize) } != base + VT_SP_FOCUS_GROUP {
        return 0;
    }
    let path = unsafe { *((group + 0x78) as *const usize) };
    let count = unsafe { *((group + 0x80) as *const usize) };
    if path == 0 || count == 0 || count > 32 {
        return 0;
    }
    type PathKey = unsafe extern "system" fn(usize, usize, *mut [u32; 2]);
    let path_key: PathKey = unsafe { core::mem::transmute(base + RVA_PATH_KEY) };
    let mut key = [0u32; 2];
    unsafe { path_key(path, count, &mut key) };
    let key = (key[0], key[1]);
    let keys = KEYS.lock();
    for (k, code) in [(0usize, 1u32), (1, 2)] {
        if keys[k].contains(&key) {
            return code;
        }
    }
    3
}

fn store_behaviours(slots: &[AtomicUsize; MAX_BEHS], list: &[usize]) {
    for (i, slot) in slots.iter().enumerate() {
        slot.store(list.get(i).copied().unwrap_or(0), Ordering::Release);
    }
}

fn clear_behaviours() {
    for set in &ENTRY_BEHS {
        store_behaviours(set, &[]);
    }
    store_behaviours(&SETTINGS_BEHS, &[]);
}

unsafe fn inject_entries(base: usize) -> bool {
    let view = unsafe { lookup_live_pause_view(base) };
    if view.is_null() {
        return false;
    }
    let stack_panel = unsafe { find_sidebar_stack_panel(base, view, 0) };
    if stack_panel.is_null() {
        return false;
    }
    let Some((count, children)) = (unsafe { container_children(base, stack_panel) }) else {
        return false;
    };
    let mut settings: Option<(u32, *mut c_void, *mut c_void)> = None;
    let mut present = [core::ptr::null_mut::<c_void>(); ENTRIES.len()];
    for i in 0..count as usize {
        let child = unsafe { *children.add(i) };
        if child.is_null() || unsafe { *(child as *const usize) } != base + VT_SIDEBAR_BUTTON {
            continue;
        }
        let text = unsafe { find_button_uitext(base, child, 0) };
        if text.is_null() {
            continue;
        }
        let label = unsafe { *((text as usize + 0x198) as *const u32) };
        if label == HASH_SETTINGS_LABEL {
            settings = Some((i as u32, child, text));
        }
        for (k, (hash, _)) in ENTRIES.iter().enumerate() {
            if label == *hash {
                present[k] = child;
            }
        }
    }
    let Some((settings_idx, settings_btn, settings_text)) = settings else {
        return false;
    };
    let mut panel_behs = Vec::new();
    unsafe { collect_own_behaviours(stack_panel, &mut panel_behs) };
    let group = panel_behs
        .iter()
        .copied()
        .find(|&b| unsafe { *(b as *const usize) } == base + VT_SP_FOCUS_GROUP)
        .unwrap_or(0);
    FOCUS_GROUP.store(group, Ordering::Release);
    BUTTONS[1].store(settings_btn as usize, Ordering::Release);
    let mut settings_behs = Vec::new();
    unsafe { collect_behaviours(base, settings_btn, 0, &mut settings_behs) };
    store_behaviours(&SETTINGS_BEHS, &settings_behs);
    BUTTONS[0].store(0, Ordering::Release);
    let mut slot = settings_idx + 1;
    let mut added = 0u32;
    for (k, (hash, app)) in ENTRIES.iter().enumerate() {
        if *app == APP_MODS && switches::groups().is_empty() {
            continue;
        }
        let button = if !present[k].is_null() {
            present[k]
        } else {
            if INJECT_DISABLED.load(Ordering::Acquire) {
                break;
            }
            let b = unsafe {
                clone_settings_button(base, stack_panel, settings_btn, settings_text, *hash, slot)
            };
            if b.is_null() {
                break;
            }
            added += 1;
            b
        };
        BUTTONS[k].store(button as usize, Ordering::Release);
        let mut behs = Vec::new();
        unsafe { collect_behaviours(base, button, 0, &mut behs) };
        behs.retain(|b| !settings_behs.contains(b));
        store_behaviours(&ENTRY_BEHS[k], &behs);
        slot += 1;
    }
    LAST_FOCUS.store(0, Ordering::Release);
    {
        let mut keys = KEYS.lock();
        for (k, slot) in keys.iter_mut().enumerate() {
            slot.clear();
            let button = BUTTONS[k].load(Ordering::Acquire);
            if button != 0 {
                unsafe { collect_keys(base, button as *mut c_void, 0, slot) };
            }
        }
    }
    if added > 0 {
        viper::log!("pause_mod_settings: Mod Settings button ready below Settings");
    }
    true
}

unsafe extern "system" fn hook_page_enter(
    host: *mut c_void,
    a1: usize,
    a2: usize,
    a3: usize,
) -> usize {
    type Orig = unsafe extern "system" fn(*mut c_void, usize, usize, usize) -> usize;
    let orig: Orig = unsafe { core::mem::transmute(ORIG_PAGE_HOST_ENTER.load(Ordering::Acquire)) };
    let ret = unsafe { orig(host, a1, a2, a3) };
    let base = IMAGE_BASE.load(Ordering::Acquire);
    if base == 0 || host.is_null() {
        return ret;
    }
    let page = unsafe { *((host as usize + 0x188) as *const u32) };
    if page != PAUSE_LANDING_PAGE_KEY {
        return ret;
    }
    if !PAUSE_LANDING_ACTIVE.swap(true, Ordering::AcqRel) {
        INJECT_DONE.store(false, Ordering::Release);
        INJECT_TRIES.store(0, Ordering::Release);
    }
    let setup_done = unsafe { *((host as usize + 0x181) as *const u8) } != 0;
    if setup_done && !INJECT_DONE.load(Ordering::Acquire) {
        let tries = INJECT_TRIES.fetch_add(1, Ordering::AcqRel);
        if tries >= INJECT_MAX_TRIES {
            INJECT_DONE.store(true, Ordering::Release);
        } else if unsafe { inject_entries(base) } {
            INJECT_DONE.store(true, Ordering::Release);
        }
    }
    ret
}

unsafe extern "system" fn hook_page_exit(
    host: *mut c_void,
    a1: usize,
    a2: usize,
    a3: usize,
) -> usize {
    if !host.is_null()
        && unsafe { *((host as usize + 0x188) as *const u32) } == PAUSE_LANDING_PAGE_KEY
    {
        let base = IMAGE_BASE.load(Ordering::Acquire);
        if base != 0 && INJECT_DONE.load(Ordering::Acquire) {
            let focus = unsafe { focused_button(base) };
            LAST_FOCUS.store(focus, Ordering::Release);
            LAST_FOCUS_MS.store(now_ms().max(1), Ordering::Release);
        }
        PAUSE_LANDING_ACTIVE.store(false, Ordering::Release);
        INJECT_DONE.store(false, Ordering::Release);
        INJECT_TRIES.store(0, Ordering::Release);
        clear_behaviours();
    }
    type Orig = unsafe extern "system" fn(*mut c_void, usize, usize, usize) -> usize;
    let orig: Orig = unsafe { core::mem::transmute(ORIG_PAGE_HOST_EXIT.load(Ordering::Acquire)) };
    unsafe { orig(host, a1, a2, a3) }
}

unsafe extern "system" fn hook_launch_node_exec(
    node: *mut c_void,
    a1: usize,
    a2: usize,
    a3: usize,
) -> usize {
    let base = IMAGE_BASE.load(Ordering::Acquire);
    if !node.is_null() && base != 0 {
        let app = unsafe { *((node as usize + 0x20) as *const u32) };
        if app == APP_HASH_SETTINGS_MENU {
            let now_focus = unsafe { focused_button(base) };
            let last = LAST_FOCUS.load(Ordering::Acquire);
            let fresh = now_ms().saturating_sub(LAST_FOCUS_MS.load(Ordering::Acquire)) <= 2_000;
            let decided = match now_focus {
                1..=2 => now_focus,
                _ if fresh => last,
                _ => 0,
            };
            if decided == 1 {
                native_screen::request(native_screen::SCREEN_MODS);
            } else {
                native_screen::request_stock();
            }
        }
    }
    type Orig = unsafe extern "system" fn(*mut c_void, usize, usize, usize) -> usize;
    let orig: Orig = unsafe { core::mem::transmute(ORIG_LAUNCH_NODE_EXEC.load(Ordering::Acquire)) };
    unsafe { orig(node, a1, a2, a3) }
}

pub(crate) fn is_installed() -> bool {
    INSTALLED.load(Ordering::Acquire)
}

/// Installs the native Pause Menu **Mod Settings** entry + Settings screen hooks.
/// Auto-yields cleanly if `bbc_mods.dll` (or any other mod) has already hooked any slot.
pub(crate) fn install(base: usize) -> bool {
    if base == 0 || INSTALLED.load(Ordering::Acquire) {
        return INSTALLED.load(Ordering::Acquire);
    }

    let slots: [(&str, u32, usize, usize, &AtomicUsize); 3] = [
        (
            "page enter",
            SLOT_PAGE_HOST_ENTER,
            EXP_PAGE_HOST_ENTER,
            hook_page_enter as *const () as usize,
            &ORIG_PAGE_HOST_ENTER,
        ),
        (
            "page exit",
            SLOT_PAGE_HOST_EXIT,
            EXP_PAGE_HOST_EXIT,
            hook_page_exit as *const () as usize,
            &ORIG_PAGE_HOST_EXIT,
        ),
        (
            "app launch",
            SLOT_LAUNCH_NODE_EXEC,
            EXP_LAUNCH_NODE_EXEC,
            hook_launch_node_exec as *const () as usize,
            &ORIG_LAUNCH_NODE_EXEC,
        ),
    ];
    for (name, slot, expected, _, _) in slots {
        let v = unsafe { read_slot(base + slot as usize) };
        if v != base + expected {
            viper::log!(
                "pause_mod_settings: yielding — {} slot already hooked ({:#x} != {:#x})",
                name,
                v,
                base + expected
            );
            return false;
        }
    }
    let exit_slot = unsafe { read_slot(base + native_screen::SLOT_SETTINGS_APP_EXIT as usize) };
    if exit_slot != base + native_screen::EXP_SETTINGS_APP_EXIT {
        viper::log!(
            "pause_mod_settings: yielding — settings exit slot already hooked ({:#x})",
            exit_slot
        );
        return false;
    }

    let screen_detours: [(&str, usize, &[u8], usize, &AtomicUsize); 3] = [
        (
            "settings tabs",
            native_screen::RVA_FILL_TABS,
            native_screen::PROLOGUE_FILL_TABS,
            native_screen::hook_fill_tabs as *const () as usize,
            &native_screen::ORIG_FILL_TABS,
        ),
        (
            "settings rows",
            native_screen::RVA_FILL_ROWS,
            native_screen::PROLOGUE_FILL_ROWS,
            native_screen::hook_fill_rows as *const () as usize,
            &native_screen::ORIG_FILL_ROWS,
        ),
        (
            "settings update",
            native_screen::RVA_SCREEN_UPDATE,
            native_screen::PROLOGUE_SCREEN_UPDATE,
            native_screen::hook_screen_update as *const () as usize,
            &native_screen::ORIG_SCREEN_UPDATE,
        ),
    ];
    for (name, rva, expected, _, _) in screen_detours {
        let actual = unsafe { core::slice::from_raw_parts((base + rva) as *const u8, expected.len()) };
        if actual != expected {
            viper::log!(
                "pause_mod_settings: yielding — {} prologue differs",
                name
            );
            return false;
        }
    }

    IMAGE_BASE.store(base, Ordering::Release);
    native_screen::init(base);

    #[cfg(all(not(test), target_os = "windows", target_arch = "x86_64"))]
    for (name, rva, entry, hook, orig) in screen_detours {
        if let Err(e) = unsafe {
            crate::wardrobe_native::detour_or_chain_rva(rva as u32, entry, hook, orig)
        } {
            viper::log!("pause_mod_settings: failed to hook {}: {}", name, e);
            return false;
        }
    }
    #[cfg(not(all(not(test), target_os = "windows", target_arch = "x86_64")))]
    let _ = screen_detours;
    native_screen::ORIG_SETTINGS_APP_EXIT
        .store(base + native_screen::EXP_SETTINGS_APP_EXIT, Ordering::Release);
    if let Err(e) = unsafe {
        write_slot(
            base + native_screen::SLOT_SETTINGS_APP_EXIT as usize,
            native_screen::hook_settings_app_exit as *const () as usize,
        )
    } {
        viper::log!("pause_mod_settings: failed to hook settings exit: {}", e);
        return false;
    }

    let mut swapped: Vec<(u32, usize)> = Vec::new();
    for (name, slot, expected, hook, orig) in slots {
        orig.store(base + expected, Ordering::Release);
        if let Err(e) = unsafe { write_slot(base + slot as usize, hook) } {
            viper::log!("pause_mod_settings: failed to hook {}: {}", name, e);
            for (s, a) in swapped {
                let _ = unsafe { write_slot(base + s as usize, a) };
            }
            return false;
        }
        swapped.push((slot, base + expected));
    }

    INSTALLED.store(true, Ordering::Release);
    viper::log!(
        "pause_mod_settings: installed native Pause Menu -> Mod Settings ({} tabs)",
        switches::groups().len()
    );
    true
}
