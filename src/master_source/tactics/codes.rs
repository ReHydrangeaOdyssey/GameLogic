use crate::master_source::codes::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EffectKind {
    Strength,
    Chance,
    Control,
}

impl EffectKind {
    pub fn maximum_level(self) -> u8 {
        match self {
            Self::Strength => 7,
            Self::Chance => 5,
            Self::Control => 0,
        }
    }
}

pub fn target(code: &str) -> bool {
    TARGETS.contains(&code)
}

pub fn effect_kind(code: &str) -> Option<EffectKind> {
    let bare = CONDITION_PREFIXES
        .iter()
        .find_map(|prefix| code.strip_prefix(prefix))
        .unwrap_or(code);
    let valid = bare
        .strip_prefix("BUFF_")
        .or_else(|| bare.strip_prefix("DEBUFF_"))
        .is_some_and(|parameter| BUFF_PARAMETERS.contains(&parameter))
        || SPECIAL_EFFECTS.contains(&bare);
    if !valid {
        return None;
    }
    Some(if bare.ends_with("_CHANCE") {
        EffectKind::Chance
    } else if CONTROL_EFFECTS.contains(&bare) {
        EffectKind::Control
    } else {
        EffectKind::Strength
    })
}
