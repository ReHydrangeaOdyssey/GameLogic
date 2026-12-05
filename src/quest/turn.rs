use super::{
    order::{self, Timing},
    status::{self, TurnUpdate},
};
use crate::{Error, model::CharacterBattle, pseudorandom::Random};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ActionEnd {
    Normal { actor: usize, base_attack: f32 },
    Interrupt,
    ParentReaction,
    Cancelled,
    ForcedElapsedTurn,
}

/// Apply the first phase of a normal turn. The caller resolves reactions and
/// turn-end abilities before it increments the global turn.
pub fn begin_update(
    end: ActionEnd,
    wave_ending: bool,
    characters: &mut [CharacterBattle],
    timings: &mut [Timing],
    individual_turns: &mut [u32],
    random: &mut Random,
) -> Result<Option<Vec<TurnUpdate>>, Error> {
    if wave_ending
        || matches!(
            end,
            ActionEnd::Interrupt | ActionEnd::ParentReaction | ActionEnd::Cancelled
        )
    {
        return Ok(None);
    }
    if characters.len() != timings.len() || characters.len() != individual_turns.len() {
        return Err(Error::InvalidValue("Quest turn roster"));
    }
    let mut next_random = random.clone();
    let mut next_characters = characters.to_vec();
    let mut next_turns = individual_turns.to_vec();
    let mut actor_timing = None;
    if let ActionEnd::Normal { actor, base_attack } = end {
        let character = characters
            .get(actor)
            .ok_or(Error::InvalidValue("Quest actor index"))?;
        if character.hp.current_hp > 0.0 {
            let living = characters
                .iter()
                .filter(|actor| actor.hp.current_hp > 0.0)
                .count();
            let mut timing = timings[actor].clone();
            let seconds =
                order::rewait(timing.speed_current, living, base_attack, &mut next_random)?;
            timing.set(seconds)?;
            timing.enabled = true;
            actor_timing = Some((actor, timing));
        }
    }

    let updates = status::update_turn(&mut next_characters, &mut next_random)?;
    for update in &updates {
        let turn = &mut next_turns[update.actor];
        *turn = turn.checked_add(1).ok_or(Error::ArithmeticOverflow)?;
    }
    if let Some((actor, timing)) = actor_timing {
        timings[actor] = timing;
    }
    characters.clone_from_slice(&next_characters);
    individual_turns.copy_from_slice(&next_turns);
    *random = next_random;
    Ok(Some(updates))
}
