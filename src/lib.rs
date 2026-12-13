//! Pumpkin Dynamics: power generators for PumpkinSlop.
//!
//! Dynamos burn a fuel list into energy (PF) and push that energy into the block behind
//! them first, then into any other neighbouring energy receiver (for example a Jack
//! O'Storage Controller). Energy buffers and fluid tanks live in `modkit-core` (see
//! `pumpkin_modkit::energy` / `pumpkin_modkit::fluid`), so any plugin can receive.
//!
//! All mechanics are written from scratch; the art is original (see `pack/`).

#![deny(missing_docs)]

pub mod augments;
pub mod content;
pub mod disenchant;
pub mod fuel;
pub mod kinds;
pub mod nbt;
pub mod rs;
pub mod tanks;

#[cfg(target_family = "wasm")]
mod plugin;

/// Plugin crate version.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Resource-pack files embedded from `pack/`.
pub mod pack {
    include!(concat!(env!("OUT_DIR"), "/pack_files.rs"));
}
