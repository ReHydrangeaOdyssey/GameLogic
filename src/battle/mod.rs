mod calculation;
mod special_skills;
pub use calculation::{damage, healing, status_abnormality};
pub const ATTACKING_SIDE: u8 = 0;
pub const DEFENDING_SIDE: u8 = 1;
const BATTLE_SIDES: [u8; 2] = [ATTACKING_SIDE, DEFENDING_SIDE];

mod abilities;
mod actions;
mod order;
mod skill_actions;
mod tactical;

use crate::{
    Error,
    formation::{Correction, Position},
    master_data::MasterData,
    model::*,
    pseudorandom::Random,
};
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Arena,
    GuildBattle,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Combatant {
    pub character: CharacterBattle,
    /// 0: requesting/attacking party, 1: defending party.
    pub side: u8,
    pub guild_id: u64,
    pub position: Position,
    pub formation: Correction,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Action {
        actor: usize,
    },
    Skill {
        actor: usize,
        skill_id: u32,
    },
    Ability {
        actor: usize,
        ability_id: u32,
    },
    Damage {
        actor: usize,
        target: usize,
        amount: f32,
    },
    Heal {
        actor: usize,
        target: usize,
        amount: f32,
    },
    Status {
        actor: usize,
        target: usize,
        status: StatusAbnormalityID,
    },
    Avoided {
        actor: usize,
        target: usize,
    },
    ForcedTurn,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Turn {
    pub number: u32,
    pub actor: Option<usize>,
    pub events: Vec<Event>,
}

/// A step-based simulation. Victory and turn-limit policies belong to the caller.
#[derive(Clone, Debug)]
pub struct Battle<'a> {
    master: &'a MasterData,
    pub(super) mode: Mode,
    pub(super) combatants: Vec<Combatant>,
    pub(super) random: Random,
    pub(super) turn: u32,
    pub(super) attack_queue: VecDeque<usize>,
    pub(super) wait_queue: VecDeque<usize>,
    pub(super) wait: Vec<u32>,
    pub(super) effects: Vec<crate::tactics::packed::BattleEffect>,
    pub(super) events: Vec<Event>,
    pub(super) counter_used: bool,
    pub(super) skill_reaction_used_effects: Vec<std::collections::BTreeSet<AbilityEffectID>>,
    pub(super) death_processed: Vec<bool>,
    special_skills: Vec<special_skills::SpecialSkills>,
}

impl<'a> Battle<'a> {
    pub fn new(
        master: &'a MasterData,
        mode: Mode,
        combatants: Vec<Combatant>,
        seed: u64,
        effects: Vec<crate::tactics::packed::BattleEffect>,
    ) -> Result<Self, Error> {
        validate_combatants(master, &combatants)?;
        for effect in &effects {
            if effect.side > DEFENDING_SIDE || !effect.effect_value.is_finite() {
                return Err(Error::InvalidValue("resolved tactics effect"));
            }
            let speed = if effect.effect_id == TacticsEffectID::SpeedCorrection {
                effect.effect_value
            } else {
                effect.battle_special.parameters.speed
            };
            if speed.fract() != 0.0 {
                return Err(Error::InvalidValue("tactics speed level"));
            }
        }
        let count = combatants.len();
        let special_skills = combatants
            .iter()
            .map(|actor| special_skills::SpecialSkills::new(actor.character.hp.max_hp))
            .collect();
        let mut battle = Self {
            master,
            mode,
            combatants,
            random: Random::new(seed),
            turn: 0,
            attack_queue: VecDeque::new(),
            wait_queue: VecDeque::new(),
            wait: vec![0; count],
            effects,
            events: Vec::new(),
            counter_used: false,
            skill_reaction_used_effects: vec![Default::default(); count],
            death_processed: vec![false; count],
            special_skills,
        };
        for c in &mut battle.combatants {
            c.character.skill_state.activation_count = 0;
            if let Some(state) = &mut c.character.uf_skill_state {
                state.activation_count = 0;
            }
            for state in &mut c.character.ability_states {
                state.activation_count = 0;
                state.activated_this_turn = false;
                state.ally_ko_stack_count = 0;
            }
            status_abnormality::update_buff_state(&mut c.character);
        }
        battle.evaluate_timing(AbilityConditionID::BattleStart, None);
        battle.initial_order();
        Ok(battle)
    }

    pub fn combatants(&self) -> &[Combatant] {
        &self.combatants
    }
    pub fn turn_count(&self) -> u32 {
        self.turn
    }
    pub fn random_state(&self) -> u64 {
        self.random.state()
    }
    pub fn tactics_effects(&self) -> &[crate::tactics::packed::BattleEffect] {
        &self.effects
    }
    pub fn pending_events(&self) -> &[Event] {
        &self.events
    }
    pub fn annihilated(&self, side: u8) -> bool {
        !self
            .combatants
            .iter()
            .any(|c| c.side == side && c.character.hp.current_hp > 0.0)
    }

    pub fn step(&mut self) -> Result<Option<Turn>, Error> {
        // Missing damage inputs must not commit a partial turn, including PRNG consumption.
        let mut next = self.clone();
        let result = next.step_inner()?;
        *self = next;
        Ok(result)
    }

    fn step_inner(&mut self) -> Result<Option<Turn>, Error> {
        if self.annihilated(ATTACKING_SIDE) || self.annihilated(DEFENDING_SIDE) {
            return Ok(None);
        }
        let next_turn = self.turn.checked_add(1).ok_or(Error::ArithmeticOverflow)?;
        // Defer next-turn scheduling until the caller has evaluated victory and turn limits.
        if self.turn > 0 && (0..self.combatants.len()).any(|i| self.actable(i)) {
            self.update_wait();
            self.refill();
        }
        self.counter_used = false;
        for used in &mut self.skill_reaction_used_effects {
            used.clear();
        }
        for c in &mut self.combatants {
            for state in &mut c.character.ability_states {
                state.activated_this_turn = false;
            }
        }
        self.filter_queues();
        let actor = if (0..self.combatants.len()).any(|i| self.actable(i)) {
            while self.attack_queue.is_empty() {
                self.update_wait();
                self.refill();
            }
            self.attack_queue.pop_front()
        } else {
            None
        };
        if let Some(actor) = actor {
            self.events.push(Event::Action { actor });
            self.evaluate_timing(
                AbilityConditionID::EveryNTurns,
                Some(AbilityTurnTiming::TurnStart),
            );
            self.evaluate_timing(
                AbilityConditionID::EveryNTurns,
                Some(AbilityTurnTiming::BeforeAction),
            );
            self.action(actor)?;
            self.evaluate_timing(
                AbilityConditionID::EveryNTurns,
                Some(AbilityTurnTiming::AfterAction),
            );
        } else {
            self.events.push(Event::ForcedTurn);
        }
        self.end_statuses()?;
        self.evaluate_timing(
            AbilityConditionID::EveryNTurns,
            Some(AbilityTurnTiming::TurnEnd),
        );
        if let Some(actor) = actor {
            self.after_action_wait(actor);
        }
        self.turn = next_turn;
        let result = Turn {
            number: next_turn,
            actor,
            events: std::mem::take(&mut self.events),
        };
        Ok(Some(result))
    }

    pub(super) fn alive(&self, i: usize) -> bool {
        self.combatants[i].character.hp.current_hp > 0.0
    }
    pub(super) fn actable(&self, i: usize) -> bool {
        self.alive(i)
            && !status_abnormality::contains(
                &self.combatants[i].character,
                StatusAbnormalityID::Coma,
            )
    }
    pub(super) fn ability(&self, i: usize, slot: usize) -> &AbilityMasterData {
        self.master
            .ability(self.combatants[i].character.ability_states[slot].ability_id)
            .expect("validated ability")
    }

    fn end_statuses(&mut self) -> Result<(), Error> {
        let mut order: Vec<_> = (0..self.combatants.len()).collect();
        order.sort_by_key(|&i| {
            let c = &self.combatants[i];
            (c.position, c.character.owner_player_id, c.side)
        });
        for i in order {
            if !self.alive(i) {
                continue;
            }
            if status_abnormality::end_turn(&mut self.combatants[i].character, &mut self.random)? {
                self.wait[i] += self.speed(i);
            }
            // Poison deaths do not activate incapacitation abilities.
            if !self.alive(i) {
                self.death_processed[i] = true;
                self.clear_special_skills(i);
            } else {
                self.tick_special_skills(i);
            }
        }
        Ok(())
    }
}

fn validate_combatants(master: &MasterData, combatants: &[Combatant]) -> Result<(), Error> {
    for side in BATTLE_SIDES {
        let members = || combatants.iter().filter(|c| c.side == side);
        let count = members().count();
        if !(1..=crate::formation::MAX_PARTY_SIZE).contains(&count) {
            return Err(Error::InvalidFormation);
        }
        crate::data::character_id::validate_distinct_characters(members().map(|c| c.character.id))?;
    }
    for (i, c) in combatants.iter().enumerate() {
        if c.side > DEFENDING_SIDE
            || combatants[..i]
                .iter()
                .any(|p| p.side == c.side && p.position == c.position)
        {
            return Err(Error::InvalidFormation);
        }
        let ch = &c.character;
        let base = master.character(ch.id)?;
        if ch.owner_player_id == u64::MAX
            || ch.bp > crate::master_data::MAX_CHARACTER_BP
            || ch.attribute != base.attribute
        {
            return Err(Error::InvalidValue("battle character"));
        }
        crate::nonnegative(ch.hp.max_hp, "max_hp")?;
        crate::nonnegative(ch.hp.current_hp, "current_hp")?;
        crate::nonnegative(ch.attack, "attack")?;
        crate::nonnegative(ch.defense, "defense")?;
        if ch.hp.max_hp == 0.0 || ch.hp.current_hp > ch.hp.max_hp {
            return Err(Error::InvalidValue("HP"));
        }
        if ch.skill_state.skill_id != 0 {
            master.fixed_damage_ability(master.skill(ch.skill_state.skill_id)?)?;
        }
        if ch.uf_skill_state.as_ref().map(|s| s.skill_id)
            != (base.skill2_id != 0).then_some(base.skill2_id)
            || (ch.skill_state.skill_id == 0 && ch.skill_state.activation_count != 0)
            || ch
                .uf_skill_state
                .as_ref()
                .is_some_and(|s| s.skill_id == ch.skill_state.skill_id)
        {
            return Err(Error::InvalidValue("battle Skill slots"));
        }
        if let Some(state) = &ch.uf_skill_state {
            master.fixed_damage_ability(master.skill(state.skill_id)?)?;
        }
        let abilities = ch
            .ability_states
            .iter()
            .map(|a| master.ability(a.ability_id))
            .collect::<Result<Vec<_>, _>>()?;
        crate::ability::validate_equipment(base, &abilities)?;
        for value in [
            c.formation.attack,
            c.formation.defense,
            c.formation.speed,
            c.formation.skill_activation_rate,
        ] {
            if !value.is_finite() {
                return Err(Error::InvalidValue("formation correction"));
            }
        }
        if c.formation.speed.fract() != 0.0 {
            return Err(Error::InvalidValue("formation speed"));
        }
        let b = &ch.buff_debuff_effect;
        for value in [
            b.attack_buff,
            b.attack_debuff,
            b.defense_buff,
            b.defense_debuff,
        ] {
            crate::nonnegative(value, "buff/debuff")?;
        }
        let mut ids = std::collections::BTreeSet::new();
        if ch.status_abnormalities.iter().any(|s| {
            s.elapsed_turns < status_abnormality::FIRST_ELAPSED_TURN
                || s.poison_cycle_turns >= status_abnormality::POISON_INTERVAL_TURNS
                || if s.status_id == StatusAbnormalityID::Poison {
                    !matches!(s.poison_strength_permille, 100 | 200)
                } else {
                    s.poison_strength_permille != 0 || s.poison_cycle_turns != 0
                }
                || !ids.insert(s.status_id)
        }) {
            return Err(Error::InvalidValue("status state"));
        }
    }
    Ok(())
}
