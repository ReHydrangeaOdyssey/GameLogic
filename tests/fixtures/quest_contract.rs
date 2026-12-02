use game_logic::{
    pseudorandom::Random,
    quest::{
        Combo, PANEL_COUNT, Panel,
        queue::{Candidate, Queues, Side, advance_wait},
    },
};

pub fn skill_selection_contract() {
    use game_logic::{master_data::MasterData, model::*, skill::selection};
    let master = MasterData::new(ProcessedMasterData {
        skills: [1, 2]
            .into_iter()
            .map(|id| SkillMasterData {
                id,
                effect_id: SkillEffectID::Attack,
                correction_value: 1.0,
                target_range: SkillTargetRange::Single,
                max_activation_count: u32::MAX,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    })
    .unwrap();
    let mut character = CharacterBattle {
        skill_state: SkillBattleState {
            skill_id: 1,
            activation_count: 0,
        },
        uf_skill_state: Some(SkillBattleState {
            skill_id: 2,
            activation_count: 0,
        }),
        ..Default::default()
    };
    // Fixed PCG vectors: state 42 rejects a zero word before selecting the main Skill.
    for (state, uf, after) in [
        (42, false, 4_159_066_171_780_167_020),
        (4_159_066_171_780_167_020, true, 7_615_522_811_268_512_075),
    ] {
        let mut actual = Random::from_state(state);
        assert_eq!(
            selection::select(&master, &character, &mut actual).unwrap(),
            Some(uf)
        );
        assert_eq!(actual.state(), after);
    }
    character.skill_state.skill_id = 0;
    let mut random = Random::new(42);
    let original = random.state();
    assert_eq!(
        selection::select(&master, &character, &mut random).unwrap(),
        Some(true)
    );
    assert_eq!(random.state(), original);
}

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
    poison_contract();
    assert_eq!(damage::weapon_affinity(108, 1).unwrap(), 1.5);
    assert_eq!(damage::weapon_affinity(108, 2).unwrap(), 0.7);
    assert_eq!(damage::weapon_affinity(108, 3).unwrap(), 1.0);
    assert!(damage::ignores_defense(233));
    assert!(!damage::ignores_defense(238));
    damage_random_contract();
}

fn damage_random_contract() {
    use game_logic::damage::{self, Normal};
    // Independent PCG vectors include the rejected zero word at initial state 42.
    let mut random = Random::from_state(42);
    for (attack, bits, state) in [
        (1000.0, 0x447dc2af, 4_159_066_171_780_167_020),
        (100.0, 0x43858000, 11_628_791_489_956_661_374),
        (1000.0, 0x447d82f1, 12_546_512_532_490_043_765),
        (100.0, 0x43810000, 401_415_969_518_064_047),
    ] {
        let input = Normal {
            attack,
            defense: 0.0,
            hp_bonus: 0.0,
            multipliers: [1.0; 6],
            tray: 1.0,
            reduction: 0.0,
        };
        assert_eq!(damage::normal(input, &mut random).unwrap().to_bits(), bits);
        assert_eq!(random.state(), state);
    }
    // Fixed seeds select the discrete 0, 5000 and 9999 endpoints of n/10000.
    for (seed, u, state) in [
        (3287, 0.0_f32, 13_720_005_451_587_025_864),
        (12789, 0.5_f32, 14_603_640_297_586_788_886),
        (25008, 0.9999_f32, 10_773_958_424_583_428_681),
    ] {
        let mut random = Random::new(seed);
        let expected = 1.03_f32 - 0.06_f32 * u;
        assert_eq!(
            damage::multiplier(&mut random).unwrap().to_bits(),
            expected.to_bits()
        );
        assert_eq!(random.state(), state);
    }
    for (seed, expected, state) in [
        (11, 250.0_f32, 1_662_399_013_181_127_196),
        (91, 300.0_f32, 13_038_406_599_302_271_724),
    ] {
        let mut random = Random::new(seed);
        let before = random.state();
        assert_eq!(damage::minimum_adjust(300.0, &mut random).unwrap(), 300.0);
        assert_eq!(random.state(), before);
        assert_eq!(
            damage::minimum_adjust(199.0, &mut random).unwrap(),
            expected
        );
        assert_eq!(random.state(), state);
    }
    let mut random = Random::new(91);
    assert_eq!(damage::minimum_adjust(299.999, &mut random).unwrap(), 300.0);
    assert_eq!(random.state(), 13_038_406_599_302_271_724);
}

fn poison_contract() {
    use game_logic::{damage, model::HitPoints};
    for (max_hp, strength, expected) in [
        (20_000.0, 50.0, 2_000.0_f32),
        (20_000.0, 250.0, 5_000.0),
        (20_000.0, 300.0, 6_000.0),
        (100_000.0, 50.0, 5_000.0),
        (100_000.0, 100.0, 5_000.0),
        (100_000.0, 299.0, 5_000.0),
        (100_000.0, 299.999, 5_000.0),
        (100_000.0, 300.0, 10_000.0),
        (100_000.0, f32::from_bits(300.0_f32.to_bits() + 1), 10_000.0),
        (100_000.0, 1000.0, 10_000.0),
        (19_996.0, 250.0, 4_999.0),
        (20_004.0, 250.0, 5_000.0),
        (9_999.0, 1000.0, 9_999.0),
        (10_000.0, 1000.0, 10_000.0),
        (10_001.0, 1000.0, 10_000.0),
    ] {
        assert_eq!(
            damage::poison(max_hp, strength).unwrap().to_bits(),
            expected.to_bits()
        );
    }
    let mut hp = HitPoints {
        max_hp: 2000.0,
        current_hp: 600.5,
    };
    hp.damage(damage::poison(hp.max_hp, 100.25).unwrap());
    assert_eq!(hp.current_hp, 400.0);
    hp.damage(damage::poison(hp.max_hp, 1000.0).unwrap());
    assert_eq!(hp.current_hp, 0.0);
    for invalid in [f32::NAN, f32::INFINITY, -1.0] {
        assert!(damage::poison(2000.0, invalid).is_err());
    }
}
