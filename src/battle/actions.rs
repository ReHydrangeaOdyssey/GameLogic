use super::{Battle, Event, tactical::Stat};
use crate::{ability, formation, model::*, pseudorandom::shuffle, skill, status_abnormality};

#[derive(Clone, Copy)]
struct AttackContext {
    actor: usize,
    cover: Option<usize>,
    ignore_defense: bool,
    damage_multiplier: f32,
}

impl Battle<'_> {
    pub(super) fn action(&mut self, actor: usize) -> Result<(), crate::Error> {
        let Some(uf) = skill::selection::select(
            self.master,
            &self.combatants[actor].character,
            &mut self.random,
        )?
        else {
            return self.normal_action(actor);
        };
        let character = &self.combatants[actor].character;
        let state = if uf {
            character.uf_skill_state.as_ref().expect("selected UF")
        } else {
            &character.skill_state
        };
        let skill = self.master.skill(state.skill_id)?.clone();
        let rate = skill::activation_rate(
            &skill,
            self.combatants[actor].formation.skill_activation_rate,
            self.tactics_correction(actor, Stat::SkillRate),
        );
        if self.random.probability(rate) {
            let character = &mut self.combatants[actor].character;
            let state = if uf {
                character.uf_skill_state.as_mut().expect("selected UF")
            } else {
                &mut character.skill_state
            };
            state.activation_count = state.activation_count.saturating_add(1);
            self.events.push(Event::Skill {
                actor,
                skill_id: skill.id,
            });
            self.skill_action(actor, &skill)?;
        } else {
            self.normal_action(actor)?;
        }
        Ok(())
    }

    fn normal_action(&mut self, actor: usize) -> Result<(), crate::Error> {
        let ignore_aggro = self
            .activate_effect(actor, AbilityEffectID::DrawAggroIgnore)
            .is_some();
        let aggro = if ignore_aggro {
            None
        } else {
            self.choose_reaction(actor, AbilityEffectID::DrawAggro, false)
        };
        let origin = aggro
            .or_else(|| self.priority_target(actor))
            .map(|i| self.combatants[i].position);
        let enemies: Vec<_> = (0..self.combatants.len())
            .filter(|&i| self.combatants[i].side != self.combatants[actor].side && self.alive(i))
            .collect();
        let positions: Vec<_> = enemies
            .iter()
            .map(|&i| self.combatants[i].position)
            .collect();
        let single = status_abnormality::contains(
            &self.combatants[actor].character,
            StatusAbnormalityID::RangeAttackDisabled,
        );
        let targets: Vec<_> = formation::normal_targets(
            self.combatants[actor].character.attribute,
            self.combatants[actor].position,
            &positions,
            origin,
            single,
        )
        .into_iter()
        .map(|i| enemies[i])
        .collect();
        let cover = self
            .choose_effect(actor, AbilityEffectID::Cover, false, |battle, i, s| {
                let condition = &battle.ability(i, s).activation_condition;
                !battle.combatants[i].character.ability_states[s].activated_this_turn
                    && targets.contains(&i)
                    && match condition.condition_id {
                        AbilityConditionID::Attacked => true,
                        AbilityConditionID::AllyHpAtOrBelowThresholdAttacked => targets
                            .iter()
                            .any(|&t| t != i && battle.hp_threshold(t, condition.condition_value)),
                        _ => false,
                    }
            })
            .map(|v| v.0);
        let mut context = AttackContext {
            actor,
            cover,
            ignore_defense: false,
            damage_multiplier: 1.0,
        };
        for slot in 0..self.combatants[actor].character.ability_states.len() {
            let a = self.ability(actor, slot);
            let valid = match a.activation_condition.condition_id {
                AbilityConditionID::NormalAttack => true,
                AbilityConditionID::HpFullNormalAttack => {
                    self.combatants[actor].character.hp.current_hp
                        == self.combatants[actor].character.hp.max_hp
                }
                AbilityConditionID::SingleTargetNormalAttack => targets.len() == 1,
                _ => false,
            };
            if valid
                && matches!(
                    a.effect_id,
                    AbilityEffectID::DefenseIgnore | AbilityEffectID::DamageIncrease
                )
                && self.roll(actor, slot)
            {
                self.mark(actor, slot);
                if self.ability(actor, slot).effect_id == AbilityEffectID::DefenseIgnore {
                    context.ignore_defense = true;
                } else {
                    context.damage_multiplier = ability::correction(self.ability(actor, slot));
                }
            }
        }
        for target in targets {
            self.normal_hit(context, target)?;
        }
        if let Some(i) = cover {
            self.incapacitated(i);
        }
        self.incapacitated(actor);
        Ok(())
    }

    fn priority_target(&mut self, actor: usize) -> Option<usize> {
        for slot in 0..self.combatants[actor].character.ability_states.len() {
            let a = self.ability(actor, slot);
            if !self.eligible(actor, slot) {
                continue;
            }
            if !matches!(
                a.effect_id,
                AbilityEffectID::TargetHpLowPriority | AbilityEffectID::TargetDefenseDownPriority
            ) {
                continue;
            }
            let mut candidates: Vec<_> = (0..self.combatants.len())
                .filter(|&i| {
                    self.alive(i)
                        && self.combatants[i].side != self.combatants[actor].side
                        && match a.effect_id {
                            AbilityEffectID::TargetHpLowPriority => {
                                self.hp_threshold(i, a.activation_condition.condition_value)
                            }
                            _ => {
                                self.combatants[i]
                                    .character
                                    .buff_debuff_effect
                                    .defense_debuff
                                    > 0.0
                            }
                        }
                })
                .collect();
            if candidates.is_empty() {
                continue;
            }
            if !self.roll(actor, slot) {
                return None;
            }
            self.mark(actor, slot);
            candidates.sort_by_key(|&i| self.combatants[i].position);
            shuffle(&mut candidates, &mut self.random);
            return candidates.first().copied();
        }
        None
    }

    fn normal_hit(&mut self, context: AttackContext, target: usize) -> Result<(), crate::Error> {
        let actor = context.actor;
        let recipient = context.cover.unwrap_or(target);
        if context.cover.is_none() && self.avoided(actor, target) {
            self.events.push(Event::Avoided { actor, target });
            self.counter(actor, target)?;
            self.incapacitated(target);
            return Ok(());
        }
        let blind_miss = status_abnormality::contains(
            &self.combatants[actor].character,
            StatusAbnormalityID::Blindness,
        ) && !self
            .random
            .probability(status_abnormality::BLINDNESS_HIT_RATE);
        if blind_miss {
            if context.cover.is_none() {
                self.counter(actor, target)?;
                self.incapacitated(target);
            }
            return Ok(());
        }
        if context.cover.is_none()
            && !self.counter_used
            && self
                .activate_effect(target, AbilityEffectID::AvoidanceCounter)
                .is_some()
        {
            self.counter_used = true;
            self.events.push(Event::Avoided { actor, target });
            self.secondary_damage(target, actor, actor)?;
            self.incapacitated(target);
            return Ok(());
        }
        self.attack_status(actor, recipient, context.cover.is_some());
        let defense = if context.ignore_defense {
            0.0
        } else {
            self.stat(recipient, false)
        };
        let mut damage = skill::normal_damage(
            self.stat(actor, true),
            defense,
            context.damage_multiplier * self.special_skills[actor].attack_multiplier(),
            &mut self.random,
        )?;
        if self.erase(recipient) {
            damage = 0.0;
        }
        let previous_hp = self.combatants[recipient].character.hp.current_hp;
        self.apply_damage(actor, recipient, damage);
        let direct_knockout = context.cover.is_none()
            && previous_hp.is_finite()
            && previous_hp > 0.0
            && self.combatants[recipient].character.hp.current_hp == 0.0;
        let pursuit = self.choose_reaction(actor, AbilityEffectID::Pursuit, true);
        if let Some(i) = pursuit {
            self.secondary_damage(i, recipient, recipient)?;
        } else if context.cover.is_none() {
            self.counter(actor, target)?;
        }
        if context.cover.is_none() {
            self.resolve_incapacitated(target, direct_knockout.then_some(actor))?;
        }
        Ok(())
    }

    fn avoided(&mut self, actor: usize, target: usize) -> bool {
        if let Some(slot) = self.slot(target, AbilityEffectID::Avoidance) {
            let normal = matches!(&self.ability(target, slot).effect_data, Some(AbilityMasterDataEffectData::StatusAbnormality(v)) if v.avoidance_type == Some(AbilityAvoidanceType::NormalAttack));
            if normal
                && self.roll(target, slot)
                && self
                    .activate_effect(actor, AbilityEffectID::AvoidanceDisable)
                    .is_none()
            {
                self.mark(target, slot);
                return true;
            }
        }
        self.has_special(target, TacticsBattleSpecialType::Elysion)
    }

    fn counter(&mut self, actor: usize, target: usize) -> Result<(), crate::Error> {
        if self.counter_used || !self.reaction_available(target, AbilityEffectID::Counter) {
            return Ok(());
        }
        if self.has_skill_reaction(target, AbilityEffectID::Counter) {
            self.roll_skill_reaction();
            return self.resolve_counter(actor, target, None);
        }
        if let Some(slot) =
            (0..self.combatants[target].character.ability_states.len()).find(|&slot| {
                let ability = self.ability(target, slot);
                ability.effect_id == AbilityEffectID::Counter
                    && ability.activation_condition.condition_id == AbilityConditionID::Attacked
            })
        {
            self.apply_counter(actor, target, slot)?;
        }
        Ok(())
    }

    pub(super) fn apply_counter(
        &mut self,
        actor: usize,
        target: usize,
        slot: usize,
    ) -> Result<(), crate::Error> {
        if self.roll(target, slot) {
            self.resolve_counter(actor, target, Some(slot))?;
        }
        Ok(())
    }

    fn resolve_counter(
        &mut self,
        actor: usize,
        target: usize,
        equipped_slot: Option<usize>,
    ) -> Result<(), crate::Error> {
        if self
            .activate_effect(actor, AbilityEffectID::CounterDisable)
            .is_some()
        {
            return Ok(());
        }
        if let Some(slot) = equipped_slot {
            self.mark(target, slot);
        }
        self.skill_reaction_used_effects[target].insert(AbilityEffectID::Counter);
        self.counter_used = true;
        self.secondary_damage(target, actor, actor)
    }

    fn secondary_damage(
        &mut self,
        actor: usize,
        original: usize,
        recipient: usize,
    ) -> Result<(), crate::Error> {
        let damage = crate::damage::secondary(
            self.stat(actor, true),
            self.stat(original, false),
            1.0,
            0.0,
            &mut self.random,
        )?;
        self.apply_damage(actor, recipient, damage);
        Ok(())
    }

    fn attack_status(&mut self, actor: usize, target: usize, covered: bool) {
        let Some(slot) = self.activate_effect(actor, AbilityEffectID::StatusAbnormalityAttack)
        else {
            return;
        };
        let Some(AbilityMasterDataEffectData::StatusAbnormality(data)) =
            &self.ability(actor, slot).effect_data
        else {
            unreachable!()
        };
        let status = data.status.expect("validated status attack");
        if !covered && let Some(slot) = self.slot(target, AbilityEffectID::Avoidance) {
            let matches = matches!(&self.ability(target, slot).effect_data, Some(AbilityMasterDataEffectData::StatusAbnormality(v)) if v.avoidance_type == Some(AbilityAvoidanceType::StatusAbnormality) && v.status == Some(status));
            if matches && self.roll(target, slot) {
                self.mark(target, slot);
                return;
            }
        }
        self.add_status(actor, target, status);
    }

    pub(super) fn add_status(&mut self, actor: usize, target: usize, status: StatusAbnormalityID) {
        self.add_skill_status(actor, target, status, false);
    }

    pub(super) fn add_skill_status(
        &mut self,
        actor: usize,
        target: usize,
        status: StatusAbnormalityID,
        enhanced_poison: bool,
    ) {
        if self.special_skills[target].status_immune() {
            return;
        }
        status_abnormality::apply_with_poison(
            &mut self.combatants[target].character,
            status,
            enhanced_poison,
        );
        self.events.push(Event::Status {
            actor,
            target,
            status,
        });
    }
}
