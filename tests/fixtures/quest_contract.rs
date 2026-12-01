use game_logic::{
    pseudorandom::Random,
    quest::{
        Combo, PANEL_COUNT, Panel,
        queue::{Candidate, Queues, Side, advance_wait},
    },
};

pub fn queue_contract() {
    let candidate = |instance_id, side, slot| Candidate {
        instance_id,
        side,
        slot,
        ready: true,
        actable: true,
        manually_requested: true,
    };
    let mut queues = Queues::new([Panel::DamageDouble; PANEL_COUNT]);
    let candidates = [
        candidate(3, Side::Ally, 9),
        candidate(2, Side::Enemy, 1),
        candidate(1, Side::Ally, 1),
    ];
    queues.enqueue_ready(&candidates, true).unwrap();
    assert_eq!(
        queues.normal().iter().copied().collect::<Vec<_>>(),
        vec![(1, Side::Ally), (2, Side::Enemy), (3, Side::Ally)]
    );
    let before = queues.normal().clone();
    assert!(
        queues
            .enqueue_ready(&[candidate(4, Side::Ally, 0)], true)
            .is_err()
    );
    assert_eq!(*queues.normal(), before);
    queues.request_skill(1, true, true, false, 100).unwrap();
    let mut random = Random::from_state(42);
    assert!(queues.pop_normal(&mut random).is_err());
    assert_eq!(random.state(), 42);
    queues.next_wave();
    assert!(queues.normal().is_empty());
    assert!(queues.skills().is_empty());
    assert_eq!(queues.panels(), &[Panel::DamageDouble; PANEL_COUNT]);
    assert_eq!(
        advance_wait(2.0, 0.25, 4).unwrap().to_bits(),
        1.0_f32.to_bits()
    );
}

pub fn random_and_combo_contract() {
    let mut random = Random::from_state(42);
    // PCG's independently specified transition from state 42, modulo 2^64.
    assert_eq!(random.next_u32(), 0);
    assert_eq!(random.state(), 10_481_999_410_520_546_993);
    let mut combo = Combo::default();
    for expected in [
        1.0_f32, 1.1, 1.2, 1.3, 1.4, 1.5, 1.6, 1.7, 1.8, 1.9, 2.1, 2.2, 2.3, 2.4, 2.5, 2.6, 2.7,
        2.8, 2.9, 3.0, 3.0,
    ] {
        assert_eq!(combo.normal_ally_hit().to_bits(), expected.to_bits());
    }
    assert_eq!(combo.value(), 20);
    combo.next_wave();
    assert_eq!(combo.value(), 0);
    combo.normal_ally_hit();
    combo.enemy_action_started();
    assert_eq!(combo.multiplier().to_bits(), 1.0_f32.to_bits());
}

pub fn packed_reference_contract() {
    use game_logic::tactics::packed::Reference;
    let reference = Reference {
        tactics_id: 1000,
        effect_index: 2,
        stage: 5,
        side: 1,
        consumed: true,
    };
    assert_eq!(reference.encode().unwrap(), 0x550203e8);
    assert_eq!(Reference::decode(0x550203e8).unwrap(), reference);
    for invalid in [0, 0x80000001, 0x06000001, 0x21000001] {
        assert!(Reference::decode(invalid).is_err());
    }
}
