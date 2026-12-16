//! 1:1 `no_std` verbatim port of `fxceless/VICBBE` (`crates/vi-body/src/rva.rs`, GPL-3.0-or-later)
//! for GTA VI 1.0.2.1 (`game_scarlett_master.exe`).

#![allow(dead_code)]

use alloc::boxed::Box;
use alloc::vec::Vec;
use core::ffi::c_char;
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// Lightweight non-reentrant atomic spinlock supporting `.try_lock()` on ALL targets
/// (used in UI redraw/event hooks where re-entering a non-reentrant SRWLOCK would deadlock).
pub struct TryMutex<T> {
    locked: AtomicBool,
    value: core::cell::UnsafeCell<T>,
}

unsafe impl<T: Send> Sync for TryMutex<T> {}
unsafe impl<T: Send> Send for TryMutex<T> {}

impl<T> TryMutex<T> {
    pub const fn new(v: T) -> Self {
        Self {
            locked: AtomicBool::new(false),
            value: core::cell::UnsafeCell::new(v),
        }
    }

    #[inline]
    pub fn try_lock(&self) -> Option<TryMutexGuard<'_, T>> {
        self.locked
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .ok()
            .map(|_| TryMutexGuard { m: self })
    }

    #[inline]
    pub fn lock(&self) -> TryMutexGuard<'_, T> {
        while self
            .locked
            .compare_exchange_weak(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            core::hint::spin_loop();
        }
        TryMutexGuard { m: self }
    }
}

pub struct TryMutexGuard<'a, T> {
    m: &'a TryMutex<T>,
}

impl<T> core::ops::Deref for TryMutexGuard<'_, T> {
    type Target = T;
    fn deref(&self) -> &T {
        unsafe { &*self.m.value.get() }
    }
}

impl<T> core::ops::DerefMut for TryMutexGuard<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        unsafe { &mut *self.m.value.get() }
    }
}

impl<T> Drop for TryMutexGuard<'_, T> {
    fn drop(&mut self) {
        self.m.locked.store(false, Ordering::Release);
    }
}

/// Uses `viper_rt::sys::Mutex` (kernel32 SRWLOCK) in the Windows game DLL and a pure atomic
/// spinlock in host unit tests (`#[cfg(test)]`) where Windows SRWLOCK imports are absent.
#[cfg(not(test))]
pub use viper_rt::sys::Mutex as SyncMutex;

#[cfg(test)]
pub use TryMutex as SyncMutex;

// --- Verified detours (all prologues byte-verified against `game_scarlett_master.exe` 1.0.2.1) ---
pub const RVA_APPLY_BODYSHAPE: usize = 0x0118_2D30;
pub const RVA_APPLY_BODYSHAPE_FLOATS: usize = 0x0118_3650;
pub const ENTRY_APPLY_BODYSHAPE: &[u8] = &[
    0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x28, 0x83, 0xB9, 0x60, 0x01, 0x00, 0x00, 0x00,
];

pub const RVA_LOOKUP_FLEX31266: usize = 0x03E4_95E0;
pub const ENTRY_LOOKUP_FLEX31266: &[u8] = &[
    0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x28, 0x89, 0xCF, 0x44, 0x89, 0xCB, 0x44, 0x89,
    0xC6,
];

pub const RVA_CR_SKELETON_POSE_UPDATE: usize = 0x04DA_5740;
pub const ENTRY_CR_SKELETON_POSE_UPDATE: &[u8] =
    &[0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53];

pub const RVA_CR_SKELETON_UPDATE: usize = 0x04DA_4DB0;
pub const ENTRY_CR_SKELETON_UPDATE: &[u8] = &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x28];

pub const RVA_PROPAGATE_FRAME: usize = 0x00F5_1CB0;
pub const ENTRY_PROPAGATE_FRAME: &[u8] = &[0x56, 0x57, 0x48, 0x81, 0xEC, 0xF8, 0x00, 0x00, 0x00];

pub const RVA_SCR_UPDATE_ALL: usize = 0x03DE_C110;
pub const ENTRY_SCR_UPDATE_ALL: &[u8] = &[
    0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x81, 0xEC, 0xA0, 0x00, 0x00, 0x00,
];

pub const RVA_TEXT_LOOKUP: usize = 0x0375_D280;
pub const ENTRY_TEXT_LOOKUP: &[u8] =
    &[0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x40, 0x45, 0x31, 0xC9, 0x31, 0xF6];

pub const RVA_EVERY_FRAME_STREAM: usize = 0x00C4_CE10;
pub const ENTRY_EVERY_FRAME_STREAM: &[u8] =
    &[0x48, 0x83, 0xEC, 0x28, 0x48, 0x8B, 0x05, 0x15, 0xDF, 0xD5, 0x08];
pub const RIP_REL_EVERY_FRAME_STREAM: &[usize] = &[7];

pub const RVA_DEFAULT_LOOK: usize = 0x05B5_6080;
pub const ENTRY_DEFAULT_LOOK: &[u8] = &[0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x28];
pub const RVA_LOAD_LOOK: usize = 0x05BA_FA20;
pub const ENTRY_LOAD_LOOK: &[u8] = &[0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x70];

// --- Direct game calls ---
pub const RVA_GET_ENTITY_SKELETON: usize = 0x04E2_58A0;
pub const RVA_GET_BONE_IDX_FROM_TAG: usize = 0x0007_46E0;
pub const RVA_GET_ENTITY_BONE_POS: usize = 0x00AA_A700;
pub const RVA_GET_PED_COMP: usize = 0x00FE_83B0;
pub const RVA_IS_PED_DEAD_OR_DYING: usize = 0x04E2_3920;

pub const RVA_AI_TASK_UPDATE: usize = 0x0044_BE70;
pub const ENTRY_AI_TASK_UPDATE: &[u8] =
    &[0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53];

pub const RVA_WORLD_PROBE_CTOR: usize = 0x051A_E520;
pub const RVA_WORLD_PROBE_GET: usize = 0x04FE_BB80;
pub const RVA_WORLD_PROBE_SET_SE: usize = 0x051A_E4B0;
pub const RVA_WORLD_PROBE_SET_RES: usize = 0x04F6_5500;
pub const RVA_WORLD_PROBE_SUBMIT: usize = 0x0141_ABE0;
pub const WORLD_PROBE_FLAGS_MAP: u64 = 0x0004;
pub const WORLD_PROBE_TYPE_FLAGS: u64 = 0x0040_0000;

pub const RVA_UIAPP_MGR_PTR: usize = 0x0999_ABD8;
pub const RVA_UIAPP_IS_ACTIVE: usize = 0x0006_E5D0;
pub const RVA_LAUNCH_UIAPP_BY_HASH_WITH_ENTRY: usize = 0x01DB_5050;
pub const RVA_REQUEST_UIAPP_TRANSITION: usize = 0x044D_0A50;
pub const RVA_UIAPP_CLOSE_BY_HASH: usize = 0x0230_8A30;
pub const RVA_PLAY_SOUND_FRONTEND: usize = 0x043D_D870;

pub const GENERIC_DYNAMIC_LIST_APP_HASH: u32 = 0x2848_F83F;
pub const PAUSE_MENU_APP_HASH: u32 = 0x01C4_6AD2;
pub const MAP_APP_HASH: u32 = 0x8646_B488;
pub const CELLPHONE_APP_HASH: u32 = 0xC44A_10D7;
pub const SHOP_MENU_APP_HASH: u32 = 0x4CE0_2008;

pub const RVA_PAR_MANAGER_PTR: usize = 0x0ABC_D240;
pub const RVA_PAR_REGISTER_STATIC: usize = 0x00C8_84B0;
pub const RVA_PAR_ATTR_BINDING_RW: usize = 0x0686_4BD0;
pub const RVA_PAR_ATTR_BINDING_RW_VTABLE: usize = 0x061B_5A60;
pub const RVA_UI_DATAMODEL_MGR_PTR: usize = 0x09E2_4DA8;
pub const RVA_CREATE_PAR_DATAMODEL_NODE: usize = 0x014E_7310;
pub const RVA_PAR_DATAMODEL_BIND: usize = 0x01B1_8240;
pub const RVA_UI_DATAMODEL_REGISTER_ROOT: usize = 0x01B1_8260;
pub const RVA_UI_DATAMODEL_BUILD_PATH: usize = 0x0038_77D0;
pub const RVA_UI_DATAMODEL_NOTIFY_PROP: usize = 0x0078_7A70;
pub const RVA_DYNAMIC_LIST_GET_PAR_STRUCT: usize = 0x058B_30C0;
pub const RVA_DYNAMIC_LIST_CTOR: usize = 0x05BD_CD10;
pub const RVA_DYNAMIC_LIST_VTABLE: usize = 0x0662_5810;
pub const RVA_PURECALL_STUB: usize = 0x05F4_0510;
pub const RVA_DYNAMIC_LIST_RESIZE: usize = 0x05BA_9AB0;
pub const RVA_DYNAMIC_LIST_SET_ELEMENT: usize = 0x0230_E370;
pub const RVA_DYNAMIC_LIST_GET_SLOT: usize = 0x0230_3950;

pub const RVA_PUT_PIECE: usize = 0x0385_0C10;
pub const RVA_LOCK: usize = 0x0000_4B40;
pub const RVA_UNLOCK: usize = 0x04D9_DAB0;
pub const RVA_NATIVES_LOCK: usize = 0x0AAD_44E0;

pub const RVA_FEED_POST_TYPE1: usize = 0x0225_C6F0;
pub const RVA_FEED_GUARD: usize = 0x074F_6B00;
pub const RVA_FEED_OBJ_PTR: usize = 0x078A_EF28;

// --- Globals ---
pub const RVA_PLAYER_PED: usize = 0x0AB5_6E38;
pub const RVA_PED_POOL: usize = 0x0ABB_6918;
pub const RVA_COMP_MUL: usize = 0x0ABB_EECC;
pub const RVA_COMP_TABLE: usize = 0x0ABB_EED8;
pub const RVA_COMP_POOL: usize = 0x0ABB_EEE8;

const RVA_MAP_COUNT: usize = 0x076D_5CD4;
const RVA_MAP_BUCKETS: usize = 0x076D_5CD8;
const RVA_IN_USE: usize = 0x076D_5CC0;
const RVA_RECORDS: usize = 0x076D_5C98;
const RVA_STRIDE: usize = 0x076D_5CA0;
const BUCKET_STRIDE: usize = 0x58;
const NO_MODEL: u32 = 0x003F_FFFF;
const RECORD_WARDROBE_OFF: usize = 0x21C;

// --- Verified character model keys & body piece IDs ---
pub const MANDY_MODEL_KEY: u64 = 0x9546_0BFD_B390_7738;
pub const VICKI_MODEL_KEY: u64 = 0x6307_3D1E_E4A0_783A;
pub const LUCIA_MODEL_KEY: u64 = 0x6B13_B6B4_3F95_9856;
pub const JASON_MODEL_KEY: u64 = 0xFBF1_DAE4_1545_B75D;
pub const MANDY_TONE_MODEL_KEY: u64 = 0x60C2_ED33_168C_A0AB;
pub const VICKI_GENITALS_MODEL_KEY: u64 = 0x701B_45EC_E9EE_F895;

pub const MANDY_BODYUPPERS: u32 = 0x806B_7D17;
pub const MANDY_BODYLOWERS: u32 = 0x2D33_8191;
pub const MANDY_NIPPLES: u32 = 0x768F_20FB;

pub const VICKI_BODYUPPERS: u32 = 0x0E90_6361;
pub const VICKI_BODYLOWERS: u32 = 0x322B_75C7;
pub const VICKI_NIPPLES: u32 = 0xC4F3_ABEA;
pub const VICKI_AREOLAS: u32 = 0xB6EB_5CA8;

pub const LUCIA_BODYUPPERS: &[u32] = &[0x492E_EE75, 0x5CA5_6403, 0x6675_A3A8];
pub const LUCIA_BODYLOWERS: &[u32] = &[0x07D2_7AF3, 0xC692_BC3F, 0x06BE_D6F8, 0xDC18_0DCE];
pub const JASON_BODYUPPERS: &[u32] = &[0x3799_C88D, 0xB9BA_B173, 0x2DFA_D671];
pub const JASON_BODYLOWERS: &[u32] = &[0xA653_999B, 0x2578_9079, 0x6D06_9BF3, 0xE13A_2B84];

pub const ENT_MODEL_INFO_OFF: usize = 0x20;
pub const ENT_KIND_OFF: usize = 0x30;
pub const ENT_FLAGS_OFF: usize = 0x34;
pub const ENT_RIGHT_OFF: usize = 0x40;
pub const ENT_FWD_OFF: usize = 0x50;
pub const ENT_UP_OFF: usize = 0x60;
pub const ENT_POS_OFF: usize = 0x70;
pub const ENT_HANDLE_OFF: usize = 0x9C;

pub const MI_KEY64_OFF: usize = 0x60;
pub const MI_SPECIES_OFF: usize = 0x264;
pub const MI_GENDER_FLAGS_OFF: usize = 0x294;
const SPECIES_HUMAN_HASH: u32 = 0xF6A7_0676;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CharacterSlot {
    Mandy,
    Vicki,
    Lucia,
    Jason,
}

impl CharacterSlot {
    pub const ALL: [CharacterSlot; 4] = [
        CharacterSlot::Mandy,
        CharacterSlot::Vicki,
        CharacterSlot::Lucia,
        CharacterSlot::Jason,
    ];

    #[inline]
    pub const fn is_male(self) -> bool {
        matches!(self, CharacterSlot::Jason)
    }

    #[inline]
    pub const fn lead_slot(self) -> usize {
        if self.is_male() { 0 } else { 1 }
    }

    #[inline]
    pub const fn display_name(self) -> &'static str {
        match self {
            CharacterSlot::Mandy => "Mandy",
            CharacterSlot::Vicki => "Vicki",
            CharacterSlot::Lucia => "Lucia",
            CharacterSlot::Jason => "Jason",
        }
    }

    #[inline]
    pub const fn key(self) -> &'static str {
        match self {
            CharacterSlot::Mandy => "mandy",
            CharacterSlot::Vicki => "vicki",
            CharacterSlot::Lucia => "lucia",
            CharacterSlot::Jason => "jason",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PedGender {
    Female,
    Male,
    NonHumanoid,
}

impl PedGender {
    #[inline]
    pub const fn is_female(self) -> bool {
        matches!(self, Self::Female)
    }
    #[inline]
    pub const fn is_male(self) -> bool {
        matches!(self, Self::Male)
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

#[inline]
pub fn sqrtf(x: f32) -> f32 {
    if x <= 0.0 || !x.is_finite() {
        return 0.0;
    }
    let mut y = f32::from_bits((x.to_bits() >> 1) + 0x1FC0_0000);
    for _ in 0..4 {
        y = 0.5 * (y + x / y);
    }
    y
}

impl Vec3 {
    pub const ZERO: Self = Self { x: 0.0, y: 0.0, z: 0.0 };
    #[inline]
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }
    #[inline]
    pub fn add(self, o: Self) -> Self {
        Self::new(self.x + o.x, self.y + o.y, self.z + o.z)
    }
    #[inline]
    pub fn sub(self, o: Self) -> Self {
        Self::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }
    #[inline]
    pub fn scale(self, s: f32) -> Self {
        Self::new(self.x * s, self.y * s, self.z * s)
    }
    #[inline]
    pub fn dot(self, o: Self) -> f32 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }
    #[inline]
    pub fn len(self) -> f32 {
        sqrtf(self.dot(self))
    }
    #[inline]
    pub fn normalize(self) -> Self {
        let l = self.len();
        if l > 1e-6 { self.scale(1.0 / l) } else { Self::new(0.0, 1.0, 0.0) }
    }
    #[inline]
    pub fn dist(self, o: Self) -> f32 {
        self.sub(o).len()
    }
}

const SECTOR_SIZE: f32 = 32.0;

#[inline]
pub fn pack_world_pos(p: Vec3) -> [u32; 4] {
    let sx = ((p.x / SECTOR_SIZE) as i32).clamp(i16::MIN as i32, i16::MAX as i32) as i16;
    let sy = ((p.y / SECTOR_SIZE) as i32).clamp(i16::MIN as i32, i16::MAX as i32) as i16;
    let lx = p.x - (sx as f32) * SECTOR_SIZE;
    let ly = p.y - (sy as f32) * SECTOR_SIZE;
    let packed = (sx as u16 as u32) | ((sy as u16 as u32) << 16);
    [lx.to_bits(), ly.to_bits(), p.z.to_bits(), packed]
}

#[inline]
pub fn unpack_world_pos(raw: [u32; 4]) -> Vec3 {
    let lx = f32::from_bits(raw[0]);
    let ly = f32::from_bits(raw[1]);
    let z = f32::from_bits(raw[2]);
    let sx = (raw[3] & 0xFFFF) as i16 as f32;
    let sy = (raw[3] >> 16) as i16 as f32;
    Vec3::new(lx + sx * SECTOR_SIZE, ly + sy * SECTOR_SIZE, z)
}

static GAME_BASE: AtomicUsize = AtomicUsize::new(0);
static TITLE_TLS_INDEX: core::sync::atomic::AtomicU32 =
    core::sync::atomic::AtomicU32::new(u32::MAX);
static ORIG_SCR_UPDATE_ALL: AtomicUsize = AtomicUsize::new(0);
static SCR_HOOK_INSTALLED: AtomicBool = AtomicBool::new(false);
static SCR_TICK_CB: AtomicUsize = AtomicUsize::new(0);

/// Resolves GTA VI's native `_tls_index` directly from the mapped PE32+ `IMAGE_DIRECTORY_ENTRY_TLS`
/// (`DataDirectory[9] -> IMAGE_TLS_DIRECTORY64.AddressOfIndex`).
pub fn resolve_title_tls_index(base_addr: usize) -> Option<u32> {
    if !is_valid_ptr(base_addr) {
        return None;
    }
    unsafe {
        if rd::<u16>(base_addr)? != 0x5A4D {
            return None;
        }
        let e_lfanew = rd::<u32>(base_addr + 0x3C)? as usize;
        let nt = base_addr.checked_add(e_lfanew)?;
        if rd::<u32>(nt)? != 0x0000_4550 || rd::<u16>(nt + 0x18)? != 0x020B {
            return None;
        }
        let num_dirs = rd::<u32>(nt + 0x84)?;
        if num_dirs <= 9 {
            return None;
        }
        let tls_rva = rd::<u32>(nt + 0x88 + 9 * 8)? as usize;
        if tls_rva == 0 {
            return None;
        }
        let addr_of_index = rd::<usize>(base_addr.checked_add(tls_rva)?.checked_add(0x10)?)?;
        if !is_valid_ptr(addr_of_index) {
            return None;
        }
        let idx = rd::<u32>(addr_of_index)?;
        TITLE_TLS_INDEX.store(idx, Ordering::Release);
        Some(idx)
    }
}

/// Reads GTA VI's live GC/Script context pointer (`gs:[0x58][tls_index] + 0x1470`, verbatim `VICBBE`).
pub fn current_script_ctx() -> usize {
    #[cfg(all(not(test), target_os = "windows", target_arch = "x86_64"))]
    {
        let mut idx = TITLE_TLS_INDEX.load(Ordering::Acquire);
        if idx == u32::MAX {
            let b = base();
            if b != 0 {
                if let Some(found) = resolve_title_tls_index(b) {
                    idx = found;
                } else {
                    idx = 0;
                    TITLE_TLS_INDEX.store(0, Ordering::Release);
                }
            } else {
                return 0;
            }
        }
        let tls_arr: usize;
        unsafe {
            core::arch::asm!(
                "mov {}, qword ptr gs:[0x58]",
                out(reg) tls_arr,
                options(nostack, readonly, preserves_flags)
            );
        }
        if !is_valid_ptr(tls_arr) {
            return 0;
        }
        let tb = unsafe { rd::<usize>(tls_arr + (idx as usize) * 8) }.unwrap_or(0);
        if !is_valid_ptr(tb) {
            0
        } else {
            unsafe { rd::<usize>(tb + 0x1470) }.unwrap_or(0)
        }
    }
    #[cfg(not(all(not(test), target_os = "windows", target_arch = "x86_64")))]
    {
        0
    }
}

#[inline]
pub fn set_base(b: usize) {
    if b != 0 {
        GAME_BASE.store(b, Ordering::Release);
        let _ = resolve_title_tls_index(b);
    }
}

#[inline]
pub fn base() -> usize {
    let b = GAME_BASE.load(Ordering::Acquire);
    if b != 0 {
        return b;
    }
    #[cfg(all(not(test), target_os = "windows", target_arch = "x86_64"))]
    {
        let gb = viper::hooks::game_base();
        if gb != 0 {
            GAME_BASE.store(gb, Ordering::Release);
        }
        gb
    }
    #[cfg(not(all(not(test), target_os = "windows", target_arch = "x86_64")))]
    {
        0
    }
}

#[inline]
pub fn is_valid_ptr(addr: usize) -> bool {
    addr >= 0x1_0000 && addr < 0x0000_7FFF_FFFF_0000
}

/// Fault-safe read of arbitrary game memory using PEB-resolved `ReadProcessMemory`
/// (zero Windows import table entries, identical semantics to `VICBBE` / `bbc-mods`).
pub fn read_bytes_safe(addr: usize, out: &mut [u8]) -> bool {
    if !is_valid_ptr(addr) || out.is_empty() {
        return false;
    }
    #[cfg(all(not(test), target_os = "windows", target_arch = "x86_64"))]
    {
        static RPM_INIT: AtomicBool = AtomicBool::new(false);
        static FN_RPM: AtomicUsize = AtomicUsize::new(0);
        if !RPM_INIT.swap(true, Ordering::AcqRel) {
            unsafe {
                let p = viper_rt::win32::resolve_proc("kernel32.dll", "ReadProcessMemory")
                    .or_else(|| viper_rt::win32::resolve_proc("kernelbase.dll", "ReadProcessMemory"));
                if let Some(f) = p {
                    FN_RPM.store(f as usize, Ordering::Release);
                }
            }
        }
        let f_addr = FN_RPM.load(Ordering::Acquire);
        if f_addr == 0 {
            return false;
        }
        type ReadProcessMemoryFn = unsafe extern "system" fn(
            usize,
            usize,
            *mut u8,
            usize,
            *mut usize,
        ) -> i32;
        let rpm: ReadProcessMemoryFn = unsafe { core::mem::transmute(f_addr) };
        let mut n_read: usize = 0;
        // `GetCurrentProcess()` pseudo-handle is always `-1isize as usize` on Windows x64.
        let ok = unsafe { rpm((-1isize) as usize, addr, out.as_mut_ptr(), out.len(), &mut n_read) };
        ok != 0 && n_read == out.len()
    }
    #[cfg(not(all(not(test), target_os = "windows", target_arch = "x86_64")))]
    {
        let _ = (addr, out);
        false
    }
}

/// Fault-safe typed read of `T: Copy` from game memory.
#[inline]
pub fn read_safe<T: Copy>(addr: usize) -> Option<T> {
    if !is_valid_ptr(addr) {
        return None;
    }
    let mut val = core::mem::MaybeUninit::<T>::uninit();
    let dst = unsafe {
        core::slice::from_raw_parts_mut(val.as_mut_ptr() as *mut u8, core::mem::size_of::<T>())
    };
    if read_bytes_safe(addr, dst) {
        Some(unsafe { val.assume_init() })
    } else {
        None
    }
}

#[inline]
pub unsafe fn rd<T: Copy>(addr: usize) -> Option<T> {
    read_safe::<T>(addr)
}

#[inline]
pub unsafe fn wr<T: Copy>(addr: usize, val: T) {
    if is_valid_ptr(addr) {
        unsafe { (addr as *mut T).write_unaligned(val) };
    }
}

#[inline]
pub fn now_ms() -> u64 {
    viper_rt::sys::now_ms()
}

pub type ScrTickFn = fn(u64);

pub fn set_script_tick_callback(cb: ScrTickFn) {
    SCR_TICK_CB.store(cb as usize, Ordering::Release);
}

#[cfg(all(not(test), target_os = "windows", target_arch = "x86_64"))]
unsafe extern "system" fn hook_scr_update_all(ins_count: u32) {
    let orig = ORIG_SCR_UPDATE_ALL.load(Ordering::Acquire);
    if orig != 0 {
        let f: unsafe extern "system" fn(u32) = unsafe { core::mem::transmute(orig) };
        unsafe { f(ins_count) };
    }
    let cb = SCR_TICK_CB.load(Ordering::Acquire);
    if cb != 0 {
        let f: ScrTickFn = unsafe { core::mem::transmute(cb) };
        f(now_ms());
    }
}

pub fn install_scr_update_hook(base_addr: usize) -> bool {
    set_base(base_addr);
    if base_addr == 0 || SCR_HOOK_INSTALLED.load(Ordering::Acquire) {
        return SCR_HOOK_INSTALLED.load(Ordering::Acquire);
    }
    #[cfg(all(not(test), target_os = "windows", target_arch = "x86_64"))]
    {
        match unsafe {
            crate::wardrobe_native::detour_or_chain_rva(
                RVA_SCR_UPDATE_ALL as u32,
                ENTRY_SCR_UPDATE_ALL,
                hook_scr_update_all as *const () as usize,
                &ORIG_SCR_UPDATE_ALL,
            )
        } {
            Ok(mode) => {
                SCR_HOOK_INSTALLED.store(true, Ordering::Release);
                viper::log!("upstream_rva: scrThread::UpdateAll hook placed ({mode})");
                return true;
            }
            Err(e) => {
                viper::log!("upstream_rva: scrThread::UpdateAll hook failed: {e}");
            }
        }
    }
    false
}

pub fn is_scr_hook_installed() -> bool {
    SCR_HOOK_INSTALLED.load(Ordering::Acquire)
}

pub fn local_player_ped() -> Option<usize> {
    let b = base();
    if b == 0 {
        return None;
    }
    let p = unsafe { rd::<usize>(b + RVA_PLAYER_PED)? };
    is_valid_ptr(p).then_some(p)
}

pub fn entity_world_pos(ent: usize) -> Option<Vec3> {
    let raw = unsafe { rd::<[u32; 4]>(ent + ENT_POS_OFF)? };
    Some(unpack_world_pos(raw))
}

pub fn entity_skeleton(ent: usize) -> Option<usize> {
    let b = base();
    if b == 0 || !is_valid_ptr(ent) {
        return None;
    }
    let f: unsafe extern "system" fn(usize) -> usize =
        unsafe { core::mem::transmute(b + RVA_GET_ENTITY_SKELETON) };
    let skel = unsafe { f(ent) };
    is_valid_ptr(skel).then_some(skel)
}

pub fn bone_index_from_tag(skel: usize, tag: u32) -> Option<i32> {
    let b = base();
    if b == 0 || !is_valid_ptr(skel) {
        return None;
    }
    let f: unsafe extern "system" fn(usize, u32, *mut i32) -> u8 =
        unsafe { core::mem::transmute(b + RVA_GET_BONE_IDX_FROM_TAG) };
    let mut idx = -1i32;
    let ok = unsafe { f(skel, tag, &mut idx) };
    (ok != 0 && idx >= 0).then_some(idx)
}

pub fn entity_bone_world_pos(ent: usize, tag: u32) -> Option<Vec3> {
    let b = base();
    if b == 0 || !is_valid_ptr(ent) {
        return None;
    }
    #[repr(align(16))]
    struct Aligned4([f32; 4]);
    let mut out = Aligned4([0.0; 4]);
    let f: unsafe extern "system" fn(usize, u32, *mut [f32; 4]) -> u8 =
        unsafe { core::mem::transmute(b + RVA_GET_ENTITY_BONE_POS) };
    let ok = unsafe { f(ent, tag, &mut out.0) };
    (ok != 0 && out.0[0].is_finite() && out.0[1].is_finite() && out.0[2].is_finite())
        .then_some(Vec3::new(out.0[0], out.0[1], out.0[2]))
}

pub fn ped_model_key64(ped: usize) -> Option<u64> {
    let mi = unsafe { rd::<usize>(ped + ENT_MODEL_INFO_OFF)? };
    if !is_valid_ptr(mi) {
        return None;
    }
    unsafe { rd::<u64>(mi + MI_KEY64_OFF) }.filter(|&k| k != 0)
}

pub fn ped_gender(ped: usize) -> PedGender {
    let Some(mi) = (unsafe { rd::<usize>(ped + ENT_MODEL_INFO_OFF) }).filter(|&p| is_valid_ptr(p))
    else {
        return PedGender::NonHumanoid;
    };
    let species = unsafe { rd::<u32>(mi + MI_SPECIES_OFF) }.unwrap_or(1);
    if species != 0 && species != SPECIES_HUMAN_HASH {
        return PedGender::NonHumanoid;
    }
    let flags = unsafe { rd::<u8>(mi + MI_GENDER_FLAGS_OFF) }.unwrap_or(0);
    if (flags & 0x04) != 0 {
        PedGender::Male
    } else {
        PedGender::Female
    }
}

#[inline]
pub const fn gender_from_mi_flags(flags: u8) -> PedGender {
    if (flags & 0x04) != 0 {
        PedGender::Male
    } else {
        PedGender::Female
    }
}

#[inline]
pub fn entity_is_visible(ent: usize) -> bool {
    is_valid_ptr(ent) && (unsafe { rd::<u32>(ent + ENT_FLAGS_OFF) }.unwrap_or(0) & 1) != 0
}

pub fn is_ped_dead_or_dying(ped: usize) -> bool {
    let b = base();
    if b == 0 || !is_valid_ptr(ped) {
        return true;
    }
    let Some(handle) = (unsafe { rd::<u32>(ped + ENT_HANDLE_OFF) }) else {
        return true;
    };
    let f: unsafe extern "system" fn(u32) -> u8 =
        unsafe { core::mem::transmute(b + RVA_IS_PED_DEAD_OR_DYING) };
    unsafe { f(handle) != 0 }
}

pub fn is_ped_handle_live(ped: usize, expected_handle: u32) -> bool {
    let b = base();
    if b == 0 || !is_valid_ptr(ped) {
        return false;
    }
    unsafe {
        let Some(pool) = rd::<usize>(b + RVA_PED_POOL) else { return false };
        let (Some(items), Some(stride), Some(count), Some(gen_ptr), Some(mask)) = (
            rd::<usize>(pool),
            rd::<u32>(pool + 8),
            rd::<u32>(pool + 0x0C),
            rd::<usize>(pool + 0x28),
            rd::<u32>(pool + 0x30),
        ) else {
            return false;
        };
        if !is_valid_ptr(items) || !is_valid_ptr(gen_ptr) || stride == 0 || ped < items {
            return false;
        }
        let off = ped - items;
        if off % (stride as usize) != 0 {
            return false;
        }
        let idx = off / (stride as usize);
        if idx >= (count as usize) {
            return false;
        }
        let Some(g) = rd::<u32>(gen_ptr + idx * 4) else { return false };
        (mask & !g) == 0
            && rd::<u8>(ped + ENT_KIND_OFF) == Some(3)
            && rd::<u32>(ped + ENT_HANDLE_OFF) == Some(expected_handle)
    }
}

pub fn has_line_of_sight(start: Vec3, end: Vec3) -> bool {
    let b = base();
    if b == 0
        || !start.x.is_finite()
        || !start.y.is_finite()
        || !start.z.is_finite()
        || !end.x.is_finite()
        || !end.y.is_finite()
        || !end.z.is_finite()
    {
        return true;
    }
    #[repr(C, align(16))]
    struct ProbeDesc([u8; 0x520]);
    #[repr(C, align(16))]
    struct ProbeHit([u8; 0x40]);
    #[repr(C, align(16))]
    struct AlignedVec4([f32; 4]);

    let mut desc = ProbeDesc([0u8; 0x520]);
    let mut hit = ProbeHit([0u8; 0x40]);
    let s4 = AlignedVec4([start.x, start.y, start.z, 0.0]);
    let e4 = AlignedVec4([end.x, end.y, end.z, 0.0]);

    let ctor: unsafe extern "system" fn(*mut u8) =
        unsafe { core::mem::transmute(b + RVA_WORLD_PROBE_CTOR) };
    let get_probe: unsafe extern "system" fn(*mut u8) -> *mut u8 =
        unsafe { core::mem::transmute(b + RVA_WORLD_PROBE_GET) };
    let set_se: unsafe extern "system" fn(*mut u8, *const AlignedVec4, *const AlignedVec4) =
        unsafe { core::mem::transmute(b + RVA_WORLD_PROBE_SET_SE) };
    let set_res: unsafe extern "system" fn(*mut u8, *mut u8, u32, u32) =
        unsafe { core::mem::transmute(b + RVA_WORLD_PROBE_SET_RES) };
    let submit: unsafe extern "system" fn(*mut u8, u64, u64, u64) -> i32 =
        unsafe { core::mem::transmute(b + RVA_WORLD_PROBE_SUBMIT) };

    unsafe {
        core::ptr::write_unaligned(hit.0.as_mut_ptr().add(0x20) as *mut u64, 0xFFFF_FFFF_0000_0000u64);
        core::ptr::write_unaligned(hit.0.as_mut_ptr().add(0x28) as *mut u16, 0xFFFFu16);
        ctor(desc.0.as_mut_ptr());
        let probe = get_probe(desc.0.as_mut_ptr());
        set_se(probe, &s4, &e4);
        set_res(probe, hit.0.as_mut_ptr(), 1, 0);
        let hits = submit(desc.0.as_mut_ptr(), WORLD_PROBE_FLAGS_MAP, WORLD_PROBE_TYPE_FLAGS, 0);
        hits == 0
    }
}

pub fn is_uiapp_active(app_hash: u32) -> bool {
    let b = base();
    if b == 0 {
        return false;
    }
    let Some(mgr) = (unsafe { rd::<usize>(b + RVA_UIAPP_MGR_PTR) }).filter(|&p| is_valid_ptr(p))
    else {
        return false;
    };
    let entries = unsafe { rd::<usize>(mgr + 0x20) }.unwrap_or(0);
    let count = unsafe { rd::<u16>(mgr + 0x28) }.unwrap_or(0);
    if !is_valid_ptr(entries) || count == 0 {
        return false;
    }
    let f: unsafe extern "system" fn(usize, u16, u32) -> u8 =
        unsafe { core::mem::transmute(b + RVA_UIAPP_IS_ACTIVE) };
    unsafe { f(entries, count, app_hash) != 0 }
}

pub fn find_uiapp_ptr(app_hash: u32) -> Option<usize> {
    let b = base();
    if b == 0 {
        return None;
    }
    let mgr = unsafe { rd::<usize>(b + RVA_UIAPP_MGR_PTR)? };
    if !is_valid_ptr(mgr) {
        return None;
    }
    let entries = unsafe { rd::<usize>(mgr + 0x20)? };
    let count = unsafe { rd::<u16>(mgr + 0x28)? } as usize;
    if !is_valid_ptr(entries) || count == 0 || count > 256 {
        return None;
    }
    for i in 0..count {
        let h = unsafe { rd::<u32>(entries + i * 16)? };
        if h == app_hash {
            let ptr = unsafe { rd::<usize>(entries + i * 16 + 8)? };
            return is_valid_ptr(ptr).then_some(ptr);
        }
    }
    None
}

pub fn launch_uiapp(app_hash: u32, entry_hash: u32) -> u32 {
    let b = base();
    if b == 0 {
        return 3;
    }
    let f: unsafe extern "system" fn(u32, u32) -> u32 =
        unsafe { core::mem::transmute(b + RVA_LAUNCH_UIAPP_BY_HASH_WITH_ENTRY) };
    unsafe { f(app_hash, entry_hash) }
}

pub fn request_uiapp_transition(app_hash: u32, trans_hash: u32) -> bool {
    let b = base();
    if b == 0 {
        return false;
    }
    let f: unsafe extern "system" fn(u32, u32) -> u8 =
        unsafe { core::mem::transmute(b + RVA_REQUEST_UIAPP_TRANSITION) };
    unsafe { f(app_hash, trans_hash) != 0 }
}

pub fn uiapp_state(app_hash: u32) -> Option<u8> {
    let app = find_uiapp_ptr(app_hash)?;
    unsafe { rd::<u8>(app + 0x3A) }
}

pub fn close_all_uiapps_except(exempt_hash: u32, immediate: bool, force: bool) -> bool {
    let b = base();
    if b == 0 {
        return false;
    }
    let Some(mgr) = (unsafe { rd::<usize>(b + RVA_UIAPP_MGR_PTR) }).filter(|&p| is_valid_ptr(p))
    else {
        return false;
    };
    let f: unsafe extern "system" fn(usize, u32, u8, u8) =
        unsafe { core::mem::transmute(b + RVA_UIAPP_CLOSE_BY_HASH) };
    unsafe { f(mgr, exempt_hash, u8::from(immediate), u8::from(force)) };
    true
}

pub fn close_uiapp(app_hash: u32) -> bool {
    const TRANS_BACK: u32 = 0x3741_8674;
    if request_uiapp_transition(app_hash, TRANS_BACK) {
        return true;
    }
    close_all_uiapps_except(0, true, true)
}

pub fn play_sound_frontend(sound_hash: u32, soundset: &'static core::ffi::CStr) {
    let b = base();
    if b == 0 {
        return;
    }
    let f: unsafe extern "system" fn(u32, *const c_char, u32) =
        unsafe { core::mem::transmute(b + RVA_PLAY_SOUND_FRONTEND) };
    unsafe { f(sound_hash, soundset.as_ptr(), 0) };
}

pub fn lookup_model(key: u64) -> Option<(u32, usize)> {
    let b = base();
    if b == 0 || key == 0 {
        return None;
    }
    unsafe {
        let buckets = u64::from(rd::<u32>(b + RVA_MAP_COUNT)?);
        if buckets == 0 {
            return None;
        }
        let bucket = b + RVA_MAP_BUCKETS + (key % buckets) as usize * BUCKET_STRIDE;
        let entries = (rd::<u32>(bucket + 4)? as usize).min(1 << 20);
        let keys = rd::<usize>(bucket + 8)?;
        let numbers = rd::<usize>(bucket + 0x18)?;
        let idx = (0..entries).find(|&i| rd::<u64>(keys + i * 8) == Some(key))?;
        let number = rd::<u32>(numbers + idx * 4)? & NO_MODEL;
        if number == NO_MODEL {
            return None;
        }
        let in_use = rd::<usize>(b + RVA_IN_USE)?;
        if (rd::<u8>(in_use + (number >> 3) as usize)? >> (number & 7)) & 1 == 0 {
            return None;
        }
        let records = rd::<usize>(b + RVA_RECORDS)?;
        let stride = rd::<u32>(b + RVA_STRIDE)? as usize;
        let record = rd::<usize>(records + number as usize * stride)?;
        is_valid_ptr(record).then_some((number, record))
    }
}

pub fn lookup_model_record(key: u64) -> Option<usize> {
    lookup_model(key).map(|(_, rec)| rec)
}

pub fn ped_model_number(ped: usize) -> Option<u32> {
    let b = base();
    if b == 0 || !is_valid_ptr(ped) {
        return None;
    }
    let want_rec = unsafe { rd::<usize>(ped + ENT_MODEL_INFO_OFF)? };
    if !is_valid_ptr(want_rec) {
        return None;
    }
    for key in [LUCIA_MODEL_KEY, MANDY_MODEL_KEY, VICKI_MODEL_KEY, JASON_MODEL_KEY] {
        if let Some((num, rec)) = lookup_model(key) {
            if rec == want_rec {
                return Some(num);
            }
        }
    }
    unsafe {
        let records = rd::<usize>(b + RVA_RECORDS)?;
        let stride = rd::<u32>(b + RVA_STRIDE)? as usize;
        let in_use = rd::<usize>(b + RVA_IN_USE)?;
        if stride == 0 || !is_valid_ptr(records) || !is_valid_ptr(in_use) {
            return None;
        }
        for num in 0..32_768u32 {
            if (rd::<u8>(in_use + (num >> 3) as usize)? >> (num & 7)) & 1 == 0 {
                continue;
            }
            if rd::<usize>(records + (num as usize) * stride) == Some(want_rec) {
                return Some(num);
            }
        }
    }
    None
}

pub fn preload_female_nude_packs(target_ped: usize, slot: CharacterSlot) {
    let b = base();
    if b == 0 || matches!(slot, CharacterSlot::Jason) {
        return;
    }
    unsafe {
        if core::slice::from_raw_parts((b + RVA_DEFAULT_LOOK) as *const u8, ENTRY_DEFAULT_LOOK.len())
            != ENTRY_DEFAULT_LOOK
            || core::slice::from_raw_parts((b + RVA_LOAD_LOOK) as *const u8, ENTRY_LOAD_LOOK.len())
                != ENTRY_LOAD_LOOK
        {
            return;
        }
    }
    let Some(target_num) = ped_model_number(target_ped)
        .or_else(|| lookup_model(LUCIA_MODEL_KEY).map(|(n, _)| n))
    else {
        return;
    };

    unsafe {
        let default_look: extern "system" fn(*mut u8, u32, u32) =
            core::mem::transmute(b + RVA_DEFAULT_LOOK);
        let load_look: extern "system" fn(*mut u8, u32, *const u8, u8) =
            core::mem::transmute(b + RVA_LOAD_LOOK);

        let stream_pack = |key: u64, max_looks: usize, also_onto_src: bool| {
            let Some((pack_num, pack_rec)) = lookup_model(key) else { return };
            let filed = rd::<u32>(pack_rec + RECORD_WARDROBE_OFF).unwrap_or(0);
            let mut count = 0usize;
            let mut first = 0u32;
            while count < max_looks {
                let mut l = [0u8; 16];
                default_look(l.as_mut_ptr(), pack_num, count as u32);
                let id = u32::from_le_bytes([l[0], l[1], l[2], l[3]]);
                let under = u32::from_le_bytes([l[4], l[5], l[6], l[7]]);
                if (filed != 0 && under != filed) || (count > 0 && id == first) {
                    break;
                }
                if count == 0 {
                    first = id;
                }
                let kept: &'static mut [u8; 16] = Box::leak(Box::new(l));
                let out_t: &'static mut [u8; 0x40] = Box::leak(Box::new([0u8; 0x40]));
                load_look(out_t.as_mut_ptr(), target_num, kept.as_ptr(), 1);
                if also_onto_src && pack_num != target_num {
                    let out_p: &'static mut [u8; 0x40] = Box::leak(Box::new([0u8; 0x40]));
                    load_look(out_p.as_mut_ptr(), pack_num, kept.as_ptr(), 1);
                }
                count += 1;
            }
        };

        if let Some((lucia_num, _)) = lookup_model(LUCIA_MODEL_KEY) {
            for idx in 0..4u32 {
                let mut look = [0u8; 16];
                default_look(look.as_mut_ptr(), lucia_num, idx);
                let kept: &'static mut [u8; 16] = Box::leak(Box::new(look));
                let out_l: &'static mut [u8; 0x40] = Box::leak(Box::new([0u8; 0x40]));
                load_look(out_l.as_mut_ptr(), lucia_num, kept.as_ptr(), 1);
                if target_num != lucia_num {
                    let out_t: &'static mut [u8; 0x40] = Box::leak(Box::new([0u8; 0x40]));
                    load_look(out_t.as_mut_ptr(), target_num, kept.as_ptr(), 1);
                }
            }
        }

        match slot {
            CharacterSlot::Mandy => {
                stream_pack(MANDY_TONE_MODEL_KEY, 64, true);
            }
            CharacterSlot::Vicki => {
                stream_pack(VICKI_MODEL_KEY, 128, true);
                stream_pack(VICKI_GENITALS_MODEL_KEY, 16, true);
            }
            CharacterSlot::Lucia | CharacterSlot::Jason => {}
        }
    }
}

/// Reads all worn variation piece hashes from `CPedVariation` (`+0x160` count, `+0x168` pages).
pub fn worn_item_hashes(ped: usize) -> Vec<u32> {
    let mut out = Vec::new();
    let b = base();
    if b == 0 || !is_valid_ptr(ped) {
        return out;
    }
    unsafe {
        let Some(handle) = rd::<u32>(ped + ENT_HANDLE_OFF) else { return out };
        if (handle & 0x3E_0000) != 0x6_0000 {
            return out;
        }
        let (Some(mul), Some(table), Some(pool)) = (
            rd::<u32>(b + RVA_COMP_MUL),
            rd::<usize>(b + RVA_COMP_TABLE),
            rd::<usize>(b + RVA_COMP_POOL),
        ) else {
            return out;
        };
        let idx = ((handle & 0x1_FFFF).wrapping_mul(mul)).wrapping_add(7) as usize;
        let Some(entry) = rd::<u16>(table + idx * 2).filter(|&e| e != 0xFFFF) else {
            return out;
        };
        let (Some(stride), Some(first)) = (rd::<u64>(pool + 0x78), rd::<u64>(pool + 0x70)) else {
            return out;
        };
        let v = (entry as u64).wrapping_mul(stride).wrapping_add(first) as usize;
        if !is_valid_ptr(v) {
            return out;
        }
        let count = rd::<u32>(v + 0x160).unwrap_or(0).min(400) as usize;
        for i in 0..count {
            let Some(page) = rd::<usize>(v + 0x168 + (i / 3) * 8) else { break };
            let Some(item) = rd::<usize>(page + (i % 3) * 0x28 + 8) else { continue };
            if let Some(piece_id) = rd::<u32>(item) {
                if piece_id != 0 {
                    out.push(piece_id);
                }
            }
        }
    }
    out
}

pub fn ped_worn_contains_any(ped: usize, targets: &[u32]) -> bool {
    let b = base();
    if b == 0 || !is_valid_ptr(ped) {
        return false;
    }
    unsafe {
        let Some(handle) = rd::<u32>(ped + ENT_HANDLE_OFF) else { return false };
        if (handle & 0x3E_0000) != 0x6_0000 {
            return false;
        }
        let (Some(mul), Some(table), Some(pool)) = (
            rd::<u32>(b + RVA_COMP_MUL),
            rd::<usize>(b + RVA_COMP_TABLE),
            rd::<usize>(b + RVA_COMP_POOL),
        ) else {
            return false;
        };
        let idx = ((handle & 0x1_FFFF).wrapping_mul(mul)).wrapping_add(7) as usize;
        let Some(entry) = rd::<u16>(table + idx * 2).filter(|&e| e != 0xFFFF) else {
            return false;
        };
        let (Some(stride), Some(first)) = (rd::<u64>(pool + 0x78), rd::<u64>(pool + 0x70)) else {
            return false;
        };
        let v = (entry as u64).wrapping_mul(stride).wrapping_add(first) as usize;
        if !is_valid_ptr(v) {
            return false;
        }
        let count = rd::<u32>(v + 0x160).unwrap_or(0).min(400) as usize;
        for i in 0..count {
            let Some(page) = rd::<usize>(v + 0x168 + (i / 3) * 8) else { break };
            let Some(item) = rd::<usize>(page + (i % 3) * 0x28 + 8) else { continue };
            if let Some(piece_id) = rd::<u32>(item) {
                if targets.contains(&piece_id) {
                    return true;
                }
            }
        }
        false
    }
}

pub fn identify_ped(ped: usize) -> Option<CharacterSlot> {
    if !is_valid_ptr(ped) {
        return None;
    }
    let model_rec = unsafe { rd::<usize>(ped + ENT_MODEL_INFO_OFF)? };
    if !is_valid_ptr(model_rec) {
        return None;
    }
    if lookup_model_record(JASON_MODEL_KEY) == Some(model_rec) {
        return Some(CharacterSlot::Jason);
    }
    if lookup_model_record(MANDY_MODEL_KEY) == Some(model_rec) {
        return Some(CharacterSlot::Mandy);
    }
    if lookup_model_record(VICKI_MODEL_KEY) == Some(model_rec) {
        return Some(CharacterSlot::Vicki);
    }
    if lookup_model_record(LUCIA_MODEL_KEY) == Some(model_rec) {
        if ped_worn_contains_any(ped, &[MANDY_BODYUPPERS, MANDY_BODYLOWERS, MANDY_NIPPLES]) {
            return Some(CharacterSlot::Mandy);
        }
        if ped_worn_contains_any(
            ped,
            &[VICKI_BODYUPPERS, VICKI_BODYLOWERS, VICKI_NIPPLES, VICKI_AREOLAS],
        ) {
            return Some(CharacterSlot::Vicki);
        }
        return Some(CharacterSlot::Lucia);
    }
    None
}

pub fn local_player_slot() -> Option<CharacterSlot> {
    identify_ped(local_player_ped()?)
}

pub fn local_player_is_male() -> Option<bool> {
    let ped = local_player_ped()?;
    if let Some(slot) = identify_ped(ped) {
        return Some(slot.is_male());
    }
    match ped_gender(ped) {
        PedGender::Male => Some(true),
        PedGender::Female => Some(false),
        PedGender::NonHumanoid => None,
    }
}

pub fn for_each_live_human_ped<F: FnMut(usize, u32, Vec3, u64, PedGender, Option<CharacterSlot>)>(
    mut f: F,
) {
    let b = base();
    if b == 0 {
        return;
    }
    unsafe {
        let Some(pool) = rd::<usize>(b + RVA_PED_POOL) else { return };
        if !is_valid_ptr(pool) {
            return;
        }
        let (Some(items), Some(stride), Some(count), Some(gen_ptr), Some(mask)) = (
            rd::<usize>(pool),
            rd::<u32>(pool + 8),
            rd::<u32>(pool + 0x0C),
            rd::<usize>(pool + 0x28),
            rd::<u32>(pool + 0x30),
        ) else {
            return;
        };
        if !is_valid_ptr(items) || !is_valid_ptr(gen_ptr) || stride == 0 || count > 2048 {
            return;
        }
        for i in 0..(count as usize) {
            let Some(g) = rd::<u32>(gen_ptr + i * 4) else { break };
            if (mask & !g) != 0 {
                continue;
            }
            let ped = items + i * (stride as usize);
            if !is_valid_ptr(ped) || rd::<u8>(ped + ENT_KIND_OFF) != Some(3) {
                continue;
            }
            let gender = ped_gender(ped);
            if matches!(gender, PedGender::NonHumanoid) {
                continue;
            }
            let handle = rd::<u32>(ped + ENT_HANDLE_OFF).unwrap_or(0);
            let model_key = ped_model_key64(ped).unwrap_or(0);
            let slot = identify_ped(ped);
            if let Some(pos) = entity_world_pos(ped) {
                f(ped, handle, pos, model_key, gender, slot);
            }
        }
    }
}

pub fn for_each_tracked_ped<F: FnMut(usize, Vec3, CharacterSlot)>(mut f: F) {
    for_each_live_human_ped(|ped, _, pos, _, _, slot| {
        if let Some(s) = slot {
            f(ped, pos, s);
        }
    });
}

pub unsafe fn post_feed_toast(title: &str, body: &str, duration_secs: f32) -> bool {
    let b = base();
    if b == 0 {
        return false;
    }
    let Some(guard) = (unsafe { rd::<i32>(b + RVA_FEED_GUARD) }) else {
        return false;
    };
    if ((guard.wrapping_add(1)) & !1) == 0 {
        return false;
    }
    let Some(feed_obj) = (unsafe { rd::<usize>(b + RVA_FEED_OBJ_PTR) }) else {
        return false;
    };
    if !is_valid_ptr(feed_obj) {
        return false;
    }
    let mut c_title: Vec<u8> = title.bytes().filter(|&b| b != 0).collect();
    c_title.push(0);
    let mut c_body: Vec<u8> = body.bytes().filter(|&b| b != 0).collect();
    c_body.push(0);

    #[repr(C, align(16))]
    struct FeedMsgType1 {
        raw: [u8; 0x70],
    }
    let mut msg = FeedMsgType1 { raw: [0u8; 0x70] };
    unsafe {
        let p = msg.raw.as_mut_ptr();
        core::ptr::write_unaligned(p.add(0x48) as *mut u32, 1u32);
        core::ptr::write_unaligned(p.add(0x4C) as *mut f32, duration_secs.clamp(1.5, 15.0));
        core::ptr::write_unaligned(p.add(0x60) as *mut *const i8, c_title.as_ptr() as *const i8);
        core::ptr::write_unaligned(p.add(0x68) as *mut *const i8, c_body.as_ptr() as *const i8);

        let post: unsafe extern "system" fn(usize, *const FeedMsgType1) =
            core::mem::transmute(b + RVA_FEED_POST_TYPE1);
        post(feed_obj, &msg);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gender_bit_matches_gta6_cpedmodelinfo() {
        assert_eq!(gender_from_mi_flags(0x00), PedGender::Female);
        assert_eq!(gender_from_mi_flags(0x04), PedGender::Male);
        assert_eq!(gender_from_mi_flags(0x10), PedGender::Female);
        assert_eq!(gender_from_mi_flags(0x14), PedGender::Male);
    }

    #[test]
    fn character_slot_gender_and_lead_mapping() {
        assert!(!CharacterSlot::Lucia.is_male());
        assert!(!CharacterSlot::Mandy.is_male());
        assert!(!CharacterSlot::Vicki.is_male());
        assert!(CharacterSlot::Jason.is_male());
        assert_eq!(CharacterSlot::Jason.lead_slot(), 0);
        assert_eq!(CharacterSlot::Lucia.lead_slot(), 1);
    }
}
