//! Dynamo kinds beyond Stirling, and the fuel tables they use.
//!
//! Stirling numbers stay in [`crate::fuel`]. New dynamos keep the same 40 PF/t, 20 000 PF
//! buffer and 160 PF/t push; only the fuel list changes. Thermal RF values are copied
//! 1:1 into PF except where vanilla stand-ins replace missing Thermal items.

use crate::fuel;

/// Which dynamo a block is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Kind {
    /// Solid furnace fuel. Existing block; values frozen.
    #[default]
    Stirling,
    /// Lava (Thermal magmatic; 4000 mB tank via modkit-core).
    Magmatic,
    /// Honey bottles as a creosote-scale liquid stand-in (Thermal compression).
    Compression,
    /// Nuggets / netherite as coin stand-ins (Thermal numismatic).
    Numismatic,
    /// Gems (Thermal lapidary).
    Lapidary,
    /// Food (Thermal gourmand).
    Gourmand,
    /// Enchanted gear / books / XP bottles (Thermal disenchantment).
    Disenchantment,
}

impl Kind {
    /// Dynamos registered **after** Stirling and the two crafting parts. Append-only.
    pub const EXTRA: [Kind; 6] = [
        Kind::Magmatic,
        Kind::Compression,
        Kind::Numismatic,
        Kind::Lapidary,
        Kind::Gourmand,
        Kind::Disenchantment,
    ];

    /// Block / item registry key.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Kind::Stirling => crate::content::DYNAMO,
            Kind::Magmatic => crate::content::MAGMATIC,
            Kind::Compression => crate::content::COMPRESSION,
            Kind::Numismatic => crate::content::NUMISMATIC,
            Kind::Lapidary => crate::content::LAPIDARY,
            Kind::Gourmand => crate::content::GOURMAND,
            Kind::Disenchantment => crate::content::DISENCHANTMENT,
        }
    }

    /// Hopper screen title.
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Kind::Stirling => "Stirling Dynamo",
            Kind::Magmatic => "Magmatic Dynamo",
            Kind::Compression => "Compression Dynamo",
            Kind::Numismatic => "Numismatic Dynamo",
            Kind::Lapidary => "Lapidary Dynamo",
            Kind::Gourmand => "Gourmand Dynamo",
            Kind::Disenchantment => "Disenchantment Dynamo",
        }
    }

    /// Short fuel hint for the info slot.
    #[must_use]
    pub const fn fuel_hint(self) -> &'static str {
        match self {
            Kind::Stirling => "Coal gives 16,000 PF (400 ticks of burning)",
            Kind::Magmatic => "Lava bucket gives 100,000 PF; empty bucket left behind",
            Kind::Compression => "Honey bottle gives 20,000 PF; glass bottle left behind",
            Kind::Numismatic => "Gold nugget 64,000 PF; iron/copper nugget 32,000",
            Kind::Lapidary => "Diamond 500,000 PF; emerald 125,000; quartz 40,000",
            Kind::Gourmand => "Better food gives more; cake 25,600 PF",
            Kind::Disenchantment => "Enchanted gear/books; XP bottle 32,000 PF",
        }
    }

    /// Empty-slot prompt.
    #[must_use]
    pub const fn empty_prompt(self) -> &'static str {
        match self {
            Kind::Stirling => "Out of fuel: add coal to the slot",
            Kind::Magmatic => "Out of fuel: add a lava bucket",
            Kind::Compression => "Out of fuel: add a honey bottle",
            Kind::Numismatic => "Out of fuel: add metal nuggets",
            Kind::Lapidary => "Out of fuel: add gems",
            Kind::Gourmand => "Out of fuel: add food",
            Kind::Disenchantment => "Out of fuel: add enchanted items or XP bottles",
        }
    }

    /// Centre crafting ingredient (with coil + iron + servo).
    #[must_use]
    pub const fn theme_item(self) -> &'static str {
        match self {
            Kind::Stirling => "minecraft:furnace",
            Kind::Magmatic => "minecraft:magma_block",
            Kind::Compression => "minecraft:piston",
            Kind::Numismatic => "minecraft:gold_nugget",
            Kind::Lapidary => "minecraft:amethyst_shard",
            Kind::Gourmand => "minecraft:bread",
            Kind::Disenchantment => "minecraft:experience_bottle",
        }
    }

    /// Parse a registry key.
    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        if key == crate::content::DYNAMO {
            Some(Kind::Stirling)
        } else if key == crate::content::MAGMATIC {
            Some(Kind::Magmatic)
        } else if key == crate::content::COMPRESSION {
            Some(Kind::Compression)
        } else if key == crate::content::NUMISMATIC {
            Some(Kind::Numismatic)
        } else if key == crate::content::LAPIDARY {
            Some(Kind::Lapidary)
        } else if key == crate::content::GOURMAND {
            Some(Kind::Gourmand)
        } else if key == crate::content::DISENCHANTMENT {
            Some(Kind::Disenchantment)
        } else {
            None
        }
    }

    /// PF one item of `item` is worth in this dynamo.
    #[must_use]
    pub fn fuel_value(self, item: &str) -> Option<i64> {
        let id = strip(item);
        match self {
            Kind::Stirling => fuel::fuel_value(item),
            Kind::Magmatic => magmatic(id),
            Kind::Compression => compression(id),
            Kind::Numismatic => numismatic(id),
            Kind::Lapidary => lapidary(id),
            Kind::Gourmand => gourmand(id),
            Kind::Disenchantment => {
                crate::disenchant::fuel_value(&crate::fuel::FuelStack::plain(item, 1))
            }
        }
    }

    /// PF of a full fuel stack (Disenchantment uses enchantments; others ignore them).
    #[must_use]
    pub fn fuel_value_of(self, stack: &crate::fuel::FuelStack) -> Option<i64> {
        match self {
            Kind::Disenchantment => crate::disenchant::fuel_value(stack),
            other => other.fuel_value(&stack.item),
        }
    }

    /// Container left in the slot (or dropped) after consuming one `item`.
    #[must_use]
    pub fn leftover(self, item: &str) -> Option<&'static str> {
        match (self, strip(item)) {
            (Kind::Magmatic, "lava_bucket") => Some("minecraft:bucket"),
            (Kind::Compression, "honey_bottle") => Some("minecraft:glass_bottle"),
            _ => None,
        }
    }

    /// Fluid tank (Magmatic lava, Compression honey stand-in). None for solid-fuel dynamos.
    #[must_use]
    pub fn tank(self) -> Option<crate::tanks::Spec> {
        match self {
            Kind::Magmatic => Some(crate::tanks::Spec::MAGMATIC),
            Kind::Compression => Some(crate::tanks::Spec::COMPRESSION),
            _ => None,
        }
    }
}

fn strip(item: &str) -> &str {
    item.strip_prefix("minecraft:").unwrap_or(item)
}

fn magmatic(id: &str) -> Option<i64> {
    // Thermal magmatic_lava.json: 100 000 RF / 1000 mB. Tank holds 4000 mB.
    (id == "lava_bucket").then_some(100_000)
}

fn compression(id: &str) -> Option<i64> {
    // Thermal creosote is 20 000 RF / bucket. Honey bottle is the vanilla stand-in.
    (id == "honey_bottle").then_some(20_000)
}

fn numismatic(id: &str) -> Option<i64> {
    Some(match id {
        "iron_nugget" | "copper_nugget" => 32_000,
        "gold_nugget" => 64_000,
        "netherite_ingot" => 320_000,
        _ => return None,
    })
}

fn lapidary(id: &str) -> Option<i64> {
    Some(match id {
        "diamond" => 500_000,
        "emerald" => 125_000,
        "lapis_lazuli" | "quartz" | "amethyst_shard" | "prismarine_crystals" => 40_000,
        _ => return None,
    })
}

/// Thermal: nutrition × 1600, ×2 beneficial effects, ×4 sat > 1, ×2 fast food.
/// Remainder items and harmful-effect foods are 0.
fn gourmand(id: &str) -> Option<i64> {
    if id == "cake" {
        return Some(25_600);
    }
    let (nutrition, sat_high, effects, fast) = match id {
        "apple" | "chorus_fruit" => (4, false, false, false),
        "baked_potato" => (5, false, false, false),
        "beetroot" | "potato" | "tropical_fish" | "dried_kelp" => {
            let fast = id == "dried_kelp";
            (1, false, false, fast)
        }
        "bread" => (5, false, false, false),
        "carrot" => (3, false, false, false),
        "cooked_beef" | "cooked_porkchop" => (8, false, false, false),
        "cooked_chicken" | "cooked_mutton" | "cooked_salmon" => (6, false, false, false),
        "cooked_cod" | "cooked_rabbit" => (5, false, false, false),
        "cookie" | "glow_berries" | "melon_slice" | "sweet_berries" => (2, false, false, false),
        "golden_apple" | "enchanted_golden_apple" => (4, true, true, false),
        "golden_carrot" => (6, true, false, false),
        "beef" | "porkchop" | "rabbit" => (3, false, false, false),
        "cod" | "mutton" | "salmon" => (2, false, false, false),
        "pumpkin_pie" => (8, false, false, false),
        // Harmful or remainder: stew, soup, honey, raw chicken, rotten flesh, …
        _ => return None,
    };
    let mut energy = i64::from(nutrition) * 1600;
    if effects {
        energy *= 2;
    }
    if sat_high {
        energy *= 4;
    }
    if fast {
        energy *= 2;
    }
    (energy > 0).then_some(energy)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extra_keys_are_unique_and_namespaced() {
        let mut seen = std::collections::HashSet::new();
        for k in Kind::EXTRA {
            let key = k.key();
            assert!(key.starts_with("pumpkin_dynamics:"));
            assert!(seen.insert(key), "{key}");
            assert_eq!(Kind::from_key(key), Some(k));
        }
        assert_eq!(Kind::from_key(crate::content::DYNAMO), Some(Kind::Stirling));
        assert_eq!(Kind::from_key("minecraft:furnace"), None);
    }

    #[test]
    fn stirling_still_uses_the_frozen_fuel_table() {
        assert_eq!(Kind::Stirling.fuel_value("minecraft:coal"), Some(16_000));
        assert_eq!(Kind::Stirling.fuel_value("lava_bucket"), None);
        assert_eq!(Kind::Stirling.leftover("coal"), None);
    }

    #[test]
    fn magmatic_lava_bucket_matches_thermal_rf() {
        assert_eq!(Kind::Magmatic.fuel_value("lava_bucket"), Some(100_000));
        assert_eq!(
            Kind::Magmatic.leftover("minecraft:lava_bucket"),
            Some("minecraft:bucket")
        );
        assert_eq!(Kind::Magmatic.fuel_value("bucket"), None);
        assert_eq!(Kind::Magmatic.fuel_value("coal"), None);
        let t = Kind::Magmatic.tank().expect("tank");
        assert_eq!(t.fluid, pumpkin_modkit::fluid::LAVA);
        assert_eq!(t.capacity, 4000);
        assert_eq!(t.bucket_pf, 100_000);
    }

    #[test]
    fn compression_honey_is_creosote_scale() {
        assert_eq!(Kind::Compression.fuel_value("honey_bottle"), Some(20_000));
        assert_eq!(
            Kind::Compression.leftover("honey_bottle"),
            Some("minecraft:glass_bottle")
        );
        assert_eq!(Kind::Compression.fuel_value("lava_bucket"), None);
        let t = Kind::Compression.tank().expect("tank");
        assert_eq!(t.fluid, crate::tanks::HONEY);
        assert_eq!(t.bucket_pf, 20_000);
        assert!(Kind::Stirling.tank().is_none());
    }

    #[test]
    fn numismatic_vanilla_coin_stand_ins() {
        assert_eq!(Kind::Numismatic.fuel_value("iron_nugget"), Some(32_000));
        assert_eq!(Kind::Numismatic.fuel_value("copper_nugget"), Some(32_000));
        assert_eq!(Kind::Numismatic.fuel_value("gold_nugget"), Some(64_000));
        assert_eq!(
            Kind::Numismatic.fuel_value("netherite_ingot"),
            Some(320_000)
        );
        assert_eq!(Kind::Numismatic.fuel_value("gold_ingot"), None);
        assert_eq!(Kind::Numismatic.fuel_value("emerald"), None);
    }

    #[test]
    fn lapidary_thermal_gem_rf() {
        assert_eq!(Kind::Lapidary.fuel_value("diamond"), Some(500_000));
        assert_eq!(Kind::Lapidary.fuel_value("emerald"), Some(125_000));
        assert_eq!(Kind::Lapidary.fuel_value("quartz"), Some(40_000));
        assert_eq!(Kind::Lapidary.fuel_value("lapis_lazuli"), Some(40_000));
        assert_eq!(Kind::Lapidary.fuel_value("amethyst_shard"), Some(40_000));
        assert_eq!(
            Kind::Lapidary.fuel_value("prismarine_crystals"),
            Some(40_000)
        );
        assert_eq!(Kind::Lapidary.fuel_value("coal"), None);
    }

    #[test]
    fn gourmand_nutrition_and_cake() {
        assert_eq!(Kind::Gourmand.fuel_value("cake"), Some(25_600));
        assert_eq!(Kind::Gourmand.fuel_value("bread"), Some(8_000));
        assert_eq!(Kind::Gourmand.fuel_value("cooked_beef"), Some(12_800));
        assert_eq!(Kind::Gourmand.fuel_value("cookie"), Some(3_200));
        assert_eq!(Kind::Gourmand.fuel_value("dried_kelp"), Some(3_200)); // fast
        assert_eq!(Kind::Gourmand.fuel_value("golden_carrot"), Some(38_400));
        assert_eq!(Kind::Gourmand.fuel_value("golden_apple"), Some(51_200));
        assert_eq!(Kind::Gourmand.fuel_value("mushroom_stew"), None);
        assert_eq!(Kind::Gourmand.fuel_value("rotten_flesh"), None);
        assert_eq!(Kind::Gourmand.fuel_value("chicken"), None);
        assert_eq!(Kind::Gourmand.fuel_value("honey_bottle"), None);
    }

    #[test]
    fn disenchantment_xp_bottle_and_not_plain_gear() {
        assert_eq!(
            Kind::Disenchantment.fuel_value("experience_bottle"),
            Some(32_000)
        );
        assert_eq!(Kind::Disenchantment.fuel_value("diamond_sword"), None);
        let sword = crate::fuel::FuelStack {
            item: "minecraft:diamond_sword".into(),
            count: 1,
            enchants: vec![("minecraft:sharpness".into(), 5)],
        };
        assert_eq!(Kind::Disenchantment.fuel_value_of(&sword), Some(46 * 8_000));
        assert_eq!(
            Kind::from_key(crate::content::DISENCHANTMENT),
            Some(Kind::Disenchantment)
        );
    }

    #[test]
    fn extra_theme_items_are_vanilla() {
        for k in Kind::EXTRA {
            assert!(
                k.theme_item().starts_with("minecraft:"),
                "{}",
                k.theme_item()
            );
        }
    }
}
