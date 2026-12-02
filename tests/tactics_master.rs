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

#[test]
fn order_variants_share_series_without_changing_wire_ids() {
    use TacticsBattleSpecialType as T;
    use tactics::Series;
    for (base, order) in [
        (T::Assault, T::AssaultOrder),
        (T::Ace, T::AceOrder),
        (T::Shadow, T::ShadowOrder),
    ] {
        assert_eq!(tactics::special_series(order), base);
        assert_ne!(base as u32, order as u32);
        assert_eq!(
            tactics::integrate(
                [(Series::Special(base), 0.25), (Series::Special(order), 0.5)],
                false
            ),
            0.75
        );
    }
}

#[test]
fn tp_cost_and_finite_count_boundaries_are_enforced() {
    let mut master = master();
    master.tp_cost = 100;
    assert!(tactics::validate(&master).is_ok());
    master.tp_cost = 101;
    assert!(tactics::validate(&master).is_err());
    let mut effects = vec![TacticsActiveEffectState {
        end_type: TacticsEndType::Count,
        remaining_count: u32::MAX,
        count_consume_trigger: TacticsCountConsumeTrigger::CastleBreak,
        ..Default::default()
    }];
    tactics::consume(&mut effects, TacticsCountConsumeTrigger::Sortie);
    assert_eq!(effects[0].remaining_count, u32::MAX);
    tactics::consume(&mut effects, TacticsCountConsumeTrigger::CastleBreak);
    assert_eq!(effects[0].remaining_count, u32::MAX - 1);
    effects[0].remaining_count = 1;
    tactics::consume(&mut effects, TacticsCountConsumeTrigger::CastleBreak);
    assert!(effects.is_empty());
}
