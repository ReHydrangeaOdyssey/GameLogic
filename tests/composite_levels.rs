use game_logic::{
    composite_skill::{CompositeSkill, SkillEffectComponent},
    model::*,
};

fn attack(level: Option<u32>) -> CompositeSkill {
    CompositeSkill {
        main_effect: SkillEffectComponent {
            code: "ENEMY_ONE_ATTACK".into(),
            level,
            random_hit_range: None,
            effect: SkillMasterData {
                id: 1,
                effect_id: SkillEffectID::Attack,
                correction_value: 1.25,
                target_range: SkillTargetRange::Single,
                max_activation_count: u32::MAX,
                ..Default::default()
            },
        },
        sub_effects: vec![],
        probability_level: Some(0),
    }
}

#[test]
fn required_effect_levels_are_one_based() {
    for level in [None, Some(0), Some(9)] {
        assert!(attack(level).validate().is_err());
    }
    for level in [1, 7] {
        assert!(attack(Some(level)).validate().is_ok());
    }
}

#[test]
fn status_probability_requires_a_valid_authored_level() {
    let mut skill = attack(Some(0));
    skill.main_effect.code = "ENEMY_STATUS_BLIND".into();
    skill.main_effect.effect.effect_id = SkillEffectID::StatusAbnormality;
    skill.main_effect.effect.effect_data = Some(SkillMasterDataEffectData::StatusAbnormality(
        SkillStatusAbnormalityData {
            application_rate: 0.2,
            ..Default::default()
        },
    ));
    for level in [None, Some(0), Some(6)] {
        skill.probability_level = level;
        assert!(skill.validate().is_err());
    }
    for level in [1, 5] {
        skill.probability_level = Some(level);
        assert!(skill.validate().is_ok());
    }
}

#[test]
fn damage_x2_is_a_single_probability_only_modifier_of_the_main_attack() {
    let mut skill = attack(Some(1));
    let mut modifier = skill.main_effect.clone();
    modifier.code = "DAMAGE_X2".into();
    modifier.level = Some(0);
    skill.sub_effects.push(modifier.clone());
    assert!(skill.validate().is_err());
    skill.probability_level = Some(5);
    assert!(skill.validate().is_ok());
    skill.sub_effects.push(modifier);
    assert!(skill.validate().is_err());
}
