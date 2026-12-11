pub(crate) const MAX_CHARACTER_BP: u16 = 99;
const MAX_CHARACTER_TACTICS: usize = 2;

use crate::{Error, data::character_id::CharacterId, model::*};
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub struct MasterData {
    tactics_table: crate::tactics::packed::Table,
    composite_skills: BTreeMap<u32, crate::composite_skill::CompositeSkill>,
    fixed_damage_ability: BTreeMap<u32, bool>,
    characters: BTreeMap<u32, CharacterMasterData>,
    skills: BTreeMap<u32, SkillMasterData>,
    abilities: BTreeMap<u32, AbilityMasterData>,
    tactics: BTreeMap<u32, TacticsMasterData>,
}

fn insert<T>(
    map: &mut BTreeMap<u32, T>,
    id: u32,
    value: T,
    kind: &'static str,
    reserved: bool,
) -> Result<(), Error> {
    if reserved && id == u32::MAX {
        return Err(Error::InvalidValue("reserved master ID"));
    }
    if map.insert(id, value).is_some() {
        return Err(Error::DuplicateId { kind, id });
    }
    Ok(())
}

impl MasterData {
    pub fn new(data: ProcessedMasterData) -> Result<Self, Error> {
        let mut result = Self {
            tactics_table: crate::tactics::packed::Table::new(&data.tactics)?,
            composite_skills: BTreeMap::new(),
            fixed_damage_ability: BTreeMap::new(),
            characters: BTreeMap::new(),
            skills: BTreeMap::new(),
            abilities: BTreeMap::new(),
            tactics: BTreeMap::new(),
        };
        for skill in data.skills {
            crate::skill::validate(&skill)?;
            insert(&mut result.skills, skill.id, skill, "skill", true)?;
        }
        for ability in data.abilities {
            crate::ability::validate(&ability)?;
            insert(&mut result.abilities, ability.id, ability, "ability", true)?;
        }
        for tactics in data.tactics {
            crate::tactics::validate(&tactics)?;
            insert(&mut result.tactics, tactics.id, tactics, "tactics", false)?;
        }
        for character in data.characters {
            if (character.skill1_id != 0 && character.skill1_id == character.skill2_id)
                || character.skill_ids
                    != [character.skill1_id, character.skill2_id]
                        .into_iter()
                        .filter(|id| *id != 0)
                        .collect::<Vec<_>>()
                || character.tactics_ids.len() > MAX_CHARACTER_TACTICS
                || character.bp > MAX_CHARACTER_BP
            {
                return Err(Error::InvalidValue("character master"));
            }
            CharacterId::try_from(character.id)?.validate_bp(character.bp as u8)?;
            for &id in &character.skill_ids {
                result.skill(id)?;
            }
            for &id in &character.ability_ids {
                result.ability(id)?;
            }
            for &id in &character.tactics_ids {
                result.tactics(id)?;
            }
            insert(
                &mut result.characters,
                character.id,
                character,
                "character",
                true,
            )?;
        }
        Ok(result)
    }

    pub fn character(&self, id: u32) -> Result<&CharacterMasterData, Error> {
        self.characters.get(&id).ok_or(Error::MissingMasterData {
            kind: "character",
            id,
        })
    }

    pub fn tactics_table(&self) -> &crate::tactics::packed::Table {
        &self.tactics_table
    }

    pub fn with_composite_skills(
        mut self,
        skills: Vec<crate::composite_skill::CompositeSkill>,
    ) -> Result<Self, Error> {
        for skill in skills {
            skill.validate()?;
            let id = skill.main_effect.effect.id;
            if self.skill(id)? != &skill.main_effect.effect {
                return Err(Error::InvalidValue("composite main skill mismatch"));
            }
            if self.composite_skills.insert(id, skill).is_some() {
                return Err(Error::DuplicateId {
                    kind: "composite skill",
                    id,
                });
            }
        }
        Ok(self)
    }

    pub fn composite_skill(&self, id: u32) -> Option<&crate::composite_skill::CompositeSkill> {
        self.composite_skills.get(&id)
    }
    pub fn with_fixed_damage_abilities(
        mut self,
        values: impl IntoIterator<Item = (u32, bool)>,
    ) -> Result<Self, Error> {
        for (id, enabled) in values {
            let skill = self.skill(id)?;
            if skill.effect_id != SkillEffectID::Attack
                || skill.damage_value_type != SkillDamageValueType::Fixed
            {
                return Err(Error::InvalidValue("fixed damage Ability skill"));
            }
            insert(
                &mut self.fixed_damage_ability,
                id,
                enabled,
                "fixed damage Ability skill",
                true,
            )?;
        }
        Ok(self)
    }

    pub(crate) fn fixed_damage_ability(&self, skill: &SkillMasterData) -> Result<bool, Error> {
        if skill.effect_id != SkillEffectID::Attack
            || skill.damage_value_type != SkillDamageValueType::Fixed
        {
            return Ok(false);
        }
        self.fixed_damage_ability
            .get(&skill.id)
            .copied()
            .ok_or(Error::MissingMasterData {
                kind: "fixed damage Ability flag",
                id: skill.id,
            })
    }
    pub fn skill(&self, id: u32) -> Result<&SkillMasterData, Error> {
        self.skills
            .get(&id)
            .ok_or(Error::MissingMasterData { kind: "skill", id })
    }
    pub fn ability(&self, id: u32) -> Result<&AbilityMasterData, Error> {
        self.abilities.get(&id).ok_or(Error::MissingMasterData {
            kind: "ability",
            id,
        })
    }
    pub fn tactics(&self, id: u32) -> Result<&TacticsMasterData, Error> {
        self.tactics.get(&id).ok_or(Error::MissingMasterData {
            kind: "tactics",
            id,
        })
    }
}
