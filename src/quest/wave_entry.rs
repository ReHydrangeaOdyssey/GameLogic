use super::{
    drops::{Drops, StartingEnemy},
    order::{InitialActor, Timing, WaveActor, initialize_wave},
    placement::{BOARD_SIZE, EnemyObjectType, PlannedEnemy},
};
use crate::{Error, pseudorandom::Random};
use std::collections::BTreeSet;

pub struct Actor {
    pub formation_slot: u8,
    pub hp: f32,
    pub attack: f32,
    pub defense: f32,
    pub base_attack: f32,
    pub speed_base: u8,
    pub speed_current: u8,
}

pub struct Enemy<'a> {
    pub plan: &'a PlannedEnemy,
    pub object_type: EnemyObjectType,
    pub actor: Actor,
}

pub struct Entry {
    pub ally_timing: Vec<Timing>,
    pub enemy_timing: Vec<Timing>,
}

fn timing_inputs<'a>(
    actors: impl Iterator<Item = &'a Actor>,
    timing: &'a mut [Timing],
) -> Vec<WaveActor<'a>> {
    actors
        .zip(timing)
        .map(|(actor, timing)| WaveActor {
            formation_slot: actor.formation_slot,
            hp: actor.hp,
            input: InitialActor {
                timing,
                attack: actor.attack,
                defense: actor.defense,
                base_attack: actor.base_attack,
            },
        })
        .collect()
}

fn timings<'a>(actors: impl Iterator<Item = &'a Actor>) -> Result<Vec<Timing>, Error> {
    let mut slots = BTreeSet::new();
    actors
        .map(|actor| {
            if !(1..=BOARD_SIZE).contains(&actor.formation_slot)
                || !slots.insert(actor.formation_slot)
            {
                return Err(Error::InvalidFormation);
            }
            Timing::new(actor.speed_base, actor.speed_current)
        })
        .collect()
}

/// Finalize new Wave state after any first-Wave opening effects have run.
/// Only the first Wave supplies allies. Subsequent Waves keep the caller's ally state.
pub fn finalize(
    wave: u32,
    last_wave: u32,
    allies: &[Actor],
    enemies: &[Enemy<'_>],
    drops: &mut Drops,
    random: &mut Random,
) -> Result<Entry, Error> {
    if wave == 0
        || wave > last_wave
        || (wave == 1 && !(1..=5).contains(&allies.len()))
        || (wave > 1 && !allies.is_empty())
        || !(1..=usize::from(BOARD_SIZE)).contains(&enemies.len())
        || enemies
            .iter()
            .any(|enemy| enemy.actor.formation_slot != enemy.plan.slot)
    {
        return Err(Error::InvalidFormation);
    }
    let mut ally_timing = timings(allies.iter())?;
    let mut enemy_timing = timings(enemies.iter().map(|enemy| &enemy.actor))?;
    let mut next_random = random.clone();
    initialize_wave(
        &mut timing_inputs(allies.iter(), &mut ally_timing),
        &mut timing_inputs(enemies.iter().map(|enemy| &enemy.actor), &mut enemy_timing),
        wave > 1,
        &mut next_random,
    )?;
    let zero_hp_candidates: Vec<_> = enemies
        .iter()
        .map(|enemy| StartingEnemy {
            plan: enemy.plan,
            object_type: enemy.object_type,
            hp: enemy.actor.hp,
        })
        .collect();
    drops.initialize_wave(wave, last_wave, &zero_hp_candidates, &mut next_random)?;
    *random = next_random;
    Ok(Entry {
        ally_timing,
        enemy_timing,
    })
}
