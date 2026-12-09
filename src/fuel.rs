//! Fuel values and the dynamo's per-tick generation rule.

/// Energy produced per tick while burning (PF/t), like a basic Thermal-style Stirling dynamo.
pub const GEN_PER_TICK: i64 = 40;
/// Energy one burn tick of fuel is worth (PF): coal (1600 burn ticks) gives 16 000 PF.
pub const PF_PER_BURN_TICK: i64 = 10;
/// Internal energy buffer (PF).
pub const BUFFER: i64 = 20_000;
/// Most energy pushed out per tick (PF/t).
pub const MAX_PUSH: i64 = 160;
/// Most fuel energy waiting to burn (PF): a bit over a stack of coal.
pub const MAX_FUEL: i64 = 1_100_000;

/// Vanilla furnace burn time (ticks) of an item, `None` if it is not a fuel the dynamo accepts.
/// Items that leave a container behind (lava bucket) are not accepted.
#[must_use]
pub fn burn_ticks(item: &str) -> Option<i64> {
    let id = item.strip_prefix("minecraft:")?;
    let exact = match id {
        "coal" | "charcoal" => 1600,
        "coal_block" => 16_000,
        "blaze_rod" => 2400,
        "dried_kelp_block" => 4001,
        "bamboo" | "scaffolding" => 50,
        "stick" => 100,
        "bowl" => 100,
        "crafting_table" | "cartography_table" | "fletching_table" | "smithing_table" | "loom"
        | "bookshelf" | "chiseled_bookshelf" | "lectern" | "composter" | "barrel" | "chest"
        | "trapped_chest" | "jukebox" | "note_block" | "daylight_detector" => 300,
        "bamboo_block" | "stripped_bamboo_block" => 300,
        _ => 0,
    };
    if exact > 0 {
        return Some(exact);
    }
    let wooden = !id.starts_with("crimson") && !id.starts_with("warped");
    let suffix = [
        ("_log", 300),
        ("_wood", 300),
        ("_planks", 300),
        ("_stairs", 300),
        ("_fence", 300),
        ("_fence_gate", 300),
        ("_trapdoor", 300),
        ("_pressure_plate", 300),
        ("_slab", 150),
        ("_door", 200),
        ("_sign", 200),
        ("_button", 100),
        ("_sapling", 100),
        ("_boat", 1200),
        ("_wool", 100),
        ("_carpet", 67),
    ];
    for (s, t) in suffix {
        if id.ends_with(s) {
            let woodish = !matches!(s, "_wool" | "_carpet" | "_sapling");
            if woodish && (!wooden || is_stone_like(id)) {
                return None;
            }
            return Some(t);
        }
    }
    None
}

fn is_stone_like(id: &str) -> bool {
    [
        "stone",
        "cobble",
        "brick",
        "andesite",
        "diorite",
        "granite",
        "deepslate",
        "blackstone",
        "quartz",
        "purpur",
        "prismarine",
        "sandstone",
        "copper",
        "iron",
        "tuff",
        "mud",
        "polished",
        "weighted",
    ]
    .iter()
    .any(|w| id.contains(w))
}

/// Fuel energy (PF) one item of `item` adds.
#[must_use]
pub fn fuel_value(item: &str) -> Option<i64> {
    burn_ticks(item).map(|t| t * PF_PER_BURN_TICK)
}

/// How many of `count` items fit when `pending` PF of fuel is already waiting.
#[must_use]
pub fn items_accepted(pending: i64, value: i64, count: i64) -> i64 {
    if value <= 0 {
        return 0;
    }
    ((MAX_FUEL - pending).max(0) / value).min(count).max(0)
}

/// One tick of generation: energy to produce from `pending` fuel with `room` left in the buffer.
#[must_use]
pub fn generate(pending: i64, room: i64) -> i64 {
    GEN_PER_TICK.min(pending).min(room).max(0)
}

/// Saved dynamo data as JSON text.
#[must_use]
pub fn save_json(pending: i64, stored: i64) -> String {
    format!("{{\"pending\":{pending},\"stored\":{stored}}}")
}

/// Reads `(pending, stored)` from [`save_json`] text, clamped to valid ranges.
#[must_use]
pub fn load_json(text: &str) -> Option<(i64, i64)> {
    let field = |name: &str| -> Option<i64> {
        let at = text.find(&format!("\"{name}\":"))? + name.len() + 3;
        let rest = &text[at..];
        let end = rest
            .find(|c: char| !(c.is_ascii_digit() || c == '-'))
            .unwrap_or(rest.len());
        rest[..end].parse().ok()
    };
    Some((
        field("pending")?.clamp(0, MAX_FUEL),
        field("stored")?.clamp(0, BUFFER),
    ))
}

#[cfg(test)]
mod tests {
    #[test]
    fn save_round_trips_and_clamps() {
        assert_eq!(
            super::load_json(&super::save_json(16_000, 250)),
            Some((16_000, 250))
        );
        assert_eq!(
            super::load_json(&super::save_json(-5, 99_999_999)),
            Some((0, super::BUFFER))
        );
        assert_eq!(super::load_json("garbage"), None);
    }

    use super::*;

    #[test]
    fn vanilla_fuels() {
        assert_eq!(burn_ticks("minecraft:coal"), Some(1600));
        assert_eq!(burn_ticks("minecraft:charcoal"), Some(1600));
        assert_eq!(burn_ticks("minecraft:coal_block"), Some(16_000));
        assert_eq!(burn_ticks("minecraft:oak_log"), Some(300));
        assert_eq!(burn_ticks("minecraft:spruce_planks"), Some(300));
        assert_eq!(burn_ticks("minecraft:oak_slab"), Some(150));
        assert_eq!(burn_ticks("minecraft:stick"), Some(100));
        assert_eq!(burn_ticks("minecraft:blaze_rod"), Some(2400));
        assert_eq!(burn_ticks("minecraft:white_wool"), Some(100));
    }

    #[test]
    fn non_fuels() {
        for id in [
            "minecraft:stone",
            "minecraft:stone_slab",
            "minecraft:cobblestone_stairs",
            "minecraft:iron_door",
            "minecraft:crimson_planks",
            "minecraft:warped_stem",
            "minecraft:lava_bucket",
            "minecraft:diamond",
            "jos:silicon",
        ] {
            assert_eq!(burn_ticks(id), None, "{id}");
        }
    }

    #[test]
    fn coal_is_worth_sixteen_thousand_and_burns_for_four_hundred_ticks() {
        let v = fuel_value("minecraft:coal").unwrap_or(0);
        assert_eq!(v, 16_000);
        assert_eq!(v / GEN_PER_TICK, 400);
    }

    #[test]
    fn generation_and_capacity() {
        assert_eq!(generate(1000, BUFFER), GEN_PER_TICK);
        assert_eq!(generate(10, BUFFER), 10);
        assert_eq!(generate(1000, 5), 5);
        assert_eq!(generate(0, BUFFER), 0);
        assert_eq!(items_accepted(0, 16_000, 64), 64);
        assert_eq!(items_accepted(MAX_FUEL - 16_000, 16_000, 64), 1);
        assert_eq!(items_accepted(MAX_FUEL, 16_000, 64), 0);
    }
}
