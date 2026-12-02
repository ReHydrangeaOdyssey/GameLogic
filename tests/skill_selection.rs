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
fn dual_candidates_draw_once_and_single_candidate_preserves_random_state() {
    let master = master();
    for seed in 0..20 {
        let mut actual = Random::new(seed);
        let mut expected = actual.clone();
        let chosen = expected.next_bounded(3) == 2;
        assert_eq!(
            selection::select(&master, &character(), &mut actual).unwrap(),
            Some(chosen)
        );
        assert_eq!(actual, expected);
    }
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
