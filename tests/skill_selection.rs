use game_logic::{master_data::MasterData, model::*, pseudorandom::Random, skill::selection};

fn master() -> MasterData {
    MasterData::new(ProcessedMasterData {
        skills: [1, 2]
            .into_iter()
            .map(|id| SkillMasterData {
                id,
                effect_id: SkillEffectID::Buff,
                effect_data: Some(SkillMasterDataEffectData::StatCorrection(
                    SkillStatCorrectionData {
                        stat_target: SkillStatTarget::Attack,
                    },
                )),
                correction_value: 1.0,
                max_activation_count: 1,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    })
    .unwrap()
}
fn character() -> CharacterBattle {
    CharacterBattle {
        skill_state: SkillBattleState {
            skill_id: 1,
            activation_count: 0,
        },
        uf_skill_state: Some(SkillBattleState {
            skill_id: 2,
            activation_count: 0,
        }),
        ..Default::default()
    }
}

#[test]
fn uf_only_slot_respects_its_activation_limit_without_drawing() {
    let master = master();
    let mut only_uf = character();
    only_uf.skill_state.skill_id = 0;
    let mut random = Random::new(10);
    let original = random.clone();
    assert_eq!(
        selection::select(&master, &only_uf, &mut random).unwrap(),
        Some(true)
    );
    assert_eq!(random, original);
    only_uf.uf_skill_state.as_mut().unwrap().activation_count = 1;
    assert_eq!(
        selection::select(&master, &only_uf, &mut random).unwrap(),
        None
    );
    assert_eq!(random, original);
}

#[test]
fn silence_and_independent_activation_limits_filter_before_selection() {
    let master = master();
    let mut character = character();
    character.uf_skill_state.as_mut().unwrap().activation_count = 1;
    let mut random = Random::new(11);
    let original = random.clone();
    assert_eq!(
        selection::select(&master, &character, &mut random).unwrap(),
        Some(false)
    );
    character.status_abnormalities.push(StatusAbnormalityState {
        status_id: StatusAbnormalityID::Silence,
        ..Default::default()
    });
    assert_eq!(
        selection::select(&master, &character, &mut random).unwrap(),
        None
    );
    assert_eq!(random, original);
}

#[test]
fn unlimited_skill_remains_eligible_after_counter_saturation() {
    let master = MasterData::new(ProcessedMasterData {
        skills: vec![SkillMasterData {
            id: 1,
            effect_id: SkillEffectID::Attack,
            correction_value: 1.0,
            target_range: SkillTargetRange::Single,
            max_activation_count: u32::MAX,
            ..Default::default()
        }],
        ..Default::default()
    })
    .unwrap();
    let character = CharacterBattle {
        skill_state: SkillBattleState {
            skill_id: 1,
            activation_count: u32::MAX,
        },
        ..Default::default()
    };
    let mut random = Random::new(3);
    let before = random.clone();
    assert_eq!(
        selection::select(&master, &character, &mut random).unwrap(),
        Some(false)
    );
    assert_eq!(random, before);
}

#[test]
fn no_skills_falls_back_to_normal_attacks_and_accepts_only_an_empty_main_selection() {
    use game_logic::{
        battle::{Battle, Combatant, Event, Mode},
        follower::{Loadout, prepare_character, validate_main_skill},
        formation::{Correction, Position},
    };
    let body = CharacterMasterData {
        id: 1001,
        hp: 1000,
        attack: 100,
        ..Default::default()
    };
    let master = MasterData::new(ProcessedMasterData {
        characters: vec![body.clone()],
        ..Default::default()
    })
    .unwrap();
    let mut loadout = Loadout {
        character_id: 1001,
        followers: [None; 2],
        main_skill_id: 0,
        ability_ids: vec![],
    };
    let actor = prepare_character(&master, &loadout, 1).unwrap();
    assert_eq!(actor.skill_state.skill_id, 0);
    assert_eq!(actor.skill_state.activation_count, 0);
    assert!(actor.uf_skill_state.is_none());
    let mut random = Random::new(42);
    let before = random.clone();
    assert_eq!(
        selection::select(&master, &actor, &mut random).unwrap(),
        None
    );
    assert_eq!(random, before);
    loadout.main_skill_id = 1;
    assert!(prepare_character(&master, &loadout, 1).is_err());
    let follower = CharacterMasterData {
        id: 1002,
        skill_ids: vec![1],
        skill1_id: 1,
        ..Default::default()
    };
    assert!(validate_main_skill(&body, [Some(&follower), None], 0).is_err());
    assert!(validate_main_skill(&body, [Some(&follower), None], 1).is_ok());

    let party = (0..2)
        .map(|side| Combatant {
            character: actor.clone(),
            side,
            guild_id: 0,
            position: Position::new(1).unwrap(),
            formation: Correction::default(),
        })
        .collect::<Vec<_>>();
    for mode in [Mode::Arena, Mode::GuildBattle] {
        let mut battle = Battle::new(&master, mode, party.clone(), 42, vec![]).unwrap();
        let turn = battle.step().unwrap().unwrap();
        assert!(
            turn.events
                .iter()
                .any(|event| matches!(event, Event::Damage { .. }))
        );
        assert!(
            !turn
                .events
                .iter()
                .any(|event| matches!(event, Event::Skill { .. }))
        );
    }
}
