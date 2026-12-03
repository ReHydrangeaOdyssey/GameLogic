use crate::{Error, master_data::MasterData, model::*, pseudorandom::Random, status_abnormality};

/// Returns whether the chosen candidate is UF. Activation probability is evaluated by the caller.
pub fn select(
    master: &MasterData,
    character: &CharacterBattle,
    random: &mut Random,
) -> Result<Option<bool>, Error> {
    if status_abnormality::contains(character, StatusAbnormalityID::Silence) {
        return Ok(None);
    }
    let eligible = |state: &SkillBattleState| -> Result<bool, Error> {
        if state.skill_id == 0 {
            return Ok(false);
        }
        let limit = master.skill(state.skill_id)?.max_activation_count;
        Ok(limit == u32::MAX || state.activation_count < limit)
    };
    let main = eligible(&character.skill_state)?;
    let uf = character
        .uf_skill_state
        .as_ref()
        .map(eligible)
        .transpose()?
        .unwrap_or(false);
    // Two eligible slots: two of three outcomes select the main Skill, one selects UF.
    Ok(match (main, uf) {
        (true, true) => Some(random.next_bounded(3) == 2),
        (true, false) => Some(false),
        (false, true) => Some(true),
        (false, false) => None,
    })
}
