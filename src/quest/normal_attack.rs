use super::{
    Combo, Panel,
    drops::{Drops, RewardTarget},
    gauge,
    queue::{SKILL_ONE_GAUGE, Side},
};
use crate::{
    Error, ability,
    damage::{self, Normal},
    master_data::MasterData,
    model::{AbilityConditionID, AbilityEffectID, CharacterBattle, HitPoints},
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
    validate_hit(target_hp, hit.damage)?;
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

fn validate_hit(target_hp: &HitPoints, damage: f32) -> Result<(), Error> {
    super::nonnegative(target_hp.current_hp, "Quest HP")?;
    super::nonnegative(target_hp.max_hp, "Quest max HP")?;
    super::nonnegative(damage, "Quest normal damage")?;
    if target_hp.current_hp > target_hp.max_hp {
        return Err(Error::InvalidValue("Quest HP"));
    }
    Ok(())
}

/// Applies the defender's lethal-damage Ability in equipment order.
pub fn apply_character_hit(
    target: &mut CharacterBattle,
    target_side: Side,
    hit: Hit,
    master: &MasterData,
    random: &mut Random,
) -> Result<AppliedHit, Error> {
    validate_hit(&target.hp, hit.damage)?;
    if target.hp.current_hp > 0.0 && hit.damage >= target.hp.current_hp {
        for state in &mut target.ability_states {
            let record = master.ability(state.ability_id)?;
            if record.effect_id == AbilityEffectID::SurviveAtOneHp
                && record.activation_condition.condition_id == AbilityConditionID::LethalDamage
                && state.activation_count == 0
                && ability::can_activate(state, record)
            {
                let activated = random.probability(record.activation_rate);
                if activated {
                    ability::mark_activated(state);
                }
                return apply_hit(&mut target.hp, target_side, hit, activated);
            }
        }
    }
    apply_hit(&mut target.hp, target_side, hit, false)
}

pub struct Attacker<'a> {
    pub side: Side,
    pub panel: Panel,
    pub character: &'a CharacterBattle,
    pub gauge: &'a mut u16,
}

pub struct Defender<'a> {
    pub character: &'a mut CharacterBattle,
    pub gauge: &'a mut u16,
    /// A present target identifies the enemy's fixed Wave placement and reward data.
    pub enemy: Option<RewardTarget<'a>>,
}

pub struct HitSequence<'a> {
    pub combo: &'a mut Combo,
    pub random: &'a mut Random,
    pub drops: &'a mut Drops,
}

fn gauge_limit(character: &CharacterBattle) -> u16 {
    // Gauge capacity = 100 × the number of non-empty Skill slots.
    let skill1 = u16::from(character.skill_state.skill_id != 0);
    let skill2 = u16::from(
        character
            .uf_skill_state
            .as_ref()
            .is_some_and(|state| state.skill_id != 0),
    );
    SKILL_ONE_GAUGE * (skill1 + skill2)
}

/// The caller provides one resolved damage input for each landed target occurrence.
pub fn execute_hit(
    attacker: Attacker<'_>,
    defender: Defender<'_>,
    input: Option<Normal>,
    master: &MasterData,
    sequence: HitSequence<'_>,
) -> Result<Option<AppliedHit>, Error> {
    let Some(input) = input else {
        return Ok(None);
    };
    let side = if defender.enemy.is_some() {
        Side::Enemy
    } else {
        Side::Ally
    };
    let mut next_combo = *sequence.combo;
    let mut next_random = sequence.random.clone();
    let Some(hit) = resolve_hit(
        attacker.side,
        true,
        attacker.panel,
        input,
        &mut next_combo,
        &mut next_random,
    )?
    else {
        return Ok(None);
    };
    let mut target = defender.character.clone();
    let applied = apply_character_hit(&mut target, side, hit, master, &mut next_random)?;
    if applied.knocked_out
        && let Some(enemy) = defender.enemy
    {
        sequence.drops.first_zero_hp(
            enemy.wave,
            enemy.final_wave,
            enemy.plan,
            enemy.object_type,
            &mut next_random,
        )?;
    }
    *attacker.gauge = gauge::add(
        *attacker.gauge,
        hit.attacker_gauge_gain,
        gauge_limit(attacker.character),
    );
    *defender.gauge = gauge::add(
        *defender.gauge,
        applied.defender_gauge_gain,
        gauge_limit(&target),
    );
    *defender.character = target;
    *sequence.combo = next_combo;
    *sequence.random = next_random;
    Ok(Some(applied))
}
