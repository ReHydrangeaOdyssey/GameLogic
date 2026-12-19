use crate::{Error, model::HitPoints, nonnegative};

pub(crate) fn validate(hp: &HitPoints) -> Result<(), Error> {
    nonnegative(hp.current_hp, "HP")?;
    nonnegative(hp.max_hp, "max HP")?;
    if hp.current_hp > hp.max_hp {
        return Err(Error::InvalidValue("HP"));
    }
    Ok(())
}

pub fn heal(hp: &mut HitPoints, amount: f32) -> Result<(), Error> {
    validate(hp)?;
    nonnegative(amount, "heal amount")?;
    if hp.current_hp == 0.0 {
        return Err(Error::InvalidValue("recovery requires a living target"));
    }
    // Next HP = HP + amount; values at or above max HP - 0.5 snap to max HP.
    let next = hp.current_hp + amount;
    if !next.is_finite() {
        return Err(Error::ArithmeticOverflow);
    }
    hp.current_hp = if next >= hp.max_hp - 0.5 {
        hp.max_hp
    } else {
        next
    };
    Ok(())
}

pub fn revive(hp: &mut HitPoints, rate: f32) -> Result<bool, Error> {
    validate(hp)?;
    nonnegative(rate, "revival rate")?;
    if hp.current_hp != 0.0 || hp.max_hp == 0.0 || rate == 0.0 {
        return Ok(false);
    }
    // Revived HP = min(max HP, max(1, trunc(max HP × rate))).
    hp.current_hp = (hp.max_hp * rate).trunc().max(1.0).min(hp.max_hp);
    Ok(true)
}

pub(crate) fn most_damaged(
    targets: &[(
        usize,
        crate::formation::Position,
        &crate::model::CharacterBattle,
    )],
) -> Option<usize> {
    targets
        .iter()
        .filter_map(|&(index, position, actor)| {
            let hp = &actor.hp;
            // Missing HP = max HP - current HP. Priority = missing HP / max HP, then missing HP.
            let missing = hp.max_hp - hp.current_hp;
            (hp.current_hp > 0.0 && missing > 0.0)
                .then(|| (index, position, missing / hp.max_hp, missing))
        })
        .max_by(|a, b| {
            a.2.total_cmp(&b.2)
                .then_with(|| a.3.total_cmp(&b.3))
                .then_with(|| b.1.cmp(&a.1))
        })
        .map(|(index, ..)| index)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{formation::Position, model::CharacterBattle};

    #[test]
    fn recovery_prioritizes_ratio_then_loss_then_formation_position() {
        let actor = |max_hp, current_hp| CharacterBattle {
            hp: HitPoints { max_hp, current_hp },
            ..Default::default()
        };
        let small = actor(100.0, 75.0);
        let large = actor(200.0, 150.0);
        let higher_ratio = actor(20.0, 10.0);
        let defeated = actor(200.0, 0.0);
        let position = |slot| Position::new(slot).unwrap();
        let targets = [
            (0, position(1), &small),
            (1, position(3), &large),
            (2, position(2), &large),
            (3, position(4), &defeated),
            (4, position(5), &higher_ratio),
        ];
        assert_eq!(most_damaged(&targets[..4]), Some(2));
        assert_eq!(most_damaged(&targets), Some(4));
    }
}
