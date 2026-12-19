use crate::{Error, model::*};
use std::collections::BTreeMap;

const INDEX_SHIFT: u32 = 16;
const STAGE_SHIFT: u32 = 24;
const SIDE_SHIFT: u32 = 28;
const CONSUMED_SHIFT: u32 = 30;
const RESERVED: u32 = 1 << 31;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reference {
    pub tactics_id: u32,
    pub effect_index: u32,
    pub stage: u32,
    pub side: u8,
    pub consumed: bool,
}

impl Reference {
    pub fn encode(self) -> Result<u32, Error> {
        if !(1..=u32::from(u16::MAX)).contains(&self.tactics_id)
            || self.effect_index > u32::from(u8::MAX)
            || !(1..=super::MAX_TACTICS_STAGE).contains(&self.stage)
            || self.side > 1
        {
            return Err(Error::InvalidValue("packed tactics reference"));
        }
        // word = id | index<<16 | stage<<24 | side<<28 | consumed<<30.
        Ok(self.tactics_id
            | (self.effect_index << INDEX_SHIFT)
            | (self.stage << STAGE_SHIFT)
            | (u32::from(self.side) << SIDE_SHIFT)
            | (u32::from(self.consumed) << CONSUMED_SHIFT))
    }

    pub fn decode(word: u32) -> Result<Self, Error> {
        if word & RESERVED != 0 {
            return Err(Error::InvalidValue("packed tactics reserved bit"));
        }
        let value = Self {
            tactics_id: word & u32::from(u16::MAX),
            effect_index: (word >> INDEX_SHIFT) & u32::from(u8::MAX),
            stage: (word >> STAGE_SHIFT) & 15,
            side: ((word >> SIDE_SHIFT) & 3) as u8,
            consumed: (word >> CONSUMED_SHIFT) & 1 != 0,
        };
        value.encode()?;
        Ok(value)
    }
}

/// Battle input contains resolved values and sides, without server lifecycle metadata.
#[derive(Clone, Debug, PartialEq)]
pub struct BattleEffect {
    pub side: u8,
    pub effect_id: TacticsEffectID,
    pub effect_value: f32,
    pub battle_special: TacticsBattleSpecialData,
    pub erase_consumed: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Table {
    stages: BTreeMap<(u32, u32), Vec<TacticsEffectData>>,
    end_types: BTreeMap<u32, TacticsEndType>,
}

impl Table {
    pub fn new(masters: &[TacticsMasterData]) -> Result<Self, Error> {
        let mut table = Self::default();
        for master in masters {
            super::validate(master)?;
            if table.end_types.insert(master.id, master.end_type).is_some() {
                return Err(Error::InvalidValue("duplicate tactics master"));
            }
            for stage in 1..=super::MAX_TACTICS_STAGE {
                table
                    .stages
                    .insert((master.id, stage), super::stage_effects(master, stage)?);
            }
        }
        Ok(table)
    }

    pub fn resolve(&self, word: u32) -> Result<BattleEffect, Error> {
        let reference = Reference::decode(word)?;
        let effect = self
            .stages
            .get(&(reference.tactics_id, reference.stage))
            .and_then(|effects| effects.get(reference.effect_index as usize))
            .ok_or(Error::InvalidValue("packed tactics master reference"))?;
        if self.end_types.get(&reference.tactics_id) == Some(&TacticsEndType::OnActivation)
            || !battle_relevant(effect)
        {
            return Err(Error::InvalidValue("nonbattle tactics reference"));
        }
        let (value, special) = match &effect.effect_data {
            Some(TacticsEffectDataEffectData::CorrectionValue(value)) => {
                (*value, TacticsBattleSpecialData::default())
            }
            Some(TacticsEffectDataEffectData::BattleSpecial(special)) => (0.0, special.clone()),
            _ => return Err(Error::InvalidValue("packed tactics effect data")),
        };
        if reference.consumed
            && (effect.effect_id != TacticsEffectID::BattleSpecial
                || special.special_type != TacticsBattleSpecialType::Erase)
        {
            return Err(Error::InvalidValue("non-ERASE consumption"));
        }
        Ok(BattleEffect {
            side: reference.side,
            effect_id: effect.effect_id,
            effect_value: value,
            battle_special: special,
            erase_consumed: reference.consumed,
        })
    }

    pub fn decode_all(&self, words: &[u32]) -> Result<Vec<BattleEffect>, Error> {
        words.iter().map(|&word| self.resolve(word)).collect()
    }

    /// Caller binds the target side after selecting the opponent and filters active effects.
    pub fn encode(&self, effect: &TacticsActiveEffectState, side: u8) -> Result<u32, Error> {
        let word = Reference {
            tactics_id: effect.tactics_id,
            effect_index: effect.effect_index,
            stage: effect.stage,
            side,
            consumed: effect.erase_consumed,
        }
        .encode()?;
        let resolved = self.resolve(word)?;
        if resolved.effect_id != effect.effect_id
            || resolved.effect_value.to_bits() != effect.effect_value.to_bits()
            || resolved.battle_special != effect.battle_special
        {
            return Err(Error::InvalidValue("unrepresentable tactics effect"));
        }
        Ok(word)
    }
}

pub fn battle_relevant(effect: &TacticsEffectData) -> bool {
    if effect.target == TacticsTarget::CastleBreak {
        return false;
    }
    match &effect.effect_data {
        Some(TacticsEffectDataEffectData::CorrectionValue(_)) => matches!(
            effect.effect_id,
            TacticsEffectID::AttackCorrection
                | TacticsEffectID::DefenseCorrection
                | TacticsEffectID::SpeedCorrection
        ),
        Some(TacticsEffectDataEffectData::BattleSpecial(special)) => {
            matches!(
                special.trigger,
                TacticsBattleSpecialTrigger::None
                    | TacticsBattleSpecialTrigger::Battle
                    | TacticsBattleSpecialTrigger::Interception
            ) && (matches!(
                special.special_type,
                TacticsBattleSpecialType::Erase | TacticsBattleSpecialType::Elysion
            ) || super::validation::parameters(special.special_type)
                .iter()
                .any(|p| {
                    matches!(
                        p,
                        super::Parameter::Attack
                            | super::Parameter::Defense
                            | super::Parameter::Speed
                            | super::Parameter::SkillActivationRate
                    )
                }))
        }
        _ => false,
    }
}
