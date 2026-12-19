use super::{csv, loadout::CharacterLoadout};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

const MAX_ATTRIBUTE: u8 = 3;
const MAX_SPEED: u8 = 32;
const MAX_BP: u8 = 99;
pub const HEADER: [&str; 14] = [
    "ID",
    "Attribute",
    "BP",
    "HP",
    "Attack",
    "Defence",
    "Speed",
    "Skill",
    "UF",
    "Tactics1",
    "Tactics2",
    "Characteristic",
    "KnightSkill",
    "SupportSkill",
];

#[derive(Clone, Serialize)]
pub struct CharacterSource {
    pub id: u32,
    pub attribute: u8,
    pub bp: u8,
    pub hp: u32,
    pub attack: u16,
    pub defense: u16,
    pub speed: u8,
    pub loadout: CharacterLoadout,
}

impl CharacterSource {
    pub fn validate_references(
        &self,
        skills: &BTreeSet<u32>,
        tactics: &BTreeSet<u32>,
    ) -> Result<(), String> {
        self.loadout
            .validate(skills, tactics)
            .map_err(|error| format!("CharacterID={}: {error}", self.id))
    }

    pub fn battle_stats(&self) -> Result<crate::model::PartyCharacterStatus, crate::Error> {
        use crate::model::{PartyCharacterStatus, SpeedRank};

        // Initial maximum HP is the source HP converted once to battle f32.
        Ok(PartyCharacterStatus {
            id: self.id,
            max_hp: self.hp as f32,
            attack: f32::from(self.attack),
            defense: f32::from(self.defense),
            speed: SpeedRank::try_from(u32::from(self.speed))?,
        })
    }
}

pub fn base_character_id(character_id: u32) -> u32 {
    // The last four decimal digits identify the base character: base = ID % 10000.
    character_id % 10_000
}

pub fn character_flag(character_id: u32) -> u32 {
    // The digit immediately before the base ID is the flag: (ID / 10000) % 10.
    (character_id / 10_000) % 10
}

pub fn character_id_error(id: u32) -> Option<&'static str> {
    match () {
        _ if id / 100_000 > u32::from(MAX_BP) => {
            Some("CharacterID exceeds the supported digit range")
        }
        _ if character_flag(id) > 2 => Some("unsupported CharacterID flag"),
        _ if base_character_id(id) < 1_000 => Some("CharacterID base ID must have four digits"),
        _ => None,
    }
}

pub fn variant_error(id: u32, bp: u8) -> Option<&'static str> {
    // The leading variant BP is ID / 100000 and must match the actual BP when nonzero.
    let variant_bp = id / 100_000;
    character_id_error(id).or_else(|| {
        (variant_bp != 0 && variant_bp != u32::from(bp))
            .then_some("CharacterID variant BP does not match BP")
    })
}

pub fn parse(text: &str) -> Result<BTreeMap<u32, CharacterSource>, String> {
    let mut records = BTreeMap::new();
    for (index, row) in csv::records(text, HEADER)?.into_iter().enumerate() {
        let [
            id,
            attribute,
            bp,
            hp,
            attack,
            defense,
            speed,
            skill,
            uf,
            tactics1,
            tactics2,
            characteristic,
            knight_skill,
            support_skill,
        ] = row;
        let record = CharacterSource {
            id: csv::integer(&id)?,
            attribute: csv::integer(&attribute)?,
            bp: csv::integer(&bp)?,
            hp: csv::integer(&hp)?,
            attack: csv::integer(&attack)?,
            defense: csv::integer(&defense)?,
            speed: csv::integer(&speed)?,
            loadout: CharacterLoadout {
                skill: csv::integer(&skill)?,
                uf: csv::integer(&uf)?,
                tactics1: csv::integer(&tactics1)?,
                tactics2: csv::integer(&tactics2)?,
                characteristic: csv::integer(&characteristic)?,
                knight_skill: csv::integer(&knight_skill)?,
                support_skill: csv::integer(&support_skill)?,
            },
        };
        if let Some(reason) = variant_error(record.id, record.bp) {
            return Err(format!(
                "invalid_csv: line {} CharacterID={} BP={}: {reason}",
                index + 2,
                record.id,
                record.bp
            ));
        }
        if record.loadout.has_duplicate_skills() {
            return Err(format!(
                "invalid_csv: CharacterID={} duplicate SkillID",
                record.id
            ));
        }
        if record.id == u32::MAX
            || record.attribute > MAX_ATTRIBUTE
            || record.speed > MAX_SPEED
            || record.bp > MAX_BP
            || record.hp == 0
            || record.loadout.skill_ids().contains(&u32::MAX)
        {
            return Err(format!(
                "invalid_csv: CharacterID={} invalid value",
                record.id
            ));
        }
        if records.insert(record.id, record).is_some() {
            return Err("invalid_csv: duplicate CharacterID".into());
        }
    }
    if records.is_empty() {
        return Err("invalid_csv: empty Character master".into());
    }
    Ok(records)
}
