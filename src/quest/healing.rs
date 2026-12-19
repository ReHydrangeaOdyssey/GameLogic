pub use crate::battle::healing::heal;
use crate::battle::healing::validate;
use crate::{Error, model::HitPoints, pseudorandom::Random};
pub fn most_damaged(
    candidates: &[(u8, HitPoints)],
    random: &mut Random,
) -> Result<Option<usize>, Error> {
    for (index, (slot, hp)) in candidates.iter().enumerate() {
        validate(hp)?;
        if !(1..=9).contains(slot) || candidates[..index].iter().any(|(other, _)| other == slot) {
            return Err(Error::InvalidFormation);
        }
    }
    let mut indices: Vec<_> = (0..candidates.len()).collect();
    indices.sort_by_key(|i| candidates[*i].0);
    let mut selected = None;
    let mut largest = 0.;
    for index in indices {
        let hp = &candidates[index].1;
        // Missing HP is an absolute f32 difference, not a ratio. Ties replace sequentially at 50%.
        let missing = hp.max_hp - hp.current_hp;
        if hp.current_hp > 0.
            && missing > 0.
            && (missing > largest || (missing == largest && random.next_bounded(2) == 0))
        {
            selected = Some(index);
            largest = missing;
        }
    }
    Ok(selected)
}
