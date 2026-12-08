use super::{Battle, Event};
use crate::{ability, model::*, skill, status_abnormality};

impl Battle<'_> {
    pub(super) fn skill_action(
        &mut self,
        actor: usize,
        skill: &SkillMasterData,
    ) -> Result<(), crate::Error> {
        if let Some(composite) = self.master.composite_skill(skill.id).cloned() {
            for mut component in std::iter::once(composite.main_effect).chain(composite.sub_effects)
            {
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
                self.skill_component(actor, &component.effect)?;
            }
        } else {
            self.skill_component(actor, skill)?;
        }
        Ok(())
    }

    fn skill_component(
        &mut self,
        actor: usize,
        skill: &SkillMasterData,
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
        let targets = skill::targets(
            skill,
            self.combatants[actor].position,
            &candidates,
            &mut self.random,
        );
        if targets.is_empty() {
            return Ok(());
        }
        let fixed = if skill.effect_id == SkillEffectID::Attack
            && skill.damage_value_type == SkillDamageValueType::Fixed
        {
            self.activate_effect(actor, AbilityEffectID::FixedDamageIncrease)
                .map(|s| ability::correction(self.ability(actor, s)))
                .unwrap_or(1.0)
        } else {
            1.0
        };
        if let Some(SkillMasterDataEffectData::RandomAttack(data)) = &skill.effect_data {
            for _ in 0..data.hit_count {
                let target = targets[self.random.next_bounded(targets.len() as u32) as usize];
                self.skill_hit(actor, target, skill, fixed)?;
            }
        } else {
            for target in targets {
                self.skill_hit(actor, target, skill, fixed)?;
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
    ) -> Result<(), crate::Error> {
        use SkillMasterDataEffectData as D;
        if skill.effect_id == SkillEffectID::Attack {
            let damage = skill::attack_damage(
                skill,
                self.stat(actor, true),
                self.stat(target, false),
                fixed,
                &mut self.random,
            )?;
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
