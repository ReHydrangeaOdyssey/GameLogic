use game_logic::{
    model::TacticsBattleSpecialType as T,
    tactics::{special_effect_codes, special_series},
};

#[test]
fn all_wire_types_have_ordered_codes_without_merging_distinct_series() {
    for id in 0..50 {
        let kind = T::try_from(id).unwrap();
        assert!(!special_effect_codes(kind).is_empty());
        assert_eq!(
            special_effect_codes(kind),
            special_effect_codes(special_series(kind))
        );
    }
    assert_eq!(
        special_effect_codes(T::Elysion),
        &["BLOCK_SURPRISE", "BUFF_ATK", "EVADE_CHANCE"]
    );
    assert_eq!(
        special_effect_codes(T::ExDrive),
        special_effect_codes(T::Slasher)
    );
    assert_ne!(special_series(T::ExDrive), special_series(T::Slasher));
    assert_eq!(
        special_effect_codes(T::Juggernaut),
        special_effect_codes(T::RectNote)
    );
    assert_ne!(special_series(T::Juggernaut), special_series(T::RectNote));
}
