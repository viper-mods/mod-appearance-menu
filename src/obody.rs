//! 1:1 VI CBBE v1.2.0 `VI OBody` standalone module:
//! - Camera-stare gaze-cone NPC targeting (`Max Stare Range 6–20 m`) with self-targeting fallback.
//! - Persistent per-NPC-model preset assignments compatible with `mods/body_studio/obody.json`.
//! - Rebindable controller combo (`LB + D-Pad Down` default) and in-game settings.

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// Cosine of the max look half-angle (~22 degrees around screen center for 1st & 3rd-person gaze).
pub const MIN_LOOK_COS: f32 = 0.9272;

pub const STARE_RANGE_CHOICES: &[f32] = &[6.0, 8.0, 10.0, 12.0, 16.0, 20.0];
pub const PAD_HOLD_CHOICES: &[&str] = &["LB", "RB", "BACK", "LS", "RS", "none"];
pub const PAD_PRESS_CHOICES: &[&str] = &[
    "DPAD_DOWN",
    "DPAD_RIGHT",
    "DPAD_LEFT",
    "DPAD_UP",
    "Y",
    "X",
    "B",
    "A",
    "RS",
    "LS",
    "none",
];

/// Persistent OBody configuration (compatible with VICBBE `mods/body_studio/obody.json`).
#[derive(Clone, Debug, PartialEq)]
pub struct ObodyConfig {
    pub hold_npc_still: bool,
    pub max_target_dist_m: f32,
    pub auto_distribute: bool,
    pub pad_hold: String,
    pub pad_press: String,
    /// Persistent per-NPC-model preset slug assignments keyed by 64-bit model hash.
    pub npc_model_assignments: BTreeMap<u64, String>,
}

impl Default for ObodyConfig {
    fn default() -> Self {
        Self {
            hold_npc_still: true,
            max_target_dist_m: 12.0,
            auto_distribute: false,
            pad_hold: String::from("LB"),
            pad_press: String::from("DPAD_DOWN"),
            npc_model_assignments: BTreeMap::new(),
        }
    }
}

impl ObodyConfig {
    pub fn set_preset_for_model(&mut self, model_key: u64, slug: Option<String>) {
        if model_key == 0 {
            return;
        }
        match slug {
            Some(s) if !s.is_empty() => {
                self.npc_model_assignments.insert(model_key, s);
            }
            _ => {
                self.npc_model_assignments.remove(&model_key);
            }
        }
    }

    pub fn preset_for_model(&self, model_key: u64) -> Option<&str> {
        self.npc_model_assignments.get(&model_key).map(|s| s.as_str())
    }
}

/// Parses a controller button name (Xbox or PlayStation alias) into a `viper::pad::BTN_*` bitmask.
pub fn parse_pad_button(name: &str) -> u16 {
    match name.trim().to_ascii_lowercase().as_str() {
        "" | "none" | "off" | "disabled" => 0,
        "lb" | "l1" => viper::pad::BTN_LB,
        "rb" | "r1" => viper::pad::BTN_RB,
        "back" | "view" | "select" | "share" | "create" => viper::pad::BTN_BACK,
        "start" | "menu" | "options" => viper::pad::BTN_START,
        "ls" | "l3" | "left_thumb" => viper::pad::BTN_LEFT_THUMB,
        "rs" | "r3" | "right_thumb" => viper::pad::BTN_RIGHT_THUMB,
        "dpad_up" | "up" => viper::pad::BTN_DPAD_UP,
        "dpad_down" | "down" => viper::pad::BTN_DPAD_DOWN,
        "dpad_left" | "left" => viper::pad::BTN_DPAD_LEFT,
        "dpad_right" | "right" => viper::pad::BTN_DPAD_RIGHT,
        "a" | "cross" => viper::pad::BTN_A,
        "b" | "circle" => viper::pad::BTN_B,
        "x" | "square" => viper::pad::BTN_X,
        "y" | "triangle" => viper::pad::BTN_Y,
        _ => 0,
    }
}

/// Formats a `viper::pad::BTN_*` mask back to a canonical button name.
pub fn pad_button_label(mask: u16) -> &'static str {
    match mask {
        0 => "none",
        viper::pad::BTN_LB => "LB",
        viper::pad::BTN_RB => "RB",
        viper::pad::BTN_BACK => "BACK",
        viper::pad::BTN_START => "START",
        viper::pad::BTN_LEFT_THUMB => "LS",
        viper::pad::BTN_RIGHT_THUMB => "RS",
        viper::pad::BTN_DPAD_UP => "DPAD_UP",
        viper::pad::BTN_DPAD_DOWN => "DPAD_DOWN",
        viper::pad::BTN_DPAD_LEFT => "DPAD_LEFT",
        viper::pad::BTN_DPAD_RIGHT => "DPAD_RIGHT",
        viper::pad::BTN_A => "A",
        viper::pad::BTN_B => "B",
        viper::pad::BTN_X => "X",
        viper::pad::BTN_Y => "Y",
        _ => "none",
    }
}

#[inline]
fn sqrtf_fast(x: f32) -> f32 {
    if x <= 0.0 || !x.is_finite() {
        return 0.0;
    }
    let mut y = f32::from_bits((x.to_bits() >> 1) + 0x1FC0_0000);
    for _ in 0..4 {
        y = 0.5 * (y + x / y);
    }
    y
}

#[inline]
fn sin_cos_fast(mut x: f32) -> (f32, f32) {
    const PI: f32 = core::f32::consts::PI;
    const TWO_PI: f32 = core::f32::consts::TAU;
    x -= ((x + PI) / TWO_PI) as i32 as f32 * TWO_PI;
    while x > PI {
        x -= TWO_PI;
    }
    while x < -PI {
        x += TWO_PI;
    }
    let (sign_s, sign_c, a) = if x > PI * 0.5 {
        (1.0f32, -1.0f32, PI - x)
    } else if x < -PI * 0.5 {
        (-1.0f32, -1.0f32, PI + x)
    } else {
        (1.0f32, 1.0f32, x)
    };
    let a2 = a * a;
    let s = a * (1.0 - a2 * (1.0 / 6.0 - a2 * (1.0 / 120.0 - a2 / 5040.0)));
    let c = 1.0 - a2 * (0.5 - a2 * (1.0 / 24.0 - a2 / 720.0));
    (sign_s * s, sign_c * c)
}

/// Computes unit forward vector from RAGE camera `(pitch_rad, yaw_rad)`.
pub fn camera_forward(pitch: f32, yaw: f32) -> [f32; 3] {
    let (sp, cp) = sin_cos_fast(pitch);
    let (sy, cy) = sin_cos_fast(yaw);
    [-sy * cp, cy * cp, sp]
}

/// Evaluates how tightly the camera ray `(cam_pos, cam_fwd)` points at a vertical ped segment
/// `seg_a..seg_b` (pelvis to head). Returns `Some((score, dist_m))` if inside `max_dist` & cone.
/// Lower score = more centered and closer.
pub fn score_gaze_segment(
    cam_pos: [f32; 3],
    cam_fwd: [f32; 3],
    seg_a: [f32; 3],
    seg_b: [f32; 3],
    max_dist: f32,
) -> Option<(f32, f32)> {
    let mut best_cos = -1.0f32;
    let mut best_dist = f32::MAX;

    for step in 0..=4 {
        let t = (step as f32) * 0.25;
        let px = seg_a[0] + (seg_b[0] - seg_a[0]) * t;
        let py = seg_a[1] + (seg_b[1] - seg_a[1]) * t;
        let pz = seg_a[2] + (seg_b[2] - seg_a[2]) * t;
        let dx = px - cam_pos[0];
        let dy = py - cam_pos[1];
        let dz = pz - cam_pos[2];
        let dist = sqrtf_fast(dx * dx + dy * dy + dz * dz);
        if dist < 0.30 || dist > max_dist {
            continue;
        }
        let cos = (dx * cam_fwd[0] + dy * cam_fwd[1] + dz * cam_fwd[2]) / dist;
        if cos > best_cos {
            best_cos = cos;
            best_dist = dist;
        }
    }

    if best_cos < MIN_LOOK_COS {
        return None;
    }
    // For small angles (cos >= 0.9272), `acos(cos) ≈ sqrt(2 * (1 - cos))` to < 0.5% error.
    let angle_rad = sqrtf_fast((2.0 * (1.0 - best_cos.clamp(-1.0, 1.0))).max(0.0));
    let score = angle_rad * 1.5 + 0.015 * best_dist;
    Some((score, best_dist))
}

/// Resolves a human-readable display name for a targeted ped (including verified Vice City NPCs).
pub fn friendly_ped_name(model_key: u64, is_male: bool, is_player: bool) -> String {
    let known: Option<&'static str> = match model_key {
        0x60C2_ED33_168C_A0AB => Some("Pricilla Pace"),
        0x79E5_A547_7516_F1E9 => Some("MonaLi$a"),
        0xEF81_C48F_4BD4_0ADD => Some("Lexi Campbell"),
        0x8382_622E_1338_4057 => Some("Zaria"),
        0xB6EE_C4DA_6504_E422 => Some("Vanessa"),
        0xC08C_2357_A7BA_2B0B => Some("Jada"),
        0x1115_7F0F_C768_263A => Some("Malena"),
        0x2D01_873C_887F_0976 => Some("Nicole"),
        0xB246_49C8_DECE_C7CE => Some("Serena"),
        0x83B2_F7D6_6155_D398 => Some("Bae-Luxe"),
        0x607D_06DA_3E30_8A2C => Some("Roxy"),
        0x34E7_08A2_3009_DDB6 => Some("Bailey"),
        0x1CFD_DD90_2C5B_AB4F => Some("Blair"),
        0x04B8_082F_7F65_B609 => Some("Mia"),
        0xE51C_07D4_7574_E857 => Some("Ali"),
        0xE964_8A99_E287_0F62 => Some("Andrea"),
        _ => None,
    };
    if let Some(nm) = known {
        return String::from(nm);
    }
    if is_player {
        return String::from(if is_male { "Jason (You)" } else { "Lucia (You)" });
    }
    let id = ((model_key.wrapping_mul(2654435761) >> 24) % 99) + 1;
    if is_male {
        format!("Male NPC #{id:02}")
    } else {
        format!("Female NPC #{id:02}")
    }
}

/// Serializes `ObodyConfig` in 100% VICBBE v1.2.0 `mods/body_studio/obody.json` schema.
pub fn serialize_obody_json(cfg: &ObodyConfig) -> String {
    let mut out = String::new();
    out.push_str("{\n");
    out.push_str("  \"schema_version\": 1,\n");
    out.push_str("  \"enabled\": true,\n");
    out.push_str(&format!("  \"pad_modifier\": {},\n", parse_pad_button(&cfg.pad_hold)));
    out.push_str(&format!("  \"pad_button\": {},\n", parse_pad_button(&cfg.pad_press)));
    out.push_str(&format!("  \"hold_npc_still\": {},\n", cfg.hold_npc_still));
    out.push_str(&format!(
        "  \"max_target_dist_m\": {:.1},\n",
        cfg.max_target_dist_m.clamp(6.0, 20.0)
    ));
    out.push_str(&format!("  \"auto_distribute\": {},\n", cfg.auto_distribute));
    out.push_str("  \"npc_model_assignments\": {");
    if !cfg.npc_model_assignments.is_empty() {
        out.push('\n');
        let entries: Vec<(&u64, &String)> = cfg.npc_model_assignments.iter().collect();
        for (i, (k, v)) in entries.iter().enumerate() {
            let comma = if i + 1 < entries.len() { "," } else { "" };
            let clean_v = v.replace('"', "").replace('\\', "");
            out.push_str(&format!("    \"0x{k:016x}\": \"{clean_v}\"{comma}\n"));
        }
        out.push_str("  ");
    }
    out.push_str("}\n}\n");
    out
}

/// Parses VICBBE v1.2.0 `obody.json` into `ObodyConfig` (`no_std`, zero serde dependency).
pub fn parse_obody_json(text: &str) -> ObodyConfig {
    let mut cfg = ObodyConfig::default();
    if let Some(b) = extract_json_bool(text, "hold_npc_still") {
        cfg.hold_npc_still = b;
    }
    if let Some(b) = extract_json_bool(text, "auto_distribute") {
        cfg.auto_distribute = b;
    }
    if let Some(v) = extract_json_num(text, "max_target_dist_m") {
        if v.is_finite() {
            cfg.max_target_dist_m = v.clamp(6.0, 20.0);
        }
    }
    if let Some(v) = extract_json_num(text, "pad_modifier") {
        cfg.pad_hold = String::from(pad_button_label(v as u16));
    }
    if let Some(v) = extract_json_num(text, "pad_button") {
        cfg.pad_press = String::from(pad_button_label(v as u16));
    }
    if let Some(pos) = text.find("\"npc_model_assignments\"") {
        let rest = &text[pos..];
        if let Some(open) = rest.find('{') {
            let body = &rest[open + 1..];
            let end = body.find('}').unwrap_or(body.len());
            for line in body[..end].split(',') {
                let mut parts = line.splitn(2, ':');
                let Some(k_raw) = parts.next() else { continue };
                let Some(v_raw) = parts.next() else { continue };
                let k_str = k_raw.trim().trim_matches('"').trim();
                let v_str = v_raw.trim().trim_matches('"').trim();
                let hex = k_str.strip_prefix("0x").or_else(|| k_str.strip_prefix("0X")).unwrap_or(k_str);
                if let Ok(model_key) = u64::from_str_radix(hex, 16) {
                    if model_key != 0 && !v_str.is_empty() {
                        cfg.npc_model_assignments.insert(model_key, String::from(v_str));
                    }
                }
            }
        }
    }
    cfg
}

fn extract_json_bool(text: &str, key: &str) -> Option<bool> {
    let needle = format!("\"{key}\"");
    let pos = text.find(&needle)?;
    let rest = text[pos + needle.len()..].trim_start().strip_prefix(':')?.trim_start();
    if rest.starts_with("true") {
        Some(true)
    } else if rest.starts_with("false") {
        Some(false)
    } else {
        None
    }
}

fn extract_json_num(text: &str, key: &str) -> Option<f32> {
    let needle = format!("\"{key}\"");
    let pos = text.find(&needle)?;
    let rest = text[pos + needle.len()..].trim_start().strip_prefix(':')?.trim_start();
    let end = rest
        .find(|c: char| !c.is_ascii_digit() && c != '.' && c != '-')
        .unwrap_or(rest.len());
    rest[..end].parse::<f32>().ok()
}

/// Returns the parent directory slice of a Windows UTF-16 path, stopping cleanly at drive roots (`X:\`).
pub fn parent_dir_u16(path: &[u16]) -> Option<&[u16]> {
    let mut end = path.len();
    while end > 0 && (path[end - 1] == b'\\' as u16 || path[end - 1] == b'/' as u16) {
        end -= 1;
    }
    if end <= 2 {
        return None;
    }
    let sep = path[..end]
        .iter()
        .rposition(|&c| c == b'\\' as u16 || c == b'/' as u16)?;
    if sep <= 1 {
        return None;
    }
    Some(&path[..sep])
}

/// Computes the ordered list of runtime root directories to scan for `mods\body_studio\presets\`
/// and `mods\body_studio\obody.json` (current `exe_dir`, parent of `.viper-rt-*`, and grandparent
/// container for sibling runtime folders like `X:\gta 6 runtimes\vodka-BBC`).
pub fn bbc_search_bases(exe_dir: &[u16]) -> (Vec<Vec<u16>>, Vec<Vec<u16>>) {
    let mut direct_roots: Vec<Vec<u16>> = Vec::new();
    let mut sibling_containers: Vec<Vec<u16>> = Vec::new();
    let mut end = exe_dir.len();
    while end > 0 && (exe_dir[end - 1] == b'\\' as u16 || exe_dir[end - 1] == b'/' as u16) {
        end -= 1;
    }
    if end == 0 {
        return (direct_roots, sibling_containers);
    }
    let cur = &exe_dir[..end];
    direct_roots.push(cur.to_vec());
    if let Some(p1) = parent_dir_u16(cur) {
        direct_roots.push(p1.to_vec());
        sibling_containers.push(p1.to_vec());
        if let Some(p2) = parent_dir_u16(p1) {
            sibling_containers.push(p2.to_vec());
        }
    }
    (direct_roots, sibling_containers)
}

/// Lossy ASCII/UTF-8 conversion of a UTF-16 Windows path for clean diagnostic logging.
pub fn u16_path_display(units: &[u16]) -> String {
    let mut out = String::with_capacity(units.len());
    for &u in units {
        if u == 0 {
            break;
        }
        if let Some(c) = char::from_u32(u32::from(u)) {
            out.push(c);
        } else {
            out.push('?');
        }
    }
    out
}

/// Max distance (15 m) to inherit an active/recent OBody preset onto a Hot-CofVIe VIP dancer double.
pub const VIP_DOUBLE_MAX_DIST_M: f32 = 15.0;
/// Retention window (60 s) for recently seen NPC bodies so a hidden dancer's body transfers cleanly.
pub const VIP_DOUBLE_TTL_MS: u64 = 60_000;

/// Recently observed live NPC body shape keyed by `model_hash`, used for Hot-CofVIe VIP booth
/// cloned double inheritance (`hotcofvie_club.luau`).
#[derive(Clone, Debug)]
pub struct RecentModelBody<T> {
    pub addr: usize,
    pub pos: [f32; 3],
    pub seen_ms: u64,
    pub body: T,
}

/// Searches `recent` for the closest live/recently-tracked ped of the same `model_key` (different
/// `new_addr`) within `VIP_DOUBLE_MAX_DIST_M` (15 m) and `VIP_DOUBLE_TTL_MS` (60 s).
pub fn find_inherited_vip_double<T: Clone>(
    recent: &[RecentModelBody<T>],
    new_addr: usize,
    new_pos: [f32; 3],
    now_ms: u64,
) -> Option<T> {
    let max_d2 = VIP_DOUBLE_MAX_DIST_M * VIP_DOUBLE_MAX_DIST_M;
    let mut best: Option<(f32, &T)> = None;
    for r in recent {
        if r.addr == new_addr || now_ms.saturating_sub(r.seen_ms) > VIP_DOUBLE_TTL_MS {
            continue;
        }
        let dx = r.pos[0] - new_pos[0];
        let dy = r.pos[1] - new_pos[1];
        let dz = r.pos[2] - new_pos[2];
        let d2 = dx * dx + dy * dy + dz * dz;
        if d2 <= max_d2 && best.is_none_or(|(bd2, _)| d2 < bd2) {
            best = Some((d2, &r.body));
        }
    }
    best.map(|(_, b)| b.clone())
}

/// Deterministic preset index from `model_key` (SplitMix64 mix), ensuring OBody World
/// Auto-Distribution gives a cloned Hot-CofVIe VIP double the exact same body as the real dancer.
pub fn deterministic_model_preset_idx(model_key: u64, count: usize) -> usize {
    if count == 0 {
        return 0;
    }
    let mut z = model_key.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    (z as usize) % count
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gaze_prefers_centered_npc_and_rejects_behind_or_out_of_range() {
        let cam_pos = [0.0, 0.0, 1.5];
        let cam_fwd = camera_forward(0.0, 0.0); // [0, 1, 0]
        assert!((cam_fwd[1] - 1.0).abs() < 1e-5);

        let center = score_gaze_segment(cam_pos, cam_fwd, [0.0, 4.0, 1.0], [0.0, 4.0, 1.7], 12.0);
        let offset = score_gaze_segment(cam_pos, cam_fwd, [0.6, 4.0, 1.0], [0.6, 4.0, 1.7], 12.0);
        let behind = score_gaze_segment(cam_pos, cam_fwd, [0.0, -4.0, 1.0], [0.0, -4.0, 1.7], 12.0);
        let too_far = score_gaze_segment(cam_pos, cam_fwd, [0.0, 18.0, 1.0], [0.0, 18.0, 1.7], 12.0);

        assert!(center.is_some());
        assert!(offset.is_some());
        assert!(center.unwrap().0 < offset.unwrap().0);
        assert!(behind.is_none());
        assert!(too_far.is_none());
    }

    #[test]
    fn obody_json_round_trips_vicbbe_schema() {
        let mut cfg = ObodyConfig::default();
        cfg.hold_npc_still = false;
        cfg.max_target_dist_m = 16.0;
        cfg.auto_distribute = true;
        cfg.pad_hold = String::from("RB");
        cfg.pad_press = String::from("Y");
        cfg.set_preset_for_model(0x60C2_ED33_168C_A0AB, Some(String::from("cbbe_curvy_hourglass")));

        let json = serialize_obody_json(&cfg);
        let parsed = parse_obody_json(&json);
        assert_eq!(parsed.hold_npc_still, false);
        assert!((parsed.max_target_dist_m - 16.0).abs() < 1e-4);
        assert_eq!(parsed.auto_distribute, true);
        assert_eq!(parsed.pad_hold, "RB");
        assert_eq!(parsed.pad_press, "Y");
        assert_eq!(
            parsed.preset_for_model(0x60C2_ED33_168C_A0AB),
            Some("cbbe_curvy_hourglass")
        );
    }

    #[test]
    fn friendly_names_recognize_vice_city_npcs() {
        assert_eq!(friendly_ped_name(0x60C2_ED33_168C_A0AB, false, false), "Pricilla Pace");
        assert_eq!(friendly_ped_name(0x79E5_A547_7516_F1E9, false, false), "MonaLi$a");
        assert_eq!(friendly_ped_name(0x1234, false, true), "Lucia (You)");
        assert_eq!(friendly_ped_name(0x1234, true, true), "Jason (You)");
    }

    #[test]
    fn bbc_search_bases_handles_viper_rt_and_sibling_runtimes() {
        let exe: Vec<u16> = r"X:\gta 6 runtimes\vodka-hotcofvie\.viper-rt-1234\"
            .encode_utf16()
            .collect();
        let (direct, containers) = bbc_search_bases(&exe);
        assert_eq!(direct.len(), 2);
        assert_eq!(
            u16_path_display(&direct[0]),
            r"X:\gta 6 runtimes\vodka-hotcofvie\.viper-rt-1234"
        );
        assert_eq!(
            u16_path_display(&direct[1]),
            r"X:\gta 6 runtimes\vodka-hotcofvie"
        );
        assert_eq!(containers.len(), 2);
        assert_eq!(
            u16_path_display(&containers[1]),
            r"X:\gta 6 runtimes"
        );
    }

    #[test]
    fn vip_double_inherits_closest_same_model_body_within_15m() {
        let recent = vec![
            RecentModelBody {
                addr: 0x1000,
                pos: [100.0, 200.0, 10.0],
                seen_ms: 50_000,
                body: "cbbe_curvy",
            },
            RecentModelBody {
                addr: 0x2000,
                pos: [130.0, 200.0, 10.0], // 30m away -> out of range
                seen_ms: 50_000,
                body: "cbbe_slim",
            },
            RecentModelBody {
                addr: 0x3000,
                pos: [101.0, 200.0, 10.0],
                seen_ms: 1_000, // expired (>60s old at t=70_000)
                body: "cbbe_expired",
            },
        ];
        // Cloned VIP double spawned 3 m from the real dancer at t=70_000
        let inherited = find_inherited_vip_double(&recent, 0x9999, [103.0, 200.0, 10.0], 70_000);
        assert_eq!(inherited, Some("cbbe_curvy"));
        // Out of range (>15 m) returns None
        assert_eq!(
            find_inherited_vip_double(&recent, 0x9999, [100.0, 250.0, 10.0], 70_000),
            None
        );
        // Deterministic model-hash index is stable across different ped pointers
        let a = deterministic_model_preset_idx(0x60C2_ED33_168C_A0AB, 7);
        let b = deterministic_model_preset_idx(0x60C2_ED33_168C_A0AB, 7);
        assert_eq!(a, b);
    }
}
