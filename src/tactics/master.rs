use super::{BASE_TACTICS_STAGE, MAX_TACTICS_STAGE, parameters, validation};
use crate::{Error, model::*};

pub fn validate(master: &TacticsMasterData) -> Result<(), Error> {
    use TacticsEffectDataEffectData as D;
    if !(1..=u32::from(u16::MAX)).contains(&master.id)
        || master.tp_cost > 100
        || master.effects.is_empty()
        || master.effects.len() > 256
    {
        return Err(Error::InvalidValue("tactics effects"));
    }
    let mut resurrection = false;
    for effect in &master.effects {
        let valid = match (&effect.effect_data, effect.effect_id) {
            (Some(D::UintValue(_)), TacticsEffectID::BpRecovery) => {
                master.end_type == TacticsEndType::OnActivation
            }
            (Some(D::HpRecovery(v)), TacticsEffectID::HpRecovery) => {
                master.end_type == TacticsEndType::OnActivation
                    && crate::rate(v.recovery_rate).is_ok()
            }
            (Some(D::BattleSpecial(v)), TacticsEffectID::BattleSpecial) => {
                resurrection |= v.special_type == TacticsBattleSpecialType::Resurrection;
                parameters::finite(&v.parameters)
                    && validation::valid_special(v, effect.target, master.end_type)
                    && crate::rate(v.parameters.revive_rate).is_ok()
            }
            (Some(D::CorrectionValue(v)), id) => {
                v.is_finite()
                    && !matches!(
                        id,
                        TacticsEffectID::BpRecovery
                            | TacticsEffectID::HpRecovery
                            | TacticsEffectID::BattleSpecial
                    )
            }
            _ => false,
        };
        if !valid {
            return Err(Error::InvalidValue("tactics effect data"));
        }
    }
    if resurrection != (master.use_condition == TacticsUseCondition::AllAnnihilated) {
        return Err(Error::InvalidValue("tactics use condition"));
    }
    if (master.end_type == TacticsEndType::Duration && master.duration_seconds == 0)
        || (master.end_type == TacticsEndType::Count && master.effect_count == 0)
    {
        return Err(Error::InvalidValue("tactics end condition"));
    }
    let mut indices = std::collections::BTreeSet::new();
    for stage in &master.stage_effects {
        let effect = master
            .effects
            .get(stage.effect_index as usize)
            .ok_or(Error::InvalidValue("tactics effect index"))?;
        if stage.effect_id != effect.effect_id
            || stage.target != effect.target
            || !indices.insert(stage.effect_index)
        {
            return Err(Error::InvalidValue("tactics stage mapping"));
        }
        let mut effect = effect.clone();
        increase(&mut effect, stage, 1)?;
    }
    Ok(())
}

fn increase(
    effect: &mut TacticsEffectData,
    stage: &TacticsStageEffectData,
    steps: u32,
) -> Result<(), Error> {
    use TacticsEffectDataEffectData as D;
    use TacticsStageEffectDataIncreaseData as I;
    // Final effect = base + (stage - 1) * increase, preserving f32 order.
    match (&mut effect.effect_data, &stage.increase_data) {
        (Some(D::CorrectionValue(v)), Some(I::IncreaseValue(i))) => *v += steps as f32 * i,
        (Some(D::UintValue(v)), Some(I::IncreaseUintValue(i))) => {
            *v = v
                .checked_add(steps.checked_mul(*i).ok_or(Error::ArithmeticOverflow)?)
                .ok_or(Error::ArithmeticOverflow)?
        }
        (Some(D::HpRecovery(v)), Some(I::IncreaseValue(i)))
            if v.recovery_type == TacticsHpRecoveryType::PositiveHpRate =>
        {
            v.recovery_rate += steps as f32 * i
        }
        (Some(D::BattleSpecial(v)), Some(I::BattleSpecialIncrease(i))) => {
            parameters::add_scaled(&mut v.parameters, i, steps)?
        }
        _ => return Err(Error::InvalidValue("tactics stage data")),
    }
    Ok(())
}

pub fn stage_effects(
    master: &TacticsMasterData,
    owned_count: u32,
) -> Result<Vec<TacticsEffectData>, Error> {
    validate(master)?;
    if owned_count == 0 {
        return Err(Error::TacticsUnavailable);
    }
    let steps = owned_count.min(MAX_TACTICS_STAGE) - BASE_TACTICS_STAGE;
    let mut effects = master.effects.clone();
    for stage in &master.stage_effects {
        increase(&mut effects[stage.effect_index as usize], stage, steps)?;
    }
    let mut scaled = master.clone();
    scaled.effects = effects.clone();
    scaled.stage_effects.clear();
    validate(&scaled)?;
    Ok(effects)
}
