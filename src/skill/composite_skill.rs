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
        if self.main_effect.code == "V_LINE_3"
            && (main.effect_id != SkillEffectID::Attack
                || main.damage_value_type != SkillDamageValueType::Rate
                || main.target_range != SkillTargetRange::VerticalColumn)
        {
            return Err(Error::InvalidValue("invalid V_LINE_3 Skill component"));
        }
        if self.main_effect.code == "RND_2_5_RAMP"
            && (main.effect_id != SkillEffectID::Attack
                || main.damage_value_type != SkillDamageValueType::Rate
                || main.target_range != SkillTargetRange::Random
                || self.main_effect.random_hit_range != Some((2, 5)))
        {
            return Err(Error::InvalidValue("invalid RND_2_5_RAMP Skill component"));
        }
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
                    || component.level.is_some_and(|level| level > 8)
                {
                    return Err(Error::InvalidValue("Skill DAMAGE_X2 data"));
                }
                continue;
            }
            if component.effect.effect_id == SkillEffectID::Special {
                self.validate_special(component)?;
                continue;
            }
            let maximum = if component.code == "FRIEND_ONE_REVIVE" {
                4
            } else {
                8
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
                        || maximum > 7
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

    fn validate_special(&self, component: &SkillEffectComponent) -> Result<(), Error> {
        let main = std::ptr::eq(component, &self.main_effect);
        let code = component.code.as_str();
        let limit = if code == "SELF_BUFF_NORMAL_ATTACK_DAMAGE" {
            1
        } else {
            u32::MAX
        };
        if component.random_hit_range.is_some()
            || component.level.is_some_and(|level| level > 8)
            || component.effect.max_activation_count != limit
        {
            return Err(Error::InvalidValue("invalid special Skill component"));
        }
        let valid = match code {
            "SELF_BUFF_NORMAL_ATTACK_DAMAGE" | "SELF_BUFF_MAX_HP" => {
                main && component.level.is_some_and(|level| level > 0)
            }
            "SELF_IMMUNE_ENEMY_STATUS_SKILL"
            | "SELF_NULLIFY_RECEIVED_DAMAGE"
            | "SELF_COUNTER"
            | "SELF_TAUNT"
            | "FOLLOW_UP_FRIEND_ATTACK" => main,
            "IGNORE_ENEMY_DEF" => {
                !main
                    && self.main_effect.effect.effect_id == SkillEffectID::Attack
                    && self.main_effect.effect.damage_value_type == SkillDamageValueType::Rate
            }
            "ENEMY_RANDOM_STATUS_INFLICT" => {
                !main
                    && self.probability_level.is_some()
                    && self.main_effect.effect.effect_id == SkillEffectID::Attack
            }
            "ENEMY_STATUS_INFLICT" => {
                !main && self.main_effect.effect.effect_id == SkillEffectID::Attack
            }
            "SELF_DAMAGE" => !main,
            "ENEMY_POISON_DAMAGE" => !main,
            _ => false,
        };
        if !valid || (main && component.effect.target_side != SkillTargetSide::SelfTarget) {
            return Err(Error::InvalidValue(
                "invalid special Skill code or placement",
            ));
        }
        skill::validate(&component.effect)
    }
}
