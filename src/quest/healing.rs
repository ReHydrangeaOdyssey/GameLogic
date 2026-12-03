use crate::{Error, model::HitPoints, pseudorandom::Random};

fn validate(hp: &HitPoints) -> Result<(), Error> {
    super::nonnegative(hp.current_hp, "Quest HP")?;
    super::nonnegative(hp.max_hp, "Quest max HP")?;
    if hp.current_hp > hp.max_hp {
        return Err(Error::InvalidValue("Quest HP"));
    }
    Ok(())
}
pub fn heal(hp: &mut HitPoints, amount: f32) -> Result<(), Error> {
    validate(hp)?;
    super::nonnegative(amount, "Quest heal")?;
    if hp.current_hp == 0. {
        return Err(Error::InvalidValue(
            "Quest recovery requires a living target",
        ));
    }
    // next=hp+amount in f32; snap to maximum when next>=max-0.5, without integer truncation.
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
pub fn most_damaged(
    candidates: &[(u8, HitPoints)],
    random: &mut Random,
) -> Result<Option<usize>, Error> {
    for (index, (slot, hp)) in candidates.iter().enumerate() {
        validate(hp)?;
        if !(1..=9).contains(slot) || candidates[..index].iter().any(|(other, _)| other == slot) {
            return Err(Error::InvalidFormation);
        }
    }
    let mut indices: Vec<_> = (0..candidates.len()).collect();
    indices.sort_by_key(|i| candidates[*i].0);
    let mut selected = None;
    let mut largest = 0.;
    for index in indices {
        let hp = &candidates[index].1;
        // Missing HP is an absolute f32 difference, not a ratio. Ties replace sequentially at 50%.
        let missing = hp.max_hp - hp.current_hp;
        if hp.current_hp > 0.
            && missing > 0.
            && (missing > largest || (missing == largest && random.next_bounded(2) == 0))
        {
            selected = Some(index);
            largest = missing;
        }
    }
    Ok(selected)
}
