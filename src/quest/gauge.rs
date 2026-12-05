use super::{
    Combo, Panel,
    queue::{PANEL_GAUGE, SKILL_ONE_GAUGE, SKILL_TWO_GAUGE, Side},
};
use crate::{Error, model::CharacterBattle};

pub const DAMAGE_RECEIVED_FLAG: u32 = 1 << 5;

pub fn normal_hit(side: Side, combo_before: u8) -> u16 {
    match (side, combo_before) {
        (Side::Enemy, _) | (_, 0..=3) => 10,
        (_, 4..=5) => 12,
        (_, 6..=9) => 16,
        _ => 20,
    }
}
pub fn damage_received(side: Side, flags: u32, damage: f32) -> u16 {
    if side == Side::Ally && flags & DAMAGE_RECEIVED_FLAG != 0 && damage > 0. {
        20
    } else {
        0
    }
}
pub fn add(gauge: u16, amount: u16, limit: u16) -> u16 {
    // The confirmed initial-version coefficient is 1: G'=min(limit,G+amount).
    gauge.saturating_add(amount).min(limit)
}
pub fn consume(gauge: u16, uf: bool) -> u16 {
    // Only successful Skill activation consumes gauge: Skill1=max(0,G-100), UF=0.
    if uf { 0 } else { gauge.saturating_sub(100) }
}

pub fn limit(actor: &CharacterBattle) -> u16 {
    // Gauge capacity = 100 × the number of possessed Skill slots.
    let (normal, uf) = slots(actor);
    SKILL_ONE_GAUGE * (u16::from(normal != 0) + u16::from(uf != 0))
}

fn slots(actor: &CharacterBattle) -> (u32, u32) {
    (
        actor.skill_state.skill_id,
        actor
            .uf_skill_state
            .as_ref()
            .map_or(0, |skill| skill.skill_id),
    )
}

fn validate_slots(actor: &CharacterBattle, gauge: u16) -> Result<(u32, u32), Error> {
    let (normal, uf) = slots(actor);
    if (normal != 0 && normal == uf) || gauge > limit(actor) {
        return Err(Error::InvalidValue("Quest Skill slots or gauge"));
    }
    Ok((normal, uf))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnemySkill {
    Normal(u32),
    Uf(u32),
}

/// Call only for a valid enemy action popped from the normal queue.
pub fn begin_enemy_action(
    actor: &CharacterBattle,
    panel: Panel,
    gauge: &mut u16,
    combo: &mut Combo,
    mut eligible: impl FnMut(u32) -> Result<bool, Error>,
) -> Result<Option<EnemySkill>, Error> {
    let (normal, uf) = validate_slots(actor, *gauge)?;
    if panel != Panel::SkillGaugeUp {
        combo.enemy_action_started();
        return Ok(None);
    }
    let after_panel = add(*gauge, PANEL_GAUGE, limit(actor));
    let uf_threshold = if normal != 0 {
        SKILL_TWO_GAUGE
    } else {
        SKILL_ONE_GAUGE
    };
    let skill = if uf != 0 && after_panel >= uf_threshold && eligible(uf)? {
        Some(EnemySkill::Uf(uf))
    } else if normal != 0 && after_panel >= SKILL_ONE_GAUGE && eligible(normal)? {
        Some(EnemySkill::Normal(normal))
    } else {
        None
    };
    *gauge = after_panel;
    combo.enemy_action_started();
    Ok(skill)
}

/// Apply costs only after the selected Skill has started successfully.
pub fn commit_enemy_skill(
    actor: &mut CharacterBattle,
    gauge: &mut u16,
    skill: EnemySkill,
) -> Result<(), Error> {
    let (normal, uf) = validate_slots(actor, *gauge)?;
    let (state, is_uf) = match skill {
        EnemySkill::Normal(id) if id != 0 && id == normal && *gauge >= SKILL_ONE_GAUGE => {
            (&mut actor.skill_state, false)
        }
        EnemySkill::Uf(id) if id != 0 && id == uf && *gauge >= limit(actor) => (
            actor
                .uf_skill_state
                .as_mut()
                .ok_or(Error::InvalidValue("Quest UF slot"))?,
            true,
        ),
        _ => return Err(Error::InvalidValue("Quest Skill activation")),
    };
    state.activation_count = state
        .activation_count
        .checked_add(1)
        .ok_or(Error::ArithmeticOverflow)?;
    *gauge = consume(*gauge, is_uf);
    Ok(())
}
