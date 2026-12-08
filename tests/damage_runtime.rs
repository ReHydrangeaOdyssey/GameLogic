use game_logic::{
    battle::{Battle, Combatant, Mode},
    formation::{Correction, Position},
    master_data::MasterData,
    model::*,
    pseudorandom::Random,
    status_abnormality,
};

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
fn poison_ticks_on_third_turn_and_reapplication_preserves_cycle() {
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
    status_abnormality::apply(&mut character, StatusAbnormalityID::Poison);
    assert_eq!(character.status_abnormalities[0].poison_cycle_turns, 2);
    assert_eq!(
        status_abnormality::end_turn(&mut character, &mut random),
        Ok(false)
    );
    assert_eq!(character.hp.current_hp, 400.5);
    assert_eq!(character.status_abnormalities[0].poison_cycle_turns, 0);
    assert_eq!(random.state(), 42);
}

#[test]
fn skill_recovery_and_revival_keep_fractional_hp_in_the_shared_rules() {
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
}
