use super::{Combo, Panel, gauge, queue::Side};
use crate::{
    Error,
    damage::{self, Normal},
    model::HitPoints,
    pseudorandom::Random,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    /// Damage before any survival-at-one-HP adjustment.
    pub damage: f32,
    pub attacker_gauge_gain: u16,
}

/// Invoke once per target occurrence after its hit or evasion has been resolved.
pub fn resolve_hit(
    side: Side,
    landed: bool,
    panel: Panel,
    mut input: Normal,
    combo: &mut Combo,
    random: &mut Random,
) -> Result<Option<Hit>, Error> {
    if !landed {
        return Ok(None);
    }

    let mut next_combo = *combo;
    let mut next_random = random.clone();
    let before = next_combo.value();
    // Combo is incremented before damage; the gauge band uses the prior count.
    input.multipliers[0] = if side == Side::Ally {
        next_combo.normal_ally_hit()
    } else {
        1.0
    };
    input.tray = match panel {
        Panel::DamageOneAndHalf => 1.5,
        Panel::DamageDouble => 2.0,
        Panel::None | Panel::SkillGaugeUp => 1.0,
    };
    let damage = damage::normal(input, &mut next_random)?;
    *combo = next_combo;
    *random = next_random;
    Ok(Some(Hit {
        damage,
        attacker_gauge_gain: gauge::normal_hit(side, before),
    }))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AppliedHit {
    pub effective_damage: f32,
    pub hp_loss: f32,
    pub display_damage: f32,
    pub defender_gauge_gain: u16,
    pub survived_at_one_hp: bool,
    pub knocked_out: bool,
}

/// Apply a landed hit after the caller resolves any eligible survival Ability.
/// A true survival decision must come from the Ability evaluation for this hit.
pub fn apply_hit(
    target_hp: &mut HitPoints,
    target_side: Side,
    hit: Hit,
    survival_activated: bool,
) -> Result<AppliedHit, Error> {
    let before = target_hp.current_hp;
    super::nonnegative(before, "Quest HP")?;
    super::nonnegative(target_hp.max_hp, "Quest max HP")?;
    super::nonnegative(hit.damage, "Quest normal damage")?;
    if before > target_hp.max_hp {
        return Err(Error::InvalidValue("Quest HP"));
    }
    let survived = survival_activated && before > 0.0 && hit.damage >= before;
    // On survival H' = min(H, 1), otherwise H' = H - min(H, D).
    let (remaining, effective) = if survived {
        let remaining = before.min(1.0);
        (remaining, hit.damage.min((before - remaining).max(0.0)))
    } else {
        (before - before.min(hit.damage), hit.damage)
    };
    let flags = if target_side == Side::Ally {
        gauge::DAMAGE_RECEIVED_FLAG
    } else {
        0
    };
    target_hp.current_hp = remaining;
    Ok(AppliedHit {
        effective_damage: effective,
        hp_loss: (before - remaining).max(0.0),
        display_damage: effective.trunc(),
        defender_gauge_gain: gauge::damage_received(target_side, flags, effective),
        survived_at_one_hp: survived,
        knocked_out: before > 0.0 && remaining == 0.0,
    })
}
