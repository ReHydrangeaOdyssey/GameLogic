use super::{PANEL_COUNT, Panel, gauge};
use crate::{Error, model::CharacterBattle, pseudorandom::Random};
use std::collections::VecDeque;

pub const NORMAL_CAPACITY: usize = 5;
pub const SKILL_ONE_GAUGE: u16 = 100;
pub const SKILL_TWO_GAUGE: u16 = 200;
pub const PANEL_GAUGE: u16 = 50;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Ally,
    Enemy,
}

#[derive(Clone, Debug)]
pub struct Candidate {
    pub instance_id: u32,
    pub side: Side,
    pub slot: u8,
    pub ready: bool,
    pub actable: bool,
    pub manually_requested: bool,
    pub speed_current: u8,
    pub base_attack: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NormalReadiness {
    Waiting,
    Incapacitated,
    Ready,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NormalStart {
    Waiting,
    Discarded {
        instance_id: u32,
    },
    Started {
        instance_id: u32,
        side: Side,
        panel: Panel,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SkillReservation {
    pub instance_id: u32,
    pub skill: gauge::Skill,
}

#[derive(Clone, Debug)]
pub struct Queues {
    normal: VecDeque<(u32, Side)>,
    skill: VecDeque<SkillReservation>,
    active_skill: Option<u32>,
    panels: [Panel; PANEL_COUNT],
    enemy_registration_remaining: f32,
    accepting_actions: bool,
}

impl Queues {
    pub fn new(panels: [Panel; PANEL_COUNT]) -> Self {
        Self {
            normal: VecDeque::new(),
            skill: VecDeque::new(),
            active_skill: None,
            panels,
            enemy_registration_remaining: 1.5,
            accepting_actions: true,
        }
    }
    pub fn normal(&self) -> &VecDeque<(u32, Side)> {
        &self.normal
    }
    pub fn skills(&self) -> &VecDeque<SkillReservation> {
        &self.skill
    }
    pub fn panels(&self) -> &[Panel; PANEL_COUNT] {
        &self.panels
    }
    pub fn enemy_registration_remaining(&self) -> f32 {
        self.enemy_registration_remaining
    }
    pub fn restore_enemy_registration(&mut self, seconds: f32) -> Result<(), Error> {
        super::nonnegative(seconds, "enemy registration timer")?;
        self.enemy_registration_remaining = seconds;
        Ok(())
    }
    pub fn advance_registration(
        &mut self,
        seconds: f32,
        speed: u8,
        play: bool,
    ) -> Result<(), Error> {
        let next = advance_wait(self.enemy_registration_remaining, seconds, speed)?;
        if play {
            self.enemy_registration_remaining = next;
        }
        Ok(())
    }
    /// Candidate slice follows management order; invoke only after manual Skill registration failed.
    /// Returned actor must have its individual action clock disabled by the runtime.
    pub fn enqueue_ready(
        &mut self,
        candidates: &[Candidate],
        auto: bool,
        random: &mut Random,
    ) -> Result<Option<u32>, Error> {
        if !self.accepting_actions {
            return Ok(None);
        }
        for (index, candidate) in candidates.iter().enumerate() {
            if candidate.instance_id == 0
                || candidate.speed_current > 32
                || !candidate.base_attack.is_finite()
                || candidate.base_attack < 0.
                || !(1..=super::placement::BOARD_SIZE).contains(&candidate.slot)
                || candidates[..index].iter().any(|prior| {
                    prior.instance_id == candidate.instance_id
                        || (prior.side == candidate.side && prior.slot == candidate.slot)
                })
            {
                return Err(Error::InvalidFormation);
            }
        }
        let eligible: Vec<_> = candidates
            .iter()
            .filter(|c| {
                c.ready
                    && c.actable
                    && (c.side == Side::Enemy || auto || c.manually_requested)
                    && !self.normal.iter().any(|(id, _)| *id == c.instance_id)
            })
            .collect();
        if self.normal.len() >= 4
            && self
                .normal
                .front()
                .is_some_and(|(_, side)| *side == Side::Enemy)
        {
            self.enemy_registration_remaining = 2.5;
        }
        if self.normal.len() == NORMAL_CAPACITY {
            return Ok(None);
        }
        if let Some(selected) = eligible
            .iter()
            .find(|c| c.side == Side::Ally && c.manually_requested)
        {
            self.normal.push_back((selected.instance_id, selected.side));
            return Ok(Some(selected.instance_id));
        }
        let mut enemy: Option<&Candidate> = None;
        if self.enemy_registration_remaining == 0. {
            for candidate in eligible
                .iter()
                .copied()
                .filter(|c| c.side == Side::Enemy && c.base_attack > 0.)
            {
                if enemy.is_none_or(|current| {
                    candidate.speed_current < current.speed_current || random.next_bounded(2) == 0
                }) {
                    enemy = Some(candidate);
                }
            }
        }
        let selected = enemy.or_else(|| {
            if auto {
                eligible.iter().copied().find(|c| c.side == Side::Ally)
            } else {
                None
            }
        });
        if let Some(selected) = selected {
            if selected.side == Side::Enemy {
                self.enemy_registration_remaining = 2.5;
            }
            self.normal.push_back((selected.instance_id, selected.side));
            return Ok(Some(selected.instance_id));
        }
        Ok(None)
    }
    pub fn request_skill(
        &mut self,
        instance: u32,
        actor: &CharacterBattle,
        actable: bool,
        gauge: u16,
        eligible: impl FnMut(u32) -> Result<bool, Error>,
    ) -> Result<Option<SkillReservation>, Error> {
        if !self.accepting_actions
            || instance == 0
            || !can_use_skill(actor, actable)
            || self
                .skill
                .iter()
                .any(|request| request.instance_id == instance)
            || self.active_skill == Some(instance)
        {
            return Err(Error::InvalidValue("skill reservation"));
        }
        let Some(skill) = gauge::select(actor, gauge, eligible)? else {
            return Ok(None);
        };
        let reservation = SkillReservation {
            instance_id: instance,
            skill,
        };
        self.skill.push_back(reservation);
        Ok(Some(reservation))
    }
    pub fn next_skill(&self) -> Option<SkillReservation> {
        self.skill.front().copied()
    }
    /// Recheck the frozen Skill without choosing between the slots again.
    pub fn start_skill(
        &mut self,
        instance: u32,
        actor: &mut CharacterBattle,
        actable: bool,
        gauge: &mut u16,
        eligible: impl FnOnce(u32) -> Result<bool, Error>,
    ) -> Result<Option<SkillReservation>, Error> {
        if self.active_skill.is_some() {
            return Err(Error::InvalidValue("active skill"));
        }
        let Some(next) = self.next_skill() else {
            return Ok(None);
        };
        if next.instance_id != instance {
            return Err(Error::InvalidValue(
                "Quest Skill actor must match the queue head",
            ));
        }
        let id = match next.skill {
            gauge::Skill::Normal(id) | gauge::Skill::Uf(id) => id,
        };
        if !can_use_skill(actor, actable)
            || !gauge::matches_reservation(actor, *gauge, next.skill)?
            || !eligible(id)?
        {
            self.skill.pop_front();
            return Ok(None);
        }
        gauge::commit_reserved_skill(actor, gauge, next.skill)?;
        self.active_skill = Some(instance);
        self.skill.pop_front();
        Ok(Some(next))
    }
    pub fn finish_skill(&mut self) {
        self.active_skill = None;
    }
    pub fn pop_normal(&mut self, random: &mut Random) -> Result<Option<(u32, Panel)>, Error> {
        match self.start_normal(NormalReadiness::Ready, random)? {
            NormalStart::Started {
                instance_id, panel, ..
            } => Ok(Some((instance_id, panel))),
            _ => Ok(None),
        }
    }
    pub fn next_normal(&self) -> Option<(u32, Side)> {
        self.normal.front().copied()
    }
    pub fn start_normal(
        &mut self,
        readiness: NormalReadiness,
        random: &mut Random,
    ) -> Result<NormalStart, Error> {
        if self.active_skill.is_some() || !self.skill.is_empty() {
            return Err(Error::InvalidValue("skill queue takes priority"));
        }
        let Some((instance_id, side)) = self.next_normal() else {
            return Ok(NormalStart::Waiting);
        };
        if readiness == NormalReadiness::Waiting {
            return Ok(NormalStart::Waiting);
        }
        let panel = self.consume_panel(0, random)?;
        self.normal.pop_front();
        if readiness == NormalReadiness::Incapacitated {
            Ok(NormalStart::Discarded { instance_id })
        } else {
            Ok(NormalStart::Started {
                instance_id,
                side,
                panel,
            })
        }
    }
    pub fn remove_incapacitated(
        &mut self,
        instance: u32,
        random: &mut Random,
    ) -> Result<(), Error> {
        if let Some(index) = self.normal.iter().position(|(id, _)| *id == instance) {
            self.consume_panel(index, random)?;
            self.normal.remove(index);
        }
        self.skill.retain(|request| request.instance_id != instance);
        Ok(())
    }
    fn consume_panel(&mut self, index: usize, random: &mut Random) -> Result<Panel, Error> {
        let panel = *self
            .panels
            .get(index)
            .ok_or(Error::InvalidValue("panel index"))?;
        self.panels[index..].rotate_left(1);
        if let Some(last) = self.panels.last_mut() {
            *last = Panel::draw(random);
        }
        Ok(panel)
    }
    /// Cancel reservations during Wave-end preparation. The returned normal
    /// reservations identify the clocks that may resume if preparation is cancelled.
    pub fn cancel_unstarted(&mut self) -> VecDeque<(u32, Side)> {
        self.skill.clear();
        std::mem::take(&mut self.normal)
    }

    pub(super) fn stop_registration(&mut self) -> VecDeque<(u32, Side)> {
        self.accepting_actions = false;
        self.cancel_unstarted()
    }

    pub(super) fn resume_registration(&mut self) {
        self.accepting_actions = true;
    }

    pub fn next_wave(&mut self) {
        self.cancel_unstarted();
        self.active_skill = None;
        self.enemy_registration_remaining = 1.5;
        self.accepting_actions = true;
    }
}

fn can_use_skill(actor: &CharacterBattle, actable: bool) -> bool {
    actable
        && actor.hp.current_hp > 0.0
        && !crate::status_abnormality::contains(actor, crate::model::StatusAbnormalityID::Silence)
}

pub fn advance_wait(remaining: f32, elapsed_seconds: f32, speed: u8) -> Result<f32, Error> {
    super::nonnegative(remaining, "remaining wait")?;
    super::nonnegative(elapsed_seconds, "elapsed time")?;
    if !matches!(speed, 1 | 2 | 4) {
        return Err(Error::InvalidValue("quest speed"));
    }
    // remaining' = max(0, remaining - foreground elapsed seconds * speed).
    let elapsed = elapsed_seconds * f32::from(speed);
    if !elapsed.is_finite() {
        return Err(Error::ArithmeticOverflow);
    }
    Ok((remaining - elapsed).max(0.0))
}
