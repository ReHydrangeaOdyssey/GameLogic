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
    // Revived HP = min(max HP, max(1, max HP × rate)).
    hp.current_hp = (hp.max_hp * rate).max(1.0).min(hp.max_hp);
    Ok(true)
}
