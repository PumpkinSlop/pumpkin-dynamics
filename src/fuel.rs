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
    generate_at(pending, room, GEN_PER_TICK)
}

/// [`generate`] at a caller-supplied PF/t (output augment).
#[must_use]
pub fn generate_at(pending: i64, room: i64, rate: i64) -> i64 {
    rate.min(pending).min(room).max(0)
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
    if id.ends_with("_boat")
        || id.ends_with("_raft")
        || id.ends_with("_bucket")
        || id == "bucket"
        || id == "cake"
    {
        1
    } else if id.ends_with("_sign") || id == "honey_bottle" {
        16
    } else {
        64
    }
}

/// One fuel stack in the dynamo slot (enchants for the Disenchantment Dynamo).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FuelStack {
    /// Item key with namespace.
    pub item: String,
    /// Count in the slot.
    pub count: u8,
    /// Enchantments `(id, level)` (empty for every dynamo except Disenchantment).
    pub enchants: Vec<(String, u32)>,
}

impl FuelStack {
    /// Item and count, no enchantments.
    #[must_use]
    pub fn plain(item: &str, count: u8) -> Self {
        Self {
            item: normalize(item),
            count,
            enchants: Vec::new(),
        }
    }
}

/// Most items the fuel slot holds of `stack`. Enchanted gear and books are 1
/// (vanilla enchanted-book max stack).
#[must_use]
pub fn slot_stack_limit(stack: &FuelStack) -> u8 {
    if stack.enchants.is_empty() {
        stack_limit(&stack.item)
    } else {
        1
    }
}

/// The fuel slot.
pub type FuelSlot = Option<FuelStack>;

/// Puts up to `count` of `item` into `slot`; returns how many went in (0 for non-fuel or a
/// different item already in the slot).
pub fn slot_insert(slot: &mut FuelSlot, item: &str, count: u8) -> u8 {
    slot_insert_if(slot, item, count, |i| fuel_value(i).is_some())
}

/// [`slot_insert`] with a caller-supplied fuel predicate (other dynamo kinds).
pub fn slot_insert_if(
    slot: &mut FuelSlot,
    item: &str,
    count: u8,
    is_fuel: impl Fn(&str) -> bool,
) -> u8 {
    let item = normalize(item);
    if !is_fuel(&item) || count == 0 {
        return 0;
    }
    slot_insert_stack(slot, FuelStack::plain(&item, count))
}

/// Puts `stack` into `slot` when the item (and enchants) match.
pub fn slot_insert_stack(slot: &mut FuelSlot, stack: FuelStack) -> u8 {
    if stack.count == 0 {
        return 0;
    }
    let limit = slot_stack_limit(&stack);
    match slot {
        None => {
            let n = stack.count.min(limit);
            *slot = Some(FuelStack { count: n, ..stack });
            n
        }
        Some(have) if have.item == stack.item && have.enchants == stack.enchants => {
            let n = stack.count.min(limit.saturating_sub(have.count));
            have.count += n;
            n
        }
        Some(_) => 0,
    }
}

/// Removes up to `amount` items from the slot and returns them.
pub fn slot_take(slot: &mut FuelSlot, amount: u8) -> FuelSlot {
    let have = slot.take()?;
    let n = amount.min(have.count);
    if n < have.count {
        *slot = Some(FuelStack {
            count: have.count - n,
            ..have.clone()
        });
    }
    (n > 0).then_some(FuelStack { count: n, ..have })
}

/// Starts burning the next fuel item when nothing is burning and the buffer has room.
/// Returns true when an item was consumed.
pub fn refuel(pending: &mut i64, burn_total: &mut i64, slot: &mut FuelSlot, room: i64) -> bool {
    refuel_full(
        pending,
        burn_total,
        slot,
        room,
        |s| fuel_value(&s.item),
        |_| None,
    )
    .consumed
}

/// Result of trying to start the next fuel item.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Refuel {
    /// True when one item was taken from the slot and `pending` was filled.
    pub consumed: bool,
    /// Leftover container that did not fit in the slot (more fuel still there).
    pub drop: Option<String>,
}

/// [`refuel`] for other dynamo kinds. `drop` is a leftover container to spawn in the world.
pub fn refuel_full(
    pending: &mut i64,
    burn_total: &mut i64,
    slot: &mut FuelSlot,
    room: i64,
    value_of: impl Fn(&FuelStack) -> Option<i64>,
    leftover_of: impl Fn(&FuelStack) -> Option<String>,
) -> Refuel {
    if *pending > 0 || room <= 0 {
        return Refuel::default();
    }
    let Some(have) = slot.as_ref() else {
        return Refuel::default();
    };
    let Some(value) = value_of(have) else {
        return Refuel::default();
    };
    let leftover = leftover_of(have);
    let left = have.count - 1;
    if left == 0 {
        *slot = leftover.map(|item| FuelStack::plain(&item, 1));
        *pending = value;
        *burn_total = value;
        return Refuel {
            consumed: true,
            drop: None,
        };
    }
    if let Some(c) = slot.as_mut() {
        c.count = left;
    }
    *pending = value;
    *burn_total = value;
    Refuel {
        consumed: true,
        drop: leftover,
    }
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
    /// Output augment installed.
    pub output: bool,
    /// Efficiency augment installed.
    pub efficiency: bool,
    /// Redstone control mode.
    pub rs: crate::rs::Mode,
}

/// Fuel/augments to drop on break: restored RAM wins (newer than last save);
/// unrestored RAM is an empty stub, so disk NBT wins.
#[must_use]
pub fn break_drop(ram: Option<Saved>, ram_restored: bool, disk: Option<Saved>) -> Option<Saved> {
    if ram_restored {
        ram.or(disk)
    } else {
        disk.or(ram)
    }
}

/// Saved dynamo data as JSON text.
#[must_use]
pub fn save_json(s: &Saved) -> String {
    let mut text = format!(
        "{{\"pending\":{},\"stored\":{},\"burn_total\":{}",
        s.pending, s.stored, s.burn_total
    );
    if let Some(fuel) = &s.fuel {
        text.push_str(&format!(
            ",\"fuel\":\"{}\",\"fuel_count\":{}",
            fuel.item, fuel.count
        ));
        if !fuel.enchants.is_empty() {
            let list: Vec<String> = fuel
                .enchants
                .iter()
                .map(|(id, lvl)| format!("{id}:{lvl}"))
                .collect();
            text.push_str(&format!(",\"enchants\":\"{}\"", list.join(",")));
        }
    }
    if s.output {
        text.push_str(",\"output\":true");
    }
    if s.efficiency {
        text.push_str(",\"efficiency\":true");
    }
    if let Some(rs) = s.rs.token() {
        text.push_str(&format!(",\"rs\":\"{rs}\""));
    }
    text.push('}');
    text
}

fn parse_enchants(text: &str) -> Vec<(String, u32)> {
    let Some(at) = text.find("\"enchants\":\"") else {
        return Vec::new();
    };
    let at = at + "\"enchants\":\"".len();
    let Some(end) = text[at..].find('"') else {
        return Vec::new();
    };
    text[at..at + end]
        .split(',')
        .filter_map(|pair| {
            let (id, lvl) = pair.rsplit_once(':')?;
            let lvl = lvl.parse().ok()?;
            Some((normalize(id), lvl))
        })
        .collect()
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
    let flag = |name: &str| text.contains(&format!("\"{name}\":true"));
    let fuel = (|| {
        let at = text.find("\"fuel\":\"")? + "\"fuel\":\"".len();
        let end = text[at..].find('"')? + at;
        let item = normalize(&text[at..end]);
        let count = u8::try_from(field("fuel_count")?.clamp(1, 64)).ok()?;
        if item.ends_with(":air") || item == "air" {
            None
        } else {
            Some(FuelStack {
                item,
                count,
                enchants: parse_enchants(text),
            })
        }
    })();
    Some(Saved {
        pending: field("pending")?.clamp(0, MAX_FUEL),
        stored: field("stored")?.clamp(0, BUFFER),
        burn_total: field("burn_total").unwrap_or(0).clamp(0, MAX_FUEL),
        fuel,
        output: flag("output"),
        efficiency: flag("efficiency"),
        rs: parse_rs(text),
    })
}

fn parse_rs(text: &str) -> crate::rs::Mode {
    let Some(at) = text.find("\"rs\":\"") else {
        return crate::rs::Mode::Ignore;
    };
    let at = at + "\"rs\":\"".len();
    let Some(end) = text[at..].find('"') else {
        return crate::rs::Mode::Ignore;
    };
    crate::rs::Mode::from_token(&text[at..at + end])
}

#[cfg(test)]
mod tests {
    #[test]
    fn save_round_trips_and_clamps() {
        let s = Saved {
            pending: 16_000,
            stored: 250,
            burn_total: 16_000,
            fuel: Some(FuelStack::plain("minecraft:coal", 12)),
            ..Saved::default()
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
        assert_eq!(slot, Some(FuelStack::plain("minecraft:coal", 64)));
        assert_eq!(slot_insert(&mut slot, "charcoal", 1), 0, "different fuel");
        assert_eq!(slot_insert(&mut slot, "stone", 1), 0, "not a fuel");
        assert_eq!(
            slot_take(&mut slot, 32),
            Some(FuelStack::plain("minecraft:coal", 32))
        );
        assert_eq!(slot, Some(FuelStack::plain("minecraft:coal", 32)));
        assert_eq!(
            slot_take(&mut slot, 99),
            Some(FuelStack::plain("minecraft:coal", 32))
        );
        assert_eq!(slot, None);
        assert_eq!(slot_take(&mut slot, 1), None);
        let mut boats = None;
        assert_eq!(slot_insert(&mut boats, "oak_boat", 5), 1);
    }

    #[test]
    fn refuel_starts_one_item_when_idle_with_room() {
        let (mut pending, mut total) = (0, 0);
        let mut slot = Some(FuelStack::plain("minecraft:coal", 2));
        assert!(!refuel(&mut pending, &mut total, &mut slot, 0), "no room");
        assert!(refuel(&mut pending, &mut total, &mut slot, 100));
        assert_eq!((pending, total), (16_000, 16_000));
        assert_eq!(slot, Some(FuelStack::plain("minecraft:coal", 1)));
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

    #[test]
    fn leftover_container_fills_empty_slot_or_drops() {
        let value = |s: &FuelStack| crate::kinds::Kind::Magmatic.fuel_value(&s.item);
        let left = |s: &FuelStack| {
            crate::kinds::Kind::Magmatic
                .leftover(&s.item)
                .map(str::to_owned)
        };
        let (mut pending, mut total) = (0, 0);
        let mut slot = Some(FuelStack::plain("minecraft:lava_bucket", 1));
        let r = refuel_full(&mut pending, &mut total, &mut slot, 100, value, left);
        assert!(r.consumed);
        assert_eq!(r.drop, None);
        assert_eq!(slot, Some(FuelStack::plain("minecraft:bucket", 1)));
        assert_eq!(pending, 100_000);
        pending = 0;
        assert!(!refuel_full(&mut pending, &mut total, &mut slot, 100, value, left).consumed);

        let value = |s: &FuelStack| crate::kinds::Kind::Compression.fuel_value(&s.item);
        let left = |s: &FuelStack| {
            crate::kinds::Kind::Compression
                .leftover(&s.item)
                .map(str::to_owned)
        };
        pending = 0;
        slot = Some(FuelStack::plain("minecraft:honey_bottle", 2));
        let r = refuel_full(&mut pending, &mut total, &mut slot, 100, value, left);
        assert_eq!(r.drop.as_deref(), Some("minecraft:glass_bottle"));
        assert_eq!(slot, Some(FuelStack::plain("minecraft:honey_bottle", 1)));
    }

    #[test]
    fn stack_limits_match_vanilla_containers() {
        assert_eq!(stack_limit("minecraft:lava_bucket"), 1);
        assert_eq!(stack_limit("minecraft:bucket"), 1);
        assert_eq!(stack_limit("minecraft:honey_bottle"), 16);
        assert_eq!(stack_limit("minecraft:cake"), 1);
        assert_eq!(stack_limit("minecraft:coal"), 64);
    }

    #[test]
    fn load_json_keeps_non_stirling_items() {
        let s = Saved {
            fuel: Some(FuelStack::plain("minecraft:lava_bucket", 1)),
            pending: 100_000,
            stored: 0,
            burn_total: 100_000,
            ..Saved::default()
        };
        assert_eq!(load_json(&save_json(&s)), Some(s));
        let empty = Saved {
            fuel: Some(FuelStack::plain("minecraft:bucket", 1)),
            ..Saved::default()
        };
        assert_eq!(load_json(&save_json(&empty)), Some(empty));
    }

    #[test]
    fn save_round_trips_enchants_and_augments() {
        let s = Saved {
            pending: 368_000,
            stored: 10,
            burn_total: 368_000,
            fuel: Some(FuelStack {
                item: "minecraft:diamond_sword".into(),
                count: 1,
                enchants: vec![("minecraft:sharpness".into(), 5)],
            }),
            output: true,
            efficiency: true,
            rs: crate::rs::Mode::High,
        };
        assert_eq!(load_json(&save_json(&s)), Some(s));
        let old = load_json("{\"pending\":1,\"stored\":2,\"burn_total\":3}").unwrap();
        assert!(!old.output && !old.efficiency && old.fuel.is_none());
        assert_eq!(old.rs, crate::rs::Mode::Ignore);
    }

    #[test]
    fn enchanted_books_and_gear_cap_at_one() {
        let book = FuelStack {
            item: "minecraft:enchanted_book".into(),
            count: 3,
            enchants: vec![("minecraft:unbreaking".into(), 3)],
        };
        assert_eq!(slot_stack_limit(&book), 1);
        let mut slot = None;
        assert_eq!(slot_insert_stack(&mut slot, book.clone()), 1);
        assert_eq!(slot_insert_stack(&mut slot, book), 0);
        assert_eq!(slot.as_ref().map(|s| s.count), Some(1));
        let sword = FuelStack {
            item: "minecraft:diamond_sword".into(),
            count: 1,
            enchants: vec![("minecraft:sharpness".into(), 1)],
        };
        let mut gear = None;
        assert_eq!(slot_insert_stack(&mut gear, sword.clone()), 1);
        assert_eq!(slot_insert_stack(&mut gear, sword), 0);
    }

    #[test]
    fn break_drop_prefers_disk_until_ram_is_restored() {
        let disk = Saved {
            pending: 16_000,
            fuel: Some(FuelStack::plain("minecraft:coal", 4)),
            output: true,
            ..Saved::default()
        };
        let empty = Saved::default();
        assert_eq!(
            break_drop(Some(empty.clone()), false, Some(disk.clone())),
            Some(disk.clone()),
            "unrestored RAM is a stub"
        );
        assert_eq!(
            break_drop(Some(empty.clone()), true, Some(disk.clone())),
            Some(empty),
            "restored RAM is newer than disk"
        );
        assert_eq!(break_drop(None, false, Some(disk.clone())), Some(disk));
        assert_eq!(break_drop(None, false, None), None);
    }
}
