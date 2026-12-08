use super::{Battle, Event, damage};
use crate::{ability, model::*, skill, status_abnormality};

impl Battle<'_> {
    pub(super) fn skill_action(
        &mut self,
        actor: usize,
        skill: &SkillMasterData,
    ) -> Result<(), crate::Error> {
        if let Some(composite) = self.master.composite_skill(skill.id).cloned() {
            // DAMAGE_X2 probability = its authored level × 0.1, applied independently to each main HIT.
            let double_probability = composite
                .sub_effects
                .iter()
                .any(|component| component.code == "DAMAGE_X2")
                .then(|| {
                    composite
                        .probability_level
                        .expect("validated Skill probability level") as f32
                        * 0.1
                });
            for (index, mut component) in std::iter::once(composite.main_effect)
                .chain(composite.sub_effects)
                .enumerate()
            {
                if component.code == "DAMAGE_X2" {
                    continue;
                }
                if let Some((minimum, maximum)) = component.random_hit_range {
                    // Uniform inclusive hit count = minimum + random(maximum - minimum + 1).
                    let count = if minimum == maximum {
                        minimum
                    } else {
                        minimum + self.random.next_bounded(maximum - minimum + 1)
                    };
                    component.effect.effect_data = Some(SkillMasterDataEffectData::RandomAttack(
                        SkillRandomAttackData { hit_count: count },
                    ));
                }
                self.skill_component(
                    actor,
                    &component.effect,
                    Some(&component.code),
                    if index == 0 { double_probability } else { None },
                )?;
            }
        } else {
            self.skill_component(actor, skill, None, None)?;
        }
        Ok(())
    }

    fn skill_component(
        &mut self,
        actor: usize,
        skill: &SkillMasterData,
        code: Option<&str>,
        double_probability: Option<f32>,
    ) -> Result<(), crate::Error> {
        let side = self.combatants[actor].side;
        let revival = matches!(&skill.effect_data, Some(SkillMasterDataEffectData::Heal(v)) if v.can_heal_incapacitated);
        if matches!(&skill.effect_data, Some(SkillMasterDataEffectData::Heal(v)) if revival && v.heal_rate <= 0.0)
        {
            return Ok(());
        }
        let candidates: Vec<_> = self
            .combatants
            .iter()
            .enumerate()
            .filter(|(i, c)| {
                let side_match = match skill.target_side {
                    SkillTargetSide::Ally => c.side == side,
                    SkillTargetSide::Enemy => c.side != side,
                    SkillTargetSide::SelfTarget => *i == actor,
                };
                side_match
                    && if revival {
                        c.character.hp.current_hp == 0.0 && c.character.hp.max_hp > 0.0
                    } else {
                        c.character.hp.current_hp > 0.0
                    }
            })
            .map(|(i, c)| (i, c.position, &c.character))
            .collect();
        let targets = if code == Some("FRIEND_MOST_DAMAGED_HEAL_HP") {
            super::healing::most_damaged(&candidates)
                .into_iter()
                .collect()
        } else {
            skill::targets(
                skill,
                self.combatants[actor].position,
                &candidates,
                &mut self.random,
            )
        };
        if targets.is_empty() {
            return Ok(());
        }
        let fixed = if self.master.fixed_damage_ability(skill)? {
            self.activate_effect(actor, AbilityEffectID::FixedDamageIncrease)
                .map(|s| ability::correction(self.ability(actor, s)))
                .unwrap_or(1.0)
        } else {
            1.0
        };
        if let Some(SkillMasterDataEffectData::RandomAttack(data)) = &skill.effect_data {
            for _ in 0..data.hit_count {
                let target = targets[self.random.next_bounded(targets.len() as u32) as usize];
                self.skill_hit(actor, target, skill, fixed, double_probability)?;
            }
        } else {
            for target in targets {
                self.skill_hit(actor, target, skill, fixed, double_probability)?;
            }
        }
        Ok(())
    }

    fn skill_hit(
        &mut self,
        actor: usize,
        target: usize,
        skill: &SkillMasterData,
        fixed: f32,
        double_probability: Option<f32>,
    ) -> Result<(), crate::Error> {
        use SkillMasterDataEffectData as D;
        if skill.effect_id == SkillEffectID::Attack {
            if !self.alive(target) {
                return Ok(());
            }
            let damage = match skill.damage_value_type {
                SkillDamageValueType::Fixed => damage::quest_fixed_hit(
                    skill.correction_value,
                    fixed,
                    double_probability,
                    0.0,
                    &mut self.random,
                )?,
                SkillDamageValueType::Rate => {
                    let input = damage::Rate {
                        attack: self.stat(actor, true),
                        defense: self.stat(target, false),
                        sequence: 1.0,
                        skill: skill.correction_value,
                        affinity: 1.0,
                        hit_modifier: 1.0,
                        extra: 0.0,
                        critical: 1.0,
                        reduction: 0.0,
                    };
                    damage::rate_before_cap(input, &mut self.random)?
                        .resolve_quest(double_probability, &mut self.random)?
                }
            };
            self.apply_damage(actor, target, damage);
            self.incapacitated(target);
            return Ok(());
        }
        match &skill.effect_data {
            Some(D::StatCorrection(v)) => {
                let ch = &mut self.combatants[target].character;
                let b = &mut ch.buff_debuff_effect;
                match (skill.effect_id, v.stat_target) {
                    (SkillEffectID::Buff, SkillStatTarget::Attack) => {
                        b.attack_buff += skill.correction_value
                    }
                    (SkillEffectID::Buff, SkillStatTarget::Defense) => {
                        b.defense_buff += skill.correction_value
                    }
                    (SkillEffectID::Debuff, SkillStatTarget::Attack) => {
                        b.attack_debuff += skill.correction_value
                    }
                    (SkillEffectID::Debuff, SkillStatTarget::Defense) => {
                        b.defense_debuff += skill.correction_value
                    }
                    (SkillEffectID::Buff, SkillStatTarget::AttackDefense) => {
                        b.attack_buff += skill.correction_value;
                        b.defense_buff += skill.correction_value;
                    }
                    (SkillEffectID::Debuff, SkillStatTarget::AttackDefense) => {
                        b.attack_debuff += skill.correction_value;
                        b.defense_debuff += skill.correction_value;
                    }
                    _ => unreachable!("validated skill data"),
                }
                status_abnormality::update_buff_state(ch);
            }
            Some(D::StatusAbnormality(v)) if self.random.probability(v.application_rate) => {
                self.add_status(actor, target, v.status_abnormality_id)
            }
            Some(D::Heal(v)) => {
                let hp = &mut self.combatants[target].character.hp;
                // Skill recovery = target maximum HP * heal rate.
                let amount = if v.can_heal_incapacitated {
                    if !super::healing::revive(hp, v.heal_rate)? {
                        return Ok(());
                    }
                    hp.current_hp
                } else {
                    let amount = hp.max_hp * v.heal_rate;
                    super::healing::heal(hp, amount)?;
                    amount
                };
                self.combatants[target]
                    .character
                    .status_abnormalities
                    .retain(|s| s.status_id != StatusAbnormalityID::Poison);
                if self.alive(target) {
                    self.death_processed[target] = false;
                }
                self.events.push(Event::Heal {
                    actor,
                    target,
                    amount,
                });
            }
            _ => {}
        }
        Ok(())
    }
}
