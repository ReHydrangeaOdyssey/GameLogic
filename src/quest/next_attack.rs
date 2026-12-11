use crate::{
    Error,
    model::{CharacterBattle, SkillNextAttackDamageState},
};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug)]
struct AppliedBuff {
    multiplier: f32,
    generation: u64,
}

#[derive(Clone, Debug, Default)]
pub struct NextAttackBuffs {
    buffs: BTreeMap<u32, AppliedBuff>,
    generation: u64,
}

#[derive(Clone, Debug)]
pub struct ActionBuffs {
    multiplier: f32,
    active_sources: Vec<(u32, u64)>,
}

impl ActionBuffs {
    pub fn multiplier(&self) -> f32 {
        self.multiplier
    }
}

impl NextAttackBuffs {
    pub fn can_apply(&self, actor: &CharacterBattle, skill_id: u32) -> bool {
        skill_id != 0
            && (actor.skill_state.skill_id == skill_id
                || actor
                    .uf_skill_state
                    .as_ref()
                    .is_some_and(|slot| slot.skill_id == skill_id))
            && !self.buffs.contains_key(&skill_id)
    }

    pub fn apply(
        &mut self,
        actor: &CharacterBattle,
        skill_id: u32,
        level: u8,
        formation_power: f32,
    ) -> Result<bool, Error> {
        if !(1..=8).contains(&level) || !(-0.5..=0.5).contains(&formation_power) {
            return Err(Error::InvalidValue("Quest next-attack Skill magnitude"));
        }
        if !self.can_apply(actor, skill_id) {
            return Ok(false);
        }
        // m = 1 + ((level - 1) × 0.35) × (1 + formation power).
        let bonus = f32::from(level - 1) * 0.35;
        let multiplier = 1.0 + bonus * (1.0 + formation_power);
        self.generation = self
            .generation
            .checked_add(1)
            .ok_or(Error::ArithmeticOverflow)?;
        self.buffs.insert(
            skill_id,
            AppliedBuff {
                multiplier,
                generation: self.generation,
            },
        );
        Ok(true)
    }

    pub fn states(&self) -> impl Iterator<Item = SkillNextAttackDamageState> + '_ {
        self.buffs
            .iter()
            .map(|(&source_skill_id, buff)| SkillNextAttackDamageState {
                source_skill_id,
                damage_multiplier: buff.multiplier,
            })
    }

    /// Resolve only verified SELF_BUFF_NEXT_DAMAGE sources to their Skill level
    /// and signed formation correction. No snapshot wire representation is assumed.
    pub fn restore(
        actor: &CharacterBattle,
        states: &[SkillNextAttackDamageState],
        resolve_source: impl Fn(u32) -> Option<(u8, f32)>,
    ) -> Result<Self, Error> {
        let mut result = Self::default();
        if states.len() > 2 {
            return Err(Error::InvalidValue("Quest saved next-attack sources"));
        }
        for state in states {
            let id = state.source_skill_id;
            let (level, power) =
                resolve_source(id).ok_or(Error::InvalidValue("Quest saved next-attack source"))?;
            if !result.apply(actor, id, level, power)?
                || result.buffs[&id].multiplier.to_bits() != state.damage_multiplier.to_bits()
            {
                return Err(Error::InvalidValue("Quest saved next-attack multiplier"));
            }
        }
        Ok(result)
    }

    pub fn begin_action(&self) -> ActionBuffs {
        let mut bonus = 0.0;
        let mut active_sources = Vec::with_capacity(self.buffs.len());
        for (&skill_id, buff) in &self.buffs {
            // Combine increment-only values in Skill ID order: M = 1 + sum(m_i - 1).
            bonus += buff.multiplier - 1.0;
            active_sources.push((skill_id, buff.generation));
        }
        ActionBuffs {
            multiplier: 1.0 + bonus,
            active_sources,
        }
    }

    pub fn complete_action(&mut self, action: ActionBuffs) {
        for (skill_id, generation) in action.active_sources {
            if self
                .buffs
                .get(&skill_id)
                .is_some_and(|buff| buff.generation == generation)
            {
                self.buffs.remove(&skill_id);
            }
        }
    }

    pub fn clear_on_defeat(&mut self) {
        self.buffs.clear();
    }
}
