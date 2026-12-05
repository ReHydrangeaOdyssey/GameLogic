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

#[test]
fn restored_drop_ledger_skips_previously_evaluated_instances() {
    use game_logic::{
        pseudorandom::Random,
        quest::{
            drops::{Award, Drops},
            placement::{Drop, Enemy, PlannedEnemy},
        },
    };

    let count = 4_294_967_296;
    let award = Award {
        wave_index: 1,
        enemy_position: 3,
        item_id: 2,
        count,
    };
    let mut ledger =
        Drops::from_checkpoint(vec![award.clone()], [(1, 3), (1, 4)].into(), false, false).unwrap();
    let mut random = Random::from_state(u64::MAX);
    let mut enemy = PlannedEnemy {
        instance_id: 8,
        enemy: Enemy {
            id: 9,
            drop: [(
                2,
                Drop {
                    probability: 1.0,
                    count,
                },
            )]
            .into(),
        },
        slot: 3,
        occupied_slots: vec![3],
        source_candidate_index: None,
    };
    ledger.first_zero_hp(1, 2, &enemy, &mut random).unwrap();
    enemy.slot = 4;
    ledger.first_zero_hp(1, 2, &enemy, &mut random).unwrap();
    assert_eq!(random.state(), u64::MAX);
    assert_eq!(ledger.results(), std::slice::from_ref(&award));

    enemy.slot = 5;
    ledger.first_zero_hp(1, 2, &enemy, &mut random).unwrap();
    assert_ne!(random.state(), u64::MAX);
    assert_eq!(ledger.results()[1].enemy_position, 5);
    assert_eq!(ledger.results()[1].count, count);
    assert!(Drops::from_checkpoint(vec![award], [(1, 4)].into(), false, false).is_err());
}

#[test]
fn wave_plan_retains_original_candidate_indices_without_additional_draws() {
    use game_logic::{
        pseudorandom::Random,
        quest::{
            PANEL_COUNT, Panel,
            placement::{Enemy, FixedEnemy, Placement, prepare},
        },
    };

    let enemy = Enemy {
        id: 9,
        drop: Default::default(),
    };
    let waves = [
        Placement::Fixed(vec![FixedEnemy {
            enemy: enemy.clone(),
            slot: 5,
            multi: vec![7, 1],
        }]),
        Placement::Auto {
            min_count: 3,
            max_count: 3,
            candidates: vec![enemy; 5],
        },
    ];
    let seed = 346;
    let mut expected = Random::new(seed);
    expected.next_bounded(1);
    let indices: Vec<_> = (0..3).map(|_| Some(expected.next_bounded(5))).collect();
    for remaining in [9, 8, 7] {
        expected.next_bounded(remaining);
    }
    for _ in 0..PANEL_COUNT {
        Panel::draw(&mut expected);
    }
    let plan = prepare(&waves, seed, 11).unwrap();
    assert_eq!(plan.waves[0][0].source_candidate_index, None);
    assert_eq!(plan.waves[0][0].occupied_slots, [1, 5, 7]);
    assert_eq!(
        plan.waves[1]
            .iter()
            .map(|enemy| enemy.source_candidate_index)
            .collect::<Vec<_>>(),
        indices
    );
    assert_eq!(plan.random.state(), expected.state());
}
