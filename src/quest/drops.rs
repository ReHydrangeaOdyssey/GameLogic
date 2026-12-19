use super::placement::{BOARD_SIZE, EnemyObjectType, PlannedEnemy, validate_enemy};
use super::status::{self, PoisonHit, TurnUpdate};
use crate::{Error, model::CharacterBattle, pseudorandom::Random};
use std::collections::{BTreeMap, BTreeSet};

const DROP_CAPACITY: usize = 4;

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

pub struct RewardTarget<'a> {
    pub wave: u32,
    pub final_wave: u32,
    pub plan: &'a PlannedEnemy,
    pub object_type: EnemyObjectType,
}

type Position = (u32, u8);

#[derive(Clone, Debug, Default)]
pub struct Drops {
    results: Vec<Award>,
    evaluated: BTreeSet<Position>,
    evaluation_order: Vec<Position>,
    bosses: BTreeSet<Position>,
}

impl Drops {
    pub fn new(waves: &[Vec<PlannedEnemy>]) -> Self {
        let bosses = waves
            .iter()
            .enumerate()
            .flat_map(|(index, wave)| wave.iter().map(move |enemy| (index, enemy)))
            .filter(|(_, enemy)| enemy.enemy.bosstype != 0)
            .map(|(index, enemy)| (index as u32 + 1, enemy.slot))
            .collect();
        Self {
            bosses,
            ..Self::default()
        }
    }

    /// Rebuilds the ledger against the same frozen plans without drawing again.
    pub fn from_checkpoint(
        waves: &[Vec<PlannedEnemy>],
        results: Vec<Award>,
        evaluation_order: Vec<Position>,
    ) -> Result<Self, Error> {
        let mut ledger = Self::new(waves);
        let invalid = Error::InvalidValue("saved Quest drop ledger");
        let mut positions = BTreeMap::new();
        let mut last_wave = 0;
        for (index, &(wave, slot)) in evaluation_order.iter().enumerate() {
            if wave < last_wave
                || saved_enemy(waves, (wave, slot)).is_none()
                || positions.insert((wave, slot), index).is_some()
            {
                return Err(invalid);
            }
            last_wave = wave;
        }
        let mut last_index = None;
        let mut recorded_bosses = BTreeSet::new();
        for award in &results {
            let key = (award.wave_index, award.enemy_position);
            let &index = positions.get(&key).ok_or_else(|| invalid.clone())?;
            let drop =
                saved_enemy(waves, key).and_then(|enemy| enemy.enemy.drop.get(&award.item_id));
            if award.item_id == 0
                || last_index.is_some_and(|last| index <= last)
                || drop.is_none_or(|drop| {
                    drop.count != award.count
                        || !(1..=super::MAX_DROP_AMOUNT).contains(&drop.count)
                        || !(drop.probability > 0.0 && drop.probability <= 1.0)
                })
            {
                return Err(invalid);
            }
            last_index = Some(index);
            if ledger.bosses.contains(&key) {
                recorded_bosses.insert(key);
            }
        }
        let boss_limit = ledger.bosses.len().min(DROP_CAPACITY);
        let expected_bosses = evaluation_order
            .iter()
            .copied()
            .filter(|key| ledger.bosses.contains(key))
            .take(boss_limit)
            .collect();
        if results.len() > DROP_CAPACITY
            || results.len() - recorded_bosses.len() > DROP_CAPACITY - boss_limit
            || recorded_bosses != expected_bosses
        {
            return Err(invalid);
        }
        ledger.results = results;
        ledger.evaluated = positions.into_keys().collect();
        ledger.evaluation_order = evaluation_order;
        Ok(ledger)
    }

    pub fn results(&self) -> &[Award] {
        &self.results
    }
    pub fn evaluated(&self) -> &BTreeSet<Position> {
        &self.evaluated
    }
    pub fn evaluation_order(&self) -> &[Position] {
        &self.evaluation_order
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

    /// Poison KO enters reward evaluation without generating a normal HIT or a KO Ability.
    pub fn resolve_enemy_poison(
        &mut self,
        enemy: &mut CharacterBattle,
        update: &mut TurnUpdate,
        retired: bool,
        target: &RewardTarget<'_>,
        random: &mut Random,
    ) -> Result<Option<PoisonHit>, Error> {
        let before_hp = enemy.hp.current_hp;
        let mut staged_update = update.clone();
        let hit = status::resolve_poison(enemy, &mut staged_update, retired)?;
        if hit.is_some_and(|hit| hit.knocked_out) {
            let reward = self.first_zero_hp(
                target.wave,
                target.final_wave,
                target.plan,
                target.object_type,
                random,
            );
            if let Err(error) = reward {
                enemy.hp.current_hp = before_hp;
                return Err(error);
            }
        }
        *update = staged_update;
        Ok(hit)
    }

    pub fn first_zero_hp(
        &mut self,
        wave: u32,
        final_wave: u32,
        enemy: &PlannedEnemy,
        _object_type: EnemyObjectType,
        random: &mut Random,
    ) -> Result<(), Error> {
        if wave == 0 || wave > final_wave {
            return Err(Error::InvalidValue("drop wave"));
        }
        validate_enemy(&enemy.enemy)?;
        let key = (wave, enemy.slot);
        let boss = enemy.enemy.bosstype != 0;
        if boss != self.bosses.contains(&key) {
            return Err(Error::InvalidValue(
                "Quest drop class does not match the frozen plan",
            ));
        }
        if !self.evaluated.insert(key) {
            return Ok(());
        }
        self.evaluation_order.push(key);
        // Boss slots = min(4, boss count). Normal slots = 4 - boss slots.
        let boss_limit = self.bosses.len().min(DROP_CAPACITY);
        let limit = if boss {
            boss_limit
        } else {
            DROP_CAPACITY - boss_limit
        };
        let used = self
            .results
            .iter()
            .filter(|award| {
                self.bosses
                    .contains(&(award.wave_index, award.enemy_position))
                    == boss
            })
            .count();
        if self.results.len() >= DROP_CAPACITY || used >= limit {
            return Ok(());
        }
        let weights = &enemy.enemy.drop;
        let sum: f64 = weights
            .values()
            .map(|drop| f64::from(drop.probability))
            .sum();
        if sum == 0.0 {
            return Ok(());
        }
        let range = if boss { sum } else { sum.max(1.0) };
        // r = f64(f32(n) / 10000) * range. Iterate by numeric ItemID.
        let draw = f64::from(random.next_bounded(10_000) as f32 / 10_000.0_f32) * range;
        let mut cumulative = 0.0;
        for (&item_id, drop) in weights {
            cumulative += f64::from(drop.probability);
            if draw < cumulative {
                self.results.push(Award {
                    wave_index: wave,
                    enemy_position: enemy.slot,
                    item_id,
                    count: drop.count,
                });
                break;
            }
        }
        Ok(())
    }
}

fn saved_enemy(waves: &[Vec<PlannedEnemy>], (wave, slot): Position) -> Option<&PlannedEnemy> {
    waves
        .get(wave.checked_sub(1)? as usize)?
        .iter()
        .find(|enemy| enemy.slot == slot)
}
