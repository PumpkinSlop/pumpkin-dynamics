//! Dynamo augments: sneak-right-click to install. One of each type per dynamo.

use crate::fuel;

/// Installed augment flags (at most one of each type).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Installed {
    /// Thermal Dynamo Output I: ×2 PF/t, −15% energy per fuel.
    pub output: bool,
    /// Thermal Dynamo Fuel Efficiency I: +10% energy per fuel.
    pub efficiency: bool,
}

impl Installed {
    /// Generation rate with output augment.
    #[must_use]
    pub fn gen_rate(self) -> i64 {
        if self.output {
            fuel::GEN_PER_TICK * 2
        } else {
            fuel::GEN_PER_TICK
        }
    }

    /// Push cap with output augment.
    #[must_use]
    pub fn push_rate(self) -> i64 {
        if self.output {
            fuel::MAX_PUSH * 2
        } else {
            fuel::MAX_PUSH
        }
    }

    /// Apply Thermal I penalties/bonuses to a fuel item's PF.
    #[must_use]
    pub fn apply_fuel(self, value: i64) -> i64 {
        let mut v = value;
        if self.output {
            v = v * 85 / 100;
        }
        if self.efficiency {
            v = v * 110 / 100;
        }
        v.max(1)
    }

    /// Short GUI label, empty if none installed.
    #[must_use]
    pub fn label(self) -> String {
        match (self.output, self.efficiency) {
            (false, false) => String::new(),
            (true, false) => "Out×2".into(),
            (false, true) => "Eff+10%".into(),
            (true, true) => "Out×2 Eff+10%".into(),
        }
    }

    /// Hopper title: dynamo name, then augment tag if any.
    #[must_use]
    pub fn title(self, base: &str) -> String {
        let extra = self.label();
        if extra.is_empty() {
            base.to_owned()
        } else {
            format!("{base} · {extra}")
        }
    }
}

/// Which augment item this is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Output / throughput boost.
    Output,
    /// Fuel efficiency.
    Efficiency,
}

impl Kind {
    /// Registry key.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Kind::Output => crate::content::OUTPUT_AUGMENT,
            Kind::Efficiency => crate::content::EFFICIENCY_AUGMENT,
        }
    }

    /// Parse a registry key.
    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        if key == crate::content::OUTPUT_AUGMENT {
            Some(Kind::Output)
        } else if key == crate::content::EFFICIENCY_AUGMENT {
            Some(Kind::Efficiency)
        } else {
            None
        }
    }

    /// Items registered **after** every dynamo. Append-only.
    pub const EXTRA: [Kind; 2] = [Kind::Output, Kind::Efficiency];
}

/// Creative does not consume the augment item on install.
#[must_use]
pub fn consume_item(creative: bool) -> bool {
    !creative
}

/// Tries to install `kind` onto `have`. `false` if that type is already there.
#[must_use]
pub fn install(have: &mut Installed, kind: Kind) -> bool {
    match kind {
        Kind::Output if !have.output => {
            have.output = true;
            true
        }
        Kind::Efficiency if !have.efficiency => {
            have.efficiency = true;
            true
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_matches_stirling_shell() {
        let a = Installed::default();
        assert_eq!(a.gen_rate(), fuel::GEN_PER_TICK);
        assert_eq!(a.push_rate(), fuel::MAX_PUSH);
        assert_eq!(a.apply_fuel(16_000), 16_000);
        assert!(a.label().is_empty());
        assert_eq!(a.title("Stirling Dynamo"), "Stirling Dynamo");
    }

    #[test]
    fn thermal_i_output_and_efficiency() {
        let mut a = Installed::default();
        assert!(install(&mut a, Kind::Output));
        assert!(!install(&mut a, Kind::Output), "one of each");
        assert_eq!(a.gen_rate(), 80);
        assert_eq!(a.push_rate(), 320);
        assert_eq!(a.apply_fuel(16_000), 13_600);
        assert!(install(&mut a, Kind::Efficiency));
        assert_eq!(a.apply_fuel(16_000), 14_960);
        assert_eq!(
            a.title("Stirling Dynamo"),
            "Stirling Dynamo · Out×2 Eff+10%"
        );
    }

    #[test]
    fn creative_keeps_the_item() {
        assert!(!consume_item(true));
        assert!(consume_item(false));
    }

    #[test]
    fn extra_keys_append() {
        assert_eq!(Kind::EXTRA[0].key(), crate::content::OUTPUT_AUGMENT);
        assert_eq!(Kind::EXTRA[1].key(), crate::content::EFFICIENCY_AUGMENT);
        assert_eq!(
            Kind::from_key(crate::content::OUTPUT_AUGMENT),
            Some(Kind::Output)
        );
        assert_eq!(Kind::from_key("minecraft:redstone"), None);
    }
}
