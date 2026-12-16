//! 1:1 `no_std` port of `fxceless/bbc-mods` (`mods/undress-wardrobe/src/swap/mem.rs`, GPL-3.0-or-later).
//! Safe reads of game memory via VIper's VEH-guarded `try_read_bytes` (zero Windows imports!).

pub fn bytes(address: usize, out: &mut [u8]) -> bool {
    crate::upstream_rva::read_bytes_safe(address, out)
}

pub fn u8(address: usize) -> Option<u8> {
    let mut b = [0; 1];
    bytes(address, &mut b).then_some(b[0])
}

pub fn u32(address: usize) -> Option<u32> {
    let mut b = [0; 4];
    bytes(address, &mut b).then(|| u32::from_le_bytes(b))
}

pub fn u64(address: usize) -> Option<u64> {
    let mut b = [0; 8];
    bytes(address, &mut b).then(|| u64::from_le_bytes(b))
}
