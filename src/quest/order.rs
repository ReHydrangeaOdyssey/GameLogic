//! Quest scheduling inputs are resolved combat values, never wall-clock or renderer state.
use crate::{Error, pseudorandom::Random};

const INITIAL: [f32; 15] = [
    0., 1., 2., 4., 4., 8., 12., 16., 20., 24., 28., 32., 36., 40., 44.,
];
const ENEMIES: [f32; 9] = [1., 2., 5., 6., 10., 12., 16., 20., 24.];
const POPULATION: [f32; 15] = [
    0., 3., 3., 3., 3., 4., 4., 6., 8., 10., 14., 16., 18., 20., 22.,
];

#[derive(Clone, Debug, PartialEq)]
pub struct Timing {
    pub remaining: f32,
    pub maximum: f32,
    pub speed_base: u8,
    pub speed_current: u8,
    pub score: f32,
    pub enabled: bool,
}
impl Timing {
    pub fn new(speed_base: u8, speed_current: u8) -> Result<Self, Error> {
        if speed_base > 32 || speed_current > 32 {
            return Err(Error::InvalidValue("Quest speed"));
        }
        Ok(Self {
            remaining: 0.,
            maximum: 0.,
            speed_base,
            speed_current,
            score: 0.,
            enabled: true,
        })
    }
    pub fn set(&mut self, seconds: f32) -> Result<(), Error> {
        super::nonnegative(seconds, "Quest wait")?;
        self.remaining = seconds;
        self.maximum = seconds;
        Ok(())
    }
    pub fn advance(
        &mut self,
        seconds: f32,
        multiplier: u8,
        play: bool,
        coma: bool,
        enemy: bool,
        base_attack: f32,
    ) -> Result<(), Error> {
        let next = super::queue::advance_wait(self.remaining, seconds, multiplier)?;
        super::nonnegative(base_attack, "base attack")?;
        if play && self.enabled && !coma && (!enemy || base_attack > 0.) {
            self.remaining = next;
            if !enemy && next == 0. {
                self.maximum = 0.;
            }
        }
        Ok(())
    }
}

pub struct InitialActor<'a> {
    pub timing: &'a mut Timing,
    pub attack: f32,
    pub defense: f32,
    pub base_attack: f32,
}

pub fn initialize(
    actors: &mut [InitialActor<'_>],
    enemies_only: bool,
    random: &mut Random,
) -> Result<(), Error> {
    let table: &[f32] = if enemies_only { &ENEMIES } else { &INITIAL };
    if actors.len() > if enemies_only { 9 } else { 14 } {
        return Err(Error::InvalidValue("Quest population"));
    }
    for actor in actors.iter() {
        for value in [actor.attack, actor.defense, actor.base_attack] {
            super::nonnegative(value, "Quest stat")?;
        }
        if actor.timing.speed_current > 32 || !(actor.attack + actor.defense).is_finite() {
            return Err(Error::InvalidValue("Quest order input"));
        }
    }
    for actor in actors.iter_mut() {
        // score=f32(((1024-speed)<<16) | (min(trunc((ATK+DEF)/4),16383)<<2) | rand(4)).
        let speed = 1024 - u32::from(actor.timing.speed_current);
        let stats = ((actor.attack + actor.defense) / 4.).trunc().min(16383.) as u32;
        actor.timing.score = ((speed << 16) | (stats << 2) | random.next_bounded(4)) as f32;
    }
    let mut indices: Vec<_> = (0..actors.len()).collect();
    indices.sort_by(|a, b| actors[*b].timing.score.total_cmp(&actors[*a].timing.score));
    for (rank, index) in indices.into_iter().enumerate() {
        let actor = &mut actors[index];
        actor.timing.set(if actor.base_attack == 0. {
            0.
        } else {
            table[rank]
        })?;
    }
    Ok(())
}

pub struct WaveActor<'a> {
    pub formation_slot: u8,
    pub hp: f32,
    pub input: InitialActor<'a>,
}

/// Call after opening effects. Later waves pass only the newly initialized enemies.
pub fn initialize_wave<'a>(
    allies: &mut [WaveActor<'a>],
    enemies: &mut [WaveActor<'a>],
    enemies_only: bool,
    random: &mut Random,
) -> Result<(), Error> {
    if enemies_only && !allies.is_empty() {
        return Err(Error::InvalidValue(
            "carried allies cannot be initialized again",
        ));
    }
    for actor in allies.iter().chain(enemies.iter()) {
        super::nonnegative(actor.hp, "Quest current HP")?;
    }
    let mut eligible: Vec<_> = allies
        .iter_mut()
        .map(|actor| (false, actor))
        .chain(enemies.iter_mut().map(|actor| (true, actor)))
        .filter(|(_, actor)| actor.hp > 0.0)
        .collect();
    eligible.sort_by_key(|(enemy, actor)| (*enemy, actor.formation_slot));
    let mut inputs: Vec<_> = eligible
        .into_iter()
        .map(|(_, actor)| InitialActor {
            timing: actor.input.timing,
            attack: actor.input.attack,
            defense: actor.input.defense,
            base_attack: actor.input.base_attack,
        })
        .collect();
    initialize(&mut inputs, enemies_only, random)?;
    for actor in allies
        .iter_mut()
        .chain(enemies.iter_mut())
        .filter(|actor| actor.hp == 0.0)
    {
        actor.input.timing.score = 0.0;
        actor.input.timing.set(0.0)?;
    }
    Ok(())
}

pub fn rewait(
    speed: u8,
    living: usize,
    base_attack: f32,
    random: &mut Random,
) -> Result<f32, Error> {
    super::nonnegative(base_attack, "base attack")?;
    if speed > 32 {
        return Err(Error::InvalidValue("Quest speed"));
    }
    // q=s/3 for s>=1, otherwise max(0,1-(1-s)/11)/3; T=K*sqrt(sqrt(q))*(1.05-0.1*u).
    let speed = f32::from(speed);
    let q = if speed >= 1. {
        speed / 3.
    } else {
        (1. - (1. - speed) / 11.).max(0.) / 3.
    };
    let base = POPULATION[living.min(14)] * q.sqrt().sqrt();
    // Exactly one PRNG word supplies the upper 24 bits, including zero-attack actors.
    let unit = (random.next_u32() >> 8) as f32 / 16777216.;
    let seconds = base * (1.05 - 0.10 * unit);
    Ok(if base_attack == 0. { 0. } else { seconds })
}
