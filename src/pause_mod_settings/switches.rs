//! Native GTA VI Pause Menu -> **Mod Settings** registry (`no_std` port of `fxceless/bbc-mods`
//! `switches.rs`, GPL-3.0-or-later).

use alloc::string::String;
use alloc::vec::Vec;
use crate::upstream_rva::SyncMutex as Mutex;

#[derive(Clone, Copy)]
pub struct SwitchEntry {
    pub group: &'static str,
    pub key: &'static str,
    pub label: &'static str,
    pub help: &'static str,
    pub get: fn() -> bool,
    pub set: fn(bool),
}

impl SwitchEntry {
    #[inline]
    pub fn get(&self) -> bool {
        (self.get)()
    }
}

#[derive(Clone, Copy)]
pub struct ChoiceEntry {
    pub group: &'static str,
    pub key: &'static str,
    pub label: &'static str,
    pub help: &'static str,
    pub values: fn() -> Vec<String>,
    pub get: fn() -> usize,
    pub set: fn(usize),
}

impl ChoiceEntry {
    #[inline]
    pub fn values(&self) -> Vec<String> {
        (self.values)()
    }

    #[inline]
    pub fn get(&self) -> usize {
        (self.get)()
    }
}

static SWITCHES: Mutex<Vec<SwitchEntry>> = Mutex::new(Vec::new());
static CHOICES: Mutex<Vec<ChoiceEntry>> = Mutex::new(Vec::new());

pub fn register(
    group: &'static str,
    key: &'static str,
    label: &'static str,
    help: &'static str,
    get: fn() -> bool,
    set: fn(bool),
) {
    let mut g = SWITCHES.lock();
    if !g.iter().any(|e| e.key == key) {
        g.push(SwitchEntry {
            group,
            key,
            label,
            help,
            get,
            set,
        });
    }
}

pub fn register_choice(
    group: &'static str,
    key: &'static str,
    label: &'static str,
    help: &'static str,
    values: fn() -> Vec<String>,
    get: fn() -> usize,
    set: fn(usize),
) {
    let mut g = CHOICES.lock();
    if !g.iter().any(|e| e.key == key) {
        g.push(ChoiceEntry {
            group,
            key,
            label,
            help,
            values,
            get,
            set,
        });
    }
}

pub fn groups() -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    for c in CHOICES.lock().iter() {
        if !out.contains(&c.group) {
            out.push(c.group);
        }
    }
    for s in SWITCHES.lock().iter() {
        if !out.contains(&s.group) {
            out.push(s.group);
        }
    }
    out
}

pub fn tabs() -> Vec<(&'static str, Vec<SwitchEntry>, Vec<ChoiceEntry>)> {
    let gs = groups();
    let sw = SWITCHES.lock();
    let ch = CHOICES.lock();
    gs.into_iter()
        .map(|g| {
            let s_list: Vec<SwitchEntry> = sw.iter().copied().filter(|e| e.group == g).collect();
            let c_list: Vec<ChoiceEntry> = ch.iter().copied().filter(|e| e.group == g).collect();
            (g, s_list, c_list)
        })
        .collect()
}

pub fn set(key: &str, val: bool) -> bool {
    let f = {
        let g = SWITCHES.lock();
        g.iter().find(|e| e.key == key).map(|e| e.set)
    };
    if let Some(setter) = f {
        setter(val);
        true
    } else {
        false
    }
}

pub fn set_choice(key: &str, idx: usize) -> bool {
    let f = {
        let g = CHOICES.lock();
        g.iter().find(|e| e.key == key).map(|e| e.set)
    };
    if let Some(setter) = f {
        setter(idx);
        true
    } else {
        false
    }
}
