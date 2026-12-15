use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// The kind of audit being run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Transcript,
    Drift,
    Story,
    Absence,
}

impl Mode {
    /// Lowercase wire name for the mode.
    pub fn as_str(self) -> &'static str {
        match self {
            Mode::Transcript => "transcript",
            Mode::Drift => "drift",
            Mode::Story => "story",
            Mode::Absence => "absence",
        }
    }
}

impl fmt::Display for Mode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str((*self).as_str())
    }
}

impl FromStr for Mode {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_ascii_lowercase().as_str() {
            "transcript" => Ok(Mode::Transcript),
            "drift" => Ok(Mode::Drift),
            "story" => Ok(Mode::Story),
            "absence" => Ok(Mode::Absence),
            other => Err(format!("unknown mode '{other}'")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mode_round_trips_through_text() {
        for mode in [Mode::Transcript, Mode::Drift, Mode::Story, Mode::Absence] {
            let parsed = mode.to_string().parse::<Mode>();
            assert_eq!(parsed, Ok(mode));
        }
    }
}
