//! Disenchantment Dynamo fuel: Thermal 1.20 formula with a hardcoded min-cost table.

use crate::fuel::FuelStack;

/// Thermal `DEFAULT_ENERGY / 2`.
pub const ENERGY_PER_COST: i64 = 8_000;
/// Dedicated experience-bottle recipe.
pub const XP_BOTTLE: i64 = 32_000;

/// PF for one fuel stack in the Disenchantment Dynamo.
#[must_use]
pub fn fuel_value(stack: &FuelStack) -> Option<i64> {
    let id = stack.item.strip_prefix("minecraft:").unwrap_or(&stack.item);
    if id == "experience_bottle" {
        return Some(XP_BOTTLE);
    }
    energy(&stack.enchants)
}

/// Thermal: `Σ minCost(level) + n(n+1)/2`, then `× 8000`.
#[must_use]
pub fn energy(enchants: &[(String, u32)]) -> Option<i64> {
    if enchants.is_empty() {
        return None;
    }
    let n = i64::try_from(enchants.len()).unwrap_or(0);
    let mut cost = 0i64;
    for (id, level) in enchants {
        cost += min_cost(id, (*level).max(1));
    }
    cost += n * (n + 1) / 2;
    (cost > 0).then_some(cost * ENERGY_PER_COST)
}

/// Vanilla 1.20/1.21 `Enchantment.getMinCost(level)` for WIT-known enchants.
#[must_use]
pub fn min_cost(id: &str, level: u32) -> i64 {
    let id = id.strip_prefix("minecraft:").unwrap_or(id);
    let l = i64::from(level);
    let step = |base: i64, per: i64| base + (l - 1).max(0) * per;
    match id {
        "protection" | "sharpness" => step(1, 11),
        "fire_protection" => step(10, 8),
        "smite" | "bane_of_arthropods" | "unbreaking" | "density" | "blast_protection" => {
            step(5, 8)
        }
        "feather_falling" => step(5, 6),
        "projectile_protection" => step(3, 6),
        "respiration" | "depth_strider" | "frost_walker" | "soul_speed" => 10 * l,
        "aqua_affinity" => 1,
        "thorns" => step(10, 20),
        "swift_sneak" => 25 * l,
        "binding_curse" | "vanishing_curse" | "channeling" | "mending" => 25,
        "knockback" => step(5, 20),
        "fire_aspect" => step(10, 20),
        "looting" | "fortune" | "luck_of_the_sea" | "lure" | "breach" | "wind_burst" => step(15, 9),
        "sweeping_edge" => step(5, 9),
        "efficiency" | "power" | "piercing" => step(1, 10),
        "silk_touch" => 15,
        "punch" | "quick_charge" => step(12, 20),
        "flame" | "infinity" | "multishot" => 20,
        "loyalty" => step(12, 7),
        "impaling" => step(1, 8),
        "riptide" => step(17, 7),
        "lunge" => 10 * l,
        // Unknown / custom: still burn something.
        _ => l.max(1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xp_bottle_is_thermal_rf() {
        assert_eq!(
            fuel_value(&FuelStack::plain("minecraft:experience_bottle", 1)),
            Some(32_000)
        );
        assert_eq!(
            fuel_value(&FuelStack::plain("minecraft:book", 1)),
            None,
            "plain book"
        );
    }

    #[test]
    fn sharpness_v_matches_thermal_formula() {
        // minCost(5) = 1+4*11 = 45; n=1 combo=1; ×8000 = 368_000
        assert_eq!(min_cost("minecraft:sharpness", 5), 45);
        assert_eq!(
            energy(&[("minecraft:sharpness".into(), 5)]),
            Some(46 * 8_000)
        );
    }

    #[test]
    fn combo_adds_n_n_plus_one_over_two() {
        let e = [
            ("minecraft:sharpness".into(), 1),
            ("minecraft:unbreaking".into(), 1),
        ];
        // sharpness 1 + unbreaking 5 + combo 3 = 9 → 72_000
        assert_eq!(min_cost("sharpness", 1), 1);
        assert_eq!(min_cost("unbreaking", 1), 5);
        assert_eq!(energy(&e), Some((1 + 5 + 3) * 8_000));
    }

    #[test]
    fn fire_protection_uses_ten_plus_eight() {
        assert_eq!(min_cost("fire_protection", 1), 10);
        assert_eq!(min_cost("fire_protection", 4), 10 + 3 * 8);
    }
}
