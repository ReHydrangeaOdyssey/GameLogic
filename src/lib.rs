//! Deterministic game calculations shared by the client and game server.
//! Callers supply validated master data, initial state, time and random state.
#![forbid(unsafe_code)]

pub mod ability;
pub mod battle;
pub mod data;
#[cfg(feature = "master-source")]
pub mod master_source;
pub mod party;
pub mod pseudorandom;
pub mod quest;
pub mod skill;
pub mod tactics;

pub use battle::{damage, status_abnormality};
pub use data::{enums, master_data, model};
pub use party::{follower, formation, party_rank};
pub use skill::composite_skill;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    InvalidValue(&'static str),
    MissingMasterData { kind: &'static str, id: u32 },
    DuplicateId { kind: &'static str, id: u32 },
    InvalidFormation,
    InvalidFollower,
    InvalidEquipment,
    EmptyParty,
    ArithmeticOverflow,
    TacticsUnavailable,
    UnresolvedNumericSkillCode,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidValue(name) => write!(f, "invalid {name}"),
            Self::MissingMasterData { kind, id } => write!(f, "missing {kind} {id}"),
            Self::DuplicateId { kind, id } => write!(f, "duplicate {kind} {id}"),
            other => write!(f, "{other:?}"),
        }
    }
}

impl std::error::Error for Error {}

pub(crate) fn nonnegative(value: f32, name: &'static str) -> Result<(), Error> {
    if value.is_finite() && value >= 0.0 {
        Ok(())
    } else {
        Err(Error::InvalidValue(name))
    }
}

pub(crate) fn rate(value: f32) -> Result<(), Error> {
    if value.is_finite() && (0.0..=1.0).contains(&value) {
        Ok(())
    } else {
        Err(Error::InvalidValue("rate"))
    }
}
