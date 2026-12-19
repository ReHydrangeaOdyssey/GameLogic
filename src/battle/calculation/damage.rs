//! Common f32 damage equations using the shared deterministic PRNG contract.
use crate::{Error, nonnegative, pseudorandom::Random};

pub const MAX_DAMAGE: f32 = 99_999.0;
const DEF_COEFFICIENT: f32 = f32::from_bits(0x3eaa_aaab);
const MINIMUM_THRESHOLD: f32 = 300.0;
const MINIMUM_BASE: f32 = 250.0;
const MINIMUM_SPAN: f32 = 50.0;
const DAMAGE_RANDOM_PRECISION: u32 = 10_000;
const MINIMUM_EXTRA_CHOICES: u32 = 51;
const POISON_STRENGTH: f32 = 100.0;
const POISON_CAP: f32 = 5_000.0;

/// Explicit samples also allow isolated equation tests alongside production PRNG tests.
pub trait Samples {
    fn unit(&mut self) -> Result<f32, Error>;
    fn minimum_offset(&mut self) -> Result<f32, Error>;
}

impl Samples for Random {
    fn unit(&mut self) -> Result<f32, Error> {
        // u=next_bounded(10000)/10000; retain rejection sampling and f32 division.
        Ok(self.next_bounded(DAMAGE_RANDOM_PRECISION) as f32 / DAMAGE_RANDOM_PRECISION as f32)
    }
    fn minimum_offset(&mut self) -> Result<f32, Error> {
        // Inclusive integer offsets 0..=50, requested only below the 300 boundary.
        Ok(self.next_bounded(MINIMUM_EXTRA_CHOICES) as f32)
    }
}

pub fn multiplier(samples: &mut impl Samples) -> Result<f32, Error> {
    let u = samples.unit()?;
    if !u.is_finite() || !(0.0..1.0).contains(&u) {
        return Err(Error::InvalidValue("damage unit sample"));
    }
    // R = 1.03 - 0.06*u; keep separate f32 operations.
    Ok(1.03 - 0.06 * u)
}

pub fn minimum_adjust(value: f32, samples: &mut impl Samples) -> Result<f32, Error> {
    if !value.is_finite() {
        return Err(Error::InvalidValue("damage intermediate"));
    }
    if value >= MINIMUM_THRESHOLD {
        return Ok(value);
    }
    let offset = samples.minimum_offset()?;
    if !offset.is_finite() || !(0.0..=MINIMUM_SPAN).contains(&offset) {
        return Err(Error::InvalidValue("minimum damage sample"));
    }
    // Only x<300 consumes a sample: max(x, 250+Uniform(0,50)).
    Ok(value.max(MINIMUM_BASE + offset))
}

pub fn defense_term(defense: f32) -> f32 {
    // F = DEF × the rounded binary32 coefficient for 1/3. Defense-ignoring callers pass 0.
    defense * DEF_COEFFICIENT
}

pub fn attack_after_defense(attack: f32, defense: f32) -> f32 {
    // ATK − DEF × the binary32 coefficient is rounded once.
    (-DEF_COEFFICIENT).mul_add(defense, attack)
}

#[derive(Clone, Copy, Debug)]
pub struct Normal {
    pub attack: f32,
    pub defense: f32,
    pub hp_bonus: f32,
    /// Ordered C, attach, attack, critical, type-up, type-down multipliers.
    pub multipliers: [f32; 6],
    pub tray: f32,
    /// Sum of normalized reduction rates (200 per mille = 0.2).
    pub reduction: f32,
}

pub fn normal(input: Normal, samples: &mut impl Samples) -> Result<f32, Error> {
    validate(&[
        input.attack,
        input.defense,
        input.hp_bonus,
        input.tray,
        input.reduction,
    ])?;
    validate(&input.multipliers)?;
    // B=(ATK-F)*R+H; M=C*attach*attack*critical*type_up*type_down.
    let base =
        attack_after_defense(input.attack, input.defense) * multiplier(samples)? + input.hp_bonus;
    let modifiers = input.multipliers.into_iter().fold(1.0, |m, v| m * v);
    // D=min(MinimumAdjust(B*M)*tray,99999)*max(0,1-reduction).
    let adjusted = minimum_adjust(base * modifiers, samples)?;
    finish((adjusted * input.tray).min(MAX_DAMAGE), input.reduction)
}

#[derive(Clone, Copy, Debug)]
pub struct Rate {
    pub attack: f32,
    pub defense: f32,
    pub sequence: f32,
    /// Normalized Proto correction, never divide by 1000 again.
    pub skill: f32,
    pub affinity: f32,
    /// Other resolved HIT modifiers applied before the cap.
    pub hit_modifier: f32,
    pub extra: f32,
    pub critical: f32,
    pub reduction: f32,
}

pub fn rate(input: Rate, samples: &mut impl Samples) -> Result<f32, Error> {
    rate_before_cap(input, samples)?.finish(false)
}

/// Keeps one generated RATE hit pending until HIT-dependent modifiers have been resolved.
pub struct PendingRateHit {
    uncapped: f32,
    extra: f32,
    critical: f32,
    reduction: f32,
}

pub fn rate_before_cap(input: Rate, samples: &mut impl Samples) -> Result<PendingRateHit, Error> {
    validate(&[
        input.attack,
        input.defense,
        input.sequence,
        input.skill,
        input.affinity,
        input.hit_modifier,
        input.extra,
        input.critical,
        input.reduction,
    ])?;
    // B=(ATK*sequence-F)*R; defense=0 for an explicitly resolved ignore effect.
    let base =
        attack_after_defense(input.attack * input.sequence, input.defense) * multiplier(samples)?;
    let adjusted = minimum_adjust(base, samples)?;
    // Uncapped = MinimumAdjust(B) × Skill × affinity × HIT modifier.
    Ok(PendingRateHit {
        uncapped: adjusted * input.skill * input.affinity * input.hit_modifier,
        extra: input.extra,
        critical: input.critical,
        reduction: input.reduction,
    })
}

impl PendingRateHit {
    fn finish(self, doubled: bool) -> Result<f32, Error> {
        // D = (min(uncapped, 99999) + extra) × X × critical × max(0, 1 - reduction).
        let multiplier = if doubled { 2.0 } else { 1.0 };
        let capped = self.uncapped.min(MAX_DAMAGE);
        finish(
            ((capped + self.extra) * multiplier) * self.critical,
            self.reduction,
        )
    }

    pub fn resolve_quest(
        self,
        double_damage_probability: Option<f32>,
        random: &mut Random,
    ) -> Result<f32, Error> {
        if let Some(probability) = double_damage_probability {
            crate::rate(probability)?;
        }
        let mut next_random = random.clone();
        let doubled = double_damage_probability.is_some_and(|p| next_random.probability(p));
        let damage = self.finish(doubled)?;
        *random = next_random;
        Ok(damage)
    }
}

pub fn fixed(value: f32, increase: f32, numeric_code: u32, reduction: f32) -> Result<f32, Error> {
    validate(&[value, increase, reduction])?;
    // Fixed damage bypasses randomness, MinimumAdjust and the RATE cap.
    let increase = if numeric_code == 191 { 1.0 } else { increase };
    finish(value * increase, reduction)
}

/// Resolves one generated Quest FIXED Skill hit.
/// The caller supplies the value after Formation and the resolved fixed-damage Ability multiplier.
pub fn quest_fixed_hit(
    formation_value: f32,
    ability_multiplier: f32,
    double_damage_probability: Option<f32>,
    reduction: f32,
    random: &mut Random,
) -> Result<f32, Error> {
    validate(&[formation_value, ability_multiplier, reduction])?;
    if let Some(probability) = double_damage_probability {
        crate::rate(probability)?;
    }
    let mut next_random = random.clone();
    let doubled = double_damage_probability.is_some_and(|p| next_random.probability(p));
    // D = ((Formation value × Ability multiplier) × HIT multiplier) × max(0, 1 - reduction).
    let hit_multiplier = if doubled { 2.0 } else { 1.0 };
    let result = finish(
        (formation_value * ability_multiplier) * hit_multiplier,
        reduction,
    )?;
    *random = next_random;
    Ok(result)
}

/// Numeric weapon values are deliberately not inferred from CSV attribute names.
pub fn weapon_affinity(code: u32, weapon: u8) -> Result<f32, Error> {
    if !(1..=4).contains(&weapon) {
        return Err(Error::InvalidValue("numeric weapon type"));
    }
    let (advantage, disadvantage) = match code {
        108 | 112 | 116 | 122 | 124 | 126 | 128 => (1, 2),
        109 | 113 | 117 | 120 => (2, 1),
        110 | 114 | 118 | 123 | 125 | 127 | 129 | 130 => (3, 4),
        111 | 115 | 119 | 121 => (4, 3),
        _ => return Ok(1.0),
    };
    Ok(if weapon == advantage {
        1.5
    } else if weapon == disadvantage {
        0.7
    } else {
        1.0
    })
}

pub fn ignores_defense(numeric_code: u32) -> bool {
    (233..=237).contains(&numeric_code)
}

pub fn counter(
    attack: f32,
    defense: f32,
    hp: crate::model::HitPoints,
    numeric_code: u32,
    sub_effect: f32,
    reduction: f32,
    samples: &mut impl Samples,
) -> Result<f32, Error> {
    validate(&[
        attack,
        defense,
        hp.max_hp,
        hp.current_hp,
        sub_effect,
        reduction,
    ])?;
    if hp.current_hp > hp.max_hp {
        return Err(Error::InvalidValue("counter HP"));
    }
    if numeric_code == 136 {
        // Fixed counter replaces the base value with sub_effect, without damage draws.
        return finish(sub_effect, reduction);
    }
    // Code138 substitutes lost HP for ATK and ignores DEF; code76 retains ATK/DEF.
    let (attack, defense, scale) = match numeric_code {
        138 => (hp.max_hp - hp.current_hp, 0.0, sub_effect / 1000.0),
        76 => (attack, defense, sub_effect / 1000.0),
        _ => (attack, defense, 1.0),
    };
    secondary(attack, defense, scale, reduction, samples)
}

pub fn secondary(
    attack: f32,
    defense: f32,
    counter: f32,
    reduction: f32,
    samples: &mut impl Samples,
) -> Result<f32, Error> {
    rate(
        Rate {
            attack,
            defense,
            sequence: 1.0,
            skill: counter,
            affinity: 1.0,
            hit_modifier: 1.0,
            extra: 0.0,
            critical: 1.0,
            reduction,
        },
        samples,
    )
}

/// Shared effective ATK/DEF after mode-specific base assembly.
pub fn effective_stat(base: f32, formation: f32, buff: f32, ko: f32, tactics: f32) -> f32 {
    // Stat = base × (1 + formation) × (1 + clamp(buff - debuff, -1, 3)) × (1 + KO) × (1 + tactics).
    let formed = base * (1.0 + formation);
    let modified = formed * (1.0 + buff.clamp(-1.0, 3.0));
    let after_ko = modified * (1.0 + ko);
    (after_ko * (1.0 + tactics)).max(0.0)
}

/// Fixed poison damage, independent of application probability.
pub fn poison(max_hp: f32) -> Result<f32, Error> {
    poison_with_strength(max_hp, POISON_STRENGTH as u32)
}

pub fn poison_with_strength(max_hp: f32, strength: u32) -> Result<f32, Error> {
    validate(&[max_hp])?;
    let cap = match strength {
        100 => POISON_CAP,
        200 => 10_000.0,
        _ => return Err(Error::InvalidValue("poison strength")),
    };
    // D = min(max HP × strength / 1000, cap), retaining f32 evaluation order.
    let raw = max_hp * strength as f32 / 1000.0;
    nonnegative(raw, "poison damage")?;
    Ok(raw.min(cap))
}

fn finish(value: f32, reduction: f32) -> Result<f32, Error> {
    nonnegative(value, "damage before reduction")?;
    // Final reduction is additive and follows the cap, allowing damage below 250.
    let result = value * (1.0 - reduction).max(0.0);
    nonnegative(result, "damage result")?;
    Ok(result)
}

fn validate(values: &[f32]) -> Result<(), Error> {
    for &value in values {
        nonnegative(value, "damage input")?;
    }
    Ok(())
}
