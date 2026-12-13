//! Thermal-style redstone control: Ignore / High / Low.

/// Dynamo redstone mode (Thermal RS Control I).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// Always run (Thermal default / ignored).
    #[default]
    Ignore,
    /// Run only when the dynamo is powered.
    High,
    /// Run only when the dynamo is unpowered.
    Low,
}

impl Mode {
    /// True when generation / fuel / push may run.
    #[must_use]
    pub fn allows(self, powered: bool) -> bool {
        match self {
            Mode::Ignore => true,
            Mode::High => powered,
            Mode::Low => !powered,
        }
    }

    /// Cycle Ignore → High → Low → Ignore (GUI click).
    #[must_use]
    pub fn next(self) -> Self {
        match self {
            Mode::Ignore => Mode::High,
            Mode::High => Mode::Low,
            Mode::Low => Mode::Ignore,
        }
    }

    /// Short GUI label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Mode::Ignore => "Ignore",
            Mode::High => "High",
            Mode::Low => "Low",
        }
    }

    /// Hopper-icon item for the RS slot.
    #[must_use]
    pub const fn icon(self) -> &'static str {
        match self {
            Mode::Ignore => "minecraft:lever",
            Mode::High => "minecraft:redstone_torch",
            Mode::Low => "minecraft:redstone",
        }
    }

    /// DynData token (`None` = default Ignore, omitted from JSON).
    #[must_use]
    pub const fn token(self) -> Option<&'static str> {
        match self {
            Mode::Ignore => None,
            Mode::High => Some("high"),
            Mode::Low => Some("low"),
        }
    }

    /// Parse a DynData token.
    #[must_use]
    pub fn from_token(s: &str) -> Self {
        match s {
            "high" => Mode::High,
            "low" => Mode::Low,
            _ => Mode::Ignore,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignore_always_runs() {
        assert!(Mode::Ignore.allows(true));
        assert!(Mode::Ignore.allows(false));
    }

    #[test]
    fn high_and_low() {
        assert!(Mode::High.allows(true));
        assert!(!Mode::High.allows(false));
        assert!(!Mode::Low.allows(true));
        assert!(Mode::Low.allows(false));
    }

    #[test]
    fn cycle_and_tokens() {
        assert_eq!(Mode::Ignore.next(), Mode::High);
        assert_eq!(Mode::High.next(), Mode::Low);
        assert_eq!(Mode::Low.next(), Mode::Ignore);
        assert_eq!(Mode::High.token(), Some("high"));
        assert_eq!(Mode::from_token("low"), Mode::Low);
        assert_eq!(Mode::from_token(""), Mode::Ignore);
        assert_eq!(Mode::from_token("high").label(), "High");
    }
}
