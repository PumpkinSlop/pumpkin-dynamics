//! Block, items, states and recipes of Pumpkin Dynamics.

/// Plugin namespace.
pub const NAMESPACE: &str = "pumpkin_dynamics";
/// The Stirling Dynamo block (and its block item).
pub const DYNAMO: &str = "pumpkin_dynamics:stirling_dynamo";
/// Magmatic Dynamo: lava buckets.
pub const MAGMATIC: &str = "pumpkin_dynamics:magmatic_dynamo";
/// Compression Dynamo: honey bottles (liquid stand-in).
pub const COMPRESSION: &str = "pumpkin_dynamics:compression_dynamo";
/// Numismatic Dynamo: nuggets as coins.
pub const NUMISMATIC: &str = "pumpkin_dynamics:numismatic_dynamo";
/// Lapidary Dynamo: gems.
pub const LAPIDARY: &str = "pumpkin_dynamics:lapidary_dynamo";
/// Gourmand Dynamo: food.
pub const GOURMAND: &str = "pumpkin_dynamics:gourmand_dynamo";
/// Disenchantment Dynamo: enchanted items / XP bottles.
pub const DISENCHANTMENT: &str = "pumpkin_dynamics:disenchantment_dynamo";
/// Output augment (×2 PF/t, −15% fuel energy). Appended after every dynamo.
pub const OUTPUT_AUGMENT: &str = "pumpkin_dynamics:output_augment";
/// Efficiency augment (+10% fuel energy). Appended after output augment.
pub const EFFICIENCY_AUGMENT: &str = "pumpkin_dynamics:efficiency_augment";
/// Crafting part: copper coil.
pub const COPPER_COIL: &str = "pumpkin_dynamics:copper_coil";
/// Crafting part: redstone servo.
pub const REDSTONE_SERVO: &str = "pumpkin_dynamics:redstone_servo";
/// Plain items, in registration order (after the Stirling block item). Never insert here.
pub const ITEMS: &[&str] = &[COPPER_COIL, REDSTONE_SERVO];

/// `facing` values in declaration order (the state index uses this order).
pub const FACINGS: [&str; 4] = ["north", "south", "east", "west"];

/// State index inside the dynamo's states. Properties are declared sorted by name
/// (`active` then `facing`); booleans list `true` first.
#[must_use]
pub const fn state_index(active: bool, facing: usize) -> u32 {
    (if active { 0 } else { 1 }) * 4 + (facing as u32 % 4)
}

/// `(active, facing)` of a state index.
#[must_use]
pub const fn decode_index(index: u32) -> (bool, usize) {
    (index / 4 == 0, (index % 4) as usize)
}

/// Offset of the block the dynamo's front faces.
#[must_use]
pub const fn facing_offset(facing: usize) -> (i32, i32, i32) {
    match facing % 4 {
        0 => (0, 0, -1),
        1 => (0, 0, 1),
        2 => (1, 0, 0),
        _ => (-1, 0, 0),
    }
}

/// Output side: the back of the dynamo (the block it was placed against when facing the player).
#[must_use]
pub const fn output_offset(facing: usize) -> (i32, i32, i32) {
    let (x, y, z) = facing_offset(facing);
    (-x, -y, -z)
}

/// A shaped recipe: id, output, count, rows, keys.
pub type Shaped = (
    &'static str,
    &'static str,
    u8,
    &'static [&'static str],
    &'static [(char, &'static str)],
);

/// Crafting recipes (original shapes).
pub const RECIPES: &[Shaped] = &[
    (
        "pumpkin_dynamics:copper_coil",
        COPPER_COIL,
        1,
        &[" C ", "CRC", " C "],
        &[('C', "minecraft:copper_ingot"), ('R', "minecraft:redstone")],
    ),
    (
        "pumpkin_dynamics:redstone_servo",
        REDSTONE_SERVO,
        1,
        &["R", "I", "R"],
        &[('R', "minecraft:redstone"), ('I', "minecraft:iron_ingot")],
    ),
    (
        "pumpkin_dynamics:stirling_dynamo",
        DYNAMO,
        1,
        &[" C ", "IFI", "ISI"],
        &[
            ('C', COPPER_COIL),
            ('I', "minecraft:iron_ingot"),
            ('F', "minecraft:furnace"),
            ('S', REDSTONE_SERVO),
        ],
    ),
    (
        MAGMATIC,
        MAGMATIC,
        1,
        &[" C ", "IFI", "ISI"],
        &[
            ('C', COPPER_COIL),
            ('I', "minecraft:iron_ingot"),
            ('F', "minecraft:magma_block"),
            ('S', REDSTONE_SERVO),
        ],
    ),
    (
        COMPRESSION,
        COMPRESSION,
        1,
        &[" C ", "IFI", "ISI"],
        &[
            ('C', COPPER_COIL),
            ('I', "minecraft:iron_ingot"),
            ('F', "minecraft:piston"),
            ('S', REDSTONE_SERVO),
        ],
    ),
    (
        NUMISMATIC,
        NUMISMATIC,
        1,
        &[" C ", "IFI", "ISI"],
        &[
            ('C', COPPER_COIL),
            ('I', "minecraft:iron_ingot"),
            ('F', "minecraft:gold_nugget"),
            ('S', REDSTONE_SERVO),
        ],
    ),
    (
        LAPIDARY,
        LAPIDARY,
        1,
        &[" C ", "IFI", "ISI"],
        &[
            ('C', COPPER_COIL),
            ('I', "minecraft:iron_ingot"),
            ('F', "minecraft:amethyst_shard"),
            ('S', REDSTONE_SERVO),
        ],
    ),
    (
        GOURMAND,
        GOURMAND,
        1,
        &[" C ", "IFI", "ISI"],
        &[
            ('C', COPPER_COIL),
            ('I', "minecraft:iron_ingot"),
            ('F', "minecraft:bread"),
            ('S', REDSTONE_SERVO),
        ],
    ),
    (
        DISENCHANTMENT,
        DISENCHANTMENT,
        1,
        &[" C ", "IFI", "ISI"],
        &[
            ('C', COPPER_COIL),
            ('I', "minecraft:iron_ingot"),
            ('F', "minecraft:experience_bottle"),
            ('S', REDSTONE_SERVO),
        ],
    ),
    (
        "pumpkin_dynamics:output_augment",
        OUTPUT_AUGMENT,
        1,
        &[" C ", "RSR", " C "],
        &[
            ('C', COPPER_COIL),
            ('R', "minecraft:redstone_block"),
            ('S', REDSTONE_SERVO),
        ],
    ),
    (
        "pumpkin_dynamics:efficiency_augment",
        EFFICIENCY_AUGMENT,
        1,
        &[" C ", "GSG", " C "],
        &[
            ('C', COPPER_COIL),
            ('G', "minecraft:gold_ingot"),
            ('S', REDSTONE_SERVO),
        ],
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_index_round_trips() {
        for active in [true, false] {
            for f in 0..4 {
                assert_eq!(decode_index(state_index(active, f)), (active, f));
            }
        }
        assert_eq!(state_index(false, 0), 4);
    }

    #[test]
    fn output_is_behind_the_front() {
        assert_eq!(output_offset(0), (0, 0, 1));
        assert_eq!(output_offset(2), (-1, 0, 0));
    }

    #[test]
    fn recipes_are_well_formed() {
        for (id, _, _, rows, keys) in RECIPES {
            let w = rows[0].len();
            for row in *rows {
                assert_eq!(row.len(), w, "{id}");
                for c in row.chars() {
                    assert!(c == ' ' || keys.iter().any(|(k, _)| *k == c), "{id} {c}");
                }
            }
        }
    }

    #[test]
    fn extra_dynamos_append_after_stirling_parts() {
        assert_eq!(ITEMS, &[COPPER_COIL, REDSTONE_SERVO]);
        let outs: Vec<_> = RECIPES.iter().map(|r| r.1).collect();
        assert_eq!(
            outs,
            [
                COPPER_COIL,
                REDSTONE_SERVO,
                DYNAMO,
                MAGMATIC,
                COMPRESSION,
                NUMISMATIC,
                LAPIDARY,
                GOURMAND,
                DISENCHANTMENT,
                OUTPUT_AUGMENT,
                EFFICIENCY_AUGMENT,
            ]
        );
    }
}
