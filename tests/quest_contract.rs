#[path = "fixtures/quest_contract.rs"]
mod fixture;

#[test]
fn skill_selection_random_contract() {
    fixture::skill_selection_contract();
}

#[test]
fn supplied_damage_equations() {
    fixture::damage_contract();
}

#[test]
fn quest_queue_boundaries() {
    fixture::queue_contract();
}

#[test]
fn fixed_state_random_and_combo() {
    fixture::random_and_combo_contract();
}

#[test]
fn packed_reference_boundaries() {
    fixture::packed_reference_contract();
}
