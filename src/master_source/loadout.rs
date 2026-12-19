use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SkillMapping {
    #[serde(with = "skill_slot")]
    pub skill1_id: Option<u32>,
    #[serde(with = "skill_slot")]
    pub skill2_id: Option<u32>,
}

mod skill_slot {
    use serde::{Deserialize, Deserializer, Serializer};

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        input: D,
    ) -> Result<Option<u32>, D::Error> {
        let id = u32::deserialize(input)?;
        Ok((id != 0).then_some(id))
    }

    pub(super) fn serialize<S: Serializer>(id: &Option<u32>, output: S) -> Result<S::Ok, S::Error> {
        output.serialize_u32(id.unwrap_or(0))
    }
}

impl SkillMapping {
    pub fn from_slots(skill1: u32, skill2: u32) -> Self {
        Self {
            skill1_id: (skill1 != 0).then_some(skill1),
            skill2_id: (skill2 != 0).then_some(skill2),
        }
    }

    pub fn initial_battle_slots(
        &self,
    ) -> (
        crate::model::SkillBattleState,
        Option<crate::model::SkillBattleState>,
    ) {
        let slot = |skill_id| crate::model::SkillBattleState {
            skill_id,
            activation_count: 0,
        };
        (slot(self.skill1_id.unwrap_or(0)), self.skill2_id.map(slot))
    }

    pub fn validate(&self, skills: &BTreeSet<u32>) -> Result<(), String> {
        if self.skill1_id.is_some() && self.skill1_id == self.skill2_id {
            return Err("duplicate owned SkillID".into());
        }
        let ids: Vec<_> = [self.skill1_id, self.skill2_id]
            .into_iter()
            .flatten()
            .collect();
        if ids
            .iter()
            .any(|id| *id == 0 || *id == u32::MAX || !skills.contains(id))
        {
            return Err("invalid or unresolved owned Skill".into());
        }
        Ok(())
    }
    pub fn gauge_limit(&self) -> u16 {
        // Each owned Skill slot contributes 100 gauge points.
        100 * (u16::from(self.skill1_id.is_some()) + u16::from(self.skill2_id.is_some()))
    }
    pub fn select(&self, gauge: u16, eligible: impl Fn(u32) -> bool) -> Option<u32> {
        if gauge < 100 {
            return None;
        }
        if (self.skill1_id.is_none() || gauge >= 200)
            && let Some(id) = self.skill2_id.filter(|id| eligible(*id))
        {
            return Some(id);
        }
        self.skill1_id.filter(|id| eligible(*id))
    }
}

/// Original CSV slots remain distinct even when Skill1 is not owned.
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CharacterLoadout {
    pub skill: u32,
    pub uf: u32,
    pub tactics1: u32,
    pub tactics2: u32,
    pub characteristic: u32,
    pub knight_skill: u32,
    pub support_skill: u32,
}

impl CharacterLoadout {
    pub fn has_duplicate_skills(&self) -> bool {
        self.skill != 0 && self.skill == self.uf
    }

    pub fn skill_ids(&self) -> Vec<u32> {
        [self.skill, self.uf]
            .into_iter()
            .filter(|id| *id != 0)
            .collect()
    }

    pub fn tactics_ids(&self) -> Vec<u32> {
        [self.tactics1, self.tactics2]
            .into_iter()
            .filter(|id| *id != 0)
            .collect()
    }

    pub fn validate(&self, skills: &BTreeSet<u32>, tactics: &BTreeSet<u32>) -> Result<(), String> {
        if self.has_duplicate_skills() {
            return Err("duplicate owned SkillID".into());
        }
        let ids = self.skill_ids();
        if ids.iter().any(|id| *id == u32::MAX || !skills.contains(id)) {
            return Err("invalid or unresolved owned Skill".into());
        }
        if self.tactics_ids().iter().any(|id| !tactics.contains(id)) {
            return Err("unresolved owned Tactics".into());
        }
        // The three unused source columns are retained without inferred Ability mappings.
        Ok(())
    }

    pub fn quest_mapping(&self) -> Result<SkillMapping, String> {
        if self.has_duplicate_skills() || [self.skill, self.uf].contains(&u32::MAX) {
            return Err("invalid owned Skill slots".into());
        }
        Ok(SkillMapping::from_slots(self.skill, self.uf))
    }
}
