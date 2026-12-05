use crate::{
    Error,
    formation::{self, Position},
    model::CharacterAttribute,
};
use std::collections::{BTreeMap, BTreeSet};

pub struct Occupant<'a> {
    pub instance_id: u32,
    pub occupied_slots: &'a [u8],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HitTarget {
    pub slot: Position,
    pub instance_id: u32,
    pub first_for_instance: bool,
}

/// Occupancy frozen at the attack's target selection boundary.
pub struct TargetBoard {
    occupants: BTreeMap<Position, u32>,
}

impl TargetBoard {
    pub fn new(occupants: &[Occupant<'_>]) -> Result<Self, Error> {
        let mut board = BTreeMap::new();
        let mut instances = BTreeSet::new();
        for occupant in occupants {
            if occupant.instance_id == 0
                || !instances.insert(occupant.instance_id)
                || occupant.occupied_slots.is_empty()
            {
                return Err(Error::InvalidFormation);
            }
            for &slot in occupant.occupied_slots {
                if board
                    .insert(Position::new(slot)?, occupant.instance_id)
                    .is_some()
                {
                    return Err(Error::InvalidFormation);
                }
            }
        }
        Ok(Self { occupants: board })
    }

    pub fn normal_targets(
        &self,
        attribute: CharacterAttribute,
        attacker: Position,
        origin: Option<Position>,
        single: bool,
    ) -> Result<Vec<HitTarget>, Error> {
        let positions: Vec<_> = self.occupants.keys().copied().collect();
        let indices = formation::normal_targets(attribute, attacker, &positions, origin, single);
        self.resolve_hits(indices.into_iter().map(|index| positions[index]))
    }

    /// Translate selected HIT cells in their original order. Repeated cells
    /// or cells occupied by the same individual remain distinct HITs.
    pub fn resolve_hits(
        &self,
        slots: impl IntoIterator<Item = Position>,
    ) -> Result<Vec<HitTarget>, Error> {
        let mut seen = BTreeSet::new();
        slots
            .into_iter()
            .map(|slot| {
                let &instance_id = self.occupants.get(&slot).ok_or(Error::InvalidFormation)?;
                Ok(HitTarget {
                    slot,
                    instance_id,
                    first_for_instance: seen.insert(instance_id),
                })
            })
            .collect()
    }
}
