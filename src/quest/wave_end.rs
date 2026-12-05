use super::placement::EnemyObjectType;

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
    pub normal_queue_empty: bool,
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

#[derive(Clone, Copy, Debug, Default)]
pub struct WaveEnd {
    preparing: bool,
}

impl WaveEnd {
    pub fn evaluate(&mut self, boundary: &Boundary<'_>) -> Decision {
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
        if !(boundary.normal_queue_empty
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
