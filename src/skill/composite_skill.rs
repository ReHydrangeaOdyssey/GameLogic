use crate::{Error, model::*, skill};
#[derive(Clone, Debug, PartialEq)]
pub struct SkillEffectComponent {
    pub code: String,
    pub level: Option<u32>,
    pub effect: SkillMasterData,
    pub random_hit_range: Option<(u32, u32)>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct CompositeSkill {
    pub main_effect: SkillEffectComponent,
    pub sub_effects: Vec<SkillEffectComponent>,
    pub probability_level: Option<u32>,
}
impl CompositeSkill {
    pub fn validate(&self) -> Result<(), Error> {
        if self.probability_level.is_some_and(|level| level > 5) {
            return Err(Error::InvalidValue("skill probability level"));
        }
        let main = &self.main_effect.effect;
        let double_effects = self
            .sub_effects
            .iter()
            .filter(|component| component.code == "DAMAGE_X2")
            .count();
        if self.main_effect.code == "DAMAGE_X2"
            || double_effects > 1
            || (double_effects != 0 && main.effect_id != SkillEffectID::Attack)
        {
            return Err(Error::InvalidValue("Skill DAMAGE_X2 placement"));
        }
        for component in std::iter::once(&self.main_effect).chain(&self.sub_effects) {
            if component.code.is_empty() || component.effect.id != main.id {
                return Err(Error::InvalidValue("skill component"));
            }
            if component.code == "DAMAGE_X2" {
                if component.random_hit_range.is_some()
                    || self.probability_level.is_none_or(|level| level == 0)
                    || component.level.is_some_and(|level| level > 7)
                {
                    return Err(Error::InvalidValue("Skill DAMAGE_X2 data"));
                }
                continue;
            }
            let maximum = if component.code == "FRIEND_ONE_REVIVE" {
                3
            } else {
                7
            };
            if component.level.is_some_and(|level| level > maximum) {
                return Err(Error::InvalidValue("skill effect level"));
            }
            if component.effect.effect_id != SkillEffectID::StatusAbnormality
                && component.level.is_none_or(|level| level == 0)
            {
                return Err(Error::InvalidValue("missing skill effect level"));
            }
            if component.effect.effect_id == SkillEffectID::StatusAbnormality
                && self.probability_level.is_none_or(|level| level == 0)
            {
                return Err(Error::InvalidValue("missing skill probability level"));
            }
            skill::validate(&component.effect)?;
            match (&component.effect.effect_data, component.random_hit_range) {
                (Some(SkillMasterDataEffectData::RandomAttack(data)), Some((minimum, maximum))) => {
                    if minimum == 0
                        || minimum > maximum
                        || data.hit_count != minimum
                        || maximum
                            .checked_sub(minimum)
                            .and_then(|v| v.checked_add(1))
                            .is_none()
                    {
                        return Err(Error::InvalidValue("skill random hit range"));
                    }
                }
                (_, None) => {}
                _ => return Err(Error::InvalidValue("skill random hit range")),
            }
        }
        Ok(())
    }
}
