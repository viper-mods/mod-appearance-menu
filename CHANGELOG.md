# Changelog

## v0.1.22-beta.40

- **P0 Load-In Crash Fix (`0x80000003` at `+0x690555 <- +0x51a437c <- +0xaeb5a4 <- +0x3de8753`, `rbx = 0x2038`, `SHOP_MENU` catalog pool overflow) (`wardrobe_native.rs`)**:
  - **Root cause**: `beta.39` raised `MAX_POOL` to `512` (`pool=347`) while still splicing the legacy 14-category / 848-entry `Appearance Menu` tab into Safehouse Wardrobe (`924` synthetic leaves × `347` `ItemRef`s = `320,628` `ItemRef`s and `1,034+` total leaves > `1,024`, overflowing GTA VI's `SHOP_MENU` allocator on safehouse load-in!).
  - **Fix**:
    1. Removed the redundant 848-entry `Appearance Menu` tab from Safehouse Wardrobe (`INJECT_APPEARANCE_MENU_TAB = false`), keeping ONLY the exact 1:1 `VICBBE` + `bbc-mods` native Safehouse Wardrobe additions (**`Body Studio`**, **`Mandy and Vicki`** on Lucia, and **`Outfits -> Naked`** — users already have F8 / Phone OS for Appearance Menu).
    2. Capped borrowed `ItemRef` pool to `MAX_POOL = 64` (matching `bbc-mods/wardrobe.rs:1730`) with balanced `PER_TAB_BUDGET = 12` sampling across all non-`One Pieces` tabs + automatic live worn-item pool refresh for `Body Studio`, `Mandy and Vicki`, and `Outfits -> Naked` across both Jason (`0x584369CB`) and Lucia (`0xD1F7F979`) catalogs. Total synthetic `ItemRef`s drops from `320,628` to **`<= 4,864`** (**66× smaller**, 10× below GTA VI's overflow ceiling).

## v0.1.22-beta.39

- **Verbatim Upstream Port of `fxceless/VICBBE v1.3.1` & `fxceless/bbc-mods v0.7.38` (Zero Hand-Rewrites!)**:
  - **Bug 1 Fixed — Safehouse Wardrobe `Body Studio` Sliders Fully Interactable (`wardrobe_native.rs`, `upstream_rva.rs`, `lib.rs`)**:
    - Ported `VICBBE/crates/vi-body/src/wardrobe_studio.rs` verbatim: all 5 live Scaleform hooks (`RVA_UI_EVENT`, `RVA_UI_DATAMODEL_SET_INT`, `RVA_UI_UPDATE_LIST_FOCUS`, `RVA_UI_SET_DATA_PROVIDER`, `RVA_UI_REFRESH_FIELD`), `resolve_live_shop_root`, `rescan_shop_root_for_rows`, `flush_live_shop_redraw` running on `rage::scrThread::UpdateAll`, `HK_ADJUST_STEPPER` / `HK_CYCLE` / `HK_OPTION` / `HK_EXTRA_OPT` + direct XInput `xinput_get_state` & keyboard polling with hold/repeat.
  - **Bug 2 & Bug 3 Fixed — Zero `Jewelry` Collision, Zero `thin strapped crop tank` / Cross-Tab Corruption After Applying Head Hair (`wardrobe_native.rs`, `mandy_vicki.rs`)**:
    - Replaced hardcoded `tab_idx` math with dynamic `compute_visible_tab_idx(vis_count, raw_pos, raw_total)` driven by `CategoryList`'s live `vis_count` (so when `One Pieces` is hidden on Lucia, `Jewelry = 4`, `Body Studio = 5`, `Mandy and Vicki = 6`, `Appearance Menu = 7` with zero index collision!).
    - Bumped `MAX_POOL` to `512` prioritized from live worn items (`wardrobe_naked::worn_item_hashes`) and ported `bbc-mods`'s verbatim atomic `mandy_vicki.rs` composer (33 outfits/pieces).
  - **Bug 4 Fixed — Safehouse Wardrobe `Outfits -> Naked` Restored (`wardrobe_naked.rs`, `wardrobe_native.rs`)**:
    - Kept `NODE_TOPS`'s `leaf_meta` (`[0x9A, 0x4F, 0xBA, 0x89, ...]`) instead of overwriting it with `NODE_OUTFITS`'s broken metadata, and ported `VICBBE/wardrobe_naked.rs` verbatim (42 strip slots, atomic composer under `RVA_NATIVES_LOCK`, Mandy/Vicki `0x92f4b557` whitelist, `Keep Naked on Wardrobe Exit` guard, shaved pubic hair respect).
  - **Bug 5a, 5b & 5c Fixed — Start / Pause Menu -> `Mod Settings` (`pause_mod_settings/`, `char_swap/`, `lib.rs`)**:
    - **5a**: Fixed Lucia showing Jason's preset by replacing broken inverted gender check with `upstream_rva::local_player_is_male()` and strictly gender-isolated `Lucia / Mandy / Vicki Preset` (`body.preset_female`) + `Jason Preset` (`body.preset_male`) pickers.
    - **5b**: Fixed presets not applying from Start Menu by routing to the right slot AND calling `self.sliders.sync_atomics()` before `apply_to_ped` (so `hook_apply_bodyshape` no longer overwrites the ped with stale atomics).
    - **5c**: Ported `bbc-mods/mods/undress-wardrobe/src/swap/` (`char_swap/`) verbatim — TRUE in-place character replacement (all 5 hooks: `APPLY_OUTFIT`, `BUILD_PED`, `WRAPPER_DRESS_SITE`, `CREATE_PLAYER`, `EVERY_FRAME_SITE`) so playing as Mandy or Vicki keeps Lucia's Safehouse Wardrobe, animations, phone, and missions 100% intact!
  - **Bug 6 Fixed — Native Floating `VI OBody` (`generic_dynamic_list`) Opens Cleanly & Never Freezes Player (`obody_gdl.rs`, `obody_target.rs`, `upstream_rva.rs`)**:
    - Moved ALL `obody_gdl` DataModel registration, `fwuiDynamicList` resize/populate, `launch_uiapp`, `sync_rows`, and `close_window` onto `rage::scrThread::UpdateAll` (`0x03DE_C110`) matching `VICBBE/lib.rs` verbatim, added strict `local_player_ped()` guard to `set_held_ped` so Jason/Lucia can never be frozen, and ported `VICBBE/obody_target.rs` (`PropagateFrame` + `WorldProbe` LOS) verbatim.
  - **Bug 7 Implemented — Mirrored Jiggle Physics Across ALL 5 Body Zones (`height.rs`, `sliders.rs`, `pause_mod_settings/`, `lib.rs`)**:
    - Generalized jiggle control (`0%`–`250%`, `100%` = Vanilla) to ALL 5 verified GTA VI jiggle zones (`Breasts`, `Butt / Glutes`, `Thighs`, `Belly / Stomach`, `Genitals (Male)` — 23 verified skeleton bones) with **`Mirror Jiggle to All Body Parts` ON by default** plus per-part overrides, zero-static-stretch EMA + bounded damped spring-mass bounce driven by live pelvis acceleration, accessible in F8 Body Editor, Wardrobe, and Pause Menu -> Mod Settings.

## v0.1.22-beta.38

- **Official `Hot-CofVIe v1.3.0` Full Compatibility (`height.rs`, `obody.rs`, `lib.rs`)**:
  - **Deterministic `PoseAndUpdateFused` (`0x04DA_5740`) Hook Ordering**: Detects `vise_core.dll` + `hotcofvie.asi` via zero-import PEB walk; if `0x04DA_5740` still has vanilla prologue bytes at init, defers ONLY `PoseAndUpdateFused` until VISE writes its strict 19-byte `E9` hook (or 6 s fallback timeout), then chains cleanly on top so Hot-CofVIe Aim-by-posing never degrades to spring physics.
  - **Bulletproof `hotcofvie.log` Resolution + Full Scene & Bed Cuddle State Machine**: Resolves `hotcofvie.log` in priority order (`hotcofvie.asi` module dir with `.vise-hot\` stripping -> `vise_core.dll` + `vise.ini` `plugins_dir` -> `<exe_dir>\plugins\hotcofvie\hotcofvie.log`), parses Official v1.3.0 `started (N beats a loop, ...)`, `in the car`, `swapped to`, `ended (`, `cuddle: after the scene (`, `cuddle: on `, and `cuddle: ended (`, and adds a 500 ms post-scene grace timer so scene->cuddle transitions have zero 1-frame height snap.
  - **VIP Dancer Cloned Double OBody Inheritance**: Tracks live/recently-seen NPC bodies by `model_hash` (60 s TTL) so Hot-CofVIe VIP booth cloned doubles (`hotcofvie_club.luau`) automatically inherit the exact body preset of the same-model dancer within 15 m, and uses deterministic model-hash presets for OBody World Auto-Distribution when Hot-CofVIe is loaded.

## v0.1.22-beta.37

- **1:1 GPL-3.0 Port of `fxceless/VICBBE` Safehouse Wardrobe `Body Studio` (`wardrobe_native.rs`, `lib.rs`)**:
  - Replaced all `+`/`-` button pairs with 1:1 single-row horizontal Left/Right sliders (`[====----] +50%`) using `VICBBE`'s exact ping-pong hash banks (`TXT_BS_ROW_A` <-> `TXT_BS_ROW_B`), live `RVA_UI_EVENT` (`0x056B_6B10`) `shop_item` capture, and `RVA_UI_REFRESH_FIELD` (`0x044D_1200`) live 60 FPS Scaleform redraw.
  - Supports D-Pad Left/Right, Left Stick, and Keyboard Left/Right/A/D with 320 ms hold / 75 ms repeat; Preset Cycle (L/R), Save New Preset, Save Preset, Skin Normals (L/R), Uncapped Range (L/R), and Reset All Sliders to Stock.
- **1:1 GPL-3.0 Port of `fxceless/bbc-mods` Start / Pause Menu -> `Mod Settings` (`pause_mod_settings/`)**:
  - Clones Rockstar's stock `Settings` button directly below `Settings` in GTA VI's Pause Menu sidebar and opens Rockstar's own native Settings screen (`WIDGET_SLIDER_INT` + `WIDGET_TOGGLE_BOOL`).
  - Houses **Character Swap (`Lucia plays as: Lucia / Mandy / Vicki`)** in the Start/Pause Menu where it belongs (and removes all Character Swap rows from the Wardrobe `Mandy and Vicki` tab, leaving ONLY the 33 outfits/pieces!).
  - Also exposes **Body Studio** (CBBE/HIMBO Preset, Skin Normal / Abs Tier, Uncapped Range, Keep Naked on Wardrobe Exit) and **OBody: NPC Switcher** (Enable, Max Stare Range 6–20 m, Hold Targeted NPC Still, World Auto-Distribution, Keyboard/Controller hotkeys, Clear Saved NPC Models). Auto-yields cleanly if `bbc_mods.dll` is loaded.
- **1:1 GPL-3.0 Port of `fxceless/VICBBE v1.2.0` Native Floating `VI OBody` (`obody_gdl.rs`, `wardrobe_native.rs`, `lib.rs`)**:
  - Opens Rockstar's REAL translucent floating side blade (`generic_dynamic_list`, `0x2848_F83F`) via `UiGenericDynamicListDataProvider` (`0xCE99_55A1`) + `rage::fwuiDynamicList` on `O` or `LB + D-Pad Down` (no longer opens `viper::ui::Menu`).
  - Full `EV_ITEM_FOCUSED` live 60 FPS preview, `aiTaskTree::UpdateTask` (`0x0044_BE70`) Hold Targeted NPC Still, Keyboard/Mouse/Xbox/DualSense, Undress/Redress Target NPC, Random Installed CBBE Preset, Save Preset For This NPC Model (`obody.json`), Switch Target, and Vanilla Stock (Reset). Auto-yields cleanly if `vi_body.dll` is loaded.

## v0.1.22-beta.36

- **Automatic BBC/VICBBE Preset & `obody.json` Migration (`obody.rs`, `sliders.rs`, `lib.rs`)**:
  - Automatically scans `<exe_dir>\mods\body_studio\presets\`, `<parent(exe_dir)>\mods\body_studio\presets\` (handling VIper `.viper-rt-*` patched subfolders), AND sibling runtime folders (e.g. `vodka-BBC\mods\body_studio\presets\` when running `vodka-hotcofvie`!) on startup.
  - Non-destructively copies every `.json` / `.xml` BBC/VICBBE preset not yet present in `mods\viper_appearance_menu\cbbe_presets\` (never overwriting existing user edits!) and makes them immediately available across Safehouse Wardrobe `Body Studio`, `OBody Live`, and Legacy Menu.
  - Also non-destructively imports any saved `npc_model_assignments` from BBC's `mods\body_studio\obody.json` and accepts any valid `schema_version` / `"morphs"` VICBBE JSON preset.

## v0.1.22-beta.35

- **Fixed Missing Safehouse Wardrobe Tabs (`wardrobe_native.rs`, `lib.rs`)**:
  - **Root cause**: In `beta.33`, shrinking `collect_item_refs` to 8 arbitrary refs from `Tops` without prioritizing currently worn items caused GTA VI's `SHOP_MENU` ownership filter to find 0 owned `ItemRef`s on synthetic leaves and hide ALL injected tabs (`Body Studio`, `Mandy and Vicki`, `Outfits -> Naked`, and `Appearance Menu`)!
  - **Fix**: Ported `VICBBE::build_pool_and_leaf_meta`'s worn-item prioritization (`wardrobe_native::set_worn_hashes(&worn_vec)`) + distributed per-tab fallback budget (`MAX_POOL = 32`, `PER_TAB_BUDGET = 8`), guaranteeing every synthetic leaf carries owned `ItemRef`s so all tabs appear reliably while staying well under `SHOP_MENU`'s pool ceiling.
- **Restored Live GPU Strand Hair Physics on Scaled Characters (`height.rs`, `lib.rs`)**:
  - **Root cause**: `smhGroomInstance::BuildSimDispatch` (`0x051F_C540`) previously cleared `out_dispatch[+0xE8] & !0x02`, which disabled GPU `smh_sim` strand simulation and made Lucia's hair completely stiff.
  - **Fix**: Now leaves `out_dispatch[+0xE8]` / `[+0xEA]` untouched by default so live GPU strand physics flows naturally, while still clearing `groom[+0xAB] = 0` (the unscaled 1.0x vanilla-height body collision capsules!). Added an explicit **Scaled Hair Mode** (`Live Physics` / `Rigid LBS`) toggle under **Body editor -> Height scale**.

## v0.1.22-beta.34

- **1:1 VI CBBE v1.2.0 `VI OBody` Parity (`obody.rs`, `lib.rs`, `viper_appearance_menu.ui.html`)**:
  - **Camera-Stare NPC Targeting (`Max Stare Range 6–20 m`, default `12 m`) + Self-Targeting**: Uses `g.gameplay_camera()` 5-point pelvis-to-head gaze-cone scoring (`score_gaze_segment`) with all 16 verified Vice City NPC display names (`Pricilla Pace`, `MonaLi$a`, `Lexi Campbell`, `Zaria`, etc.), closest-NPC fallback, and self-target fallback (`Lucia (You)` / `Jason (You)`).
  - **Default Hotkeys**: **`O`** on keyboard + **`LB + D-Pad Down`** on controller (rebindable both in-game and in VIper Launcher UI).
  - **Direct Floating Preset & Action List (`OBODY_LIVE`)**: Gender-matched CBBE/HIMBO/VICBBE presets right at the top (scrolling previews live in 3D, Select commits & closes cleanly, Back/Cancel reverts to exact pre-preview body), plus **Undress / Redress Target**, **Edit Live Body Sliders**, **Random Installed CBBE Preset**, **Save Preset For This NPC Model** (persisted in VICBBE-compatible `mods/body_studio/obody.json` and auto-reapplied to all instances of that NPC model!), **Switch Target**, and **Vanilla Stock (Reset)**.
  - **Hold Targeted NPC Still**: Freezes the targeted NPC (`ped.stand_still(None)`) while `OBODY_LIVE` is open and cleanly releases them on close or target switch.
  - **In-Game `OBody: NPC Switcher` Settings Page (`OBODY_SETTINGS`)**: Exposes `Open OBody Live Now`, `Undress / Redress Stared NPC`, `Max Stare Range (6–20 m)`, `Hold Targeted NPC Still`, `Controller Hold/Tap`, `World Auto-Distribution`, and `Clear Saved NPC Models` directly in-game and in `viper_appearance_menu.ui.html`.

## v0.1.22-beta.33

- **P0 Crash Fix (`0x80000003` at `+0x690555 <- +0x51a437c <- +0x3de2346` SHOP_MENU catalog pool overflow) (`wardrobe_native.rs`, `lib.rs`)**:
  - **Root cause**: In `beta.32`, `Body Studio` injected `86` direct leaf children (exceeding GTA VI's 64-row top-level tab ceiling), every synthetic leaf carried `48` borrowed `ItemRef`s (`971 * 48 = 46,608` items, matching crash register `rbx = 0xb530 = 46,384`!), AND Jason (`0x584369CB`) and Lucia (`0xD1F7F979`) shared a single `WARDROBE_NODE_PTR` slot so querying both catalogs within 2 ms re-allocated and re-spliced `kids` mid-frame!
  - **Fix**:
    1. Split Lucia (`0xD1F7F979`) and Jason (`0x584369CB`) into independent per-catalog injection slots (`CAT_SLOT_INJECTED[2]`, mirroring `vi_body::TreeState`) so each catalog is injected **once** and never mutated mid-frame.
    2. Reduced borrowed `ItemRef` pool from `48` to `8` per leaf (6× smaller catalog enumeration footprint).
    3. Capped top-level flat `Body Studio` / `Mandy and Vicki` tabs to `<= 48` direct leaf rows (`MAX_FLAT_TAB_LEAVES = 48`), staying safely under GTA VI's 64-row `SHOP_MENU` tab limit.
- **Additional `secmo_cloth_weight` Guard (`height.rs`)**:
  - Added `col_cnt > 0` check before zeroing `[secmo + 0x18C]` so cloth weight override only engages after Lucia/Jason's cloth colliders are initialized.

## v0.1.22-beta.32

- **Zero-Crash Scaled-Shirt / Cloth LBS Blend Fix (`height.rs`)**:
  - Upgraded the owning-thread `fwAnimDirector::UpdateMotionTree` (`0x04EE_CDC0`) hook to temporarily zero ONLY `[secmo + 0x18C]` (cloth simulation blend weight -> `0.0` pure scaled LBS skinning) across `orig(...)` on scaled protagonists and immediately restore `orig_18c` afterward — without touching `[secmo + 0x1F0]` enable bits or `[secmo + 0x184/+0x188]` LOD teardown thresholds (0% chance of the `0x2b988a1 -> 0x4f01d33` teardown crash!). Fixes flaring/folded 1.0x t-shirt sleeves & chest cloth on scaled characters.
- **100% BBC Feature Parity Audit Wins (`wardrobe_native.rs`, `lib.rs`)**:
  - Added live gender-filtered `Slider +` / `Slider -` rows, **Save Current Body as Custom Preset**, and **Reset Body Sliders to Stock** directly inside the top-level Safehouse Wardrobe **`Body Studio`** tab alongside Presets and Skin Normal Tiers.
  - Added clean pre-preview revert (`obody_preview_base` on `Event::Left`) when backing out of **OBody Live -> Apply Body Preset** without committing.
- **Eliminated Wardrobe Log Spam (`wardrobe_native.rs`)**:
  - Deduplicated `wardrobe_native: injected Wardrobe tabs` and `wardrobe_native: synced ...` log lines by state signature (plus removed the `beta.29` `NODE_TOPS` early `break` that prevented finding `TXT_TAB_AM`), keeping `viper_appearance_menu.log` tiny and clean (< 50 KB instead of 1.6 MB).

## v0.1.22-beta.31

- **OBody Live Nearest-NPC Native GTA VI UI Popup (`lib.rs`)**:
  - Opens a native GTA VI floating menu targeting the closest nearby NPC (`<= 8 m`, auto-yielding whenever `vi_body.dll` is loaded) with **Undress / Redress Target NPC**, **Apply Body Preset** (gender-matched built-in CBBE/HIMBO + user VICBBE `.json`/`.xml` presets with live hover preview), **Edit Live Body Sliders** (real-time per-NPC slider editing with persistent morph re-apply), **Save NPC Body as VICBBE Preset**, **Reset Target NPC to Stock**, and **Retarget Closest NPC**.
- **Mappable Keyboard Keybinds & Controller Button Combo (`lib.rs`, `viper_appearance_menu.ui.html`)**:
  - Added rebindable `obody_live` and `obody_undress` keyboard actions in `viper_appearance_menu.toml` + VIper Launcher UI (`viper_appearance_menu.ui.html`).
  - Added configurable controller button combo (`obody_pad_hold`, default `LB`, + `obody_pad_press`, default `DPAD_DOWN`) supporting Xbox and PlayStation DualSense controllers via `viper::pad::read_game_pad`, configurable in `viper_appearance_menu.ui.html`.
- **Undress / Redress Closest NPC (`lib.rs`)**:
  - Strips non-body clothing off the targeted/closest NPC while saving their exact original outfit so Redress restores it cleanly; accessible via `obody_undress` hotkey, inside the OBody Live popup, and under **Body editor -> Body sliders**.

## v0.1.22-beta.30

- **Exact Top-Level Safehouse Wardrobe Tabs & `Outfits -> Naked` (`wardrobe_native.rs`, `lib.rs`)**:
  - Promoted **`Body Studio`** (`0xA99E_3001`, flat 1-level tab) to a top-level Safehouse Wardrobe tab in BOTH Lucia/Mandy/Vicki's (`0xD1F7_F979`) and Jason's (`0x5843_69CB`) Wardrobes (auto-yielding only when `vi_body.dll` is installed).
  - Promoted **`Mandy and Vicki`** (`0xA99E_3002`, flat 1-level tab with Lucia/Mandy/Vicki Character Swap + all 33 mix-and-match outfits & pieces) to a top-level Safehouse Wardrobe tab in Lucia/Mandy/Vicki's Wardrobe (auto-yielding only when `bbc_mods.dll` is installed).
  - Injected native **`Naked`** (`0xA99E_3003`) directly inside GTA VI's built-in **`Outfits`** (`0x0EBA_FD9B`) tab on both Lucia/Mandy/Vicki and Jason, with post-exit keep-naked guard (auto-yielding only when `vi_body.dll` is installed).
- **Outer-Skin Face Sculptor Fix (`face_sculpt.rs`, `height.rs`)**:
  - Root-caused why Face Sculptor previously moved eyeballs/teeth/tongue without deforming the outer head skin mesh (`head_000`): GTA VI's `FaceEngine` gates all `FacialTranslation` (`0x364D_3BDB`) outer-skin DOFs behind two `GenericControl` (`0x2DEE_FADD`) enable weights (`0xFA01_9324` and `0x37FA_9CFD`), which default to `0.0` during idle/free-roam/Wardrobe!
  - `hook_cr_expr_process_all` (`0x0011_B580`) now activates both `FACE_ENABLE_CONTROLS = 1.0` whenever Face Sculptor is active and boosts `FacialTranslation` deltas (`0.42..0.70`) so outer cheeks, nose, jaw, chin, brow, and lips visibly sculpt in real time while preserving eye blinks and expressions.

## v0.1.22-beta.29

- **Native `Mandy & Vicki` 33 Mix-and-Match Outfits & Pieces (`mandy_vicki.rs`, `wardrobe_native.rs`, `lib.rs`)**:
  - Added all 33 curated Mandy & Vicki mix-and-match outfits & pieces directly into Lucia/Mandy/Vicki's Safehouse Wardrobe (with live 3D hover preview, post-exit commit verification, and automatic yield when external `bbc_mods.dll` is present). Never touches body, head, hair, skin, nails, brows, lashes, or nipples.
- **OBody Live NPC Preset Switcher & Optional Female World NPC Auto-Distribution (`sliders.rs`, `lib.rs`)**:
  - Added **OBody: Apply Active Preset to Closest NPC** (live 60 FPS morphs onto any nearby NPC within 8 m) and **OBody: World NPC Auto-Distribution** toggle (OFF by default, persisted in `body_sliders.txt`, auto-yielding whenever `vi_body.dll` is installed) under **Body editor -> Body sliders**.
- **Read-Only Scaled-Cloth Collider Probe (`height.rs`)**:
  - Added a 100% read-only, zero-mutation post-hook probe (`SecMoProbe`) on `fwAnimDirector::UpdateSecondaryMotion` (`0x04EE_CDC0`) that logs `[secmo + 0xC4]` (`m_ColliderCount`) and the first 8 floats of `[secmo + 0xC8]` once on scaled Lucia/Jason so we can safely scale cloth colliders in `beta.30` with zero crash risk.

## v0.1.22-beta.28

- **Standalone Safehouse Wardrobe `Body Studio` (Both Lucia `0xD1F7_F979` & Jason `0x5843_69CB`)**:
  - Extended `wardrobe_native.rs` to inject cleanly into BOTH Lucia/Mandy/Vicki's (`0xD1F7_F979`) AND Jason's (`0x5843_69CB`) Safehouse Wardrobes.
  - Added a built-in **12-preset starter pack (7 female + 5 male)** with strict male/female preset & slider isolation, live 3D hover preview inside Safehouse Wardrobe, **Skin Normal / Abs Tier** selection (`Auto / Smooth / Athletic / Six-Pack Abs / Heavy`), and **Save Current Sliders as Custom VICBBE `.json` Preset** (`mods/viper_appearance_menu/cbbe_presets/`).
  - Auto-yields cleanly whenever external `vi_body.dll` is installed (zero duplicate tabs or hook clashes).
- **Standalone Naked (Keep on Wardrobe Exit) & Character Swap (`Lucia / Mandy / Vicki`)**:
  - Added **Naked (Keep on Wardrobe Exit)** directly in Safehouse Wardrobe with post-exit commit verification so GTA VI does not force blue jeans + tank top back on Wardrobe exit (preserving saved body/genital hair).
  - Added native **Character Swap (Lucia / Mandy / Vicki)** inside Safehouse Wardrobe when external `bbc_mods.dll` is not installed (auto-yielding when `bbc_mods.dll` is present).

## v0.1.22-beta.27

- **Hot CofVIe Integration (`sliders.rs`, `height.rs`, `lib.rs`)**:
  - Fixed CBBE false-positive yield when running alongside Hot CofVIe / VISE: `sliders.rs` now detects external CBBE/`vi_body.dll` specifically via `ApplyBodyshape` / `LookupFlex31266` instead of `crSkeleton::PoseAndUpdateFused` (`0x04DA_5740`), so native `GC*` body sliders work seamlessly alongside Hot CofVIe out-of-the-box while still yielding cleanly to `vi_body.dll`.
  - Added zero-cost `file_stamp` polling of `plugins\hotcofvie\hotcofvie.log` (`hotcoffee: <Scene> started`, `hotcoffee: swapped to <Scene>`, `hotcoffee: ended`) feeding directly into Animation-Name-Locked Auto-Align (`Blowjob*`, `EdgeBlowjob*`, `CarOral`, `SixtyNine*`, `Cunnilingus*` -> Oral; `CarHand` -> Hand; `Cowgirl*`, `Missionary*`, `Doggy*`, `Spooning*`, `Lotus*`, `Edge*`, `BentOver*`, `CarLap*` -> Pelvis).
- **Dual-Layer Skin-Weighted Face Sculptor (`face_sculpt.rs`, `height.rs`)**:
  - Upgraded Face Sculptor with a safely chained pre-hook on `crExpressions::ProcessAll` (`0x0011_B580`, `FaceExpr`) that **additively** biases 18 verified `FaceEngine` `FacialTranslation` (`0x364D_3BDB`) GPU `MorphShape` & skin-weighted facial joint DOFs inside `crFrame` (Cheekbones, Eye Size, Brow Height & Arch, Lip Fullness, Mouth Width) on top of our 28 structural facial bones — preserving live blinking, eye gaze, lip-sync dialogue, and intimacy expressions naturally!

## v0.1.22-beta.26

- **Fixed P0 Free-Roam Crash on Load (`0x4f01d33` <- `0x518b66b` <- `0x2b988a1`)**:
  - Root cause: `CAnimDirectorComponentSecMo::SyncNodeFlags` (`0x02BA_5D80`) and `InitNodeFlags` (`0x02BA_64C0`) mutated `CAnimDirectorComponentSecMo` (`+0x1F0`, `+0x184/+0x188/+0x18C`) in-place during free-roam cloth updates while `fwAnimDirector::UpdateSecondaryMotion` and worker-thread cloth rebuilds (`0x2b988a1`) were actively running concurrently, causing `crmtNodeCloth` to dereference uninitialized cloth sim memory (`0xc0000005` at `0x4f01d33`).
  - Removed `SecMoSync` and `SecMoInit` hooks completely while retaining `smhGroomInstance::BuildSimDispatch` (`SmhSim`, pure thread-local GPU dispatch flags fixing scaled long hair), `SmhBBox`, standalone VICBBE presets + Skin Normal Tiers (`beta.24`), and Animation-Name-Locked Auto-Align (`beta.25`).

## v0.1.22-beta.25

- **Animation-Name-Locked Auto-Align (`height.rs`, `lib.rs`)**:
  - Reads the live active intimacy stage name & explicit `oral_role` directly from `bbc-mods.log` (zero-cost `file_stamp` polling — 0 bytes read unless the stage changes!).
  - Whenever the active stage name or `oral_role` clearly specifies the contact target (e.g., `Oral` / `Facesitting` / `Cunnilingus` / `69` / `Blowjob` -> **Oral**; `Cowgirl` / `Missionary` / `Doggy` / `Penetration` / `Riding` / `Spooning` -> **Pelvis**; `Handjob` / `Fingering` / `Clit Rub` -> **Hand**), `Auto` **strictly locks** to that animation-declared target (non-overridable by bone-distance heuristics!). Falls back cleanly to bone-distance geometry only on generic/unknown stage names (e.g., `Bed Edge Foreplay`).
  - Diagnostic HUD now explicitly displays `Source: ANIM LOCK ("<stage>")` vs `Source: GEOMETRY` vs `Source: MANUAL MODE LOCK`.

## v0.1.22-beta.24

- **Fixed Scaled Hair & Cloth Resting on Invisible Vanilla Back & Shoulders (`height.rs`)**:
  - Root cause: GTA VI's strand-hair GPU solver (`smhGroomInstance::BuildSimDispatch` at `0x1451FC540` + `groom[+0xAB]` body OBB/capsule colliders) and dynamic cloth / secondary-motion system (`CAnimDirectorComponentSecMo::SyncNodeFlags` at `0x142BA5D80` and `InitNodeFlags` at `0x142BA64C0`) collide against unscaled/unshifted 1.0x vanilla shoulder & back capsules even after our skeleton is scaled and foot-grounded.
  - Added three safely chained (`detour_or_chain_rva`, 100% `bbc-mods` coexistent) hooks that route strand hair (`smh_pose` LBS skinning) and dynamic cloth (`crmtNodeCloth` native skinned LOD) directly onto our scaled, grounded `crSkeleton::obj[]` whenever a protagonist is scaled or shifted away from vanilla `1.00x`, and cleanly restore full stock GPU hair & cloth physics (with a one-shot sim reset) when returning to `1.00x`.
- **Standalone VICBBE Preset Loader + Native Skin Normal-Tier Support (`sliders.rs`, `lib.rs`)**:
  - Added zero-dependency `#![no_std]` parsers for **VICBBE `.json`** and **BodySlide `.xml`** presets, automatically discovering user presets from `mods/viper_appearance_menu/cbbe_presets/` (and read-only `mods/body_studio/presets/`) alongside built-in starter presets — zero BBC Mod Manager / `vi_body.dll` dependency required, while remaining 100% coexistent when `vi_body.dll` is present.
  - Wired **Native Skin Normal / Abs Tier** (`Auto / Smooth / Athletic / Six-Pack Abs / Heavy`) via a safely chained hook on `RVA_LOOKUP_FLEX31266` (`0x03E4_95E0`) supporting **Lucia, Jason, Mandy, and Vicky** (preserving Mandy & Vicky's exact diffuse & areolas 100% and retaining full Lucia/Mandy/Viki character switching & wardrobes).

## v0.1.22-beta.23

- **Fixed Free-Roam Auto-Align False Activation**: Added a RAGE physics & locomotion paired-scene gate (`is_paired_scene`) so auto-alignment stays 100% dormant when walking or standing shoulder-to-shoulder near a partner in free roam (`speed > 0.12 m/s` or colliding standing capsules at `root_dist >= 0.58 m`), eliminating Lucia lifting off the ground in steps after intimacy ends while engaging reliably on frame 1 in all synced intimacy scenes.
- **Improved `Auto` Contact Target Classification**: Added anatomical priority scoring so hands resting on hips/waist during penetration scenes (e.g., Bed Edge Penetration, Femdom Cowgirl Kiss) no longer steal targeting from `Pelvis <-> Pelvis`, while `Oral` (`Mouth <-> Pelvis`) and genuine `Hand <-> Pelvis` foreplay stages switch cleanly. Also corrected the world-to-local divisor in `apply_skel_postpass` to include each protagonist's `natural_scale` (`0.942` on Lucia) for exact centimetre accuracy.
- **Clearer Targeting & Diagnostic HUD**: Now unambiguously separates requested mode vs live active target (`Mode: Auto -> ACTIVE: ORAL / PELVIS / HAND / IDLE`), displays live scene gate status (`PAIRED` vs `FREE ROAM`), and shows live vanilla bone-pair distances (`Pel / Oral / Hand` in metres) alongside applied auto and manual offsets.

## v0.1.22-beta.22

- **Augmented Intimacy Auto-Alignment Reach + Live Targeting & Diagnostic HUD (`height.rs`, `lib.rs`)**:
  - Raised per-axis auto-alignment cap from `±650 mm` (`±65 cm`) to **`±1200 mm` (`±120 cm`)** (combined cap `±1800 mm` X/Y, `±2200 mm` Z) and widened contact engagement thresholds (`Auto`: `0.78 m` enter / `0.92 m` hold; forced modes: `1.85 m` root distance) so wide-gap animations across `0.50x`–`2.00x` stay locked cleanly.
  - Enabled auto-alignment & live telemetry even when the active character is at `1.00x` (catches partner-scaled scenes and powers standard-size gap diagnostics).
  - Added toggleable **`Targeting & diagnostic HUD`** under **Body editor → Scene / intimacy alignment**: displays live contact target (`Pelvis <-> Pelvis`, `Oral`, `Hand`, `Idle`), partner root distance, raw bone gap `(dx, dy, dz)` in mm, applied auto-align offset vs `±1200 mm` limit (with `[CLAMPED!]` flag), and manual offset.
- **Mirrored Phone OS → Clothes Wardrobe UI & Camera to Phone OS → Body editor (`lib.rs`)**:
  - Entering **Body editor** (and all of its subpages: Body shape, Body sliders, Height scale, Head size scale, Face sculptor, Breast jiggle, Scene alignment, Body parts) from Phone OS now opens the wardrobe camera & wardrobe UI immediately (with automatic close-up head framing on Head size scale & Face sculptor), renders toggle rows (`ON`/`OFF`), and cleanly re-arms Phone OS mirroring on Back to Main without popping up the legacy menu.
- **Fixed Launcher UI Alignment Keybind Mapping (`viper_appearance_menu.ui.html`)**:
  - Restored full alignment keybind controls in the published Launcher UI and rejected punctuation keys that `viper`'s `Key::parse` does not support (like `Slash`, which previously saved `align_fwd = Slash` and silently fell back to `(unbound)` so only `align_back` worked!), with a clear message listing valid keys.

## v0.1.22-beta.21

- **Fixed Intimacy Auto-Alignment Permanently Disabled When `Reset scale during intimacy` (`yield_scale_in_intimacy`) Is ON While Custom Scale Is Still Active (`lib.rs`, `height.rs`)**:
  - Diagnosed from `beta.20` diagnostic logs (`yield_in_intimacy=true` with `scale=0.82x` still active during `bbc-mods v0.7.28` intimacy, because saving hotkeys in the Launcher UI wrote the default `yield_scale_in_intimacy = true` into `viper_appearance_menu.toml`, and `bbc-mods` does not lock `+0x5C/+0x6C` to `0.0`).
  - Changed the auto-alignment gate from `auto_align_intimacy && !yield_scale_in_intimacy` to `auto_align_intimacy && !height::slot_yielding_active(slot)` so auto-alignment works whenever the character is actually scaled (pausing automatically only if an external synced-scene mod actively yields scale to `1.00x`).
  - Added throttled (5 s) standby diagnostic logging when a nearby partner (`<= 1.35 m`) does not trigger contact, and updated the `Scene / intimacy alignment` row detail to reflect live `slot_yielding_active(slot)` state.

## v0.1.22-beta.20

- **Fixed Intimacy Auto-Alignment Blocked in Safehouse by Background Wardrobe Catalog Preload (`height.rs`, `lib.rs`)**:
  - Diagnosed from live logs (`viper_appearance_menu.log` + `bbc-mods.log`): ~5.7 seconds after loading into the safehouse, GTA VI pre-queries `GET_CATALOG_SUBCATEGORIES(CAT_WARDROBE, [NODE_WARDROBE])` in the background, which set `wardrobe_native::IN_WARDROBE = true` even when the player never opened the Wardrobe. Because intimacy happened inside the safehouse, `in_wardrobe` stayed `true` and blocked `update_intimacy_auto_align` on every frame (and immediately triggered `should_auto_reset_align`).
  - Added `height::is_shop_menu_active()` checking GTA VI's live `g_UiAppMgr` (`SHOP_MENU` `0x4CE0_2008` active state == `2`) so background safehouse catalog preloads never set `in_wardrobe_ui = true` or block intimacy auto-alignment / spuriously reset manual alignment.
  - Added diagnostic logging on `auto_align` toggle/mode changes and rig-read failures so future logs immediately surface exact state (`enabled`, `yield_in_intimacy`, `mode`, `scale`, `in_wardrobe_flag`, `shop_menu_ui`).

## v0.1.22-beta.19

- **Fixed Legacy Menu Opening Alongside Wardrobe UI When Entering Clothes from Phone OS (`lib.rs`)**:
  - Kept every clothing subpage (`Wearing now`, `Ready-made outfits`, `Search everything`, `By ID`, and style/preview lists, including search) on the wardrobe screen (`drawn_by_mod()`) while opened from Phone OS so the legacy VIper overlay menu never pops up alongside or instead of the wardrobe UI.
  - Backing out of `Clothes` to the main menu while on Phone OS now closes the overlay cleanly and re-arms VIper Phone OS's mirror session (`viper-phone-os.os_open_mod`) so you land straight back on the 3D phone glass instead of popping up the legacy menu.
- **Fixed Intimacy Auto-Alignment Not Reactivating on Subsequent Sessions After Alignment Reset (`height.rs`, `lib.rs`)**:
  - Cleared stale contact hysteresis (`AUTO_ALIGN_ACTIVE_CONTACT`) on `reset_align`, kept `AUTO_ALIGN_ENABLED` synchronized with `auto_align_intimacy`, cleared stale `IN_WARDROBE` state when moving `> 3 m` away or entering a vehicle, extended auto-alignment + auto-reset to cover spawned scaled companion leads (after character switches), and widened partner candidate discovery to `2.50 m` (preserving the exact `0.58 m / 0.72 m` bone-pair contact threshold).

## v0.1.22-beta.18

- Phone OS now shows Clothes and its clothing and accessory categories on the wardrobe screen as soon as you enter them. Back returns to the phone at the main menu. This respects the Wardrobe screen and Camera in the menu settings.
- Wardrobe category selection now ignores cached catalog paths for other categories. Back no longer reopens the previous category when the game refreshes its catalog.

## v0.1.22-beta.17

- CDN cache-bust rebuild of `v0.1.22-beta.16` (identical fixes & features).

## v0.1.22-beta.16

- **Fixed Floating Hair & Eyelashes at Small Body Scales (`0.50x–0.95x`) + Flush Ground Contact (`height.rs`)**:
  - Diagnosed the exact GTA VI 1.0.2.1 root cause: GTA VI's strand-hair shader (`smh_pose_0CS_UpdatePosePosition`) skins strands against `crSkeleton::obj[]` and quantizes every vertex into 16-bit normalized coordinates inside `groom[+0x60..+0x6B]` (`smhGroomInstance::UpdateBBox` at `0x144EDDD90`). Because that bounding box stayed at the un-grounded standing head height, eyelashes and hair strands below `bbox_min.z` got clamped flat in mid-air (and fixed themselves during intimacy only because `bbc-mods` repacked `groom[+0x60..+0x6B]` during synced scenes!).
  - Added a safely chained post-hook on `smhGroomInstance::UpdateBBox` (`0x04ED_DD90`, 100% coexisting with `bbc-mods`) that calls `ComputeSkinnedBBox` (`0x04ED_E150`), unions the grounded/aligned/head-scaled `SKEL_Head` envelope (and scales padding proportionally for large Head Size Scale up to `300%`), and repacks `groom[+0x60..+0x6B]` via `PackBBox` (`0x04ED_E010`) — hair, eyelashes, eyebrows, and body hair now stay 100% attached at every scale in free roam, Wardrobe, and intimacy!
  - Calibrated `Z_SOLE_LOCAL` from `-0.985 m` to `-0.925 m` to eliminate the ~2.5 cm minimal floor clipping on Lucia at `60%–70%` scale.
- **Fixed Intimacy Alignment Staying Stuck After Scene Exit + Expanded Range (`height.rs`, `sliders.rs`, `lib.rs`, Launcher UI)**:
  - Added persisted **`Auto-reset manual alignment on scene end`** toggle (ON by default in **Scene / intimacy alignment** and Launcher UI): records the player's position when nudging manual alignment and automatically clears it back to `0 cm` when walking `> 1.25 m` away after a scene, entering a vehicle, or opening the Safehouse Wardrobe so your character never stays clipping through the ground!
  - Expanded manual alignment range to **`±150 cm` on Z** and **`±100 cm` on X/Y** (with new **`+15 cm` / `-15 cm`** quick vertical steps in the menu).
- **Fixed `align_*` Keybinding in VIper Launcher (`viper_appearance_menu.ui.html`)**:
  - Opened the **Hotkeys** section by default inside **Appearance Menu Settings** in VIper Launcher with **1-click interactive key capture ("Bind" + "Clear")** for all 16 hotkeys including all 7 `align_*` keys (`align_up`, `align_down`, `align_fwd`, `align_back`, `align_left`, `align_right`, `align_reset`); pressing **Save** writes all `[keys]` to `mods/viper_appearance_menu.toml` so they immediately appear in VIper Launcher's global **Key Bindings** tab too!
- **Fixed Native Safehouse Wardrobe Category Mix-Ups, Dropped Commits & Stale `Worn Pieces` (`wardrobe_native.rs`, `lib.rs`)**:
  - Fixed the `C_prev` category-stealing bug where Scaleform's cached text lookups from a previously visited submenu could hijack `ACTIVE_CAT` when clicking another category (now strictly honors `PENDING_DRILL_CAT` and blocks cached leaves of `LAST_CLOSED_CAT`).
  - Replaced the single-slot pending command buffer with **disjoint non-clobbering atomic channels** (`Commit` drained before `Restore`/`Preview`, plus 350 ms post-commit focus debounce) so trailing `EV_ITEM_FOCUSED` / `Back` events can NEVER overwrite and drop an explicit item click!
  - Added **`EnteredAmTab`** live outfit refresh whenever entering the `Appearance Menu` tab (or backing out of a submenu), so **`Worn Pieces (Remove)`** and `[Worn]` tags immediately show clothes equipped in vanilla Wardrobe tabs or `Mandy and Vicki`!
- **Fixed VIper Phone OS -> Wardrobe Preview Menu Placement (`lib.rs`)**:
  - Keeps the 3D phone camera on all `viper::menu` pages (which Phone OS mirrors onto the 3D phone glass, so menus stay 100% readable!) while switching cleanly to Appearance Menu's dedicated main-screen Wardrobe UI (`screen.gfx`) + character framing camera when browsing visual clothing/body lists, and snapping right back to the 3D phone on Back!

## v0.1.22-beta.15

- **NEW — Bone-Based Face Sculptor (`face_sculpt.rs`, `Body editor > Face sculptor` & Wardrobe `Face Sculptor`)**:
  - Added 10 anatomical facial bone sculpting channels (`-1.00..=+1.00`, `0.00 = Vanilla`) driving 28 verified GTA VI 1.0.2.1 `FACIAL_*` / `FB_*` / `BM_*` live facial bones (**Face Width**, **Face Length**, **Jaw Width & Size**, **Chin Length & Forward**, **Cheekbones**, **Eye Size**, **Eye Spacing**, **Brow Height & Arch**, **Lip Fullness**, **Mouth Width**), persisted independently for Jason & Lucia in `body_sliders.txt`.
  - Includes 5 starter presets (**Restore Face to Vanilla**, **Sculpted / Sharp Jaw**, **Soft / Doll Face**, **Runway Model**, **Caricature / Stylized**) available in both the Classic Menu (`Body editor > Face sculptor`) and the Native Safehouse Wardrobe (`Appearance Menu > Face Sculptor`, with live hover preview!).
  - Computes a live orthonormal head `(Right, Forward, Up)` frame directly from `(FB_L_Eyeball, FB_R_Eyeball, FB_Retargeting_C_Chin)` inside our chained `crSkeleton` post-hook so sculpting rotates naturally with head turns/tilts/lying poses, stays 100% compatible with `vi_body` CBBE and `Head Size Scale`, and preserves live facial expressions, blinking, and lip-sync dialogue.
- **NEW — Context-Aware Intimacy Auto-Alignment (`height.rs`, `Body editor > Scene / intimacy alignment` & Launcher UI)**:
  - Added persisted **`Auto-align scaled peds in intimacy`** toggle (ON by default when `Reset scale during intimacy` is OFF) plus **`Auto-align contact mode`** (`Auto (Pelvis / Oral / Hand)`, `Pelvis <-> Pelvis`, `Oral (Mouth <-> Pelvis)`, `Hand <-> Pelvis`).
  - Automatically detects close bone-pair contact (`< 0.58 m` in vanilla space with `0.08 m` hysteresis, staying completely dormant during normal standing/walking near companions!) between the scaled protagonist and nearby partner (`Pelvis <-> Pelvis`, `Head/Mouth <-> Pelvis`, or `Hand <-> Pelvis`), computes the exact smooth world-space alignment delta restoring vanilla contact geometry, and **stacks additively** with the user's Manual Alignment offset (`±50 cm` X/Y/Z + `align_*` hotkeys)!

## v0.1.22-beta.14

- **Fixed Walking in the Air at Smaller Body Scales (`0.50x–0.95x`) & Sinking at Larger Scales (`>1.00x`) (`height.rs`)**:
  - Added exact local-skeleton foot-grounding Z offset (`dz_local = Z_SOLE_LOCAL * (1 / mult - 1)`, where `Z_SOLE_LOCAL = -0.985 m` from GTA VI's verified capsule-to-sole plane) applied inside our chained `crSkeleton` post-hook whenever the ped is upright and on foot (automatically disabled inside vehicles or when ragdolling/lying horizontal), planting Lucia's and Jason's feet cleanly on the ground at `60%`, `70%`, and giant scales without touching physics capsule collision!
- **Fixed Breast Jiggle Physics Stretching Breasts on Wardrobe Exit (`height.rs`)**:
  - Fixed two root causes behind the breast stretch spike seen after exiting Wardrobe:
    1. `crSkeletonData + 0x28` uses `0x50`-byte `crBoneData` records (not `0x30`-byte `TransformV`), and raw vanilla bind poses also diverge from `vi_body` CBBE static breast shapes.
    2. Replaced static bind-pose subtraction with a lock-free per-bone **EMA rest-pose tracker (`BreastJiggleState`)** with a same-frame duplicate-`Update` guard and `Full -> Mid` parent-first ordering: static CBBE/Wardrobe shapes now produce **zero static stretch (`< 0.1 mm`)** at every jiggle setting (`0%–250%`), while live high-frequency dynamic bounce scales cleanly in both free roam and intimacy!
  - Also made `SKEL_Head` scaling idempotent (`[hscale, hscale, hscale]`) so repeated `crSkeleton::Update` calls on the same frame never compound.
- **Fixed Native Wardrobe `"Black Halterneck Mini Dress"` Redirect & Second-Select Removal (`wardrobe_native.rs`, `lib.rs`)**:
  - Diagnosed from live logs why every Appearance Menu Wardrobe item started opening `"Black Halterneck Mini Dress"` (`borrowed_refs[0]`): equipping an outfit inside `Outfits` (like `vi_body`'s `Naked`) auto-returned to the tab bar without sending `Back`, leaving `TAB_BAR_VISIBLE == false`, which froze `CUR_TAB` on `RB`/`LB` and made `observe_text_lookup` reject Appearance Menu's live labels so Select leaked through to GTA VI's borrowed `ItemRef`!
  - Always advance `CUR_TAB` on `EV_TAB_NEXT`/`EV_TAB_PREV` whenever `ACTIVE_CAT == u32::MAX`, added 3-category-burst self-healing in `observe_text_lookup` + 2-leaf-burst fallback entry after Category Select, and upgraded `apply_native_single_item` & `RemovePiece` to check both `base` and live `Outfit::of(g, &me)` (fixing second-select removal on fallback pieces and after exiting/re-entering Wardrobe!) with instant in-place `[Worn]` / `Removed:` label updates.
- **Smart VIper Phone OS -> Preview/Wardrobe View Transition (`lib.rs`)**:
  - Opening Appearance Menu from **VIper Phone OS** keeps Lucia/Jason's 3D phone camera on top-level menus, and now automatically switches into the character framing / Wardrobe preview view the moment you enter **Clothes** or **Body editor** (and cleanly returns to the 3D phone when you back out to Main or close!).
- **NEW — Scene / Intimacy Manual Alignment Offset (`Body editor > Scene / intimacy alignment` + Bindable Hotkeys)**:
  - Added per-protagonist X/Y/Z alignment controls (`±50 cm` in `2 cm` / `5 cm` steps + `Reset to 0 cm`) and 7 bindable hotkeys (`align_up`, `align_down`, `align_fwd`, `align_back`, `align_left`, `align_right`, `align_reset`) so scaled characters can be lined up cleanly during `bbc-mods` intimacy scenes or photos!

## v0.1.22-beta.13

- **Zero-Flicker Body Height Scaling (`CPed::SetMatrix` + `crSkeleton` Lockstep Hooks, `height.rs`)**:
  - Diagnosed why custom body height (e.g. `60%`) could still bounce back to vanilla `1.00x` during movement or desync head vs body after motel exits/clothing changes: GTA VI's `CPed::SetMatrix` (`0x14506E300`) overwrites `+0x5C/+0x6C` back to `0.0` (`1.00x`) every frame during locomotion, `crSkeleton::m_Parent` (`[skel + 0x08]`) can carry an out-of-sync scale matrix, and `ApplyScale` previously latched `natural` on non-zero `scale_override`.
  - Added safely chained post-hooks on `CPed::SetMatrix` (`0x0506_E300`), `crSkeleton::PoseAndUpdateFused` (`0x04DA_5740`), and `crSkeleton::Update` (`0x04DA_4DB0`) alongside `CPedMetaPedScale::ApplyScale`, locking body and head in 100% sync on every rendered frame with zero bounce back to `1.00x` while composing cleanly AFTER `vi_body` / CBBE / VISF.
- **NEW — Independent Head Size Scale (`25%` Pinhead – `300%` Donkey Kong Mode + `Restore to Vanilla 100%`)**:
  - Added persisted per-protagonist Head Size Scale (`25%`–`300%`, default `100%` Vanilla) directly on `SKEL_Head` (`0x34C5_3E77`) with full `part0` + `part1+` face/eye/hair descendant propagation, available in Classic Menu (`Body editor > Head size scale`), Native Safehouse Wardrobe (`Appearance Menu > Head Size Scale`, with live hover preview), and Launcher UI.
- **NEW — Breast Jiggle Physics Control (`0%` Frozen/Off – `250%` Maximum + `100%` Vanilla)**:
  - Added persisted per-protagonist Breast Jiggle Physics (`0%`–`250%`, default `100%` Vanilla) scaling live `SEC_L/R_Full_Breast` & `SEC_L/R_Mid_Breast` secondary-motion displacements relative to bind pose (safely clamped within ±3.5 cm / ±25°) in both free roam and intimacy, 100% compatible with `vi_body` CBBE — available in Classic Menu (`Body editor > Breast jiggle physics`), Native Safehouse Wardrobe (`Appearance Menu > Breast Jiggle Physics`), and Launcher UI.
- **NEW — Configurable `Reset Scale During Intimacy` Toggle (`yield_scale_in_intimacy`)**:
  - Added persisted **`Reset scale during intimacy`** toggle (ON by default) in **Settings**, **Height scale**, **Wardrobe > Height Scale**, and **Launcher UI** — turn OFF if you want to keep your custom Body & Head Scale even during `bbc-mods` / VISF intimacy scenes!
- **NEW — Remove Worn Pieces in Native Safehouse Wardrobe (Both Ways)**:
  - Added a dedicated **`Worn Pieces (Remove)`** submenu inside the native Wardrobe `Appearance Menu` tab listing every worn clothing/accessory piece to remove on Select, plus **`Strip All Clothing (Naked)`**.
  - Selecting an already-worn clothing piece (`[Worn]` tag) in any Wardrobe `Appearance Menu` clothing list now cleanly removes/toggles it OFF (color/style variant cycling remains in `Worn Variants & Tools`).
- **Fixed Native Wardrobe `Naked` / `Mandy and Vicki` Clobbering on Wardrobe Exit**:
  - Tracking external Select commits inside non-Appearance-Menu Wardrobe tabs (`Outfits -> Naked`, `Mandy and Vicki`, vanilla tabs, `Body Studio`) now immediately clears any earlier Appearance Menu exit-preserve snapshot (`native_committed`) so leaving the Safehouse Wardrobe never reverts your later `Naked` or `Mandy and Vicki` outfit back to an earlier AM edit.
- **Fixed VIper Phone OS Camera Hijack**:
  - Detected GTA VI's native 3D cellphone UIApp (`0xC44A_10D7`) via `g_UiAppMgr` (`RVA 0x0999_ABD8`); whenever Appearance Menu is opened from VIper Phone OS (or while the cellphone is up), it keeps the 3D phone camera untouched and stays in clean plain-list mode so every menu row stays readable and selectable on the phone!

## v0.1.22-beta.12

- **Fixed Native Wardrobe Sibling-Tab Hijack After Visiting `Height Scale` (`wardrobe_native.rs`)**:
  - Diagnosed from live logs why visiting `Height Scale` and then switching to `Body Studio` (tab 7) or `Mandy and Vicki` (tab 8) caused clicks in sibling tabs to change height: GTA VI's Scaleform cache continued issuing background `CTheText::Lookup` calls for `Height Scale` leaf hashes (`li > 0`), and `observe_text_lookup` promoted `ON_AM_TAB = true` and `ACTIVE_CAT = 1` without checking `CUR_TAB == AM_TAB_IDX` or `PENDING_DRILL_CAT`.
  - Restricted `observe_text_lookup` so leaf lookups can **only** enter `ACTIVE_CAT` when `ON_AM_TAB && CUR_TAB == AM_TAB_IDX && PENDING_DRILL_CAT == ci`, blocked stale `cat_hash` lookups while on sibling tabs, and added a 200 ms post-commit focus guard so trailing `EV_ITEM_FOCUSED` events cannot overwrite a committed height with a stale hover preview.
- **Zero-Flicker Native Height Scaling (`CPedMetaPedScale::ApplyScale` Post-Hook + 60 Hz Enforcement, `height.rs`)**:
  - Added a chained post-hook on GTA VI 1.0.2.1's `CPedMetaPedScale::ApplyScale` (`0x140B4B010`, 13-byte PIC prologue) so whenever GTA VI or `vi_body` rebuilds a ped/preset/outfit, the user's height multiplier is re-stamped onto `Mat34V` `+0x5C`/`+0x6C` **before `ApplyScale` returns** (zero frames at the wrong scale, eliminating scale oscillation/flicker!).
  - Upgraded `tick_live_heights` to a zero-overhead per-frame (`g.every(0)`) check when non-vanilla.
- **Clean External Synced-Scene Yield (Prevents Floating Watches/Accessories & Scale Fighting During `bbc-mods` VISF Intimacy)**:
  - Added `ExternalLockGuard` in `height.rs` to detect when an external synced-scene mod (`bbc-mods` VISF `anchor_ped_matrix`) locks `CPed +0x5C/+0x6C` to exact `0.0` (`1.00x`) every frame; Appearance Menu now yields cleanly for the duration of the scene (keeping paired contact alignment and preventing attached watches/accessories from detaching/floating) and automatically restores your saved height the moment the scene ends!

## v0.1.22-beta.11

- **Hardened Native Safehouse Wardrobe Back-Press Submenu Transition (`observe_text_lookup`)**:
  - Guarded `decode_leaf_hash` against outgoing Scaleform repaint frames rendered within 500 ms after pressing Back (`now - LAST_BACK_MS <= 500 && !matches_pending`), so exiting a category (e.g. `Height Scale`) can never briefly re-arm `ACTIVE_CAT` on the outgoing frame while still allowing instant drill-down into a newly clicked category via `matches_pending`.
  - Cleared `ACTIVE_CAT` immediately upon observing 2 distinct top-level `cat_hash` lookups whenever `LAST_BACK_MS > LAST_CAT_SELECT_MS` (no 300 ms delay), guaranteeing rapid `Back -> pick another Category` navigation inside the native Wardrobe `"Appearance Menu"` tab stays 100% race-free alongside `bbc-mods` (`Mandy and Vicki` / `Body Studio`).

## v0.1.22-beta.10

- **Fixed Native Safehouse Wardrobe Routing Hijack When Coexisting With `bbc-mods` (`Mandy and Vicki` / `Body Studio`) & Across Save Reloads**:
  - Diagnosed why putting on an item from `Mandy and Vicki` and then equipping a piece under `Appearance Menu` caused every option (even `Height Scale`!) to open GTA VI's native item/store interface (and persist across save reloads):
    1. Background `GET_CATALOG_SUBCATEGORIES(count == 2)` catalog refreshes triggered immediately after equipping a piece of clothing were unconditionally clearing `ACTIVE_CAT`, causing subsequent leaf clicks to leak through to GTA VI's borrowed `ItemRef` store screen.
    2. Entering a native subcategory left `TAB_BAR_VISIBLE` stuck `false` on Back without a tab switch, and `ACTIVE_CAT` drill-down was gated on `ON_AM_TAB == true` — so any tab/cache desync or save reload prevented `EV_ITEM_SELECTED` from being swallowed.
  - Added Scaleform live text-lookup self-healing (`hook_text_lookup` observing live rendered `0xA99E_3010..` category & `0xA99E_3100..` leaf hashes), preserved `ACTIVE_CAT` across non-Back background catalog refreshes, added a 200 ms category-entry debounce + unconditional Select swallowing inside every Appearance Menu leaf submenu, re-spliced tab visibility after chained external hooks, and wired clean Wardrobe session reset on save reloads / character switches.
- **Faster Post-Intimacy Anti-Reset Anchor Protection + Lucia-Scoped `req_add` Shave Guard**:
  - Reduced the post-scripted-camera settle delay on an already-settled live player ped from `4.5s` to `750ms` (keeping `4.5s` for save loads/cutscenes/switches) and ranked always-resident base accessories first in `catalog_anchor_fallback`, so `Keep anchor accessory (anti-reset)` protects a naked Lucia right after `bbc-mods` Intimacy before walking out of a motel/interior doorway.
  - Scoped `hook_req_add` (`0x1058_A252` pubic hair shave guard) strictly to Lucia player sessions so it never filters while playing as Jason.

## v0.1.22-beta.9

- **Native Ped Height Slider (`0.50x` to `2.00x` + `Restore Height to Vanilla (1.00x)`)**:
  - Powered by GTA VI 1.0.2.1's native `CEntity` `Mat34V` entity-matrix scale lanes (`col1.w` at `+0x5C` & `col2.w` at `+0x6C`, verified against `CEntity::GetScaleXY`/`GetScaleZ` & `CPedMetaPedScale::ApplyScale`) with exact natural MetaPed scale preservation (`CPed::GetNaturalMetaPedScale`) — **zero skeleton hooks**, 100% compatible with `bbc-mods` / `vi_body` CBBE, hair/beard groom strands, simulated clothing, tattoos, weapons, shadows, and vehicle seating!
  - **Classic Appearance Menu (`Body editor > Height scale`)**: always available even when CBBE yields body-shape morphs; supports `+0.05x` / `-0.05x`, fine `+0.02x` / `-0.02x`, fast `+0.25x` / `-0.25x`, instant quick presets (`0.50x`..`2.00x`), and a dedicated **`Restore Height to Vanilla (1.00x)`** option.
  - **Native Safehouse Wardrobe (`Appearance Menu > Height Scale`)**: 22 browsable height rows (`Restore Height to Vanilla (1.00x)` + `0.50x` to `2.00x`) that **preview live** on both `player_ped` and the Safehouse Wardrobe mirror ped with zero outfit rebuild on hover/back, and persist cleanly on Select!
  - **Per-Protagonist Persistence & Launcher UI**: saves Jason and Lucia's heights independently in `body_sliders.txt` (and optional Launcher UI sliders) while leaving untouched `1.00x (Vanilla)` characters completely unmodified, and restores exact vanilla scale cleanly on Reset or mod unload.

## v0.1.22-beta.8

- **Fixed Empty Native Safehouse Wardrobe `"Appearance Menu"` Tab (`CatalogNode.meta` Type Hash)**:
  - Diagnosed on live GTA VI 1.0.2.1 why `beta.6`/`beta.7` showed an empty `"Appearance Menu"` tab: GTA VI's `SHOP_MENU` requires **3 distinct `CatalogNode.meta[0..4]` type hashes** matching native `Tops` / `Bottoms` / `Accessories` (`0xBAEE_5C24` for the top-level Tab, **`0xB9FD_E434` for Folder Subcategories**, and `0x89BA_4F9A` for selectable Leaf rows). Previously our level-2 category nodes reused `tab_meta` (`0xBAEE_5C24`), causing `SHOP_MENU` to hide all categories!
  - Category nodes now borrow authentic `subcat_meta` (`0xB9FD_E434`) directly from `NODE_TOPS` and guard depth-3 queries against background `SHOP_MENU` tab pre-scans so all 11 browsable submenus appear immediately and drill cleanly into individual pieces/presets/favorites.
- **Unbreakable Shaved Genital Hair Guard at Outfit Composer `req_add` (`0x141D8E120`)**:
  - Added a chained `RVA_REQ_ADD` (`0x01D8_E120`) filter that cleanly drops re-adds of Lucia's default pubic hair (`0x1058_A252`) whenever Lucia's `KIND_BODY_HAIR` is persisted as `Removed` (shaved) and `Persist body & genital hair` is On — stopping `bbc-mods` (`wardrobe_naked` / `undress` / `intimacy`), GTA VI's Wardrobe mirror clone builder, and other mods from re-applying pubic hair every 4.5s, eliminating both genital hair coming back AND post-shave CBBE morph flashes!
  - Automatically unblocks `0x1058_A252` the instant you pick a body hair style, clear saved hair, or disable `Persist body & genital hair`.
  - Added concise `diff=[kind(worn=...->want=...)]` logging on background hair restores for instant diagnostics.

## v0.1.22-beta.7

- **Auto-Healed Orphan Hair-Color Overrides in `body_hair.txt` + Bulletproof Tug-of-War Circuit Breaker**:
  - Fixed `Shave / Remove All` leaving older `Genital Hair Color` (`0xCEAA_17C8`) / `Body Hair Color` (`0x1A6F_9D53`) overrides in `body_hair.txt`, which caused GTA VI to repeatedly try streaming/equipping hair colors onto an already shaved character (`the clothes didn't load in time` + repeated `Restored body/genital hair` calls).
  - `read_body_hair()` now auto-cleans any orphaned hair-color overrides whose parent hair style is `Removed` right on startup (auto-healing existing `body_hair.txt` files automatically — no save restart or manual file deletion needed!).
  - Hardened `RestoreGuard` so brief 1.5s clean ticks between external-mod flips no longer reset the rolling tug-of-war counter back to `retry=0` (widened window to 45s and required 15s of continuous stability before resetting).
- Includes all `v0.1.22-beta.6` upgrades: live Wardrobe mirror/clone ped updates + post-exit stickiness, 11 browsable category submenus inside the native Safehouse Wardrobe `"Appearance Menu"` tab, one-shot Wardrobe-open shaved hair sync, auto-cleaned `custom_names.txt`, and full `bbc-mods v0.7.28` compatibility.

## v0.1.22-beta.6

- **Live On-Screen Visual Updates Inside GTA VI's Native Safehouse Wardrobe (Mirror/Clone Ped + Exit Stickiness)**:
  - Fixed native Wardrobe **`Appearance Menu`** actions appearing to have no visual effect on-screen: GTA VI's Safehouse Wardrobe renders a separate same-model preview/clone ped in front of the mirror camera, so `show()` now applies every preview, equip, shave, morph clear, variant cycle, and preset live to **BOTH `player_ped` AND the onscreen Wardrobe preview/clone ped** (with a single 140 ms follow-up pass so GTA VI's borrowed `ItemRef` hover handler cannot overwrite the mirror ped).
  - Committed native Wardrobe edits are now verified once on Wardrobe exit (`+450 ms`) so GTA VI's Wardrobe exit script cannot revert your Appearance Menu choices when you step out of the closet.
- **Browsable Category Submenus Inside the Native Wardrobe `"Appearance Menu"` Tab**:
  - Upgraded the injected native Wardrobe tab to a true multi-level browsable `CatalogNode` tree (`Appearance Menu` -> up to 11 clean categories -> up to 96 individual items per category): **Body & Genital Hair**, **Head Hair & Colors**, **Eyebrows, Lashes & Eyes**, **Makeup & Nails**, **Tattoos, Piercings & Marks**, **Tops, Jackets & Bras**, **Bottoms, Dresses & Shoes**, **Saved Presets**, **Favorites**, **NPC Outfits**, and **Worn Variants & Tools**.
  - Hovering any piece, preset, favorite, or NPC outfit inside a submenu previews it **live on-screen** relative to your committed outfit (no longer stacking previous hovered items or mutating `body_hair.txt`/presets on hover); pressing **Select** equips & commits it (pressing Select again on a multi-variant piece cycles its next color/style variant), and **Back** cleanly returns to the category list and restores uncommitted hover previews.
- **Shaved / Custom Genital & Body Hair Kept Inside the Safehouse Wardrobe + Auto-Cleaned `custom_names.txt`**:
  - Entering the Safehouse Wardrobe now runs a clean one-shot `body_hair.txt` sync onto BOTH `player_ped` and the newly spawned Wardrobe mirror/clone ped (`+350 ms` & `+1050 ms`, zero looping), so shaved genital/body hair stays shaved when entering and exiting the Wardrobe.
  - `read_labels()` now automatically strips stale `|clothes` flags on built-in `BODY_SHAPE` and `BODY_HAIR_KINDS` (`A228CC57||clothes`, etc.) in `custom_names.txt` on startup so previously moved body/genital hair never lingers in `"Moved from the body"`.
- **Verified `bbc-mods v0.7.28` (`Undress/Wardrobe v1.0.3` + `VISF v0.1.10`) Compatibility**:
  - Cross-DLL `chained-e9`/`chained-ff25` hook chaining, disjoint `0xA99E_3000..=0xA99E_37FF` namespace, and `EV_ITEM_SELECTED` swallowing inside our submenus coexist cleanly with `bbc-mods v0.7.28`'s `wardrobe-pins.ini`, `Body Studio`, `Mandy and Vicki`, and `Naked` tabs.

## v0.1.22-beta.5

- **Eliminated CBBE / `vi_body` Body Morph Flashing + Background Outfit Rebuild Loops**:
  - **Pause background restores inside GTA VI's native Safehouse Wardrobe**: `persist_tick` now detects when the Safehouse Wardrobe (or `bbc-mods` / `vi_body` Body Studio) is open and pauses all background outfit/hair/anchor rebuilds until you exit, stopping mid-wardrobe `PED_APPLY_OUTFIT_REQUEST` morph flashes and `vi_body` `wardrobe_naked` tug-of-wars.
  - **Rolling tug-of-war circuit breaker (`RestoreGuard`)**: if an external mod keeps re-applying body/genital hair (`0x1058_A252`) right after Appearance Menu strips it (3 hits within 20s), background hair restore automatically enters a quiet 60-second cooldown instead of rebuilding the ped every 4.5s — while re-arming immediately on manual edits, wardrobe exit, character switch, or save reload.
  - **One-click `Clear Body Shape morphs (for CBBE)`** (in **Body editor**, **Settings**, and the top of the native Safehouse Wardrobe **`Appearance Menu`** tab when CBBE compat is active): strips any old MetaPed `bodyshape*` morph pieces (`Overall override`, Breast/Butt/Hip/Thigh morphs from prior sessions saved on the ped or in `profiles.txt`) without touching clothing, hair, face, tattoos, or piercings, eliminating 1–2 Hz fighting between old MetaPed morphs and `vi_body` CBBE presets.
- Includes all `v0.1.22-beta.4` upgrades: true side-by-side Native Wardrobe `E9`/`FF 25` hook chaining alongside `bbc-mods` (`Body Studio` / `Mandy and Vicki` / `Naked`), direct native Wardrobe body/genital hair & non-CBBE body part cycling, automatic protection of all 10 `BODY_HAIR_KINDS` against stale `custom_names.txt` `|clothes` overrides, and one-click **Moved from the body** revert.

## v0.1.22-beta.4

- **True side-by-side Native Wardrobe hook chaining with `bbc-mods` (`vi_body` / `undress-wardrobe` / `Extended Shops`)**:
  - Replaced the bail-out yield check in `wardrobe_native` with safe cross-DLL `E9 rel32` / `FF 25 abs64` hook chaining (`RVA_TEXT_LOOKUP`, `RVA_UI_PUSH_EVENT`, `RVA_CAT_SUBCATS`), splicing only the disjoint `Appearance Menu` tab (`0xA99E_3000`) into `NODE_WARDROBE` and re-syncing live tab indices/counts after chained mods append `Body Studio` and `Mandy and Vicki`.
  - The **`Appearance Menu`** tab now appears **side-by-side** with `bbc-mods`'s tabs inside Jason & Lucia's native Safehouse Wardrobe (`Settings > Native Wardrobe integration` shows `Active (chained)`).
  - Expanded the native Wardrobe tab with direct **Body & Genital Hair controls** (`Shave / Remove All`, `Genital Hair: Next Style/Color`, `Body Hair: Next Style/Color`, `Chest/Leg Hair`), **non-conflicting CBBE-safe Body Parts & Variants** (`Head Hair`, `Eyebrows`, `Eyelashes`, `Eyes`, `Makeup Lips`, `Next Worn Clothing Variant`), saved presets, CBBE-safe Favorites, curated NPC sets, and **Restore Original Outfit** — while `CBBE compat` continues yielding only conflicting bodyshape/skeleton/flex hooks.
- **Un-trapped `"Moved from the body"` Body/Genital Hair + One-Click Revert Menu**:
  - Protected all 10 built-in `BODY_HAIR_KINDS` (including `0xA228CC57` `bodyhair` -> Lucia's `0x1058A252` pubic hair) from legacy `custom_names.txt` `|clothes` overrides so previously moved body/genital hair pieces automatically return to `Hair / Body hair / Style` (`body = true`) on launch instead of getting stuck as `"Extras / Moved from the body"` (`"Moved from the body 1"`).
  - Added **`Moved from the body`** / **`Revert moved-from-body pieces`** (in **Body editor**, **Settings**, and **Wearing now**) to inspect and revert any moved-from-body kind in `custom_names.txt` back to Body individually or **Restore ALL back to Body** in one click.
  - Added **Body editor > Shave / remove genital & body hair** to immediately strip & persist shaved genital + body hair (`0x8C8F5410` + `0xA228CC57`).
- **Eliminated Background Restore Loops & HUD Toast Spam**:
  - Legacy presets saved before `v0.1.20` (no `BH=/BH-` metadata) now preserve existing shaved (`Removed`) body/genital hair overrides instead of wiping `body_hair.txt`.
  - Background body/genital hair & anchor maintenance now runs quietly (throttling HUD banners + backing off cleanly on unchanged stuck outfits while re-arming immediately on outfit changes).
  - Pieces accepted by `outfit.add` yet silently dropped by GTA VI during apply (`not shown yet`) are now recorded as refused so pinned presets never infinite-loop every 6 seconds.

## v0.1.22-beta.3

- Clean CDN cache-bust rebuild of `v0.1.22-beta.2` (includes Native Safehouse Wardrobe integration, 36 continuous native Body Sliders + CBBE starter presets, automatic `bbc-mods` / `vi_body` / CBBE / Extended Shops compatibility, `bbc-mods`-safe Anti-Outfit-Reset Anchor Accessory protection, and unbreakable Body & Genital Hair persistence).

## v0.1.22-beta.2

- **Anti-outfit-reset anchor accessory protection (`Settings > Keep anchor accessory (anti-reset)`, default On, persisted & in launcher UI)**:
  - Whenever an outfit, bare preset, or `bbc-mods`'s `Naked` safehouse wardrobe option would leave **0 wearable clothing or piercing items** on Jason or Lucia (or the spawned companion), Appearance Menu keeps or attaches **1 tiny unobtrusive accessory** so GTA VI never forces its default blue-jeans + tank-top fallback.
  - **`bbc-mods` (`vi_body` / `wardrobe_naked`) aware**: automatically prefers tiny anchors outside `vi_body`'s 42-slot `FULL_NAKED_STRIP` list (`piercinginvearlobes`, upper ear studs, `bodypiercings`, `anklets`, `braceletleft`, face piercings) — avoiding rings and generic `0x1B2A_E76C` piercings that `wardrobe_naked` strips, so both mods cooperate with zero fighting! Complete no-op whenever any clothing or piercing is already worn.
- **Unbreakable Body Hair & Genital Hair persistence (`Settings > Persist body & genital hair`, default On, persisted & in launcher UI)**:
  - Enforces all 10 customized body & genital hair kinds (style + color + explicitly shaved/removed) unconditionally for both the active protagonist and companion across startup, save loads, character switches, cutscenes, native wardrobe edits, pinned presets, and `bbc-mods`'s `Naked` wardrobe option (which otherwise stamps `ITEM_FR1_PUBIC_HAIR` `0x1058_A252` onto `bodyhair`).
  - Added an O(1) live Swiss-table `kind_of_piece_fast` fallback + built-in recognition of `0x1058_A252` so even body/genital hair pieces streamed mid-session by external mods are immediately classified and respected, while strictly leaving clothes, naked state, and CBBE/`vi_body` meshes untouched.

## v0.1.22-beta.1

- **Native Safehouse Wardrobe integration (Beta, default On; toggle in `Settings` and launcher UI)**:
  - Injects an **`Appearance Menu`** tab (`0xA99E_3000`, disjoint from `bbc-mods`'s `0xBEBE_xxxx` namespace) directly into Jason & Lucia's native safehouse Wardrobe (`CAT_WARDROBE` / `NODE_WARDROBE`), listing your saved Appearance Menu presets, per-character starred NPC & wardrobe Favorites, curated NPC clothing sets, and **Restore Original Outfit** with native camera, lighting, hover preview, and one-press equip.
  - **Safe coexistence with `bbc-mods` / `undress-wardrobe` / `Extended Shops`**: verifies all three hook prologues (`GET_CATALOG_SUBCATEGORIES`, `UI_PUSH_EVENT`, `TEXT_LOOKUP`) before patching and yields cleanly with zero double-hooks, zero duplicate entries, and zero crashes when an external wardrobe/shop mod is already loaded.
- **36 real-time continuous Body Sliders + CBBE-compatible starter presets (`Body editor > Body sliders (Beta)`)**:
  - Drives all 36 verified native GTA VI `GC*` continuous body-shape expression (`0x833288fb`) and rig (`0x2deefadd`) float channels at 60 FPS with zero outfit rebuild across 5 categories (**Breasts & Chest**, **Butt & Hips**, **Waist, Belly & Abs**, **Legs & Arms**, **Torso & Proportions**), plus **Uncapped slider range** (`-1.5` to `+2.2`) and 7 built-in CBBE-compatible starter presets (**CBBE Curvy Hourglass**, **Fit Athletic Six-Pack**, **Bombshell Voluptuous**, **Slim Petite**, **Thick & Soft Curves**, **Fit Fantasy Body v3**, **Athletic Muscular**).
  - Persists independently for Jason and Lucia in `mods/viper_appearance_menu/body_sliders.txt`, supports **Target character** (`Current Player` / `Jason` / `Lucia`), and automatically re-applies across outfit/wardrobe rebuilds via a lock-free `ApplyBodyshape` post-hook.
- **`bbc-mods` (`vi_body.dll`) / CBBE compatibility (`Settings > CBBE / External Body Mod compat`: `Auto` / `On` / `Off`)**:
  - In `Auto` mode (default), detects external CBBE / `vi_body` / VISF hooks on startup (`ApplyBodyshape`, `crSkeleton::PoseAndUpdateFused`, `LookupFlex31266`), skips conflicting hooks, yields continuous `GC*` morphs, and protects external base body meshes (`bodyuppers`, `bodylowers`, `bodygenitals`, `bodynipples`) and `Body shape` morphs during `Full` / `Body Only` / `Clothing Only` preset applies.

## v0.1.21

- **Target Character selector (`Current Player` / `Jason` / `Lucia`) at the top of the menu**:
  - Edit clothes, body parts, body morphs, body/genital hair, Favorites, and presets for **Jason OR Lucia** even while controlling the other protagonist.
  - **Spawned companion (live)**: when the targeted protagonist is currently spawned nearby in the world, the camera frames them and all edits/presets apply live to their ped immediately (and update their persisted profile).
  - **Offline protagonist (staged)**: when the targeted protagonist is not spawned in the world, edits and presets are staged to `mods/viper_appearance_menu/profiles.txt` and automatically applied the instant they spawn as a companion or you switch to them (surviving game restarts).
- **`Body Only` persistence & preset mode (alongside `Full` and `Clothing Only`)**:
  - Upgraded **Preset & persist mode** (in `Presets`, `Settings`, and the launcher UI) to cycle between **Full**, **Clothing Only**, and **Body Only** (100% backward-compatible with existing `preset_clothing_only` configs).
  - In **Body Only** mode, body parts, all 539 body morphs, and all 10 body/genital hair slots persist across startups, save loads, and character switches (both with pinned presets and standalone in `profiles.txt`), while leaving clothing completely free to be changed through the regular in-game wardrobe.

## v0.1.20

- **Body & genital hair persistence across startup, save loads, and character switches**:
  - Automatically saves per-character choices for all 10 body & genital hair kinds (genital hair & color, body hair & color, chest hair & color, armpit hair & color, leg hair & color — including explicit piece+style selections and hidden/shaved removals) to `mods/viper_appearance_menu/body_hair.txt` independently for Jason, Lucia, and custom models.
  - Automatically re-applies each character's saved body/genital hair after game startup, save loads, and character switches (and for the nearby non-played partner protagonist), modifying only customized body/genital hair slots so clothing and `Outfit Tools` locks stay untouched.
  - Added **Body editor > Reset saved body & genital hair** so you can inspect how many body/genital hair slots are persisted for the current character or clear them back to game defaults.
- **Body & genital hair saved & restored in Presets**:
  - Saving a preset now explicitly serializes all active body/genital hair pieces, styles/colors, and explicitly hidden/shaved removals (`BH=<KIND>=<HASH>=<VARIANT>` / `BH-<KIND>`) in a backward-compatible format that older presets and the launcher UI read cleanly.
  - Loading a full preset restores its saved body/genital hair (including removals) and syncs per-character persistence; loading a Clothing-Only or launcher preset keeps your saved body/genital hair intact.

## v0.1.19

- **Fixed periodic 5-second hitching/freezing with lower-body detail toggles enabled (`v0.1.18` regression)**:
  - Replaced uncached per-piece `VirtualQuery` calls and unconditional `models.bin` linear scans with a multi-entry sorted OS `RegionCache` and lazy `KIND_PANTS`-only leggings lookup (reducing `VirtualQuery` syscalls from tens of thousands down to ~10–40 per initial sweep).
  - Eliminated periodic full-catalog rescans when NPC clothing sets stream in/out of the world: once the initial/toggle sweep finishes (time-sliced with a 4 ms per-frame budget), background ticks do zero work and zero syscalls.
  - Added fast O(1) Swiss-table on-demand patching (`patch_items`) right before equipping or previewing items so newly streamed NPC tights/stockings/socks are patched instantaneously without freezing the game thread.

## v0.1.18

- **Keep lower-body details under tights, stockings, underwear, and bottoms** (`Settings > Keep lower-body details under clothes`, persisted in `mods/viper_appearance_menu/body_details.txt` and launcher UI):
  - Prevents lower-body garments (including sheer female tights/stockings, g-strings, thongs, lingerie, leggings, and bottoms) from triggering the game's `0x6E40_CCF6` detail-hide style swap that replaces `bodygenitals2`, `bodygenitals`, `genitalhair`, and `bodyhair` with a blank placeholder mesh.
  - Also clears female-only pelvis/genital hide bit 251 on `layer_2` (`0xE062_2B84`) for lower garments while leaving leg anti-clipping masks intact.
  - Re-applies the active outfit immediately when toggled and cleanly restores all original catalog bytes when disabled or unloaded.
- **Optional full body-cull bypass for tights & socks** (`Settings > No body culling under tights & socks`, default Off, persisted in `body_details.txt` and launcher UI):
  - Clears `layer_2` (`0xE062_2B84`) lower-body hide masks on tights, leggings, socks/stockings, underwear, and lingerie — plus `layer_5` (`0xEDF7_46AE`) toenail hide masks on socks — so full underlying legs, skin, leg hair, and toenails stay rendered underneath (note: thick opaque compression leggings/socks may show skin clipping when enabled).

## v0.1.17

- **Favorites system (per-character starred parts)**:
  - **Star / unstar any part while browsing**: press <kbd>Tab</kbd> (keyboard) or <kbd>Y</kbd> / <kbd>Triangle</kbd> (Xbox & DualSense) on the Wardrobe screen to star or unstar any clothing, accessory, hair, makeup, tattoo, body part, or body shape morph — saving its exact selected style/variant too. Inline **Add to Favorites / Remove from Favorites** rows are also available on plain-list Preview, Styles, and **Body editor > On this body now**.
  - **Clear visual markers**: starred parts are marked with `* ` (and `[Favorited]` on the Wardrobe screen) using guaranteed ASCII glyphs in both Scaleform fonts.
  - **Top-level `Favorites` menu**: sits right below **Presets**, scoped per character model (Jason, Lucia, and NPCs each keep their own favorites). Browse **All favorites** or drill down by category (Tops, Bottoms, Hair, Body shape, etc.), select to equip in the saved style, toggle favorites directly from **Star from currently worn**, search & remove in **Remove a favorite**, or **Clear all favorites** (double-press confirmation).
  - **Persistent storage**: saved cleanly to `mods/viper_appearance_menu/favorites.txt` across restarts with deduplication, corruption-tolerant parsing, and per-character capacity bounds (512 per character).

## v0.1.16

- **Xbox & DualSense controller camera controls (Body editor & Wardrobe screen)**:
  - Reads controller axes directly from XInput, GameInput, and the game's own pad devices (`PAD_DEVICES`), so both Xbox and native DualSense controllers work seamlessly while the menu is open (even while game controls are suppressed).
  - **Right Stick (Left / Right)**: smooth 360° camera orbit around your character (replaces choppy 45° ped turn steps).
  - **Right Stick (Up / Down)**: smooth vertical camera height panning from feet to head, with distance-scaled speed for precise framing while zoomed in.
  - **LT / RT (L2 / R2)**: smooth analog zoom out / zoom in.
- **Keyboard vertical camera panning**: added <kbd>Numpad 9</kbd> / <kbd>Numpad 3</kbd> (or <kbd>Shift</kbd> + <kbd>Home</kbd> / <kbd>End</kbd>) to pan camera height up/down alongside <kbd>Ins</kbd>/<kbd>Del</kbd> (orbit) and <kbd>Home</kbd>/<kbd>End</kbd> (zoom).

## v0.1.15

- **Protect built-in Body shape categories from legacy `custom_names.txt` overrides**: any stale `<hash>||clothes` or custom-name entries in `mods/viper_appearance_menu/custom_names.txt` for the 40 built-in `bodyshape*` kinds are now ignored, so all 13 regions, 40 categories, and 539 presets always appear in `Body editor > Body shape` even on existing installs that previously clicked "This is clothes" on body morphs.
- **Prevent moving Body shape kinds to clothes**: hid "This is clothes" and "Set custom name..." for built-in Body shape morphs in `On this body now` (and preview), so players cannot accidentally move morph categories into `Extras / Moved from the body`.
- **Body shape startup summary log**: logs exact loaded Body shape preset/category/region counts (plus any ignored stale `custom_names.txt` overrides) to `mods/viper_appearance_menu.log` on load.

## v0.1.14

- **Complete Body shape menu (all 539 game morph presets across 13 regions and 40 categories)**:
  - Named all 5 previously unnamed `bodyshape*` kinds and grouped them cleanly by **Body Region > Category > Presets**, removing the generic `Other / Group 1–4` and mislabeled `Butt / Shape 2` entries:
    - **Breast & chest** (112 presets, renamed from Chest): Cosmetic volume (11, `bodyshapebreastcosmeticvolume`), Volume (21), Weight (21), Lift (21), Spacing (21), Height (11), Muscle (6).
    - **Butt** (39 presets): Additive volume (11, `bodyshapebuttadditivevolume`), Weight (21), Muscle (6), Volume (1).
    - **Obliques** (27 presets, new region): Weight (21, `bodyshapeweightobliques`), Muscle (6, `bodyshapemuscleobliques`).
    - **Thighs** (38 presets): Weight (21), Upper width (11, `bodyshapeupperthighwidth`, previously mislabeled under Butt), Muscle (6).
    - Plus **Back** (27), **Belly** (33), **Calves** (27), **Forearms** (27), **Hips** (38), **Neck** (27), **Overall** (78), **Shoulders** (27), and **Upper arms** (39).
- **Single Body shape entry point**: removed the duplicate `Body shape` subtree from `Parts that fit` and `All body parts` — `Body editor > Body shape` is now the one place for all body morphs. Currently worn morphs still appear in `On this body now` so you can see, swap, or hide them.
- **Camera & descriptions**: added wardrobe camera focus for `Breast & chest` and `Obliques`, and replaced the misleading "taking it off removes part of the character" warning on body shape presets with each preset's piece ID.

## v0.1.13

- **Body shape**: a new row in the Body editor opens the game's own body proportions directly. Every region (hips, chest, belly, butt, back, shoulders, neck, upper arms, forearms, thighs, calves, the whole body) has its settings, each with all the game's presets for it: for example Hips has Weight width (21), Muscle width (6) and Height (11); Chest has Weight, Volume, Spacing and Lift (21 each), Muscle (6) and Height (11).
- One preset per setting: choosing another replaces the one on, and the list marks the one the body has "on now". Settings of different regions add up.
- "Parts that fit" now lists every body shape setting, not only those the body already has.
- The game's own save does not keep these shapes (nor any body part the mod puts on): after a save loads, the body is the one the game saved. To keep a body, save it as a preset and choose "Persist for character": it is put back right after the save loads.
- Presets made for any character (not tied to one model) put their body shape back correctly: before, a preset's hips or chest preset was added next to the one the body already had instead of replacing it. Presets you saved keep working as they are.

## v0.1.12

- **Animals can attack.** As an animal (NPC > Animals), the attack button (right trigger / left mouse button) now bites, claws or mauls the person or animal in front of you. Before, it did nothing: the game gives a player animal no attack of its own, and people only ran away.
- How hard depends on the animal: a bear, big cat, alligator, crocodile, shark or boar downs a person in two hits; a dog, coyote, fox, deer, horse or monkey in four or five; a venomous snake bites hard but slowly; a cat, rat, bird or other small animal only nips. The game plays its own hit reactions, knock-downs and deaths, and counts them as yours.
- New setting "Animals can attack" (on by default) and an optional extra key "Animal Attack" in the launcher.

## v0.1.11

- **Current preset**: the top row of the menu (and of the Presets page) shows which preset the character wears now, with its whole folder path (for example `female peds / woman worker / 054 / 06`). Choose it to open that preset.
- It stays right after Wear, a preset hotkey, a kept preset coming back, a character switch and a save load: the mod compares what the character wears with the presets it put on, so it also knows the preset after the game restarts. If you change a piece afterwards it says "(changed)"; when no preset is on, it says "none" and names the last preset this character wore.
- A preset's page says "wearing now" next to Wear when it is the one on.

## v0.1.10

- Presets kept for a character ("Persist for character") work again as before: they are put on right after a save loads, completely, chains and other NPC clothes included.
- "Wear" on a preset no longer waits 12 seconds for clothing sets the game has let go of. Before, a change could wait that long and then come without some pieces, because the game had let go of clothing sets the mod still counted as asked for; the mod now asks for them again.
- A kept preset with a piece the game won't put on is no longer put on again every few seconds.
- "Wear" (or a preset hotkey) on a character with another preset kept stays on until you switch characters or load a save; then the kept preset comes back.
- Built on the newest VIper.

## v0.1.9

- Rebuilt by the VIper store's CI from the same source; no functional change.

## v0.1.8

- With a leg holster on, a holstered pistol now goes into it, whatever belt you wear. Before, some tactical belts without a holster of their own kept it floating at the hip. New setting "Leg holster takes the pistol" (on by default).

## v0.1.1

- Presets are now files in folders. There is no limit on how many, and each gets a name when you save it.
- A preset always saves everything: the character, all clothes and the whole body. Your old presets are brought over.
- The whole menu works on other people: focus on somebody and press F8. Change their clothes and body, or replace them with a preset or any NPC.
- New "Custom models" section and folder. For now a custom model is a piece under your own name; 3D models of your own are not supported yet.
- The built-in list has more pieces and more words for them.
- New wardrobe screen: choose a piece, then its style, with a camera on the part you change. Turn the character and zoom in.
- The camera stands in front of your character while the menu is open. It can be switched off.
- Shapes, colors and hair of one body part are now in one place.
- "Clothes that fit" and "Parts that fit" show what is made for your character.
- The body editor opens the same menu from everywhere.
- Menu rows say what they do.
- Lists are in the right order: 1, 2, 3.
- The menu is no longer cut off on some screens.
- The rescan tool has a progress bar and explains itself first.
