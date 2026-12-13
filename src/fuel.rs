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
    // The host reports Java item keys without a namespace ("coal"); accept both forms.
    let id = item.strip_prefix("minecraft:").unwrap_or(item);
    if id.contains(':') {
        return None;
    }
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

/// Item key with the `minecraft:` namespace the host's item constructor expects.
#[must_use]
pub fn normalize(item: &str) -> String {
    if item.contains(':') {
        item.to_owned()
    } else {
        format!("minecraft:{item}")
    }
}

/// Most items one fuel slot holds of `item` (vanilla max stack size of the accepted fuels).
#[must_use]
pub fn stack_limit(item: &str) -> u8 {
    let id = item.strip_prefix("minecraft:").unwrap_or(item);
    if id.ends_with("_boat") || id.ends_with("_raft") {
        1
    } else if id.ends_with("_sign") {
        16
    } else {
        64
    }
}

/// The fuel slot: item key (with namespace) and count.
pub type FuelSlot = Option<(String, u8)>;

/// Puts up to `count` of `item` into `slot`; returns how many went in (0 for non-fuel or a
/// different item already in the slot).
pub fn slot_insert(slot: &mut FuelSlot, item: &str, count: u8) -> u8 {
    let item = normalize(item);
    if fuel_value(&item).is_none() || count == 0 {
        return 0;
    }
    let limit = stack_limit(&item);
    match slot {
        None => {
            let n = count.min(limit);
            *slot = Some((item, n));
            n
        }
        Some((key, have)) if *key == item => {
            let n = count.min(limit.saturating_sub(*have));
            *have += n;
            n
        }
        Some(_) => 0,
    }
}

/// Removes up to `amount` items from the slot and returns them.
pub fn slot_take(slot: &mut FuelSlot, amount: u8) -> FuelSlot {
    let (key, have) = slot.take()?;
    let n = amount.min(have);
    if n < have {
        *slot = Some((key.clone(), have - n));
    }
    (n > 0).then_some((key, n))
}

/// Starts burning the next fuel item when nothing is burning and the buffer has room.
/// Returns true when an item was consumed.
pub fn refuel(pending: &mut i64, burn_total: &mut i64, slot: &mut FuelSlot, room: i64) -> bool {
    if *pending > 0 || room <= 0 {
        return false;
    }
    let Some((key, count)) = slot.as_ref() else {
        return false;
    };
    let Some(value) = fuel_value(key) else {
        return false;
    };
    let left = count - 1;
    if left == 0 {
        *slot = None;
    } else if let Some((_, c)) = slot.as_mut() {
        *c = left;
    }
    *pending = value;
    *burn_total = value;
    true
}

/// Percent (0-100) of the current fuel item still to burn.
#[must_use]
pub fn burn_percent(pending: i64, burn_total: i64) -> i64 {
    if burn_total <= 0 || pending <= 0 {
        0
    } else {
        (pending * 100 / burn_total).clamp(0, 100)
    }
}

/// Text progress bar of `width` cells, `filled` of `total` full.
#[must_use]
pub fn bar(filled: i64, total: i64, width: usize) -> String {
    let cells = if total <= 0 {
        0
    } else {
        ((filled.clamp(0, total) * width as i64 + total - 1) / total) as usize
    };
    let cells = cells.min(width);
    format!("{}{}", "█".repeat(cells), "░".repeat(width - cells))
}

/// `12345` as `12,345`.
#[must_use]
pub fn group(n: i64) -> String {
    let digits = n.abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    if n < 0 { format!("-{out}") } else { out }
}

/// Saved dynamo data (block entity JSON).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Saved {
    /// Fuel energy waiting to burn (PF).
    pub pending: i64,
    /// Energy in the buffer (PF).
    pub stored: i64,
    /// Energy value of the item being burnt (PF), for the progress bar.
    pub burn_total: i64,
    /// Fuel slot contents.
    pub fuel: FuelSlot,
}

/// Saved dynamo data as JSON text.
#[must_use]
pub fn save_json(s: &Saved) -> String {
    let mut text = format!(
        "{{\"pending\":{},\"stored\":{},\"burn_total\":{}",
        s.pending, s.stored, s.burn_total
    );
    if let Some((item, count)) = &s.fuel {
        text.push_str(&format!(",\"fuel\":\"{item}\",\"fuel_count\":{count}"));
    }
    text.push('}');
    text
}

/// Reads [`Saved`] from [`save_json`] text (older saves without the slot fields load too),
/// clamped to valid ranges.
#[must_use]
pub fn load_json(text: &str) -> Option<Saved> {
    let field = |name: &str| -> Option<i64> {
        let at = text.find(&format!("\"{name}\":"))? + name.len() + 3;
        let rest = &text[at..];
        let end = rest
            .find(|c: char| !(c.is_ascii_digit() || c == '-'))
            .unwrap_or(rest.len());
        rest[..end].parse().ok()
    };
    let fuel = (|| {
        let at = text.find("\"fuel\":\"")? + "\"fuel\":\"".len();
        let end = text[at..].find('"')? + at;
        let item = normalize(&text[at..end]);
        let count = u8::try_from(field("fuel_count")?.clamp(1, 64)).ok()?;
        fuel_value(&item).map(|_| (item, count))
    })();
    Some(Saved {
        pending: field("pending")?.clamp(0, MAX_FUEL),
        stored: field("stored")?.clamp(0, BUFFER),
        burn_total: field("burn_total").unwrap_or(0).clamp(0, MAX_FUEL),
        fuel,
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn save_round_trips_and_clamps() {
        let s = Saved {
            pending: 16_000,
            stored: 250,
            burn_total: 16_000,
            fuel: Some(("minecraft:coal".into(), 12)),
        };
        assert_eq!(load_json(&save_json(&s)), Some(s));
        let wild = Saved {
            pending: -5,
            stored: 99_999_999,
            ..Saved::default()
        };
        assert_eq!(
            load_json(&save_json(&wild)),
            Some(Saved {
                stored: BUFFER,
                ..Saved::default()
            })
        );
        assert_eq!(load_json("garbage"), None);
    }

    #[test]
    fn old_saves_without_a_slot_still_load() {
        assert_eq!(
            load_json("{\"pending\":160,\"stored\":7}"),
            Some(Saved {
                pending: 160,
                stored: 7,
                ..Saved::default()
            })
        );
    }

    use super::*;

    #[test]
    fn host_item_keys_have_no_namespace() {
        // The host reports Java items as "coal", not "minecraft:coal".
        assert_eq!(burn_ticks("coal"), Some(1600));
        assert_eq!(burn_ticks("oak_planks"), Some(300));
        assert_eq!(burn_ticks("stone"), None);
        assert_eq!(burn_ticks("jos:silicon"), None);
        assert_eq!(normalize("coal"), "minecraft:coal");
        assert_eq!(normalize("jos:silicon"), "jos:silicon");
    }

    #[test]
    fn fuel_slot_insert_and_take() {
        let mut slot = None;
        assert_eq!(slot_insert(&mut slot, "coal", 30), 30);
        assert_eq!(slot_insert(&mut slot, "minecraft:coal", 64), 34);
        assert_eq!(slot, Some(("minecraft:coal".into(), 64)));
        assert_eq!(slot_insert(&mut slot, "charcoal", 1), 0, "different fuel");
        assert_eq!(slot_insert(&mut slot, "stone", 1), 0, "not a fuel");
        assert_eq!(
            slot_take(&mut slot, 32),
            Some(("minecraft:coal".into(), 32))
        );
        assert_eq!(slot, Some(("minecraft:coal".into(), 32)));
        assert_eq!(
            slot_take(&mut slot, 99),
            Some(("minecraft:coal".into(), 32))
        );
        assert_eq!(slot, None);
        assert_eq!(slot_take(&mut slot, 1), None);
        let mut boats = None;
        assert_eq!(slot_insert(&mut boats, "oak_boat", 5), 1);
    }

    #[test]
    fn refuel_starts_one_item_when_idle_with_room() {
        let (mut pending, mut total) = (0, 0);
        let mut slot = Some(("minecraft:coal".to_owned(), 2));
        assert!(!refuel(&mut pending, &mut total, &mut slot, 0), "no room");
        assert!(refuel(&mut pending, &mut total, &mut slot, 100));
        assert_eq!((pending, total), (16_000, 16_000));
        assert_eq!(slot, Some(("minecraft:coal".into(), 1)));
        assert!(
            !refuel(&mut pending, &mut total, &mut slot, 100),
            "still burning"
        );
        pending = 0;
        assert!(refuel(&mut pending, &mut total, &mut slot, 100));
        assert_eq!(slot, None);
        pending = 0;
        assert!(
            !refuel(&mut pending, &mut total, &mut slot, 100),
            "empty slot"
        );
    }

    #[test]
    fn readout_helpers() {
        assert_eq!(group(0), "0");
        assert_eq!(group(20_000), "20,000");
        assert_eq!(group(1_234_567), "1,234,567");
        assert_eq!(bar(0, 10, 10), "░░░░░░░░░░");
        assert_eq!(bar(5, 10, 10), "█████░░░░░");
        assert_eq!(bar(1, 1000, 10), "█░░░░░░░░░");
        assert_eq!(bar(10, 10, 10), "██████████");
        assert_eq!(burn_percent(8_000, 16_000), 50);
        assert_eq!(burn_percent(0, 16_000), 0);
        assert_eq!(burn_percent(5, 0), 0);
    }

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
