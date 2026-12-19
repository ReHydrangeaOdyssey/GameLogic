//! Formal master source inputs and deterministic conversion without external I/O.
pub mod ability;
pub mod character;
pub mod codes;
pub mod csv;
pub mod display;
pub mod formation;
pub mod item;
pub mod loadout;
pub mod skill;
pub mod skill_code;
pub mod tactics;

fn present_option<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::Deserialize<'de>,
{
    serde::Deserialize::deserialize(deserializer)
}

fn canonical_u32(text: &str) -> Result<u32, String> {
    let value: u32 = csv::integer(text)?;
    if text != value.to_string() {
        return Err("non-canonical ID".into());
    }
    Ok(value)
}
