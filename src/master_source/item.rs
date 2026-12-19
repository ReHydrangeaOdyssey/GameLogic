use serde::{Deserialize, Serialize};
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct OfflineItem {
    pub name: String,
    pub icon_file_name: String,
}

use std::collections::BTreeMap;

pub const HEADER: [&str; 3] = ["ID", "Name", "IconFileName"];

pub fn known_name(id: u32) -> Option<&'static str> {
    match id {
        1 => Some("聖王石"),
        2 => Some("ゴールド"),
        3 => Some("騎士ポイント"),
        4 => Some("騎士メダル"),
        _ => None,
    }
}

pub fn parse(text: &str) -> Result<BTreeMap<String, OfflineItem>, String> {
    let mut result = BTreeMap::new();
    for [id, name, icon_file_name] in crate::master_source::csv::records(text, HEADER)? {
        let value = super::canonical_u32(&id)?;
        if value == 0 {
            return Err("invalid_offline_item: zero ID".into());
        }
        let expected = known_name(value);
        if expected.is_some_and(|expected| name != expected) {
            return Err("invalid_offline_item: known item name mismatch".into());
        }
        if !icon_file_name.is_empty()
            && (icon_file_name.contains('/')
                || icon_file_name.chars().any(char::is_control)
                || icon_file_name.contains(['\\', '?', '#', ':', '%'])
                || matches!(icon_file_name.as_str(), "." | "..")
                || !icon_file_name
                    .rsplit_once('.')
                    .is_some_and(|(stem, ext)| !stem.trim().is_empty() && !ext.trim().is_empty()))
        {
            return Err("invalid_offline_item: invalid icon filename".into());
        }
        if result
            .insert(
                id,
                OfflineItem {
                    name,
                    icon_file_name,
                },
            )
            .is_some()
        {
            return Err("invalid_offline_item: duplicate ID".into());
        }
    }
    if result.is_empty() {
        return Err("invalid_offline_item: empty CSV".into());
    }
    Ok(result)
}
