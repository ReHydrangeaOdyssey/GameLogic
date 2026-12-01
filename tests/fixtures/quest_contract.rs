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

pub fn damage_contract() {
    use game_logic::{
        Error,
        damage::{self, Normal, Rate, Samples},
        model::HitPoints,
    };
    struct Supplied {
        units: usize,
        minimums: usize,
        offset: f32,
    }
    impl Samples for Supplied {
        fn unit(&mut self) -> Result<f32, Error> {
            self.units += 1;
            Ok(0.5)
        }
        fn minimum_offset(&mut self) -> Result<f32, Error> {
            self.minimums += 1;
            Ok(self.offset)
        }
    }
    let mut samples = Supplied {
        units: 0,
        minimums: 0,
        offset: 25.0,
    };
    // Published synthetic example: (18000-6000/3)*1.4*2*1.5*0.8=53760.
    let normal = Normal {
        attack: 18000.0,
        defense: 6000.0,
        hp_bonus: 0.0,
        multipliers: [1.4, 1.0, 1.0, 2.0, 1.0, 1.0],
        tray: 1.5,
        reduction: 0.2,
    };
    assert_eq!(
        damage::normal(normal, &mut samples).unwrap().to_bits(),
        53760.0_f32.to_bits()
    );
    assert_eq!((samples.units, samples.minimums), (1, 0));
    assert_eq!(damage::minimum_adjust(300.0, &mut samples).unwrap(), 300.0);
    assert_eq!(samples.minimums, 0);
    assert_eq!(damage::minimum_adjust(299.0, &mut samples).unwrap(), 299.0);
    assert_eq!(damage::minimum_adjust(-100.0, &mut samples).unwrap(), 275.0);
    assert_eq!(samples.minimums, 2);
    // Combo precedes MinimumAdjust, tray follows it; final reduction can fall below 250.
    let low = Normal {
        attack: 100.0,
        defense: 0.0,
        multipliers: [2.0, 1.0, 1.0, 1.0, 1.0, 1.0],
        tray: 2.0,
        reduction: 0.8,
        ..normal
    };
    assert!((damage::normal(low, &mut samples).unwrap() - 110.0).abs() < 0.0001);
    let rate = Rate {
        attack: 12000.0,
        defense: 6000.0,
        sequence: 1.0,
        skill: 2.5,
        affinity: 1.5,
        hit_modifier: 1.0,
        extra: 0.0,
        critical: 1.0,
        reduction: 0.2,
    };
    assert_eq!(
        damage::rate(rate, &mut samples).unwrap().to_bits(),
        30000.0_f32.to_bits()
    );
    let capped = Rate {
        attack: 100000.0,
        defense: 0.0,
        extra: 100.0,
        critical: 2.0,
        reduction: 0.5,
        ..rate
    };
    assert_eq!(damage::rate(capped, &mut samples).unwrap(), 100099.0);
    let before = (samples.units, samples.minimums);
    assert_eq!(damage::fixed(99999.0, 2.0, 190, 0.0).unwrap(), 199998.0);
    assert_eq!(
        damage::fixed(1500.0, 2.0, 191, 0.9).unwrap(),
        1500.0 * (1.0 - 0.9)
    );
    assert_eq!(damage::fixed(1500.0, 2.0, 190, 1.0).unwrap(), 0.0);
    let mut hp = HitPoints {
        current_hp: 100.5,
        max_hp: 200.0,
    };
    hp.damage(0.75);
    assert_eq!(hp.current_hp, 99.75);
    assert_eq!(
        damage::counter(1000.0, 9999.0, hp.clone(), 136, 123.5, 0.0, &mut samples).unwrap(),
        123.5
    );
    assert_eq!((samples.units, samples.minimums), before);
    assert_eq!(damage::poison(2000.0, 50.0, 125.0).unwrap(), 125.0);
    assert_eq!(damage::weapon_affinity(108, 1).unwrap(), 1.5);
    assert_eq!(damage::weapon_affinity(108, 2).unwrap(), 0.7);
    assert_eq!(damage::weapon_affinity(108, 3).unwrap(), 1.0);
    assert!(damage::ignores_defense(233));
    assert!(!damage::ignores_defense(238));
    let mut production = Random::from_state(42);
    assert_eq!(
        damage::normal(normal, &mut production),
        Err(Error::UnresolvedDamageRandom)
    );
    assert_eq!(production.state(), 42);
}
