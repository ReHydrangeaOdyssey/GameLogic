//! Quest natural releases are evaluated for all living actors before poison reactions apply.
use crate::{
    Error,
    model::{CharacterBattle, StatusAbnormalityID as Status},
    pseudorandom::Random,
};

pub fn reference_mask(status: Status) -> Option<u32> {
    match status {
        Status::Poison => Some(0x00800000),
        Status::Blindness => Some(0x01000000),
        Status::Silence => Some(0x00400000),
        Status::RangeAttackDisabled => Some(0x02000000),
        Status::Coma => None,
    }
}
pub fn apply(character: &mut CharacterBattle, status: Status) -> bool {
    if status != Status::Coma && crate::battle::status_abnormality::contains(character, status) {
        return false;
    }
    crate::battle::status_abnormality::apply(character, status);
    true
}
fn release_percent(status: Status, n: u32) -> u32 {
    if status == Status::Coma {
        return if n >= 3 { 50 } else { 0 };
    }
    if status == Status::Poison && n >= 12 {
        return 100;
    }
    match n {
        6 => 40,
        9 => {
            if status == Status::Poison {
                60
            } else {
                50
            }
        }
        12 => 60,
        15 => 70,
        18 => 80,
        21 => 90,
        24.. => 100,
        _ => 0,
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct TurnUpdate {
    pub actor: usize,
    pub released: bool,
    pub woke: bool,
    pub poison_damage: f32,
}
/// `characters` is the persisted ally-management list followed by the enemy-management list.
/// The caller skips duration decay for `released` actors and processes reactions only after all updates.
pub fn update_turn(
    characters: &mut [CharacterBattle],
    random: &mut Random,
) -> Result<Vec<TurnUpdate>, Error> {
    let mut next = characters.to_vec();
    let mut rng = random.clone();
    let mut updates = Vec::new();
    for (actor, character) in next.iter_mut().enumerate() {
        super::nonnegative(character.hp.current_hp, "Quest HP")?;
        super::nonnegative(character.hp.max_hp, "Quest max HP")?;
        if character.hp.current_hp > character.hp.max_hp {
            return Err(Error::InvalidValue("Quest HP"));
        }
        if character.hp.current_hp == 0. {
            continue;
        }
        character
            .status_abnormalities
            .sort_by_key(|s| match s.status_id {
                Status::Silence => 0,
                Status::Poison => 1,
                Status::Blindness => 2,
                Status::RangeAttackDisabled => 3,
                Status::Coma => 4,
            });
        let mut update = TurnUpdate {
            actor,
            released: false,
            woke: false,
            poison_damage: 0.,
        };
        let mut kept = Vec::new();
        for mut state in std::mem::take(&mut character.status_abnormalities) {
            let poison = state.status_id == Status::Poison;
            let n = if poison {
                state
                    .poison_cycle_turns
                    .checked_add(1)
                    .ok_or(Error::ArithmeticOverflow)?
            } else {
                state.elapsed_turns
            };
            let percent = release_percent(state.status_id, n);
            let release = percent == 100 || (percent > 0 && rng.next_bounded(100) < percent);
            if release {
                update.released = true;
                update.woke |= state.status_id == Status::Coma;
                continue;
            }
            if poison {
                state.poison_cycle_turns = n;
                if n.is_multiple_of(3) {
                    update.poison_damage = crate::battle::damage::poison_with_strength(
                        character.hp.max_hp,
                        state.poison_strength_permille,
                    )?;
                }
            }
            state.elapsed_turns = state
                .elapsed_turns
                .checked_add(1)
                .ok_or(Error::ArithmeticOverflow)?;
            kept.push(state);
        }
        character.status_abnormalities = kept;
        updates.push(update);
    }
    characters.clone_from_slice(&next);
    *random = rng;
    Ok(updates)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PoisonHit {
    pub damage: f32,
    pub knocked_out: bool,
}

/// Resolve a previously queued tick after both management lists have been updated.
pub fn resolve_poison(
    character: &mut CharacterBattle,
    update: &mut TurnUpdate,
    retired: bool,
) -> Result<Option<PoisonHit>, Error> {
    if std::mem::take(&mut update.poison_damage) == 0.0
        || retired
        || !crate::battle::status_abnormality::contains(character, Status::Poison)
    {
        return Ok(None);
    }
    super::nonnegative(character.hp.current_hp, "Quest HP")?;
    if character.hp.current_hp == 0.0 {
        return Ok(None);
    }
    if character.hp.current_hp > character.hp.max_hp {
        return Err(Error::InvalidValue("Quest HP"));
    }
    // Applied damage = min(current HP, max HP × 0.10, 5000).
    let strength = character
        .status_abnormalities
        .iter()
        .find(|state| state.status_id == Status::Poison)
        .ok_or(Error::InvalidValue("Quest poison state"))?
        .poison_strength_permille;
    let damage = crate::battle::damage::poison_with_strength(character.hp.max_hp, strength)?
        .min(character.hp.current_hp);
    character.hp.current_hp -= damage;
    Ok(Some(PoisonHit {
        damage,
        knocked_out: character.hp.current_hp == 0.0,
    }))
}
