const SURVIVAL_HP: f32 = 1.0;
const PERCENT_SCALE: f32 = 100.0;

use super::{Battle, Event};
use crate::{ability, model::*, pseudorandom::shuffle, status_abnormality};

impl Battle<'_> {
    pub(super) fn eligible(&self, i: usize, slot: usize) -> bool {
        ability::can_activate(
            &self.combatants[i].character.ability_states[slot],
            self.ability(i, slot),
        )
    }

    pub(super) fn slot(&self, i: usize, effect: AbilityEffectID) -> Option<usize> {
        (0..self.combatants[i].character.ability_states.len())
            .find(|&s| self.ability(i, s).effect_id == effect)
    }

    pub(super) fn roll(&mut self, i: usize, slot: usize) -> bool {
        self.eligible(i, slot)
            && (self.ability(i, slot).activation_condition.condition_id
                == AbilityConditionID::BattleStart
                || self
                    .random
                    .probability(self.ability(i, slot).activation_rate))
    }

    pub(super) fn mark(&mut self, i: usize, slot: usize) {
        let ability_id = self.ability(i, slot).id;
        ability::mark_activated(&mut self.combatants[i].character.ability_states[slot]);
        self.events.push(Event::Ability {
            actor: i,
            ability_id,
        });
    }

    pub(super) fn activate_effect(&mut self, i: usize, effect: AbilityEffectID) -> Option<usize> {
        let slot = self.slot(i, effect)?;
        if !self.roll(i, slot) {
            return None;
        }
        self.mark(i, slot);
        Some(slot)
    }

    pub(super) fn evaluate_timing(
        &mut self,
        condition: AbilityConditionID,
        timing: Option<AbilityTurnTiming>,
    ) {
        let candidates = (0..self.combatants.len())
            .filter(|&i| {
                self.alive(i)
                    && (0..self.combatants[i].character.ability_states.len()).any(|s| {
                        let c = &self.ability(i, s).activation_condition;
                        self.eligible(i, s)
                            && c.condition_id == condition
                            && timing.is_none_or(|t| {
                                c.turn_timing == t
                                    && ability::every_n_turns(self.turn, c.condition_value)
                            })
                    })
            })
            .collect();
        for i in self.sorted(candidates, true) {
            self.evaluate_character(i, condition, timing);
        }
    }

    pub(super) fn evaluate_character(
        &mut self,
        i: usize,
        condition: AbilityConditionID,
        timing: Option<AbilityTurnTiming>,
    ) {
        for slot in 0..self.combatants[i].character.ability_states.len() {
            let c = &self.ability(i, slot).activation_condition;
            if c.condition_id != condition
                || timing.is_some_and(|t| {
                    c.turn_timing != t || !ability::every_n_turns(self.turn, c.condition_value)
                })
            {
                continue;
            }
            self.evaluate_slot(i, slot);
        }
    }

    fn evaluate_slot(&mut self, i: usize, slot: usize) {
        if self.roll(i, slot) {
            self.mark(i, slot);
            self.apply_ability(i, slot);
        }
    }

    pub(super) fn apply_ability(&mut self, actor: usize, slot: usize) {
        let master = self.ability(actor, slot).clone();
        let side = self.combatants[actor].side;
        let mut targets: Vec<_> = (0..self.combatants.len())
            .filter(|&i| {
                if !self.alive(i) {
                    return false;
                }
                match master.target {
                    AbilityTarget::SelfTarget => i == actor,
                    AbilityTarget::AllySingle | AbilityTarget::AllyAll => {
                        self.combatants[i].side == side
                    }
                    AbilityTarget::EnemySingle | AbilityTarget::EnemyAll => {
                        self.combatants[i].side != side
                    }
                    AbilityTarget::None => false,
                }
            })
            .collect();
        targets.sort_by_key(|&i| self.combatants[i].position);
        if matches!(
            master.target,
            AbilityTarget::AllySingle | AbilityTarget::EnemySingle
        ) {
            if master.effect_id == AbilityEffectID::Heal
                && master.target == AbilityTarget::AllySingle
            {
                targets.sort_by(|&a, &b| {
                    let a_hp = &self.combatants[a].character.hp;
                    let b_hp = &self.combatants[b].character.hp;
                    // Ascending remaining HP ratio, absolute HP, then formation position.
                    (a_hp.current_hp / a_hp.max_hp)
                        .total_cmp(&(b_hp.current_hp / b_hp.max_hp))
                        .then(a_hp.current_hp.total_cmp(&b_hp.current_hp))
                        .then(
                            self.combatants[a]
                                .position
                                .cmp(&self.combatants[b].position),
                        )
                });
            } else {
                shuffle(&mut targets, &mut self.random);
            }
            targets.truncate(1);
        }
        for target in targets {
            match &master.effect_data {
                Some(AbilityMasterDataEffectData::StatCorrection(v)) => {
                    let ch = &mut self.combatants[target].character;
                    if master.effect_id == AbilityEffectID::Buff {
                        ch.buff_debuff_effect.attack_buff += v.attack;
                        ch.buff_debuff_effect.defense_buff += v.defense;
                    }
                    if master.effect_id == AbilityEffectID::Debuff {
                        ch.buff_debuff_effect.attack_debuff += v.attack;
                        ch.buff_debuff_effect.defense_debuff += v.defense;
                    }
                    status_abnormality::update_buff_state(ch);
                }
                Some(AbilityMasterDataEffectData::Correction(v))
                    if master.effect_id == AbilityEffectID::Heal =>
                {
                    // Ability recovery = min(max HP * correction, max HP).
                    let hp = &mut self.combatants[target].character.hp;
                    let amount = (hp.max_hp * v.correction_value).min(hp.max_hp);
                    hp.heal(amount);
                    self.events.push(Event::Heal {
                        actor,
                        target,
                        amount,
                    });
                }
                _ => {}
            }
        }
    }

    pub(super) fn choose_effect(
        &mut self,
        actor: usize,
        effect: AbilityEffectID,
        same_side: bool,
        predicate: impl Fn(&Self, usize, usize) -> bool,
    ) -> Option<(usize, usize)> {
        let side = self.combatants[actor].side;
        let mut candidates = Vec::new();
        for i in 0..self.combatants.len() {
            if !self.alive(i) || (self.combatants[i].side == side) != same_side {
                continue;
            }
            if let Some(s) = self.slot(i, effect) {
                let eligible = self.combatants[i].character.ability_states[s].activation_count
                    < self.ability(i, s).max_activation_count;
                if eligible && predicate(self, i, s) {
                    candidates.push((i, s));
                }
            }
        }
        candidates.sort_by_key(|&(i, _)| self.combatants[i].position);
        shuffle(&mut candidates, &mut self.random);
        let (i, slot) = candidates.first().copied()?;
        if self.roll(i, slot) {
            self.mark(i, slot);
            Some((i, slot))
        } else {
            None
        }
    }

    pub(super) fn choose_reaction(
        &mut self,
        actor: usize,
        effect: AbilityEffectID,
        same_side: bool,
    ) -> Option<usize> {
        let side = self.combatants[actor].side;
        let mut candidates = Vec::new();
        for (i, target) in self.combatants.iter().enumerate() {
            if i == actor
                || (target.side == side) != same_side
                || !self.reaction_available(i, effect)
            {
                continue;
            }
            let skill = self.has_skill_reaction(i, effect);
            let equipped = self.slot(i, effect).filter(|&slot| self.eligible(i, slot));
            if skill || equipped.is_some() {
                candidates.push((i, skill, equipped));
            }
        }
        candidates.sort_by_key(|&(i, _, _)| self.combatants[i].position);
        shuffle(&mut candidates, &mut self.random);
        let (i, skill, equipped) = candidates.first().copied()?;
        if skill {
            self.roll_skill_reaction();
        } else {
            let slot = equipped?;
            if !self.roll(i, slot) {
                return None;
            }
            self.mark(i, slot);
        }
        self.skill_reaction_used_effects[i].insert(effect);
        Some(i)
    }

    pub(super) fn has_skill_reaction(&self, actor: usize, effect: AbilityEffectID) -> bool {
        let character = &self.combatants[actor].character;
        self.special_skills[actor].has_reaction(effect)
            && !status_abnormality::contains(character, StatusAbnormalityID::Coma)
            && !status_abnormality::contains(character, StatusAbnormalityID::Silence)
    }

    pub(super) fn roll_skill_reaction(&mut self) {
        // At 1000 per mille the cutoff is 1000 ? 10 = 10000, so every draw succeeds.
        self.random.next_bounded(10_000);
    }

    pub(super) fn reaction_available(&self, i: usize, effect: AbilityEffectID) -> bool {
        self.alive(i) && !self.skill_reaction_used_effects[i].contains(&effect)
    }

    pub(super) fn incapacitated(&mut self, i: usize) {
        if self.begin_incapacitated(i) {
            for slot in 0..self.combatants[i].character.ability_states.len() {
                if self.is_incapacitated_ability(i, slot)
                    && self.ability(i, slot).effect_id != AbilityEffectID::Counter
                {
                    self.evaluate_slot(i, slot);
                }
            }
        }
    }

    pub(super) fn resolve_incapacitated(
        &mut self,
        i: usize,
        normal_attacker: Option<usize>,
    ) -> Result<(), crate::Error> {
        let Some(attacker) = normal_attacker else {
            self.incapacitated(i);
            return Ok(());
        };
        if !self.begin_incapacitated(i) {
            return Ok(());
        }
        let mut eligible = self.alive(attacker)
            && !self.counter_used
            && !self.skill_reaction_used_effects[i].contains(&AbilityEffectID::Counter)
            && !status_abnormality::contains(
                &self.combatants[i].character,
                StatusAbnormalityID::Coma,
            );
        for slot in 0..self.combatants[i].character.ability_states.len() {
            if !self.is_incapacitated_ability(i, slot) {
                continue;
            }
            if self.ability(i, slot).effect_id == AbilityEffectID::Counter {
                if eligible && self.eligible(i, slot) {
                    eligible = false;
                    self.apply_counter(attacker, i, slot)?;
                }
            } else {
                self.evaluate_slot(i, slot);
            }
        }
        Ok(())
    }

    fn is_incapacitated_ability(&self, i: usize, slot: usize) -> bool {
        self.ability(i, slot).activation_condition.condition_id == AbilityConditionID::Incapacitated
    }

    fn begin_incapacitated(&mut self, i: usize) -> bool {
        if self.alive(i) || self.death_processed[i] {
            return false;
        }
        self.death_processed[i] = true;
        self.clear_special_skills(i);
        self.ally_incapacitated(i);
        true
    }

    fn ally_incapacitated(&mut self, fallen: usize) {
        let side = self.combatants[fallen].side;
        for holder in 0..self.combatants.len() {
            if holder == fallen || !self.alive(holder) || self.combatants[holder].side != side {
                continue;
            }
            for slot in 0..self.combatants[holder].character.ability_states.len() {
                let master = self.ability(holder, slot);
                if master.effect_id != AbilityEffectID::IncapacitatedAllyCountStatCorrection
                    || master.activation_condition.condition_id
                        != AbilityConditionID::AllyIncapacitated
                {
                    continue;
                }
                // One stack per confirmed ally KO; no roll and no per-turn suppression.
                let state = &mut self.combatants[holder].character.ability_states[slot];
                state.ally_ko_stack_count = state.ally_ko_stack_count.saturating_add(1);
                self.mark(holder, slot);
            }
        }
    }

    pub(super) fn apply_damage(&mut self, actor: usize, target: usize, damage: f32) {
        let damage = self.special_skills[target].hit_damage(damage);
        let hp = self.combatants[target].character.hp.current_hp;
        let survives = hp > 0.0
            && damage >= hp
            && self
                .activate_effect(target, AbilityEffectID::SurviveAtOneHp)
                .is_some();
        // HP1 endurance limits D to HP - min(HP, 1), so it never heals a survivor.
        let damage = if survives {
            damage.min(hp - hp.min(SURVIVAL_HP))
        } else {
            damage
        };
        self.combatants[target].character.hp.damage(damage);
        self.events.push(Event::Damage {
            actor,
            target,
            amount: damage.trunc(),
        });
        if self.alive(target) {
            for slot in 0..self.combatants[target].character.ability_states.len() {
                let a = self.ability(target, slot);
                if a.activation_condition.condition_id == AbilityConditionID::HpAtOrBelowThreshold
                    && self.hp_threshold(target, a.activation_condition.condition_value)
                    && self.roll(target, slot)
                {
                    self.mark(target, slot);
                    self.apply_ability(target, slot);
                }
            }
        }
    }

    pub(super) fn hp_threshold(&self, i: usize, percent: u32) -> bool {
        let hp = &self.combatants[i].character.hp;
        // Threshold compares current HP with max HP * (integer percent / 100).
        hp.current_hp <= hp.max_hp * (percent as f32 / PERCENT_SCALE)
    }
}
