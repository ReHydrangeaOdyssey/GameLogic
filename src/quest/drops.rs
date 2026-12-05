use super::placement::{BOARD_SIZE, EnemyObjectType, PlannedEnemy};
use crate::{Error, pseudorandom::Random};
use std::collections::BTreeSet;

const DROP_CAPACITY: usize = 4;
const RESERVED_CAPACITY: usize = DROP_CAPACITY - 1;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Award {
    pub wave_index: u32,
    pub enemy_position: u8,
    pub item_id: u32,
    pub count: u64,
}

pub struct StartingEnemy<'a> {
    pub plan: &'a PlannedEnemy,
    pub object_type: EnemyObjectType,
    pub hp: f32,
}

#[derive(Clone, Debug, Default)]
pub struct Drops {
    results: Vec<Award>,
    evaluated: BTreeSet<(u32, u8)>,
    reserved: bool,
    claimed: bool,
}

impl Drops {
    pub fn new(reserved: bool) -> Self {
        Self {
            reserved,
            ..Self::default()
        }
    }
    /// Rebuilds the runtime ledger after the caller verifies its saved placement and item sources.
    pub fn from_checkpoint(
        results: Vec<Award>,
        evaluated: BTreeSet<(u32, u8)>,
        reserved: bool,
        claimed: bool,
    ) -> Result<Self, Error> {
        let capacity = if reserved && !claimed {
            RESERVED_CAPACITY
        } else {
            DROP_CAPACITY
        };
        if results.len() > capacity
            || claimed && (!reserved || results.is_empty())
            || evaluated
                .iter()
                .any(|&(wave, slot)| wave == 0 || !(1..=BOARD_SIZE).contains(&slot))
        {
            return Err(Error::InvalidValue("saved Quest drop ledger"));
        }
        let mut recorded = BTreeSet::new();
        for award in &results {
            if !evaluated.contains(&(award.wave_index, award.enemy_position))
                || award.item_id == 0
                || !(1..=super::MAX_DROP_AMOUNT).contains(&award.count)
                || !recorded.insert((award.wave_index, award.enemy_position, award.item_id))
            {
                return Err(Error::InvalidValue("saved Quest drop award"));
            }
        }
        Ok(Self {
            results,
            evaluated,
            reserved,
            claimed,
        })
    }
    pub fn results(&self) -> &[Award] {
        &self.results
    }
    pub fn evaluated(&self) -> &BTreeSet<(u32, u8)> {
        &self.evaluated
    }
    pub fn claimed(&self) -> bool {
        self.claimed
    }
    /// Applies the initial HP0 rewards after opening effects and timing initialization.
    pub fn initialize_wave(
        &mut self,
        wave: u32,
        final_wave: u32,
        enemies: &[StartingEnemy<'_>],
        random: &mut Random,
    ) -> Result<(), Error> {
        if wave == 0 || wave > final_wave {
            return Err(Error::InvalidValue("drop wave"));
        }
        let mut positions = BTreeSet::new();
        for enemy in enemies {
            super::nonnegative(enemy.hp, "Quest current HP")?;
            if !(1..=BOARD_SIZE).contains(&enemy.plan.slot) || !positions.insert(enemy.plan.slot) {
                return Err(Error::InvalidValue("Quest enemy position"));
            }
        }
        let mut defeated: Vec<_> = enemies.iter().filter(|enemy| enemy.hp == 0.0).collect();
        defeated.sort_by_key(|enemy| enemy.plan.slot);
        let mut staged = self.clone();
        let mut next_random = random.clone();
        for enemy in defeated {
            staged.first_zero_hp(
                wave,
                final_wave,
                enemy.plan,
                enemy.object_type,
                &mut next_random,
            )?;
        }
        *self = staged;
        *random = next_random;
        Ok(())
    }

    pub fn first_zero_hp(
        &mut self,
        wave: u32,
        final_wave: u32,
        enemy: &PlannedEnemy,
        object_type: EnemyObjectType,
        random: &mut Random,
    ) -> Result<(), Error> {
        if wave == 0 || wave > final_wave {
            return Err(Error::InvalidValue("drop wave"));
        }
        if enemy.enemy.drop.contains_key(&0) {
            return Err(Error::InvalidValue("zero OfflineItemID"));
        }
        for drop in enemy.enemy.drop.values() {
            super::rate(drop.probability)?;
            if !(1..=super::MAX_DROP_AMOUNT).contains(&drop.count) {
                return Err(Error::InvalidValue("drop count"));
            }
        }
        if !self.evaluated.insert((wave, enemy.slot)) {
            return Ok(());
        }
        for (&item_id, drop) in &enemy.enemy.drop {
            // Each item consumes its probability draw even when the capacity is exhausted.
            let won = random.probability(drop.probability);
            let guaranteed = self.reserved
                && wave == final_wave
                && object_type.qualifies_for_guaranteed_drop()
                && drop.probability == 1.0;
            let capacity = if self.reserved && !self.claimed && !guaranteed {
                RESERVED_CAPACITY
            } else {
                DROP_CAPACITY
            };
            if won && self.results.len() < capacity {
                self.results.push(Award {
                    wave_index: wave,
                    enemy_position: enemy.slot,
                    item_id,
                    count: drop.count,
                });
                if guaranteed {
                    self.claimed = true;
                }
            }
        }
        Ok(())
    }
}
