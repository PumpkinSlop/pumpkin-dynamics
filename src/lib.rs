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

#[cfg(test)]
mod pack_tests {
    fn png_wh(bytes: &[u8]) -> (u32, u32) {
        assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"), "not png");
        (
            u32::from_be_bytes(bytes[16..20].try_into().unwrap()),
            u32::from_be_bytes(bytes[20..24].try_into().unwrap()),
        )
    }

    #[test]
    fn item_textures_are_16x16() {
        for (name, bytes) in [
            (
                "copper_coil",
                include_bytes!("../pack/assets/pumpkin_dynamics/textures/item/copper_coil.png")
                    .as_slice(),
            ),
            (
                "redstone_servo",
                include_bytes!("../pack/assets/pumpkin_dynamics/textures/item/redstone_servo.png")
                    .as_slice(),
            ),
            (
                "output_augment",
                include_bytes!("../pack/assets/pumpkin_dynamics/textures/item/output_augment.png")
                    .as_slice(),
            ),
            (
                "efficiency_augment",
                include_bytes!(
                    "../pack/assets/pumpkin_dynamics/textures/item/efficiency_augment.png"
                )
                .as_slice(),
            ),
        ] {
            assert_eq!(png_wh(bytes), (16, 16), "{name}");
        }
    }

    #[test]
    fn creative_tab_metadata() {
        let raw = include_str!("../pack/assets/pumpkin_dynamics/pumpkinslop/tab.json");
        assert_eq!(
            raw.trim(),
            r#"{"title":"Pumpkin Dynamics","icon":"pumpkin_dynamics:stirling_dynamo"}"#
        );
    }
}
