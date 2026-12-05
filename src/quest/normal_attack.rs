use super::{Combo, Panel, gauge, queue::Side};
use crate::{
    Error,
    damage::{self, Normal},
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
