//! Magmatic / Compression fluid tanks (mB via modkit-core).

use crate::fuel::{FuelSlot, FuelStack};

/// One bucket in millibuckets.
pub const BUCKET_MB: i64 = 1000;
/// Thermal-like dynamo tank size (4 buckets).
pub const CAPACITY_MB: i64 = 4000;
/// Honey-bottle stand-in for Compression (creosote-scale). Pipes insert this id.
pub const HONEY: &str = "pumpkin_dynamics:honey";

/// Tank + fuel numbers for a fluid dynamo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spec {
    /// Fluid id stored in the tank.
    pub fluid: &'static str,
    /// Tank capacity (mB).
    pub capacity: i64,
    /// PF one bucket (1000 mB) is worth, before augments.
    pub bucket_pf: i64,
    /// Item that pours one bucket into the tank.
    pub fill_item: &'static str,
}

impl Spec {
    /// Magmatic: lava, 100,000 PF / bucket.
    pub const MAGMATIC: Self = Self {
        fluid: pumpkin_modkit::fluid::LAVA,
        capacity: CAPACITY_MB,
        bucket_pf: 100_000,
        fill_item: "minecraft:lava_bucket",
    };
    /// Compression: honey stand-in, 20,000 PF / bottle-as-bucket.
    pub const COMPRESSION: Self = Self {
        fluid: HONEY,
        capacity: CAPACITY_MB,
        bucket_pf: 20_000,
        fill_item: "minecraft:honey_bottle",
    };

    /// PF per millibucket (integer; bucket_pf is a multiple of 1000).
    #[must_use]
    pub const fn pf_per_mb(self) -> i64 {
        self.bucket_pf / BUCKET_MB
    }

    /// True when `item` is the fill container for this tank.
    #[must_use]
    pub fn is_fill_item(self, item: &str) -> bool {
        let id = item.strip_prefix("minecraft:").unwrap_or(item);
        let fill = self
            .fill_item
            .strip_prefix("minecraft:")
            .unwrap_or(self.fill_item);
        id == fill
    }
}

/// Result of pouring one fill container from the fuel slot into a tank.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pour {
    /// True when one container was consumed and 1000 mB should be inserted.
    pub accepted: bool,
    /// Leftover empty container that did not fit in the slot.
    pub drop: Option<String>,
}

/// True when an insert/simulate result is a full bucket.
#[must_use]
pub fn is_full_bucket(amount: i64) -> bool {
    amount == BUCKET_MB
}

/// True when the hand still holds `expected` (`None` = empty), so overwrite is safe.
#[must_use]
pub fn hand_still_ours(held: Option<&str>, expected: Option<&str>) -> bool {
    match (held, expected) {
        (None, None) => true,
        (Some(h), Some(e)) => crate::fuel::normalize(h) == crate::fuel::normalize(e),
        _ => false,
    }
}

/// If the slot holds a fill container and `room_mb` ≥ 1000, consume one and leave
/// the empty container (or drop it when more fill remains).
pub fn pour_container(
    slot: &mut FuelSlot,
    room_mb: i64,
    is_fill: impl Fn(&str) -> bool,
    leftover_of: impl Fn(&str) -> Option<&'static str>,
) -> Pour {
    if room_mb < BUCKET_MB {
        return Pour::default();
    }
    let Some(have) = slot.as_ref() else {
        return Pour::default();
    };
    if !is_fill(&have.item) {
        return Pour::default();
    }
    let leftover = leftover_of(&have.item).map(str::to_owned);
    let left = have.count.saturating_sub(1);
    if left == 0 {
        *slot = leftover.map(|item| FuelStack::plain(&item, 1));
        return Pour {
            accepted: true,
            drop: None,
        };
    }
    if let Some(c) = slot.as_mut() {
        c.count = left;
    }
    Pour {
        accepted: true,
        drop: leftover,
    }
}

/// Consume one fill container only if simulate and insert both accept exactly
/// [`BUCKET_MB`]. A partial real insert is extracted back and the slot restored.
///
/// `room` is not enough: a tank can have space but reject the dynamo's fluid
/// (wrong fluid already stored). Callers must simulate the insert.
pub fn commit_bucket(
    slot: &mut FuelSlot,
    is_fill: impl Fn(&str) -> bool,
    leftover_of: impl Fn(&str) -> Option<&'static str>,
    simulate: impl FnOnce() -> Result<i64, String>,
    insert: impl FnOnce() -> Result<i64, String>,
    extract_partial: impl FnOnce(i64),
) -> Pour {
    let Some(have) = slot.as_ref() else {
        return Pour::default();
    };
    if !is_fill(&have.item) {
        return Pour::default();
    }
    match simulate() {
        Ok(n) if is_full_bucket(n) => {}
        _ => return Pour::default(),
    }
    let before = slot.clone();
    let pour = pour_container(slot, BUCKET_MB, is_fill, leftover_of);
    if !pour.accepted {
        *slot = before;
        return Pour::default();
    }
    match insert() {
        Ok(n) if is_full_bucket(n) => pour,
        Ok(n) if n > 0 => {
            extract_partial(n);
            *slot = before;
            Pour::default()
        }
        _ => {
            *slot = before;
            Pour::default()
        }
    }
}

/// Millibuckets to extract so `pending` can cover at least `want_pf` at `pf_per_mb`.
#[must_use]
pub fn mb_for_pf(want_pf: i64, pf_per_mb: i64) -> i64 {
    if want_pf <= 0 || pf_per_mb <= 0 {
        0
    } else {
        (want_pf + pf_per_mb - 1) / pf_per_mb
    }
}

/// PF from `mb` millibuckets at `pf_per_mb`, then the augment transform.
#[must_use]
pub fn apply_extracted(mb: i64, pf_per_mb: i64, apply: impl Fn(i64) -> i64) -> i64 {
    if mb <= 0 {
        0
    } else {
        apply(mb.saturating_mul(pf_per_mb)).max(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fuel::FuelStack;

    #[test]
    fn thermal_bucket_energy() {
        assert_eq!(Spec::MAGMATIC.pf_per_mb(), 100);
        assert_eq!(Spec::COMPRESSION.pf_per_mb(), 20);
        assert_eq!(Spec::MAGMATIC.capacity, 4000);
        assert!(Spec::MAGMATIC.is_fill_item("lava_bucket"));
        assert!(Spec::COMPRESSION.is_fill_item("minecraft:honey_bottle"));
        assert!(!Spec::MAGMATIC.is_fill_item("bucket"));
    }

    #[test]
    fn pour_lava_leaves_empty_bucket() {
        let mut slot = Some(FuelStack::plain("minecraft:lava_bucket", 1));
        let r = pour_container(
            &mut slot,
            4000,
            |i| Spec::MAGMATIC.is_fill_item(i),
            |_| Some("minecraft:bucket"),
        );
        assert!(r.accepted);
        assert_eq!(r.drop, None);
        assert_eq!(slot, Some(FuelStack::plain("minecraft:bucket", 1)));
        assert!(
            !pour_container(
                &mut slot,
                4000,
                |i| Spec::MAGMATIC.is_fill_item(i),
                |_| Some("minecraft:bucket"),
            )
            .accepted
        );
    }

    #[test]
    fn pour_stacked_honey_drops_glass() {
        let mut slot = Some(FuelStack::plain("minecraft:honey_bottle", 2));
        let r = pour_container(
            &mut slot,
            4000,
            |i| Spec::COMPRESSION.is_fill_item(i),
            |_| Some("minecraft:glass_bottle"),
        );
        assert!(r.accepted);
        assert_eq!(r.drop.as_deref(), Some("minecraft:glass_bottle"));
        assert_eq!(slot, Some(FuelStack::plain("minecraft:honey_bottle", 1)));
        let full = pour_container(
            &mut slot,
            500,
            |i| Spec::COMPRESSION.is_fill_item(i),
            |_| Some("minecraft:glass_bottle"),
        );
        assert!(!full.accepted);
    }

    #[test]
    fn mb_covers_generation_rate() {
        assert_eq!(mb_for_pf(40, 100), 1);
        assert_eq!(mb_for_pf(40, 20), 2);
        assert_eq!(mb_for_pf(80, 20), 4);
        assert_eq!(mb_for_pf(0, 100), 0);
        assert_eq!(apply_extracted(2, 20, |v| v), 40);
        assert_eq!(apply_extracted(1, 100, |v| v * 85 / 100), 85);
        assert!(is_full_bucket(BUCKET_MB));
        assert!(!is_full_bucket(999));
        assert!(!is_full_bucket(0));
    }

    #[test]
    fn commit_skips_when_tank_holds_other_fluid() {
        let mut tank = pumpkin_modkit::fluid::Tank::new(CAPACITY_MB);
        assert_eq!(tank.insert(HONEY, 1000), 1000);
        assert_eq!(tank.room(), 3000);
        assert_eq!(tank.accepts(Spec::MAGMATIC.fluid, BUCKET_MB), 0);
        let tank = std::cell::RefCell::new(tank);
        let lava = Spec::MAGMATIC.fluid;
        let mut slot = Some(FuelStack::plain("minecraft:lava_bucket", 1));
        let r = commit_bucket(
            &mut slot,
            |i| Spec::MAGMATIC.is_fill_item(i),
            |_| Some("minecraft:bucket"),
            || Ok(tank.borrow().accepts(lava, BUCKET_MB)),
            || Ok(tank.borrow_mut().insert(lava, BUCKET_MB)),
            |n| {
                let _ = tank.borrow_mut().extract(Some(lava), n);
            },
        );
        assert!(!r.accepted);
        assert_eq!(slot, Some(FuelStack::plain("minecraft:lava_bucket", 1)));
        assert_eq!(tank.borrow().amount, 1000);
        assert_eq!(tank.borrow().fluid, HONEY);
    }

    #[test]
    fn commit_pours_when_simulate_and_insert_are_full() {
        let tank = std::cell::RefCell::new(pumpkin_modkit::fluid::Tank::new(CAPACITY_MB));
        let lava = Spec::MAGMATIC.fluid;
        let mut slot = Some(FuelStack::plain("minecraft:lava_bucket", 1));
        let r = commit_bucket(
            &mut slot,
            |i| Spec::MAGMATIC.is_fill_item(i),
            |_| Some("minecraft:bucket"),
            || Ok(tank.borrow().accepts(lava, BUCKET_MB)),
            || Ok(tank.borrow_mut().insert(lava, BUCKET_MB)),
            |n| {
                let _ = tank.borrow_mut().extract(Some(lava), n);
            },
        );
        assert!(r.accepted);
        assert_eq!(r.drop, None);
        assert_eq!(slot, Some(FuelStack::plain("minecraft:bucket", 1)));
        assert_eq!(tank.borrow().amount, BUCKET_MB);
        assert_eq!(tank.borrow().fluid, Spec::MAGMATIC.fluid);
    }

    #[test]
    fn commit_restores_slot_on_partial_insert() {
        let mut slot = Some(FuelStack::plain("minecraft:lava_bucket", 1));
        let extracted = std::cell::Cell::new(0);
        let r = commit_bucket(
            &mut slot,
            |i| Spec::MAGMATIC.is_fill_item(i),
            |_| Some("minecraft:bucket"),
            || Ok(BUCKET_MB),
            || Ok(400),
            |n| extracted.set(n),
        );
        assert!(!r.accepted);
        assert_eq!(extracted.get(), 400);
        assert_eq!(slot, Some(FuelStack::plain("minecraft:lava_bucket", 1)));
    }

    #[test]
    fn commit_restores_slot_on_insert_error() {
        let mut slot = Some(FuelStack::plain("minecraft:honey_bottle", 2));
        let r = commit_bucket(
            &mut slot,
            |i| Spec::COMPRESSION.is_fill_item(i),
            |_| Some("minecraft:glass_bottle"),
            || Ok(BUCKET_MB),
            || Err("no core".into()),
            |_| panic!("no extract on insert error"),
        );
        assert!(!r.accepted);
        assert_eq!(slot, Some(FuelStack::plain("minecraft:honey_bottle", 2)));
    }

    #[test]
    fn commit_skips_on_simulate_error() {
        let mut slot = Some(FuelStack::plain("minecraft:lava_bucket", 1));
        let r = commit_bucket(
            &mut slot,
            |i| Spec::MAGMATIC.is_fill_item(i),
            |_| Some("minecraft:bucket"),
            || Err("missing plugin".into()),
            || panic!("no insert"),
            |_| panic!("no extract"),
        );
        assert!(!r.accepted);
        assert_eq!(slot, Some(FuelStack::plain("minecraft:lava_bucket", 1)));
    }

    #[test]
    fn hand_restore_only_when_ours() {
        assert!(hand_still_ours(None, None));
        assert!(hand_still_ours(Some("bucket"), Some("minecraft:bucket")));
        assert!(hand_still_ours(
            Some("minecraft:bucket"),
            Some("minecraft:bucket")
        ));
        assert!(!hand_still_ours(
            Some("minecraft:diamond_sword"),
            Some("minecraft:bucket")
        ));
        assert!(!hand_still_ours(Some("bucket"), None));
        assert!(!hand_still_ours(None, Some("minecraft:bucket")));
    }
}
