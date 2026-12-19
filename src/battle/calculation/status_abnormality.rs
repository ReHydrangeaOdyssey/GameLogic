pub(crate) const FIRST_ELAPSED_TURN: u32 = 1;
pub(crate) const POISON_INTERVAL_TURNS: u32 = 3;
const COMA_MINIMUM_TURNS: u32 = 3;
const OTHER_STATUS_MINIMUM_TURNS: u32 = 5;
const STATUS_RELEASE_RATE: f32 = 0.5;
pub(crate) const BLINDNESS_HIT_RATE: f32 = 0.5;

use crate::{model::*, pseudorandom::Random};

pub fn contains(character: &CharacterBattle, status: StatusAbnormalityID) -> bool {
    character
        .status_abnormalities
        .iter()
        .any(|s| s.status_id == status)
}

pub fn apply(character: &mut CharacterBattle, status: StatusAbnormalityID) {
    apply_with_poison(character, status, false);
}

pub fn apply_with_poison(
    character: &mut CharacterBattle,
    status: StatusAbnormalityID,
    enhanced: bool,
) {
    let poison_strength_permille = if status == StatusAbnormalityID::Poison {
        if enhanced { 200 } else { 100 }
    } else {
        0
    };
    let replacement = StatusAbnormalityState {
        status_id: status,
        elapsed_turns: FIRST_ELAPSED_TURN,
        poison_cycle_turns: 0,
        poison_strength_permille,
    };
    if let Some(state) = character
        .status_abnormalities
        .iter_mut()
        .find(|s| s.status_id == status)
    {
        *state = replacement;
    } else {
        character.status_abnormalities.push(replacement);
        character.status_abnormalities.sort_by_key(|s| s.status_id);
    }
}

/// Caller visits characters in (position, player ID, fixed side) order.
/// Returns true when coma is removed, so the scheduler can add the speed wait.
pub fn end_turn(
    character: &mut CharacterBattle,
    random: &mut Random,
) -> Result<bool, crate::Error> {
    let poison_due = character.status_abnormalities.iter().find(|state| {
        state.status_id == StatusAbnormalityID::Poison
            && state.poison_cycle_turns >= POISON_INTERVAL_TURNS - 1
    });
    if let Some(state) = poison_due {
        let damage = super::damage::poison_with_strength(
            character.hp.max_hp,
            state.poison_strength_permille,
        )?;
        character.hp.damage(damage);
    }
    let mut woke = false;
    character.status_abnormalities.sort_by_key(|s| s.status_id);
    character.status_abnormalities.retain_mut(|state| {
        if state.status_id == StatusAbnormalityID::Poison {
            state.poison_cycle_turns += 1;
            if state.poison_cycle_turns == POISON_INTERVAL_TURNS {
                state.poison_cycle_turns = 0;
            }
        } else {
            let minimum = if state.status_id == StatusAbnormalityID::Coma {
                COMA_MINIMUM_TURNS
            } else {
                OTHER_STATUS_MINIMUM_TURNS
            };
            if state.elapsed_turns >= minimum && random.probability(STATUS_RELEASE_RATE) {
                woke |= state.status_id == StatusAbnormalityID::Coma;
                return false;
            }
        }
        state.elapsed_turns = state.elapsed_turns.saturating_add(1);
        true
    });
    Ok(woke)
}

pub fn update_buff_state(character: &mut CharacterBattle) {
    let b = &character.buff_debuff_effect;
    character.buff_debuff_state = match (
        b.attack_buff != 0.0 || b.defense_buff != 0.0,
        b.attack_debuff != 0.0 || b.defense_debuff != 0.0,
    ) {
        (false, false) => BuffDebuffState::None,
        (true, false) => BuffDebuffState::Buff,
        (false, true) => BuffDebuffState::Debuff,
        (true, true) => BuffDebuffState::BuffDebuff,
    };
}

impl HitPoints {
    pub fn damage(&mut self, damage: f32) {
        // HP_loss=min(HP,D); HP_next=HP-HP_loss, retaining fractional damage.
        self.current_hp -= damage.max(0.0).min(self.current_hp);
    }
    pub fn heal(&mut self, amount: f32) {
        // Recovery retains fractional values and cannot exceed max HP.
        self.current_hp = (self.current_hp + amount).clamp(0.0, self.max_hp);
    }
}
