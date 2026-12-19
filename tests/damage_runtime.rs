use game_logic::{
    battle::{Battle, Combatant, Mode},
    formation::{Correction, Position},
    master_data::MasterData,
    model::*,
    pseudorandom::Random,
    status_abnormality,
};

#[test]
fn rounded_defense_coefficient_preserves_minimum_damage_draws() {
    use game_logic::{
        Error,
        battle::damage::{self, Normal, Rate, Samples},
    };

    struct BoundarySamples(Random);
    impl Samples for BoundarySamples {
        fn unit(&mut self) -> Result<f32, Error> {
            Ok(0.5)
        }

        fn minimum_offset(&mut self) -> Result<f32, Error> {
            self.0.minimum_offset()
        }
    }

    let attack = f32::from_bits(0x43d6_2aaa);
    let defense = 385.0;
    assert_eq!(damage::defense_term(defense).to_bits(), 0x4300_5556);
    assert_eq!(
        damage::attack_after_defense(1.0, 3.0).to_bits(),
        0xb300_0000
    );
    let normal = Normal {
        attack,
        defense,
        hp_bonus: 0.0,
        multipliers: [1.0; 6],
        tray: 1.0,
        reduction: 0.0,
    };
    let rate = Rate {
        attack,
        defense,
        sequence: 1.0,
        skill: 1.0,
        affinity: 1.0,
        hit_modifier: 1.0,
        extra: 0.0,
        critical: 1.0,
        reduction: 0.0,
    };
    let mut samples = BoundarySamples(Random::from_state(0));
    let check = |result: Result<f32, Error>, state| {
        assert_eq!(result.unwrap().to_bits(), 0x4395_ffff);
        assert_eq!(state, 1_876_011_003_808_476_466);
    };
    check(damage::normal(normal, &mut samples), samples.0.state());
    samples.0 = Random::from_state(0);
    check(damage::rate(rate, &mut samples), samples.0.state());
    samples.0 = Random::from_state(0);
    check(
        damage::secondary(attack, defense, 1.0, 0.0, &mut samples),
        samples.0.state(),
    );
    samples.0 = Random::from_state(0);
    let hp = HitPoints {
        max_hp: 100.0,
        current_hp: 100.0,
    };
    check(
        damage::counter(attack, defense, hp, 0, 0.0, 0.0, &mut samples),
        samples.0.state(),
    );
    samples.0 = Random::from_state(0);
    assert_eq!(
        damage::normal(
            Normal {
                defense: 0.0,
                ..normal
            },
            &mut samples
        )
        .unwrap(),
        attack
    );
    assert_eq!(samples.0.state(), 0);
}

#[test]
fn resolved_damage_advances_identical_battles_deterministically() {
    let master = MasterData::new(ProcessedMasterData {
        characters: [1001, 11_001]
            .into_iter()
            .map(|id| CharacterMasterData {
                id,
                skill_ids: vec![1],
                skill1_id: 1,
                ..Default::default()
            })
            .collect(),
        skills: vec![SkillMasterData {
            id: 1,
            effect_id: SkillEffectID::Attack,
            activation_rate: -1.0,
            correction_value: 1.0,
            max_activation_count: u32::MAX,
            target_range: SkillTargetRange::Single,
            ..Default::default()
        }],
        ..Default::default()
    })
    .unwrap();
    let combatants: Vec<_> = (0..2)
        .map(|side| Combatant {
            character: CharacterBattle {
                id: 1001,
                owner_player_id: u64::from(side),
                hp: HitPoints {
                    max_hp: 10000.0,
                    current_hp: 10000.0,
                },
                attack: 1000.0,
                skill_state: SkillBattleState {
                    skill_id: 1,
                    ..Default::default()
                },
                ..Default::default()
            },
            side,
            guild_id: 0,
            position: Position::new(1).unwrap(),
            formation: Correction::default(),
        })
        .collect();
    let first = master.character(1001).unwrap();
    let variant = master.character(11_001).unwrap();
    assert!(game_logic::follower::party_status(first, [Some(variant), None]).is_err());
    let mut duplicate = combatants[0].clone();
    duplicate.character.id = variant.id;
    duplicate.position = Position::new(2).unwrap();
    let mut invalid_party = combatants.clone();
    invalid_party.push(duplicate);
    assert!(matches!(
        Battle::new(&master, Mode::Arena, invalid_party, 42, vec![]),
        Err(game_logic::Error::DuplicateId {
            kind: "base character",
            id: 1001
        })
    ));
    let mut battle = Battle::new(&master, Mode::Arena, combatants, 42, vec![]).unwrap();
    let mut replay = battle.clone();
    let turn = battle.step().unwrap().unwrap();
    assert_eq!(replay.step().unwrap(), Some(turn));
    assert_eq!(battle.turn_count(), 1);
    assert_eq!(battle.combatants(), replay.combatants());
    // A subsequent turn also observes the random state and pending action queues.
    let next = battle.step().unwrap().unwrap();
    assert_eq!(replay.step().unwrap(), Some(next));
    assert_eq!(battle.turn_count(), 2);
    assert_eq!(battle.combatants(), replay.combatants());
    assert!(
        battle
            .combatants()
            .iter()
            .any(|c| c.character.hp.current_hp < 10000.0)
    );
}

#[test]
fn poison_reapplication_restarts_the_cycle_and_replaces_strength() {
    let mut character = CharacterBattle {
        hp: HitPoints {
            max_hp: 2000.0,
            current_hp: 600.5,
        },
        ..Default::default()
    };
    let mut random = Random::from_state(42);
    let healthy = character.clone();
    assert_eq!(
        status_abnormality::end_turn(&mut character, &mut random),
        Ok(false)
    );
    assert_eq!(character, healthy);
    assert_eq!(random.state(), 42);
    status_abnormality::apply(&mut character, StatusAbnormalityID::Poison);
    for _ in 0..2 {
        assert_eq!(
            status_abnormality::end_turn(&mut character, &mut random),
            Ok(false)
        );
    }
    assert_eq!(character.status_abnormalities[0].poison_cycle_turns, 2);
    status_abnormality::apply_with_poison(&mut character, StatusAbnormalityID::Poison, true);
    assert_eq!(character.status_abnormalities[0].elapsed_turns, 1);
    assert_eq!(
        character.status_abnormalities[0].poison_strength_permille,
        200
    );
    for _ in 0..3 {
        assert_eq!(
            status_abnormality::end_turn(&mut character, &mut random),
            Ok(false)
        );
    }
    assert_eq!(character.hp.current_hp, 200.5);
    assert_eq!(character.status_abnormalities[0].poison_cycle_turns, 0);
    status_abnormality::apply(&mut character, StatusAbnormalityID::Poison);
    assert_eq!(
        character.status_abnormalities[0].poison_strength_permille,
        100
    );
    assert_eq!(random.state(), 42);
}

#[test]
fn skill_recovery_and_revival_apply_their_own_rounding_rules() {
    use game_logic::battle::healing::{heal, revive};
    let mut living = HitPoints {
        max_hp: 10.0,
        current_hp: 0.5,
    };
    heal(&mut living, 9.0).unwrap();
    assert_eq!(living.current_hp, 10.0);
    assert!(!revive(&mut living, 0.25).unwrap());
    let mut down = HitPoints {
        max_hp: 0.5,
        current_hp: 0.0,
    };
    assert!(heal(&mut down, 0.5).is_err());
    assert!(!revive(&mut down, 0.0).unwrap());
    assert!(revive(&mut down, f32::MIN_POSITIVE).unwrap());
    assert_eq!(down.current_hp, 0.5);
    let mut another = HitPoints {
        max_hp: 101.0,
        current_hp: 0.0,
    };
    assert!(revive(&mut another, 0.25).unwrap());
    assert_eq!(another.current_hp, 25.0);
}

#[test]
fn arena_and_guild_fixed_skills_use_the_explicit_ability_flag() {
    let base = MasterData::new(ProcessedMasterData {
        characters: vec![CharacterMasterData {
            id: 1001,
            skill_ids: vec![1],
            skill1_id: 1,
            ability_ids: vec![2],
            ..Default::default()
        }],
        skills: vec![SkillMasterData {
            id: 1,
            effect_id: SkillEffectID::Attack,
            activation_rate: 1.0,
            correction_value: 2000.0,
            max_activation_count: u32::MAX,
            target_range: SkillTargetRange::Single,
            target_side: SkillTargetSide::Enemy,
            damage_value_type: SkillDamageValueType::Fixed,
            ..Default::default()
        }],
        abilities: vec![AbilityMasterData {
            id: 2,
            allowed_attributes: vec![CharacterAttribute::Slash],
            activation_rate: 1.0,
            max_activation_count: u32::MAX,
            effect_id: AbilityEffectID::FixedDamageIncrease,
            activation_condition: AbilityActivationConditionData {
                condition_id: AbilityConditionID::SkillAttack,
                ..Default::default()
            },
            effect_data: Some(AbilityMasterDataEffectData::Correction(
                AbilityCorrectionData {
                    correction_value: 2.0,
                },
            )),
            ..Default::default()
        }],
        ..Default::default()
    })
    .unwrap();
    let party = |equipped: bool| {
        (0..2)
            .map(|side| Combatant {
                character: game_logic::follower::prepare_character(
                    &base,
                    &game_logic::follower::Loadout {
                        character_id: 1001,
                        followers: [None; 2],
                        main_skill_id: 1,
                        ability_ids: if equipped { vec![2] } else { vec![] },
                    },
                    u64::from(side),
                )
                .map(|mut actor| {
                    actor.hp = HitPoints {
                        max_hp: 10000.0,
                        current_hp: 10000.0,
                    };
                    actor
                })
                .unwrap(),
                side,
                guild_id: 0,
                position: Position::new(1).unwrap(),
                formation: Correction::default(),
            })
            .collect::<Vec<_>>()
    };
    let disabled = base
        .clone()
        .with_fixed_damage_abilities([(1, false)])
        .unwrap();
    let enabled = base
        .clone()
        .with_fixed_damage_abilities([(1, true)])
        .unwrap();
    for mode in [Mode::Arena, Mode::GuildBattle] {
        assert!(Battle::new(&base, mode, party(true), 42, vec![]).is_err());
        let mut disabled_ability = Battle::new(&disabled, mode, party(true), 42, vec![]).unwrap();
        let mut no_ability = Battle::new(&disabled, mode, party(false), 42, vec![]).unwrap();
        let mut enabled_ability = Battle::new(&enabled, mode, party(true), 42, vec![]).unwrap();
        let turn = disabled_ability.step().unwrap().unwrap();
        assert_eq!(no_ability.step().unwrap(), Some(turn.clone()));
        assert_eq!(no_ability.random_state(), disabled_ability.random_state());
        assert!(turn.events.iter().any(|event| matches!(
            event,
            game_logic::battle::Event::Damage { amount: 2000.0, .. }
        )));
        let boosted = enabled_ability.step().unwrap().unwrap();
        assert!(boosted.events.iter().any(|event| matches!(
            event,
            game_logic::battle::Event::Damage { amount: 4000.0, .. }
        )));
    }
}

#[test]
fn online_knockout_counter_uses_only_the_direct_normal_knockout_boundary() {
    use game_logic::battle::Event;

    for (skill_rate, expected_counter) in [(0.0, true), (1.0, false)] {
        let master = MasterData::new(ProcessedMasterData {
            characters: vec![CharacterMasterData {
                id: 1001,
                skill_ids: vec![1],
                skill1_id: 1,
                ability_ids: vec![2],
                ..Default::default()
            }],
            skills: vec![SkillMasterData {
                id: 1,
                effect_id: SkillEffectID::Attack,
                activation_rate: skill_rate,
                correction_value: 1.0,
                target_range: SkillTargetRange::Single,
                max_activation_count: u32::MAX,
                ..Default::default()
            }],
            abilities: vec![AbilityMasterData {
                id: 2,
                allowed_attributes: vec![CharacterAttribute::Slash],
                activation_rate: 0.625,
                max_activation_count: u32::MAX,
                effect_id: AbilityEffectID::Counter,
                target: AbilityTarget::SelfTarget,
                activation_condition: AbilityActivationConditionData {
                    condition_id: AbilityConditionID::Incapacitated,
                    ..Default::default()
                },
                effect_data: Some(AbilityMasterDataEffectData::NoParameter(Default::default())),
                ..Default::default()
            }],
            ..Default::default()
        })
        .unwrap();
        let party = |equipped| {
            (0..2)
                .map(|side| Combatant {
                    character: CharacterBattle {
                        id: 1001,
                        owner_player_id: u64::from(side),
                        hp: HitPoints {
                            max_hp: 10.0,
                            current_hp: 10.0,
                        },
                        attack: 1000.0,
                        skill_state: SkillBattleState {
                            skill_id: 1,
                            ..Default::default()
                        },
                        ability_states: if side == 1 && equipped {
                            vec![AbilityBattleState {
                                ability_id: 2,
                                ..Default::default()
                            }]
                        } else {
                            vec![]
                        },
                        ..Default::default()
                    },
                    side,
                    guild_id: 0,
                    position: Position::new(1).unwrap(),
                    formation: Correction::default(),
                })
                .collect()
        };
        for mode in [Mode::Arena, Mode::GuildBattle] {
            let mut observed_counter = false;
            for seed in 0..20 {
                let mut equipped = Battle::new(&master, mode, party(true), seed, vec![]).unwrap();
                let mut baseline = Battle::new(&master, mode, party(false), seed, vec![]).unwrap();
                let turn = equipped.step().unwrap().unwrap();
                let reference = baseline.step().unwrap().unwrap();
                if turn.events.contains(&Event::Ability {
                    actor: 1,
                    ability_id: 2,
                }) {
                    observed_counter = true;
                    assert_eq!(equipped.combatants()[0].character.hp.current_hp, 0.0);
                    assert_eq!(equipped.combatants()[1].character.hp.current_hp, 0.0);
                    assert!(turn.events.iter().any(|event| matches!(
                        event,
                        Event::Damage {
                            actor: 1,
                            target: 0,
                            ..
                        }
                    )));
                } else if !expected_counter {
                    assert_eq!(turn, reference);
                    assert_eq!(equipped.random_state(), baseline.random_state());
                }
            }
            assert_eq!(observed_counter, expected_counter);
        }
    }
}
