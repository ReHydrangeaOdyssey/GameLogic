use game_logic::{model::*, tactics};

fn master() -> TacticsMasterData {
    TacticsMasterData {
        id: 1,
        duration_seconds: 60,
        effects: vec![TacticsEffectData {
            effect_id: TacticsEffectID::AttackCorrection,
            target: TacticsTarget::SelfParty,
            effect_data: Some(TacticsEffectDataEffectData::CorrectionValue(0.25)),
        }],
        stage_effects: vec![TacticsStageEffectData {
            effect_id: TacticsEffectID::AttackCorrection,
            target: TacticsTarget::SelfParty,
            effect_index: 0,
            increase_data: Some(TacticsStageEffectDataIncreaseData::IncreaseValue(0.125)),
        }],
        ..Default::default()
    }
}

#[test]
fn stage_scaling_preserves_base_and_clamps_owned_count() {
    let master = master();
    let original = master.clone();
    // base + (stage - 1) * increment; these binary fractions are exactly representable.
    for (owned, expected) in [(1, 0.25_f32), (3, 0.5), (5, 0.75), (99, 0.75)] {
        let effects = tactics::stage_effects(&master, owned).unwrap();
        let Some(TacticsEffectDataEffectData::CorrectionValue(value)) = effects[0].effect_data
        else {
            panic!("correction data expected");
        };
        assert_eq!(value.to_bits(), expected.to_bits());
    }
    assert_eq!(master, original);
    assert!(tactics::stage_effects(&master, 0).is_err());
}

#[test]
fn duplicate_stage_indices_are_rejected_without_mutating_input() {
    let mut master = master();
    master.stage_effects.push(master.stage_effects[0].clone());
    let original = master.clone();
    assert!(tactics::validate(&master).is_err());
    assert!(tactics::stage_effects(&master, 5).is_err());
    assert_eq!(master, original);
}
