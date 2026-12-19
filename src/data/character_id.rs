use crate::Error;

const BASE_RADIX: u32 = 10_000;
const BP_RADIX: u32 = 100_000;
const MAX_BP: u8 = 99;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum CharacterFlag {
    Normal = 0,
    Shingi = 1,
    Kibou = 2,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CharacterId(u32);

impl CharacterId {
    pub fn compose(bp_variant: u8, flag: CharacterFlag, base: u16) -> Result<Self, Error> {
        if bp_variant > MAX_BP || !(1_000..=9_999).contains(&base) {
            return Err(Error::InvalidValue("CharacterID"));
        }
        // ID = BP variant × 100,000 + flag × 10,000 + the four-digit base ID.
        u32::from(bp_variant)
            .checked_mul(BP_RADIX)
            .and_then(|id| id.checked_add(u32::from(flag as u8) * BASE_RADIX))
            .and_then(|id| id.checked_add(u32::from(base)))
            .map(Self)
            .ok_or(Error::ArithmeticOverflow)
    }

    pub const fn value(self) -> u32 {
        self.0
    }

    pub fn base(self) -> u16 {
        // Only identity comparison and the base-name lookup use ID modulo 10,000.
        (self.0 % BASE_RADIX) as u16
    }

    pub fn validate_bp(self, actual_bp: u8) -> Result<(), Error> {
        let variant = self.0 / BP_RADIX;
        if actual_bp > MAX_BP || (variant != 0 && variant != u32::from(actual_bp)) {
            return Err(Error::InvalidValue("Character BP"));
        }
        Ok(())
    }
}

impl TryFrom<u32> for CharacterId {
    type Error = Error;

    fn try_from(id: u32) -> Result<Self, Error> {
        // Decimal division separates the BP variant, the flag digit and the four-digit base.
        let invalid = Error::InvalidValue("CharacterID");
        let bp = u8::try_from(id / BP_RADIX).map_err(|_| invalid.clone())?;
        let flag = match (id / BASE_RADIX) % 10 {
            0 => CharacterFlag::Normal,
            1 => CharacterFlag::Shingi,
            2 => CharacterFlag::Kibou,
            _ => return Err(invalid),
        };
        let composed = Self::compose(bp, flag, (id % BASE_RADIX) as u16)?;
        if composed.value() != id {
            return Err(invalid);
        }
        Ok(composed)
    }
}

pub fn validate_distinct_characters(ids: impl IntoIterator<Item = u32>) -> Result<(), Error> {
    let mut bases = std::collections::BTreeSet::new();
    for value in ids {
        let id = CharacterId::try_from(value)?;
        if !bases.insert(id.base()) {
            return Err(Error::DuplicateId {
                kind: "base character",
                id: u32::from(id.base()),
            });
        }
    }
    Ok(())
}
