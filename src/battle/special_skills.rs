use crate::{
    Error,
    model::{AbilityEffectID, StatusAbnormalityID as Status},
};

use super::Battle;
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub(super) struct SpecialSkills {
    base_hp: f32,
    attack: (u8, f32),
    max_hp_turns: u8,
    status_turns: u8,
    nullify_damage_turns: u16,
    reactions: BTreeMap<AbilityEffectID, u8>,
}

impl SpecialSkills {
    pub(super) fn new(base_hp: f32) -> Self {
        Self {
            base_hp,
            attack: (0, 0.0),
            max_hp_turns: 0,
            status_turns: 0,
            nullify_damage_turns: 0,
            reactions: BTreeMap::new(),
        }
    }

    pub(super) fn attack_multiplier(&self) -> f32 {
        1.0 + self.attack.1
    }

    pub(super) fn status_immune(&self) -> bool {
        self.status_turns != 0
    }

    pub(super) fn has_reaction(&self, effect: AbilityEffectID) -> bool {
        self.reactions.contains_key(&effect)
    }

    pub(super) fn hit_damage(&mut self, damage: f32) -> f32 {
        if std::mem::take(&mut self.nullify_damage_turns) != 0 {
            0.0
        } else {
            damage
        }
    }
}

impl Battle<'_> {
    pub(super) fn apply_special_skill(
        &mut self,
        actor: usize,
        code: &str,
        correction: f32,
    ) -> Result<(), Error> {
        let state = &mut self.special_skills[actor];
        let hp = &mut self.combatants[actor].character.hp;
        if hp.current_hp == 0.0 {
            return Ok(());
        }
        let reaction = match code {
            "SELF_COUNTER" => Some(AbilityEffectID::Counter),
            "SELF_TAUNT" => Some(AbilityEffectID::DrawAggro),
            "FOLLOW_UP_FRIEND_ATTACK" => Some(AbilityEffectID::Pursuit),
            _ => None,
        };
        if let Some(effect) = reaction {
            state.reactions.entry(effect).or_insert(10);
            return Ok(());
        }
        match code {
            "SELF_BUFF_NORMAL_ATTACK_DAMAGE" if state.attack.0 == 0 => {
                state.attack = (20, correction)
            }
            "SELF_BUFF_MAX_HP" if state.max_hp_turns == 0 => {
                // The effective maximum is H × (1 + b); add only the increase to current HP.
                let maximum = state.base_hp * (1.0 + correction);
                if !maximum.is_finite() {
                    return Err(Error::ArithmeticOverflow);
                }
                hp.current_hp = (hp.current_hp + (maximum - state.base_hp)).min(maximum);
                hp.max_hp = maximum;
                state.max_hp_turns = 20;
            }
            "SELF_IMMUNE_ENEMY_STATUS_SKILL" if state.status_turns == 0 => state.status_turns = 20,
            "SELF_NULLIFY_RECEIVED_DAMAGE" if state.nullify_damage_turns == 0 => {
                state.nullify_damage_turns = 999;
            }
            "SELF_DAMAGE" => hp.current_hp = 1.0_f32.min(hp.max_hp),
            _ => {}
        }
        Ok(())
    }

    pub(super) fn tick_special_skills(&mut self, actor: usize) {
        let state = &mut self.special_skills[actor];
        state.attack.0 = state.attack.0.saturating_sub(1);
        if state.attack.0 == 0 {
            state.attack.1 = 0.0;
        }
        state.reactions.retain(|_, turns| {
            *turns -= 1;
            *turns > 0
        });
        state.status_turns = state.status_turns.saturating_sub(1);
        state.nullify_damage_turns = state.nullify_damage_turns.saturating_sub(1);
        state.max_hp_turns = state.max_hp_turns.saturating_sub(1);
        if state.max_hp_turns == 0 {
            let hp = &mut self.combatants[actor].character.hp;
            hp.max_hp = state.base_hp;
            hp.current_hp = hp.current_hp.min(hp.max_hp);
        }
    }

    pub(super) fn clear_special_skills(&mut self, actor: usize) {
        let state = &mut self.special_skills[actor];
        *state = SpecialSkills::new(state.base_hp);
        self.combatants[actor].character.hp.max_hp = state.base_hp;
    }

    pub(super) fn hit_status(
        &mut self,
        actor: usize,
        targets: &[usize],
        probability: Option<f32>,
        enhanced_poison: bool,
    ) {
        const ORDER: [Status; 5] = [
            Status::Poison,
            Status::Blindness,
            Status::Silence,
            Status::RangeAttackDisabled,
            Status::Coma,
        ];
        for &target in targets {
            if !self.alive(target) {
                continue;
            }
            let status = ORDER[self.random.next_bounded(ORDER.len() as u32) as usize];
            if probability.is_some_and(|rate| !self.random.probability(rate)) {
                continue;
            }
            self.add_skill_status(actor, target, status, enhanced_poison);
        }
    }
}
