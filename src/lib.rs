//! Pumpkin Dynamics: power generators for PumpkinSlop.
//!
//! One block for now, the **Stirling Dynamo**: it burns vanilla furnace fuel, turns it into
//! energy (PF) and pushes that energy into the block behind it first, then into any other
//! neighbouring energy receiver (for example a Jack O'Storage Controller). Energy buffers live
//! in the host registry (see `pumpkin_modkit::energy`), so any plugin can receive.
//!
//! All mechanics are written from scratch; the art is original (see `pack/README.md`).

#![deny(missing_docs)]

pub mod content;
pub mod fuel;
pub mod nbt;

#[cfg(target_family = "wasm")]
mod plugin;

/// Plugin crate version.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Resource-pack files embedded from `pack/`.
pub mod pack {
    include!(concat!(env!("OUT_DIR"), "/pack_files.rs"));
}
