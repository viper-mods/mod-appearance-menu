//! 1:1 `no_std` port of `fxceless/VICBBE` v1.2.0 (`crates/vi-body/src/obody_ui.rs`, GPL-3.0-or-later).
//!
//! 100% Native GTA VI Floating Scrollable OBody Preset Window (`generic_dynamic_list`, `0x2848_F83F`):
//! - Rockstar's own `MV_Generic_Dynamic_List_Host` (`MENU_BLADE` translucent floating side window)
//!   with full Keyboard, Mouse, Xbox & DualSense support (`InputContextType = GENERIC_MENU`).
//! - Pure-C++ `UIDataModel` root (`UiGenericDynamicListDataProvider`, `0xCE99_55A1`) + `rage::fwuiDynamicList`.
//! - Highlighting any preset fires `EV_ITEM_FOCUSED` (`0x9847_50E7`) -> live 60 FPS preview on the NPC!
//! - Selecting (`A` / `Enter` / `Click`) commits & closes; `B` / `Esc` / `Right-Click` cancels & reverts.
//! - `aiTaskTree::UpdateTask` (`0x0044_BE70`) gently holds ONLY the targeted NPC still while open.

use alloc::collections::VecDeque;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::UnsafeCell;
use core::ffi::c_char;
use core::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, AtomicUsize, Ordering};

use crate::upstream_rva::SyncMutex as Mutex;

// =================================================================================================
// Verified GTA VI 1.0.2.1 RVAs & Constants
// =================================================================================================

pub(crate) const GENERIC_DYNAMIC_LIST_APP_HASH: u32 = 0x2848_F83F;
pub(crate) const GDL_ALT_CHANNEL_HASH: u32 = 0x6ADD_75A1;
const PAUSE_MENU_APP_HASH: u32 = 0x01C4_6AD2;
const MAP_APP_HASH: u32 = 0x8646_B488;
const CELLPHONE_APP_HASH: u32 = 0xC44A_10D7;
const SHOP_MENU_APP_HASH: u32 = 0x4CE0_2008;

const RVA_AI_TASK_UPDATE: usize = 0x0044_BE70;
const ENTRY_AI_TASK_UPDATE: &[u8] =
    &[0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53];

const RVA_UIAPP_MGR_PTR: usize = 0x0999_ABD8;
const RVA_UIAPP_IS_ACTIVE: usize = 0x0006_E5D0;
const RVA_LAUNCH_UIAPP_BY_HASH_WITH_ENTRY: usize = 0x01DB_5050;
const RVA_REQUEST_UIAPP_TRANSITION: usize = 0x044D_0A50;
const RVA_UIAPP_CLOSE_BY_HASH: usize = 0x0230_8A30;

const RVA_PAR_MANAGER_PTR: usize = 0x0ABC_D240;
const RVA_PAR_REGISTER_STATIC: usize = 0x00C8_84B0;
const RVA_PAR_ATTR_BINDING_RW: usize = 0x0686_4BD0;
const RVA_PAR_ATTR_BINDING_RW_VTABLE: usize = 0x061B_5A60;
const RVA_UI_DATAMODEL_MGR_PTR: usize = 0x09E2_4DA8;
const RVA_CREATE_PAR_DATAMODEL_NODE: usize = 0x014E_7310;
const RVA_PAR_DATAMODEL_BIND: usize = 0x01B1_8240;
const RVA_UI_DATAMODEL_REGISTER_ROOT: usize = 0x01B1_8260;
const RVA_UI_DATAMODEL_BUILD_PATH: usize = 0x0038_77D0;
const RVA_UI_DATAMODEL_NOTIFY_PROP: usize = 0x0078_7A70;
const RVA_DYNAMIC_LIST_GET_PAR_STRUCT: usize = 0x058B_30C0;
const RVA_DYNAMIC_LIST_CTOR: usize = 0x05BD_CD10;
const RVA_DYNAMIC_LIST_VTABLE: usize = 0x0662_5810;
const RVA_PURECALL_STUB: usize = 0x05F4_0510;
const RVA_DYNAMIC_LIST_RESIZE: usize = 0x05BA_9AB0;
const RVA_DYNAMIC_LIST_SET_ELEMENT: usize = 0x0230_E370;
const RVA_DYNAMIC_LIST_GET_SLOT: usize = 0x0230_3950;

const fn cs_joaat(s: &[u8]) -> u32 {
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

pub const MAX_OBODY_ROWS: usize = 96;
const ROOT_MEMBER_COUNT: usize = 1 + MAX_OBODY_ROWS;

const HASH_ROOT_GDL: u32 = cs_joaat(b"UiGenericDynamicListDataProvider");
const HASH_STRUCT_ITEM: u32 = cs_joaat(b"ViObodyListItemData");
const HASH_DYNAMIC_LIST: u32 = cs_joaat(b"_dynamicList");

const HASH_ITEM_UNIQUE_ID: u32 = cs_joaat(b"_uniqueId");
const HASH_ITEM_LABEL_TEXT: u32 = cs_joaat(b"_labelText");
const HASH_ITEM_VALUE_TEXT: u32 = cs_joaat(b"_valueText");
const HASH_ITEM_ENABLED: u32 = cs_joaat(b"_enabled");
const HASH_ITEM_VISIBLE: u32 = cs_joaat(b"_visible");
const HASH_ITEM_SELECTABLE: u32 = cs_joaat(b"_selectable");
const HASH_ITEM_IS_VALUE_VISIBLE: u32 = cs_joaat(b"_isValueVisible");

const fn build_row_field_hashes() -> [u32; MAX_OBODY_ROWS] {
    let mut out = [0u32; MAX_OBODY_ROWS];
    let mut i = 0;
    while i < MAX_OBODY_ROWS {
        let d0 = b'0' + ((i / 10) as u8);
        let d1 = b'0' + ((i % 10) as u8);
        let name = [b'_', b'r', d0, d1];
        out[i] = cs_joaat(&name);
        i += 1;
    }
    out
}

const HASH_ROW_FIELDS: [u32; MAX_OBODY_ROWS] = build_row_field_hashes();

const OBODY_UID_BASE: u32 = 0x4F42_4400;

// Disjoint text label hash range (`0xA99E_5000..=0xA99E_517F`, 384 slots).
const TXT_BASE: u32 = 0xA99E_5000;
const TXT_LBL_A: u32 = TXT_BASE;
const TXT_LBL_B: u32 = TXT_BASE + 96;
const TXT_VAL_A: u32 = TXT_BASE + 192;
const TXT_VAL_B: u32 = TXT_BASE + 288;
const TXT_TOTAL_SLOTS: usize = 384;
const TXT_SLOT_CAP: usize = 96;

const EV_TYPE_ITEM_FOCUSED: u32 = 0x9847_50E7;
const EV_TYPE_ITEM_SELECTED: u32 = 0xB841_988C;
const EV_SCREEN_HOTKEY: u32 = 0x7344_6E9B;
const EV_HOTKEY_ACTION: u32 = 0x3710_4AFD;
const EV_GENERIC_ACTION: u32 = 0x4A86_5EDE;
const EV_ITEM_SELECTED_CS: u32 = 0x03B9_C2EB;
const EV_ACCEPT_CI: u32 = 0x5DAF_DC72;
const EV_ACCEPT_CS: u32 = 0xA67A_ED64;
const EV_SELECT_CI: u32 = 0x4502_1B6F;
const EV_SELECT_CS: u32 = 0x8DCB_DF5D;
const HK_SELECT_LO: u32 = 0xAE6E_6837;
const HK_SELECT_KEPT: u32 = 0x8D53_25BC;
const EV_BACK_CS: u32 = 0x8722_776A;
const EV_BACK_CI: u32 = 0x3741_8674;
const EV_EXIT_CI: u32 = 0x728E_4B44;
const EV_EXIT_CS: u32 = 0xBF6F_79CF;
const TRANS_BACK: u32 = 0x3741_8674;

const PAR_TYPE_BOOL: u8 = 0x00;
const PAR_TYPE_STRING: u8 = 0x0B;
const PAR_TYPE_STRUCT: u8 = 0x0C;
const PAR_STR_SUBTYPE_HASH32: u8 = 0x07;
const PAR_STRUCT_SUBTYPE_EMBEDDED: u8 = 0x00;

// =================================================================================================
// `rage::parStructure` & `rage::fwuiDynamicList` ABI
// =================================================================================================

#[repr(C, packed)]
#[derive(Copy, Clone)]
struct ParMemberSimpleData {
    extra_attributes: u64,
    extra_data: u64,
    offset: u64,
    name_hash: u32,
    par_type: u8,
    par_subtype: u8,
    flags: u16,
    visit_flags: u16,
    extra_flags: u16,
    init_value: f64,
}

impl ParMemberSimpleData {
    const fn new(name_hash: u32, par_type: u8, init_value: f64) -> Self {
        Self {
            extra_attributes: 0,
            extra_data: 0,
            offset: 0,
            name_hash,
            par_type,
            par_subtype: 0,
            flags: 0x0001,
            visit_flags: 0xFFFF,
            extra_flags: 0,
            init_value,
        }
    }
}

#[repr(C, packed)]
#[derive(Copy, Clone)]
struct ParMemberStringData {
    extra_attributes: u64,
    extra_data: u64,
    offset: u64,
    name_hash: u32,
    par_type: u8,
    par_subtype: u8,
    flags: u16,
    visit_flags: u16,
    extra_flags: u16,
    max_len: u32,
}

impl ParMemberStringData {
    const fn new(name_hash: u32, par_subtype: u8, extra_flags: u16) -> Self {
        Self {
            extra_attributes: 0,
            extra_data: 0,
            offset: 0,
            name_hash,
            par_type: PAR_TYPE_STRING,
            par_subtype,
            flags: 0x0001,
            visit_flags: 0xFFFF,
            extra_flags,
            max_len: 0,
        }
    }
}

#[repr(C, packed)]
#[derive(Copy, Clone)]
struct ParMemberStructData {
    extra_attributes: u64,
    extra_data: u64,
    offset: u64,
    name_hash: u32,
    par_type: u8,
    par_subtype: u8,
    flags: u16,
    visit_flags: u16,
    extra_flags: u16,
    structure_ptr: u64,
    _reserved: [u8; 20],
}

impl ParMemberStructData {
    const fn new_embedded(name_hash: u32) -> Self {
        Self {
            extra_attributes: 0,
            extra_data: 0,
            offset: 0,
            name_hash,
            par_type: PAR_TYPE_STRUCT,
            par_subtype: PAR_STRUCT_SUBTYPE_EMBEDDED,
            flags: 0x0001,
            visit_flags: 0xFFFF,
            extra_flags: 0,
            structure_ptr: 0,
            _reserved: [0u8; 20],
        }
    }
}

#[repr(C, packed)]
struct ParStructureStaticData<const N: usize> {
    par_struct: usize,
    blob_ptr: usize,
    struct_name_hash: u32,
    struct_size: u32,
    flags: u16,
    member_offsets: [u32; N],
}

#[repr(C, align(8))]
struct DynamicListStorage {
    raw: [u8; 0x138],
}

#[repr(C, align(8))]
struct UiDataModelPathBuf {
    span_ptr: usize,
    span_len: usize,
    hashes: [u32; 48],
    count: i32,
    _pad: i32,
}

impl UiDataModelPathBuf {
    fn pair(h0: u32, h1: u32) -> Self {
        let mut hashes = [0u32; 48];
        hashes[0] = h0;
        hashes[1] = h1;
        Self {
            span_ptr: 0,
            span_len: 2,
            hashes,
            count: 2,
            _pad: 0,
        }
    }

    #[inline]
    fn fix_span_ptr(&mut self) {
        self.span_ptr = self.hashes.as_ptr() as usize;
    }
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct SharedPtr16 {
    ptr: usize,
    ctrl: usize,
}

struct SyncCell<T>(UnsafeCell<T>);
unsafe impl<T> Sync for SyncCell<T> {}
impl<T> SyncCell<T> {
    const fn new(v: T) -> Self {
        Self(UnsafeCell::new(v))
    }
    #[inline]
    fn get(&self) -> *mut T {
        self.0.get()
    }
}

#[repr(C, align(8))]
#[derive(Copy, Clone)]
struct ObodyListItemData {
    unique_id: u32,
    label_text: u32,
    value_text: u32,
    enabled: u8,
    visible: u8,
    selectable: u8,
    is_value_visible: u8,
}

#[repr(C, align(8))]
struct ObodyRootData {
    dynamic_list: DynamicListStorage,
    items: [ObodyListItemData; MAX_OBODY_ROWS],
}

#[repr(C, packed)]
struct ObodyItemBlob {
    blob_flags: u8,
    member_count: u16,
    rel_offsets: [u16; 7],
    m_unique_id: ParMemberStringData,
    m_label_text: ParMemberStringData,
    m_value_text: ParMemberStringData,
    m_enabled: ParMemberSimpleData,
    m_visible: ParMemberSimpleData,
    m_selectable: ParMemberSimpleData,
    m_is_value_visible: ParMemberSimpleData,
}

impl ObodyItemBlob {
    const fn new() -> Self {
        Self {
            blob_flags: 0,
            member_count: 7,
            rel_offsets: [
                core::mem::offset_of!(Self, m_unique_id) as u16,
                core::mem::offset_of!(Self, m_label_text) as u16,
                core::mem::offset_of!(Self, m_value_text) as u16,
                core::mem::offset_of!(Self, m_enabled) as u16,
                core::mem::offset_of!(Self, m_visible) as u16,
                core::mem::offset_of!(Self, m_selectable) as u16,
                core::mem::offset_of!(Self, m_is_value_visible) as u16,
            ],
            m_unique_id: ParMemberStringData::new(HASH_ITEM_UNIQUE_ID, PAR_STR_SUBTYPE_HASH32, 0),
            m_label_text: ParMemberStringData::new(HASH_ITEM_LABEL_TEXT, PAR_STR_SUBTYPE_HASH32, 0),
            m_value_text: ParMemberStringData::new(HASH_ITEM_VALUE_TEXT, PAR_STR_SUBTYPE_HASH32, 0),
            m_enabled: ParMemberSimpleData::new(HASH_ITEM_ENABLED, PAR_TYPE_BOOL, 1.0),
            m_visible: ParMemberSimpleData::new(HASH_ITEM_VISIBLE, PAR_TYPE_BOOL, 1.0),
            m_selectable: ParMemberSimpleData::new(HASH_ITEM_SELECTABLE, PAR_TYPE_BOOL, 1.0),
            m_is_value_visible: ParMemberSimpleData::new(
                HASH_ITEM_IS_VALUE_VISIBLE,
                PAR_TYPE_BOOL,
                1.0,
            ),
        }
    }
}

#[repr(C, packed)]
struct ObodyRootBlob {
    blob_flags: u8,
    member_count: u16,
    rel_offsets: [u16; ROOT_MEMBER_COUNT],
    m_dynamic_list: ParMemberStructData,
    m_rows: [ParMemberStructData; MAX_OBODY_ROWS],
}

impl ObodyRootBlob {
    const fn new() -> Self {
        let mut rel_offsets = [0u16; ROOT_MEMBER_COUNT];
        let base_list = core::mem::offset_of!(Self, m_dynamic_list);
        let base_rows = core::mem::offset_of!(Self, m_rows);
        let stride = core::mem::size_of::<ParMemberStructData>();
        rel_offsets[0] = base_list as u16;
        let mut i = 0;
        while i < MAX_OBODY_ROWS {
            rel_offsets[1 + i] = (base_rows + i * stride) as u16;
            i += 1;
        }
        let mut m_rows = [ParMemberStructData::new_embedded(0); MAX_OBODY_ROWS];
        let mut j = 0;
        while j < MAX_OBODY_ROWS {
            m_rows[j] = ParMemberStructData::new_embedded(HASH_ROW_FIELDS[j]);
            j += 1;
        }
        Self {
            blob_flags: 0,
            member_count: ROOT_MEMBER_COUNT as u16,
            rel_offsets,
            m_dynamic_list: ParMemberStructData::new_embedded(HASH_DYNAMIC_LIST),
            m_rows,
        }
    }
}

const fn build_root_member_offsets() -> [u32; ROOT_MEMBER_COUNT] {
    let mut offs = [0u32; ROOT_MEMBER_COUNT];
    offs[0] = core::mem::offset_of!(ObodyRootData, dynamic_list) as u32;
    let items_base = core::mem::offset_of!(ObodyRootData, items);
    let stride = core::mem::size_of::<ObodyListItemData>();
    let mut i = 0;
    while i < MAX_OBODY_ROWS {
        offs[1 + i] = (items_base + i * stride) as u32;
        i += 1;
    }
    offs
}

const fn init_items() -> [ObodyListItemData; MAX_OBODY_ROWS] {
    let mut out = [ObodyListItemData {
        unique_id: 0,
        label_text: 0,
        value_text: 0,
        enabled: 1,
        visible: 1,
        selectable: 1,
        is_value_visible: 1,
    }; MAX_OBODY_ROWS];
    let mut i = 0;
    while i < MAX_OBODY_ROWS {
        out[i].unique_id = OBODY_UID_BASE + i as u32;
        out[i].label_text = TXT_LBL_A + i as u32;
        out[i].value_text = TXT_VAL_A + i as u32;
        i += 1;
    }
    out
}

const _: () = {
    assert!(core::mem::size_of::<ParMemberSimpleData>() == 44);
    assert!(core::mem::size_of::<ParMemberStringData>() == 40);
    assert!(core::mem::size_of::<ParMemberStructData>() == 64);
    assert!(core::mem::size_of::<DynamicListStorage>() == 0x138);
    assert!(core::mem::size_of::<ObodyListItemData>() == 16);
    assert!(core::mem::offset_of!(UiDataModelPathBuf, hashes) == 0x10);
    assert!(core::mem::offset_of!(UiDataModelPathBuf, count) == 0xD0);
    assert!(HASH_ROOT_GDL == 0xCE99_55A1);
    assert!(HASH_DYNAMIC_LIST == 0xCD7E_2852);
    assert!(HASH_ITEM_UNIQUE_ID == 0xD9C6_9813);
    assert!(HASH_ITEM_LABEL_TEXT == 0x1B48_D98B);
    assert!(HASH_ITEM_VALUE_TEXT == 0xD0F8_EA4D);
    assert!(HASH_ITEM_ENABLED == 0x9862_7A91);
    assert!(HASH_ITEM_VISIBLE == 0x1610_352B);
    assert!(HASH_ITEM_SELECTABLE == 0x3344_70BC);
    assert!(HASH_ITEM_IS_VALUE_VISIBLE == 0x775E_D285);
};

static ROOT_DATA: SyncCell<ObodyRootData> = SyncCell::new(ObodyRootData {
    dynamic_list: DynamicListStorage { raw: [0u8; 0x138] },
    items: init_items(),
});
static DYNAMIC_LIST_VTABLE_CLONE: SyncCell<[usize; 24]> = SyncCell::new([0usize; 24]);
static ITEM_BLOB: SyncCell<ObodyItemBlob> = SyncCell::new(ObodyItemBlob::new());
static ROOT_BLOB: SyncCell<ObodyRootBlob> = SyncCell::new(ObodyRootBlob::new());
static ITEM_STATIC: SyncCell<ParStructureStaticData<7>> = SyncCell::new(ParStructureStaticData {
    par_struct: 0,
    blob_ptr: 0,
    struct_name_hash: HASH_STRUCT_ITEM,
    struct_size: core::mem::size_of::<ObodyListItemData>() as u32,
    flags: 0x0180,
    member_offsets: [
        core::mem::offset_of!(ObodyListItemData, unique_id) as u32,
        core::mem::offset_of!(ObodyListItemData, label_text) as u32,
        core::mem::offset_of!(ObodyListItemData, value_text) as u32,
        core::mem::offset_of!(ObodyListItemData, enabled) as u32,
        core::mem::offset_of!(ObodyListItemData, visible) as u32,
        core::mem::offset_of!(ObodyListItemData, selectable) as u32,
        core::mem::offset_of!(ObodyListItemData, is_value_visible) as u32,
    ],
});
static ROOT_STATIC: SyncCell<ParStructureStaticData<ROOT_MEMBER_COUNT>> =
    SyncCell::new(ParStructureStaticData {
        par_struct: 0,
        blob_ptr: 0,
        struct_name_hash: HASH_ROOT_GDL,
        struct_size: core::mem::size_of::<ObodyRootData>() as u32,
        flags: 0x0180,
        member_offsets: build_root_member_offsets(),
    });
static OWN_ROOT_SP: SyncCell<SharedPtr16> = SyncCell::new(SharedPtr16 { ptr: 0, ctrl: 0 });

// Static label buffer (`384 * 96` bytes) served lock-free to `hook_text_lookup`.
static LABEL_BUFS: SyncCell<[[u8; TXT_SLOT_CAP]; TXT_TOTAL_SLOTS]> =
    SyncCell::new([[0u8; TXT_SLOT_CAP]; TXT_TOTAL_SLOTS]);

fn set_local_label(hash: u32, text: &str) {
    if hash < TXT_BASE || hash >= TXT_BASE + TXT_TOTAL_SLOTS as u32 {
        return;
    }
    let idx = (hash - TXT_BASE) as usize;
    let mut end = text.len().min(TXT_SLOT_CAP - 1);
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    unsafe {
        let dst = (*LABEL_BUFS.get())[idx].as_mut_ptr();
        core::ptr::copy_nonoverlapping(text.as_ptr(), dst, end);
        dst.add(end).write(0);
    }
}

/// Called from `wardrobe_native::hook_text_lookup`.
#[inline]
pub(crate) fn lookup_text(hash: u32) -> Option<*const c_char> {
    if hash >= TXT_BASE && hash < TXT_BASE + TXT_TOTAL_SLOTS as u32 {
        let idx = (hash - TXT_BASE) as usize;
        return Some(unsafe { (*LABEL_BUFS.get())[idx].as_ptr() as *const c_char });
    }
    None
}

// =================================================================================================
// Public Row Descriptor & Events
// =================================================================================================

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GdlRow {
    pub label: String,
    pub value: String,
    pub enabled: bool,
    pub selectable: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GdlAction {
    Ignore,
    FocusRow(usize),
    SelectRow(Option<usize>),
    Back,
}

static GAME_BASE: AtomicUsize = AtomicUsize::new(0);
static REGISTERED: AtomicBool = AtomicBool::new(false);
static REGISTERING: AtomicBool = AtomicBool::new(false);
static OPEN: AtomicBool = AtomicBool::new(false);
static OPEN_PENDING: AtomicBool = AtomicBool::new(false);
static EXTERNAL_CLOSED: AtomicBool = AtomicBool::new(false);
static PING_PONG: AtomicBool = AtomicBool::new(false);
static HELD_NPC_PED: AtomicUsize = AtomicUsize::new(0);
static ORIG_AI_TASK_UPDATE: AtomicUsize = AtomicUsize::new(0);
static ACTIVE_ROW_COUNT: AtomicU32 = AtomicU32::new(0);
static OPENED_MS: AtomicU64 = AtomicU64::new(0);
static PENDING_CLOSE_CHECK_MS: AtomicU64 = AtomicU64::new(0);

enum ScriptCmd {
    Open {
        rows: Vec<GdlRow>,
        held_ped_ptr: usize,
        now_ms: u64,
    },
    SyncRows {
        rows: Vec<GdlRow>,
        notify_existing: bool,
    },
    Close {
        close_native_app: bool,
        now_ms: u64,
    },
}

static PENDING_SCRIPT_CMDS: Mutex<VecDeque<ScriptCmd>> = Mutex::new(VecDeque::new());
static PENDING_EVENTS: Mutex<VecDeque<GdlAction>> = Mutex::new(VecDeque::new());

#[inline]
fn is_valid_ptr(addr: usize) -> bool {
    addr >= 0x1_0000 && addr < 0x0000_7FFF_FFFF_0000
}

#[inline]
unsafe fn rd<T: Copy>(addr: usize) -> Option<T> {
    if !is_valid_ptr(addr) {
        return None;
    }
    Some(unsafe { (addr as *const T).read_unaligned() })
}

// =================================================================================================
// Hold Targeted NPC Still (`aiTaskTree::UpdateTask` `0x0044_BE70`)
// =================================================================================================

unsafe extern "system" fn hook_ai_task_update(tree: usize, task: usize, dt: f32) -> i32 {
    let held = HELD_NPC_PED.load(Ordering::Acquire);
    if held != 0 && is_valid_ptr(task) {
        if unsafe { rd::<usize>(task + 0x10) } == Some(held) {
            return 0;
        }
    }
    let orig = ORIG_AI_TASK_UPDATE.load(Ordering::Acquire);
    if orig != 0 {
        let f: unsafe extern "system" fn(usize, usize, f32) -> i32 =
            unsafe { core::mem::transmute(orig) };
        return unsafe { f(tree, task, dt) };
    }
    0
}

pub fn install(base: usize) {
    if base == 0 {
        return;
    }
    GAME_BASE.store(base, Ordering::Release);
    #[cfg(all(not(test), target_os = "windows", target_arch = "x86_64"))]
    match unsafe {
        crate::wardrobe_native::detour_or_chain_rva(
            RVA_AI_TASK_UPDATE as u32,
            ENTRY_AI_TASK_UPDATE,
            hook_ai_task_update as *const () as usize,
            &ORIG_AI_TASK_UPDATE,
        )
    } {
        Ok(mode) => viper::log!("obody_gdl: aiTaskTree::UpdateTask hold-still hook placed ({})", mode),
        Err(e) => viper::log!("obody_gdl: aiTaskTree::UpdateTask hook skipped: {}", e),
    }
}

pub fn set_held_ped(ped_ptr: usize) {
    // Safety guard: NEVER freeze the local player ped!
    let safe_ptr = if ped_ptr != 0 && crate::upstream_rva::local_player_ped() == Some(ped_ptr) {
        0
    } else {
        ped_ptr
    };
    HELD_NPC_PED.store(safe_ptr, Ordering::Release);
}

#[inline]
pub fn is_open() -> bool {
    OPEN.load(Ordering::Acquire) || OPEN_PENDING.load(Ordering::Acquire)
}

// =================================================================================================
// Native UIApp Helpers
// =================================================================================================

fn is_uiapp_active(b: usize, app_hash: u32) -> bool {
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

fn find_uiapp_ptr(b: usize, app_hash: u32) -> Option<usize> {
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

fn uiapp_state(b: usize, app_hash: u32) -> Option<u8> {
    let app = find_uiapp_ptr(b, app_hash)?;
    unsafe { rd::<u8>(app + 0x3A) }
}

fn launch_uiapp(b: usize, app_hash: u32, entry_hash: u32) -> u32 {
    if b == 0 {
        return 3;
    }
    let f: unsafe extern "system" fn(u32, u32) -> u32 =
        unsafe { core::mem::transmute(b + RVA_LAUNCH_UIAPP_BY_HASH_WITH_ENTRY) };
    unsafe { f(app_hash, entry_hash) }
}

fn request_uiapp_transition(b: usize, app_hash: u32, trans_hash: u32) -> bool {
    if b == 0 {
        return false;
    }
    let f: unsafe extern "system" fn(u32, u32) -> u8 =
        unsafe { core::mem::transmute(b + RVA_REQUEST_UIAPP_TRANSITION) };
    unsafe { f(app_hash, trans_hash) != 0 }
}

fn close_all_uiapps_except(b: usize, exempt_hash: u32, immediate: bool, force: bool) -> bool {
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

pub fn is_gameplay_input_safe() -> bool {
    let b = GAME_BASE.load(Ordering::Acquire);
    if b == 0 {
        return false;
    }
    !is_uiapp_active(b, PAUSE_MENU_APP_HASH)
        && !is_uiapp_active(b, MAP_APP_HASH)
        && !is_uiapp_active(b, CELLPHONE_APP_HASH)
        && !is_uiapp_active(b, SHOP_MENU_APP_HASH)
}

// =================================================================================================
// Event Classification (Called from `wardrobe_native::hook_ui_push_event`)
// =================================================================================================

#[inline]
fn row_idx_from_uid(uid: u32) -> Option<usize> {
    if uid >= OBODY_UID_BASE && uid < OBODY_UID_BASE + MAX_OBODY_ROWS as u32 {
        Some((uid - OBODY_UID_BASE) as usize)
    } else {
        None
    }
}

#[inline]
fn is_back_or_exit(h: u32) -> bool {
    matches!(h, EV_BACK_CS | EV_BACK_CI | EV_EXIT_CI | EV_EXIT_CS)
}

#[inline]
fn is_select_param(h: u32) -> bool {
    matches!(
        h,
        EV_TYPE_ITEM_SELECTED
            | EV_ITEM_SELECTED_CS
            | EV_ACCEPT_CI
            | EV_ACCEPT_CS
            | EV_SELECT_CI
            | EV_SELECT_CS
            | HK_SELECT_LO
            | HK_SELECT_KEPT
    )
}

pub fn classify_gdl_event(ev: [u32; 6]) -> GdlAction {
    let ev_type = ev[0];
    let p1 = ev[1];
    let p2 = ev[2];

    if ev_type == EV_TYPE_ITEM_FOCUSED {
        if let Some(idx) = row_idx_from_uid(p2).or_else(|| row_idx_from_uid(p1)) {
            return GdlAction::FocusRow(idx);
        }
        return GdlAction::Ignore;
    }

    if is_back_or_exit(p2) || is_back_or_exit(p1) || is_back_or_exit(ev_type) {
        return GdlAction::Back;
    }

    if ev_type == EV_TYPE_ITEM_SELECTED
        || is_select_param(p2)
        || is_select_param(p1)
        || matches!(ev_type, EV_SCREEN_HOTKEY | EV_HOTKEY_ACTION | EV_GENERIC_ACTION)
            && (is_select_param(p2) || is_select_param(p1) || row_idx_from_uid(p2).is_some())
    {
        return GdlAction::SelectRow(row_idx_from_uid(p2).or_else(|| row_idx_from_uid(p1)));
    }

    GdlAction::Ignore
}

pub(crate) fn on_gdl_push_event(ev: [u32; 6]) -> bool {
    if !OPEN.load(Ordering::Acquire) {
        return false;
    }
    let action = classify_gdl_event(ev);
    if action != GdlAction::Ignore {
        let mut q = PENDING_EVENTS.lock();
        if q.len() < 64 {
            q.push_back(action);
        }
        return true;
    }
    false
}

pub fn drain_events() -> Vec<GdlAction> {
    let mut q = PENDING_EVENTS.lock();
    let mut out = Vec::with_capacity(q.len());
    while let Some(ev) = q.pop_front() {
        out.push(ev);
    }
    out
}

// =================================================================================================
// DataModel & `rage::fwuiDynamicList` Registration
// =================================================================================================

fn get_ui_datamodel_mgr(b: usize) -> Option<usize> {
    let mgr = unsafe { rd::<usize>(b + RVA_UI_DATAMODEL_MGR_PTR)? };
    if !is_valid_ptr(mgr) {
        return None;
    }
    if unsafe { rd::<u8>(mgr + 0x82B10) } != Some(1) {
        return None;
    }
    Some(mgr)
}

fn notify_datamodel_property(path: &[u32]) {
    let b = GAME_BASE.load(Ordering::Acquire);
    if b == 0 || path.is_empty() {
        return;
    }
    let Some(ui_mgr) = get_ui_datamodel_mgr(b) else {
        return;
    };
    let build_path: unsafe extern "system" fn(*mut [u32; 2], *const u32, usize) =
        unsafe { core::mem::transmute(b + RVA_UI_DATAMODEL_BUILD_PATH) };
    let notify: unsafe extern "system" fn(usize, *const [u32; 2]) =
        unsafe { core::mem::transmute(b + RVA_UI_DATAMODEL_NOTIFY_PROP) };
    let mut pair = [0u32; 2];
    unsafe {
        build_path(&mut pair, path.as_ptr(), path.len());
        notify(ui_mgr, &pair);
    }
}

unsafe fn register_par_structure<const N: usize>(
    b: usize,
    static_data: *mut ParStructureStaticData<N>,
    blob_ptr: *mut u8,
    rw_attr_ptr: usize,
) -> Option<usize> {
    unsafe {
        let count = core::ptr::read_unaligned(blob_ptr.add(1) as *const u16) as usize;
        debug_assert_eq!(count, N);
        for i in 0..count {
            let rel_off = core::ptr::read_unaligned(blob_ptr.add(3 + i * 2) as *const u16) as usize;
            core::ptr::write_unaligned(blob_ptr.add(rel_off) as *mut u64, rw_attr_ptr as u64);
        }
        core::ptr::write_unaligned(
            core::ptr::addr_of_mut!((*static_data).blob_ptr),
            blob_ptr as usize,
        );
    }
    let register_static: unsafe extern "system" fn(usize, usize) -> usize =
        unsafe { core::mem::transmute(b + RVA_PAR_REGISTER_STATIC) };
    let par_struct = unsafe { register_static(static_data as usize, 0) };
    is_valid_ptr(par_struct).then_some(par_struct)
}

unsafe fn bind_and_register_node(
    b: usize,
    ui_mgr: usize,
    root_hash: u32,
    par_struct: usize,
    cpp_struct: usize,
    own_slot: *mut SharedPtr16,
) -> bool {
    let create_node: unsafe extern "system" fn(*mut SharedPtr16, *const u32) =
        unsafe { core::mem::transmute(b + RVA_CREATE_PAR_DATAMODEL_NODE) };
    let mut sp = SharedPtr16::default();
    let hash_val = root_hash;
    unsafe { create_node(&mut sp, &hash_val) };
    if !is_valid_ptr(sp.ptr) || !is_valid_ptr(sp.ctrl) {
        return false;
    }

    let bind_node: unsafe extern "system" fn(usize, usize, usize, u32) =
        unsafe { core::mem::transmute(b + RVA_PAR_DATAMODEL_BIND) };
    unsafe { bind_node(sp.ptr, cpp_struct, par_struct, 0) };
    unsafe { *own_slot = sp };

    let strong_ref = unsafe { &*((sp.ctrl + 8) as *const AtomicI32) };
    strong_ref.fetch_add(1, Ordering::AcqRel);
    let mut sp_iface = SharedPtr16 {
        ptr: sp.ptr + 8,
        ctrl: sp.ctrl,
    };
    let register_root: unsafe extern "system" fn(usize, *mut SharedPtr16) =
        unsafe { core::mem::transmute(b + RVA_UI_DATAMODEL_REGISTER_ROOT) };
    unsafe { register_root(ui_mgr, &mut sp_iface) };
    true
}

unsafe extern "system" fn obody_dynamic_list_populate_range(this: usize, start_idx: u32, end_idx: u32) {
    let b = GAME_BASE.load(Ordering::Acquire);
    if b == 0 || !is_valid_ptr(this) {
        return;
    }
    let get_slot: unsafe extern "system" fn(usize, u32) -> u32 =
        unsafe { core::mem::transmute(b + RVA_DYNAMIC_LIST_GET_SLOT) };
    let set_elem: unsafe extern "system" fn(usize, u32, u32, *const UiDataModelPathBuf, *const u32) =
        unsafe { core::mem::transmute(b + RVA_DYNAMIC_LIST_SET_ELEMENT) };
    let max_n = ACTIVE_ROW_COUNT.load(Ordering::Acquire).min(MAX_OBODY_ROWS as u32);
    let total = unsafe { rd::<u32>(this + 0x128) }.unwrap_or(max_n).min(max_n);
    if total == 0 {
        return;
    }

    let populate_one = |idx: u32| {
        let i = idx as usize;
        if i >= MAX_OBODY_ROWS {
            return;
        }
        let slot = unsafe { get_slot(this, idx) };
        if slot == u32::MAX {
            return;
        }
        let mut path = UiDataModelPathBuf::pair(HASH_ROOT_GDL, HASH_ROW_FIELDS[i]);
        path.fix_span_ptr();
        let prefab_hash: u32 = 0;
        unsafe { set_elem(this, idx, slot, &path, &prefab_hash) };
    };

    if start_idx < end_idx {
        let clamped_end = end_idx.min(total);
        for idx in start_idx..clamped_end {
            populate_one(idx);
        }
    } else if start_idx != 0 || end_idx != 0 {
        for idx in start_idx..total {
            populate_one(idx);
        }
        for idx in 0..end_idx.min(total) {
            populate_one(idx);
        }
    }
}

unsafe fn resize_and_populate_list(b: usize, count: usize) -> bool {
    let count_u32 = count.min(MAX_OBODY_ROWS) as u32;
    ACTIVE_ROW_COUNT.store(count_u32, Ordering::Release);
    let list_ptr = unsafe { core::ptr::addr_of_mut!((*ROOT_DATA.get()).dynamic_list) as usize };
    let resize_elems: unsafe extern "system" fn(usize, u32) =
        unsafe { core::mem::transmute(b + RVA_DYNAMIC_LIST_RESIZE) };
    unsafe { resize_elems(list_ptr + 0x100, count_u32) };

    let elem_count = unsafe { rd::<u32>(list_ptr + 0x104) }.unwrap_or(0);
    let elem_data = unsafe { rd::<usize>(list_ptr + 0x108) }.unwrap_or(0);
    if elem_count != count_u32 || (count_u32 > 0 && !is_valid_ptr(elem_data)) {
        return false;
    }

    unsafe {
        ((list_ptr + 0x118) as *mut u32).write(0);
        ((list_ptr + 0x11C) as *mut u32).write(count_u32);
        ((list_ptr + 0x120) as *mut u32).write(0);
        ((list_ptr + 0x124) as *mut u32).write(0);
        ((list_ptr + 0x128) as *mut u32).write(count_u32);
        obody_dynamic_list_populate_range(list_ptr, 0, count_u32);
    }
    true
}

unsafe fn register_datamodel_inner(b: usize, ui_mgr: usize, rw_attr_ptr: usize) -> bool {
    unsafe {
        let get_par_struct: unsafe extern "system" fn() -> usize =
            core::mem::transmute(b + RVA_DYNAMIC_LIST_GET_PAR_STRUCT);
        let dyn_list_par = get_par_struct();
        if !is_valid_ptr(dyn_list_par) {
            return false;
        }

        let src_vt = b + RVA_DYNAMIC_LIST_VTABLE;
        let expected_purecall = b + RVA_PURECALL_STUB;
        let actual_slot4 = rd::<usize>(src_vt + 4 * 8).unwrap_or(0);
        if actual_slot4 != expected_purecall {
            return false;
        }
        let clone_vt = DYNAMIC_LIST_VTABLE_CLONE.get();
        for i in 0..24 {
            (*clone_vt)[i] = rd::<usize>(src_vt + i * 8).unwrap_or(0);
        }
        (*clone_vt)[4] = obody_dynamic_list_populate_range as *const () as usize;

        let list_ptr = core::ptr::addr_of_mut!((*ROOT_DATA.get()).dynamic_list) as usize;
        let ctor: unsafe extern "system" fn(usize) -> usize =
            core::mem::transmute(b + RVA_DYNAMIC_LIST_CTOR);
        ctor(list_ptr);
        (list_ptr as *mut usize).write(clone_vt as usize);

        let Some(item_ps) =
            register_par_structure(b, ITEM_STATIC.get(), ITEM_BLOB.get() as *mut u8, rw_attr_ptr)
        else {
            return false;
        };

        let root_blob = ROOT_BLOB.get();
        core::ptr::write_unaligned(
            core::ptr::addr_of_mut!((*root_blob).m_dynamic_list.structure_ptr),
            dyn_list_par as u64,
        );
        for i in 0..MAX_OBODY_ROWS {
            let row_ptr = core::ptr::addr_of_mut!((*root_blob).m_rows)
                .cast::<ParMemberStructData>()
                .add(i);
            core::ptr::write_unaligned(
                core::ptr::addr_of_mut!((*row_ptr).structure_ptr),
                item_ps as u64,
            );
        }

        let Some(root_ps) =
            register_par_structure(b, ROOT_STATIC.get(), root_blob as *mut u8, rw_attr_ptr)
        else {
            return false;
        };

        bind_and_register_node(
            b,
            ui_mgr,
            HASH_ROOT_GDL,
            root_ps,
            ROOT_DATA.get() as usize,
            OWN_ROOT_SP.get(),
        )
    }
}

fn ensure_datamodel_registered() -> bool {
    if REGISTERED.load(Ordering::Acquire) {
        return true;
    }
    let b = GAME_BASE.load(Ordering::Acquire);
    if b == 0 {
        return false;
    }
    let Some(ui_mgr) = get_ui_datamodel_mgr(b) else {
        return false;
    };
    let Some(par_mgr) = (unsafe { rd::<usize>(b + RVA_PAR_MANAGER_PTR) }) else {
        return false;
    };
    if !is_valid_ptr(par_mgr) {
        return false;
    }
    let rw_attr_ptr = b + RVA_PAR_ATTR_BINDING_RW;
    if unsafe { rd::<usize>(rw_attr_ptr) } != Some(b + RVA_PAR_ATTR_BINDING_RW_VTABLE) {
        return false;
    }
    if REGISTERING
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return REGISTERED.load(Ordering::Acquire);
    }

    let ok = unsafe { register_datamodel_inner(b, ui_mgr, rw_attr_ptr) };
    if ok {
        REGISTERED.store(true, Ordering::Release);
        viper::log!("obody_gdl: registered native UiGenericDynamicListDataProvider (96 rows)");
    } else {
        REGISTERING.store(false, Ordering::Release);
    }
    ok
}

// =================================================================================================
// Public Open / Refresh / Close / Watchdog API (Executed Strictly on `rage::scrThread::UpdateAll`!)
// =================================================================================================

/// Internal sync running strictly on `rage::scrThread::UpdateAll` (`0x03DE_C110`).
fn sync_rows_inner(rows: &[GdlRow], notify_existing: bool) {
    let pp = !PING_PONG.load(Ordering::Acquire);
    PING_PONG.store(pp, Ordering::Release);
    let lbl_base = if pp { TXT_LBL_B } else { TXT_LBL_A };
    let val_base = if pp { TXT_VAL_B } else { TXT_VAL_A };

    let n = rows.len().min(MAX_OBODY_ROWS);
    for i in 0..n {
        let lbl_h = lbl_base + i as u32;
        let val_h = val_base + i as u32;
        set_local_label(lbl_h, &rows[i].label);
        set_local_label(val_h, &rows[i].value);
        unsafe {
            let item = &mut (*ROOT_DATA.get()).items[i];
            item.unique_id = OBODY_UID_BASE + i as u32;
            item.label_text = lbl_h;
            item.value_text = val_h;
            item.enabled = u8::from(rows[i].enabled);
            item.visible = 1;
            item.selectable = u8::from(rows[i].selectable);
            item.is_value_visible = u8::from(!rows[i].value.is_empty());
        }
        if notify_existing {
            let row_field = HASH_ROW_FIELDS[i];
            notify_datamodel_property(&[HASH_ROOT_GDL, row_field, HASH_ITEM_LABEL_TEXT]);
            notify_datamodel_property(&[HASH_ROOT_GDL, row_field, HASH_ITEM_VALUE_TEXT]);
        }
    }
}

/// Internal open running strictly on `rage::scrThread::UpdateAll` (`0x03DE_C110`, matching
/// `VICBBE/lib.rs:84` verbatim so RAGE's script-thread TLS allocator & `UIDataModel` bind cleanly!).
fn open_window_on_script_thread(rows: &[GdlRow], held_ped_ptr: usize, now_ms: u64) -> bool {
    let b = GAME_BASE.load(Ordering::Acquire);
    if b == 0 || !is_gameplay_input_safe() {
        OPEN_PENDING.store(false, Ordering::Release);
        EXTERNAL_CLOSED.store(true, Ordering::Release);
        return false;
    }
    if uiapp_state(b, GENERIC_DYNAMIC_LIST_APP_HASH) == Some(2) {
        let _ = close_all_uiapps_except(b, 0, true, true);
    }
    if !ensure_datamodel_registered() {
        viper::log!("obody_gdl: DataModel not ready yet on script thread");
        OPEN_PENDING.store(false, Ordering::Release);
        EXTERNAL_CLOSED.store(true, Ordering::Release);
        return false;
    }
    sync_rows_inner(rows, false);
    let count = rows.len().min(MAX_OBODY_ROWS);
    if !unsafe { resize_and_populate_list(b, count) } {
        viper::log!("obody_gdl: fwuiDynamicList resize_and_populate_list failed (rows={count})");
        OPEN_PENDING.store(false, Ordering::Release);
        EXTERNAL_CLOSED.store(true, Ordering::Release);
        return false;
    }
    notify_datamodel_property(&[HASH_ROOT_GDL, HASH_DYNAMIC_LIST]);

    PENDING_CLOSE_CHECK_MS.store(0, Ordering::Release);
    PENDING_EVENTS.lock().clear();
    set_held_ped(held_ped_ptr);
    OPENED_MS.store(now_ms, Ordering::Release);
    OPEN.store(true, Ordering::Release);
    OPEN_PENDING.store(false, Ordering::Release);

    let rc = launch_uiapp(b, GENERIC_DYNAMIC_LIST_APP_HASH, 0);
    viper::log!(
        "obody_gdl: launched native generic_dynamic_list on scrThread (rc={}, rows={})",
        rc,
        count
    );
    if rc > 1 {
        close_window_on_script_thread(false, now_ms);
        EXTERNAL_CLOSED.store(true, Ordering::Release);
        return false;
    }
    true
}

fn close_window_on_script_thread(close_native_app: bool, now_ms: u64) {
    OPEN.store(false, Ordering::Release);
    OPEN_PENDING.store(false, Ordering::Release);
    HELD_NPC_PED.store(0, Ordering::Release);
    if close_native_app {
        let b = GAME_BASE.load(Ordering::Acquire);
        if b != 0 {
            let trans_ok = request_uiapp_transition(b, GENERIC_DYNAMIC_LIST_APP_HASH, TRANS_BACK);
            if !trans_ok {
                let _ = close_all_uiapps_except(b, 0, true, true);
            } else {
                PENDING_CLOSE_CHECK_MS.store(now_ms.saturating_add(200), Ordering::Release);
            }
        }
    }
}

/// 60 Hz script-thread tick invoked directly from `rage::scrThread::UpdateAll` (`0x03DE_C110`).
/// Executes all queued `generic_dynamic_list` DataModel registration, list population, `launch_uiapp`,
/// `sync_rows`, `close_uiapp`, and watchdog checks strictly on GTA VI's real script thread!
pub fn on_script_tick(now_ms: u64) {
    // 1. Drain any queued open/sync/close commands from VIper's tick thread.
    loop {
        let cmd = {
            let mut q = PENDING_SCRIPT_CMDS.lock();
            q.pop_front()
        };
        let Some(cmd) = cmd else { break };
        match cmd {
            ScriptCmd::Open {
                rows,
                held_ped_ptr,
                now_ms: req_ms,
            } => {
                let _ = open_window_on_script_thread(&rows, held_ped_ptr, now_ms.max(req_ms));
            }
            ScriptCmd::SyncRows {
                rows,
                notify_existing,
            } => {
                if REGISTERED.load(Ordering::Acquire) {
                    sync_rows_inner(&rows, notify_existing);
                }
            }
            ScriptCmd::Close {
                close_native_app,
                now_ms: req_ms,
            } => {
                close_window_on_script_thread(close_native_app, now_ms.max(req_ms));
            }
        }
    }

    // 2. Watchdog & deferred close cleanup strictly on script thread.
    let b = GAME_BASE.load(Ordering::Acquire);
    if b == 0 {
        return;
    }
    if OPEN.load(Ordering::Acquire) {
        let opened = OPENED_MS.load(Ordering::Acquire);
        if now_ms.saturating_sub(opened) >= 650 && !is_uiapp_active(b, GENERIC_DYNAMIC_LIST_APP_HASH)
        {
            OPEN.store(false, Ordering::Release);
            HELD_NPC_PED.store(0, Ordering::Release);
            EXTERNAL_CLOSED.store(true, Ordering::Release);
        }
    } else {
        let due = PENDING_CLOSE_CHECK_MS.load(Ordering::Acquire);
        if due != 0 && now_ms >= due {
            PENDING_CLOSE_CHECK_MS.store(0, Ordering::Release);
            if uiapp_state(b, GENERIC_DYNAMIC_LIST_APP_HASH) == Some(2) {
                let _ = close_all_uiapps_except(b, 0, true, true);
            }
        }
    }
}

/// Queues a live row label/value update to run on `rage::scrThread::UpdateAll`.
pub fn sync_rows(rows: &[GdlRow], notify_existing: bool) {
    let mut q = PENDING_SCRIPT_CMDS.lock();
    if q.len() < 32 {
        q.push_back(ScriptCmd::SyncRows {
            rows: rows.to_vec(),
            notify_existing,
        });
    }
}

/// Queues launching GTA VI's native `generic_dynamic_list` (`0x2848_F83F`) floating side blade on
/// `rage::scrThread::UpdateAll` (`0x03DE_C110`).
pub fn open_window(rows: &[GdlRow], held_ped_ptr: usize, now_ms: u64) -> bool {
    let b = GAME_BASE.load(Ordering::Acquire);
    if b == 0 || !is_gameplay_input_safe() {
        return false;
    }
    EXTERNAL_CLOSED.store(false, Ordering::Release);
    OPEN_PENDING.store(true, Ordering::Release);
    let mut q = PENDING_SCRIPT_CMDS.lock();
    q.clear();
    q.push_back(ScriptCmd::Open {
        rows: rows.to_vec(),
        held_ped_ptr,
        now_ms,
    });
    true
}

/// Queues closing the native `generic_dynamic_list` floating side blade cleanly on `scrThread::UpdateAll`
/// and immediately releases any held NPC.
pub fn close_window(close_native_app: bool, now_ms: u64) {
    OPEN.store(false, Ordering::Release);
    OPEN_PENDING.store(false, Ordering::Release);
    EXTERNAL_CLOSED.store(false, Ordering::Release);
    HELD_NPC_PED.store(0, Ordering::Release);
    let mut q = PENDING_SCRIPT_CMDS.lock();
    q.clear();
    q.push_back(ScriptCmd::Close {
        close_native_app,
        now_ms,
    });
}

/// Returns `true` once if `generic_dynamic_list` closed externally or failed to open on `scrThread`.
pub fn poll_watchdog(_now_ms: u64) -> bool {
    EXTERNAL_CLOSED.swap(false, Ordering::AcqRel)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gdl_event_classifier_handles_focus_select_and_back() {
        assert_eq!(
            classify_gdl_event([EV_TYPE_ITEM_FOCUSED, 0, OBODY_UID_BASE + 3, 0, 0, 0]),
            GdlAction::FocusRow(3)
        );
        // Back emitted inside EV_TYPE_ITEM_SELECTED must classify as Back, NOT Select!
        assert_eq!(
            classify_gdl_event([EV_TYPE_ITEM_SELECTED, 0, EV_BACK_CS, 0, 0, 0]),
            GdlAction::Back
        );
        assert_eq!(
            classify_gdl_event([EV_TYPE_ITEM_SELECTED, 0, OBODY_UID_BASE + 5, 0, 0, 0]),
            GdlAction::SelectRow(Some(5))
        );
    }

    #[test]
    fn gdl_label_lookup_is_disjoint_and_nul_terminated() {
        set_local_label(TXT_LBL_A + 2, "CBBE Curvy");
        let ptr = lookup_text(TXT_LBL_A + 2).expect("valid label slot");
        let s = unsafe { core::ffi::CStr::from_ptr(ptr) }.to_str().unwrap();
        assert_eq!(s, "CBBE Curvy");
        assert!(lookup_text(0x1234_5678).is_none());
    }
}
