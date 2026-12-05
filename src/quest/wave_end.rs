use super::{
    drops::Drops,
    placement::{EnemyObjectType, PlannedEnemy},
    queue::{Queues, Side},
};
use crate::{Error, model::HitPoints, pseudorandom::Random};
use std::collections::VecDeque;

#[derive(Clone, Copy)]
pub struct Enemy {
    pub instance_id: u32,
    pub object_type: EnemyObjectType,
    pub alive: bool,
    pub poor_box_processed: bool,
}

pub struct Boundary<'a> {
    pub last_wave: bool,
    pub ally_alive: bool,
    /// Enemy list follows management order, with one entry per individual.
    pub enemies: &'a [Enemy],
    pub turn_update_pending: bool,
    pub reactions_pending: bool,
    pub action_idle: bool,
    pub effects_idle: bool,
    pub living_units_idle: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Decision {
    Continue,
    Wait,
    BeginPreparation,
    BreakPoorBoxes(Vec<u32>),
    ResumeBattle,
    NextWave,
    QuestClear,
    Defeat,
}

#[derive(Clone, Debug, Default)]
pub struct WaveEnd {
    preparing: bool,
    cancelled: VecDeque<(u32, Side)>,
    outcome: Option<Decision>,
}

impl WaveEnd {
    pub fn advance(
        &mut self,
        boundary: &Boundary<'_>,
        queues: &mut Queues,
    ) -> (Decision, VecDeque<(u32, Side)>) {
        if self.outcome.is_some() {
            return (Decision::Wait, VecDeque::new());
        }
        let decision = self.evaluate(boundary, queues.normal().is_empty());
        if matches!(
            decision,
            Decision::NextWave | Decision::QuestClear | Decision::Defeat
        ) {
            self.outcome = Some(decision.clone());
        }
        let cancelled = match decision {
            Decision::BeginPreparation => {
                self.cancelled = queues.stop_registration();
                self.cancelled.clone()
            }
            Decision::ResumeBattle => {
                queues.resume_registration();
                std::mem::take(&mut self.cancelled)
            }
            Decision::Defeat => {
                self.cancelled.clear();
                queues.stop_registration()
            }
            _ => VecDeque::new(),
        };
        (decision, cancelled)
    }

    pub fn begin_next_wave(&mut self, queues: &mut Queues) -> Result<(), Error> {
        if self.outcome != Some(Decision::NextWave) {
            return Err(Error::InvalidValue("Quest Wave does not allow advancement"));
        }
        queues.next_wave();
        *self = Self::default();
        Ok(())
    }

    fn evaluate(&mut self, boundary: &Boundary<'_>, normal_queue_empty: bool) -> Decision {
        if boundary.turn_update_pending || boundary.reactions_pending {
            return Decision::Wait;
        }
        let enemies_alive = boundary
            .enemies
            .iter()
            .any(|enemy| enemy.alive && enemy.object_type == EnemyObjectType::Normal);
        if enemies_alive {
            if self.preparing {
                self.preparing = false;
                return Decision::ResumeBattle;
            }
            return if boundary.ally_alive {
                Decision::Continue
            } else {
                Decision::Defeat
            };
        }

        if !self.preparing {
            self.preparing = true;
            return Decision::BeginPreparation;
        }
        if !(normal_queue_empty
            && boundary.action_idle
            && boundary.effects_idle
            && boundary.living_units_idle)
        {
            return Decision::Wait;
        }
        let poor_boxes: Vec<_> = boundary
            .enemies
            .iter()
            .filter(|enemy| {
                enemy.alive
                    && !enemy.poor_box_processed
                    && enemy.object_type == EnemyObjectType::PoorBox
            })
            .map(|enemy| enemy.instance_id)
            .collect();
        if !poor_boxes.is_empty() {
            return Decision::BreakPoorBoxes(poor_boxes);
        }
        if boundary.last_wave {
            Decision::QuestClear
        } else if boundary.ally_alive {
            Decision::NextWave
        } else {
            Decision::Defeat
        }
    }
}

pub struct EnemyObject<'a> {
    pub plan: &'a PlannedEnemy,
    pub object_type: EnemyObjectType,
    pub hp: &'a mut HitPoints,
    pub retired_without_reward: &'a mut bool,
}

/// Apply the IDs emitted by BreakPoorBoxes in their original management order.
pub fn break_poor_boxes(
    wave: u32,
    last_wave: u32,
    instances: &[u32],
    objects: &mut [EnemyObject<'_>],
    drops: &mut Drops,
    random: &mut Random,
) -> Result<(), Error> {
    let mut indices = Vec::with_capacity(instances.len());
    let mut staged = drops.clone();
    let mut next_random = random.clone();
    for &instance in instances {
        let index = objects
            .iter()
            .position(|object| object.plan.instance_id == instance)
            .ok_or(Error::InvalidValue("Quest poor box instance"))?;
        let object = &objects[index];
        super::nonnegative(object.hp.current_hp, "Quest object HP")?;
        if object.object_type != EnemyObjectType::PoorBox
            || *object.retired_without_reward
            || indices.contains(&index)
            || object.hp.current_hp == 0.0
        {
            return Err(Error::InvalidValue("Quest poor box cannot be broken"));
        }
        staged.first_zero_hp(
            wave,
            last_wave,
            object.plan,
            object.object_type,
            &mut next_random,
        )?;
        indices.push(index);
    }
    for index in indices {
        objects[index].hp.current_hp = 0.0;
    }
    *drops = staged;
    *random = next_random;
    Ok(())
}

/// Called after the successful Wave-clear presentation finishes.
pub fn retire_after_clear(objects: &mut [EnemyObject<'_>]) -> Vec<u32> {
    let mut retired = Vec::new();
    for object in objects {
        if object.object_type != EnemyObjectType::Normal && object.hp.current_hp > 0.0 {
            object.hp.current_hp = 0.0;
            *object.retired_without_reward = true;
            retired.push(object.plan.instance_id);
        }
    }
    retired
}
