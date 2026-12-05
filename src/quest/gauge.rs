use super::queue::Side;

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
