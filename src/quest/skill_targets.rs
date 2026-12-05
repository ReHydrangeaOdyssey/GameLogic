use crate::{
    model::{CharacterBattle, HitPoints, SkillBattleState, StatusAbnormalityID},
    status_abnormality,
};

pub enum EffectCandidates<'a> {
    Attack(&'a [HitPoints]),
    Heal(&'a [HitPoints]),
    Revive {
        eligible_targets: &'a [HitPoints],
        rate: f32,
    },
    ApplyStatus {
        targets: &'a [CharacterBattle],
        status: StatusAbnormalityID,
    },
    ChangeStats {
        any_target_changes: bool,
    },
    NextNormalAttack {
        source_available: bool,
    },
    RemoveEffect {
        any_effect_to_remove: bool,
    },
    DamageX2,
}

impl EffectCandidates<'_> {
    fn has_target(&self) -> bool {
        match self {
            Self::Attack(targets) => targets.iter().any(|hp| hp.current_hp > 0.0),
            Self::Heal(targets) => targets
                .iter()
                .any(|hp| hp.current_hp > 0.0 && hp.current_hp < hp.max_hp),
            Self::Revive {
                eligible_targets,
                rate,
            } => {
                rate.is_finite()
                    && *rate > 0.0
                    && eligible_targets
                        .iter()
                        .any(|hp| hp.current_hp == 0.0 && hp.max_hp > 0.0 && hp.max_hp.is_finite())
            }
            Self::ApplyStatus { targets, status } => targets.iter().any(|target| {
                target.hp.current_hp > 0.0
                    && (*status == StatusAbnormalityID::Coma
                        || !status_abnormality::contains(target, *status))
            }),
            Self::ChangeStats { any_target_changes } => *any_target_changes,
            Self::NextNormalAttack { source_available } => *source_available,
            Self::RemoveEffect {
                any_effect_to_remove,
            } => *any_effect_to_remove,
            Self::DamageX2 => false,
        }
    }
}

pub(super) fn can_use_skill(actor: &CharacterBattle, actable: bool) -> bool {
    actable
        && actor.hp.current_hp > 0.0
        && !status_abnormality::contains(actor, StatusAbnormalityID::Silence)
}

/// Candidate slices already obey the resolved range and target filters. This
/// predicate uses one view of the roster and does not select or modify targets.
pub fn can_activate(
    actor: &CharacterBattle,
    actable: bool,
    skill_id: u32,
    max_activation_count: u32,
    effects: &[EffectCandidates<'_>],
) -> bool {
    let slot_matches = |slot: &SkillBattleState| {
        slot.skill_id == skill_id && slot.activation_count < max_activation_count
    };
    skill_id != 0
        && can_use_skill(actor, actable)
        && (slot_matches(&actor.skill_state)
            || actor.uf_skill_state.as_ref().is_some_and(slot_matches))
        && effects.iter().any(EffectCandidates::has_target)
}
