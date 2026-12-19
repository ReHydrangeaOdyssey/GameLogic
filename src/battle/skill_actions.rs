use super::{Battle, Event, damage};
use crate::{ability, model::*, skill, status_abnormality};

#[derive(Clone, Copy, Default)]
struct HitModifiers {
    double: Option<f32>,
    ignores_defense: bool,
    affinity: Option<(CharacterAttribute, CharacterAttribute)>,
    repeat_column: bool,
    ramp: bool,
    sequence: f32,
    enhanced_poison: bool,
}

fn affinity(code: &str) -> Option<(CharacterAttribute, CharacterAttribute)> {
    fn weapon(value: &str) -> Option<CharacterAttribute> {
        use CharacterAttribute::*;
        match value {
            "SLASH" => Some(Slash),
            "PIERCE" => Some(Pierce),
            "STRIKE" => Some(Strike),
            "RANGED" => Some(Ranged),
            _ => None,
        }
    }
    let (_, pair) = code.split_once("_ADV_")?;
    let (advantage, disadvantage) = pair.split_once("_DIS_")?;
    Some((weapon(advantage)?, weapon(disadvantage)?))
}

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
            let modifiers = HitModifiers {
                double: double_probability,
                ignores_defense: composite
                    .sub_effects
                    .iter()
                    .any(|effect| effect.code == "IGNORE_ENEMY_DEF"),
                affinity: affinity(&composite.main_effect.code),
                repeat_column: composite.main_effect.code == "V_LINE_3",
                ramp: composite.main_effect.code == "RND_2_5_RAMP",
                enhanced_poison: composite
                    .sub_effects
                    .iter()
                    .any(|effect| effect.code == "ENEMY_POISON_DAMAGE"),
                ..HitModifiers::default()
            };
            let mut confirmed_hits = Vec::new();
            for (index, mut component) in std::iter::once(composite.main_effect)
                .chain(composite.sub_effects)
                .enumerate()
            {
                if component.code == "DAMAGE_X2" {
                    continue;
                }
                if component.effect.effect_id == SkillEffectID::Special {
                    match component.code.as_str() {
                        "ENEMY_RANDOM_STATUS_INFLICT" => {
                            const PROBABILITIES: [f32; 6] = [0.20, 0.20, 0.40, 0.60, 0.80, 0.99];
                            let level = composite
                                .probability_level
                                .expect("validated HIT status probability");
                            self.hit_status(
                                actor,
                                &confirmed_hits,
                                Some(PROBABILITIES[level as usize]),
                                modifiers.enhanced_poison,
                            );
                        }
                        "ENEMY_STATUS_INFLICT" => {
                            self.hit_status(actor, &confirmed_hits, None, modifiers.enhanced_poison)
                        }
                        "IGNORE_ENEMY_DEF" | "ENEMY_POISON_DAMAGE" => {}
                        code => self.apply_special_skill(
                            actor,
                            code,
                            component.effect.correction_value,
                        )?,
                    }
                    continue;
                }
                if let Some((minimum, maximum)) = component.random_hit_range {
                    let count = weighted_hit_count(minimum, maximum, &mut self.random);
                    component.effect.effect_data = Some(SkillMasterDataEffectData::RandomAttack(
                        SkillRandomAttackData { hit_count: count },
                    ));
                }
                let hits = self.skill_component(
                    actor,
                    &component.effect,
                    Some(&component.code),
                    if index == 0 {
                        modifiers
                    } else {
                        HitModifiers::default()
                    },
                )?;
                if index == 0 {
                    confirmed_hits = hits;
                }
            }
        } else {
            self.skill_component(actor, skill, None, HitModifiers::default())?;
        }
        Ok(())
    }

    fn skill_component(
        &mut self,
        actor: usize,
        skill: &SkillMasterData,
        code: Option<&str>,
        modifiers: HitModifiers,
    ) -> Result<Vec<usize>, crate::Error> {
        let side = self.combatants[actor].side;
        let revival = matches!(&skill.effect_data, Some(SkillMasterDataEffectData::Heal(v)) if v.can_heal_incapacitated);
        if matches!(&skill.effect_data, Some(SkillMasterDataEffectData::Heal(v)) if revival && v.heal_rate <= 0.0)
        {
            return Ok(Vec::new());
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
            return Ok(Vec::new());
        }
        let fixed = if self.master.fixed_damage_ability(skill)? {
            self.activate_effect(actor, AbilityEffectID::FixedDamageIncrease)
                .map(|s| ability::correction(self.ability(actor, s)))
                .unwrap_or(1.0)
        } else {
            1.0
        };
        let mut confirmed_hits = Vec::new();
        if let Some(SkillMasterDataEffectData::RandomAttack(data)) = &skill.effect_data {
            let fixed_target = modifiers
                .ramp
                .then(|| targets[self.random.next_bounded(targets.len() as u32) as usize]);
            for index in 0..data.hit_count {
                let target = fixed_target.unwrap_or_else(|| {
                    targets[self.random.next_bounded(targets.len() as u32) as usize]
                });
                if modifiers.ramp && !self.alive(target) {
                    break;
                }
                let mut hit = modifiers;
                // Ramp multiplier = 1 + zero-based HIT index × 100/1000.
                hit.sequence = 1.0
                    + if modifiers.ramp {
                        index as f32 * 0.1
                    } else {
                        0.0
                    };
                if self.skill_hit(actor, target, skill, fixed, hit)? {
                    confirmed_hits.push(target);
                }
            }
        } else {
            let repeats = if modifiers.repeat_column { 3 } else { 1 };
            for _ in 0..repeats {
                for &target in &targets {
                    if self.skill_hit(actor, target, skill, fixed, modifiers)? {
                        confirmed_hits.push(target);
                    }
                }
            }
        }
        Ok(confirmed_hits)
    }

    fn skill_hit(
        &mut self,
        actor: usize,
        target: usize,
        skill: &SkillMasterData,
        fixed: f32,
        modifiers: HitModifiers,
    ) -> Result<bool, crate::Error> {
        use SkillMasterDataEffectData as D;
        if skill.effect_id == SkillEffectID::Attack {
            if !self.alive(target) && !modifiers.repeat_column {
                return Ok(false);
            }
            let damage = match skill.damage_value_type {
                SkillDamageValueType::Fixed => damage::quest_fixed_hit(
                    skill.correction_value,
                    fixed,
                    modifiers.double,
                    0.0,
                    &mut self.random,
                )?,
                SkillDamageValueType::Rate => {
                    let input = damage::Rate {
                        attack: self.stat(actor, true),
                        defense: if modifiers.ignores_defense {
                            0.0
                        } else {
                            self.stat(target, false)
                        },
                        sequence: if modifiers.ramp {
                            modifiers.sequence
                        } else {
                            1.0
                        },
                        skill: skill.correction_value,
                        affinity: match modifiers.affinity {
                            Some((advantage, _))
                                if self.combatants[target].character.attribute == advantage =>
                            {
                                1.5
                            }
                            Some((_, disadvantage))
                                if self.combatants[target].character.attribute == disadvantage =>
                            {
                                0.7
                            }
                            _ => 1.0,
                        },
                        hit_modifier: 1.0,
                        extra: 0.0,
                        critical: 1.0,
                        reduction: 0.0,
                    };
                    damage::rate_before_cap(input, &mut self.random)?
                        .resolve_quest(modifiers.double, &mut self.random)?
                }
            };
            self.apply_damage(actor, target, damage);
            self.incapacitated(target);
            return Ok(true);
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
            Some(D::StatusAbnormality(v)) if self.random.probability(v.application_rate) => self
                .add_skill_status(
                    actor,
                    target,
                    v.status_abnormality_id,
                    modifiers.enhanced_poison,
                ),
            Some(D::Heal(v)) => {
                let hp = &mut self.combatants[target].character.hp;
                // Skill recovery = target maximum HP * heal rate.
                let amount = if v.can_heal_incapacitated {
                    if !super::healing::revive(hp, v.heal_rate)? {
                        return Ok(false);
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
        Ok(false)
    }
}

fn weighted_hit_count(min: u32, max: u32, random: &mut crate::pseudorandom::Random) -> u32 {
    if min == max {
        return min;
    }
    let mut candidates = Vec::new();
    for (layer, low) in (min..=min + (max - min) / 2).enumerate() {
        let high = max - layer as u32;
        // Each layer contributes (layer + 1)² alternating copies of its endpoints.
        for _ in 0..(layer + 1).pow(2) {
            candidates.push(low);
            if high != low {
                candidates.push(high);
            }
        }
    }
    candidates[random.next_bounded(candidates.len() as u32) as usize]
}
