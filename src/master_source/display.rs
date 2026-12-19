//! Display dictionaries retain authored metadata independently from battle values.
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy)]
pub enum DisplayKind {
    Character,
    Skill,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CharacterDisplay {
    pub animationeffect: i32,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SkillDisplay {
    pub voice: u32,
    pub skillcost: u32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CharacterDictionary {
    schema_version: u32,
    characters: BTreeMap<String, CharacterDisplay>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SkillDictionary {
    schema_version: u32,
    skills: BTreeMap<String, SkillDisplay>,
}

pub enum DisplayMaster {
    Character(BTreeMap<u32, CharacterDisplay>),
    Skill(BTreeMap<u32, SkillDisplay>),
}

impl DisplayMaster {
    pub fn presentation_values(self) -> BTreeMap<u32, Option<i32>> {
        match self {
            Self::Character(records) => records
                .into_iter()
                .map(|(id, record)| (id, Some(record.animationeffect)))
                .collect(),
            Self::Skill(records) => records
                .into_iter()
                .map(|(id, record)| (id, i32::try_from(record.voice).ok()))
                .collect(),
        }
    }
}

pub fn read<'de, D: Deserializer<'de>>(
    kind: DisplayKind,
    input: D,
    contains_id: impl Fn(&u32) -> bool,
) -> Result<DisplayMaster, String> {
    match kind {
        DisplayKind::Character => {
            let dictionary = CharacterDictionary::deserialize(input)
                .map_err(|_| "invalid_display_dictionary")?;
            if dictionary.schema_version != 1 {
                return Err("invalid_display_dictionary".into());
            }
            resolve(dictionary.characters, false, contains_id).map(DisplayMaster::Character)
        }
        DisplayKind::Skill => {
            let dictionary =
                SkillDictionary::deserialize(input).map_err(|_| "invalid_display_dictionary")?;
            if dictionary.schema_version != 1 {
                return Err("invalid_display_dictionary".into());
            }
            if dictionary.skills.values().any(|record| {
                i32::try_from(record.voice).is_err() || i32::try_from(record.skillcost).is_err()
            }) {
                return Err("invalid_display_record".into());
            }
            resolve(dictionary.skills, true, contains_id).map(DisplayMaster::Skill)
        }
    }
}

fn resolve<T>(
    records: BTreeMap<String, T>,
    skill: bool,
    contains_id: impl Fn(&u32) -> bool,
) -> Result<BTreeMap<u32, T>, String> {
    let mut result = BTreeMap::new();
    for (id, record) in records {
        let id = super::canonical_u32(&id)?;
        if (skill && id == 0) || !contains_id(&id) {
            return Err("invalid_display_reference".into());
        }
        result.insert(id, record);
    }
    Ok(result)
}
