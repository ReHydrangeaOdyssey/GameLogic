//! Quest rules independent of browser storage, rendering and wall clocks.
pub mod drops;
pub mod gauge;
pub mod healing;
pub mod next_attack;
pub mod normal_attack;
pub mod order;
pub mod placement;
pub mod queue;
pub mod skill_targets;
pub mod status;
pub mod targets;
pub mod turn;
pub mod wave_end;
pub mod wave_entry;

pub const ALLY_PLAYER_ID: u32 = 0;
pub const ENEMY_PLAYER_ID: u32 = u32::MAX;
pub const INITIAL_SEED: u64 = 20_150_422;
pub const PANEL_COUNT: usize = 5;
pub const MAX_DROP_AMOUNT: u64 = 9_007_199_254_740_991;
pub const COMBO_LIMIT: u8 = 20;
const COMBO_MULTIPLIERS: [f32; 20] = [
    1.0, 1.1, 1.2, 1.3, 1.4, 1.5, 1.6, 1.7, 1.8, 1.9, 2.1, 2.2, 2.3, 2.4, 2.5, 2.6, 2.7, 2.8, 2.9,
    3.0,
];

use crate::pseudorandom::Random;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    None,
    SkillGaugeUp,
    DamageOneAndHalf,
    DamageDouble,
}

impl Panel {
    pub fn tray_type(self) -> u8 {
        match self {
            Self::None => 0,
            Self::SkillGaugeUp => 1,
            Self::DamageOneAndHalf => 5,
            Self::DamageDouble => 6,
        }
    }
    pub fn draw(random: &mut Random) -> Self {
        const EFFECT_COUNT: u32 = 4;
        match random.next_bounded(EFFECT_COUNT) {
            0 => Self::None,
            1 => Self::SkillGaugeUp,
            2 => Self::DamageOneAndHalf,
            _ => Self::DamageDouble,
        }
    }
}

pub fn initial_seed(epoch_microseconds: u64) -> u64 {
    // Quest seed = 20150422 XOR UNIX epoch microseconds; no clock is read here.
    INITIAL_SEED ^ epoch_microseconds
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Combo(u8);

impl Combo {
    pub fn value(self) -> u8 {
        self.0
    }
    pub fn multiplier(self) -> f32 {
        // After HIT increment: C=1+0.1*(n-1) for n<=10, otherwise 1+0.1*n.
        // The literal f32 table avoids arithmetic rounding before MinimumAdjust.
        COMBO_MULTIPLIERS[usize::from(self.0.saturating_sub(1))]
    }
    pub fn normal_ally_hit(&mut self) -> f32 {
        // Confirmed ally normal HIT: combo' = min(20, combo + 1), before damage.
        self.0 = self.0.saturating_add(1).min(COMBO_LIMIT);
        self.multiplier()
    }
    pub fn enemy_action_started(&mut self) {
        self.0 = 0;
    }
    pub fn next_wave(&mut self) {
        self.0 = 0;
    }
}

fn nonnegative(value: f32, name: &'static str) -> Result<(), crate::Error> {
    if value.is_finite() && value >= 0.0 {
        Ok(())
    } else {
        Err(crate::Error::InvalidValue(name))
    }
}

fn rate(value: f32) -> Result<(), crate::Error> {
    if value.is_finite() && (0.0..=1.0).contains(&value) {
        Ok(())
    } else {
        Err(crate::Error::InvalidValue("probability"))
    }
}
