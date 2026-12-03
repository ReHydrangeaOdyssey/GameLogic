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
        characters: vec![CharacterMasterData {
            id: 1,
            skill_ids: vec![1],
            skill1_id: 1,
            ..Default::default()
        }],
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
    let combatants = (0..2)
        .map(|side| Combatant {
            character: CharacterBattle {
                id: 1,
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
