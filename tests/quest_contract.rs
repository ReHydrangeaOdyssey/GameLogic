#[path = "fixtures/quest_contract.rs"]
mod fixture;

#[test]
fn skill_selection_random_contract() {
    fixture::skill_selection_contract();
}

#[test]
fn supplied_damage_equations() {
    fixture::damage_contract();
}

#[test]
fn quest_skill_hit_uses_confirmed_flags_for_defender_gauge() {
    use game_logic::{
        master_data::MasterData,
        model::{CharacterBattle, HitPoints, ProcessedMasterData, SkillBattleState},
        pseudorandom::Random,
        quest::{
            drops::Drops,
            gauge::DAMAGE_RECEIVED_FLAG,
            normal_attack::{Defender, apply_skill_hit},
        },
    };
    let mut target = CharacterBattle {
        hp: HitPoints {
            max_hp: 10.0,
            current_hp: 10.0,
        },
        skill_state: SkillBattleState {
            skill_id: 1,
            activation_count: 0,
        },
        ..Default::default()
    };
    let mut gauge = 0;
    let mut random = Random::from_state(42);
    let mut drops = Drops::default();
    let master = MasterData::new(ProcessedMasterData::default()).unwrap();
    for (flags, gained) in [(0, 0), (DAMAGE_RECEIVED_FLAG, 20)] {
        let hit = apply_skill_hit(
            Defender {
                character: &mut target,
                gauge: &mut gauge,
                enemy: None,
            },
            0.5,
            flags,
            &master,
            &mut drops,
            &mut random,
        )
        .unwrap();
        assert_eq!(hit.hp_loss, 0.5);
        assert_eq!(hit.defender_gauge_gain, gained);
    }
    assert_eq!(target.hp.current_hp, 9.0);
    assert_eq!(gauge, 20);
    assert_eq!(random.state(), 42);
}

#[test]
fn quest_rate_hit_doubles_the_capped_damage_and_extra_before_reduction() {
    use game_logic::{
        damage::{Rate, rate_before_cap},
        pseudorandom::Random,
    };
    let input = Rate {
        attack: 180_000.0,
        defense: 0.0,
        sequence: 1.0,
        skill: 1.0,
        affinity: 1.0,
        hit_modifier: 1.0,
        extra: 123.0,
        critical: 1.0,
        reduction: 0.5,
    };
    let mut random = Random::from_state(42);
    let mut saw_double = false;
    for _ in 0..16 {
        let pending = rate_before_cap(input, &mut random).unwrap();
        let mut expected = random.clone();
        let doubled = expected.probability(0.5);
        let damage = pending.resolve_quest(Some(0.5), &mut random).unwrap();
        assert_eq!(random.state(), expected.state());
        if doubled {
            assert_eq!(damage, 100_122.0);
            saw_double = true;
        } else {
            assert_eq!(damage, 50_061.0);
        }
    }
    assert!(saw_double);
}

#[test]
fn quest_fixed_hit_doubles_before_reduction_and_consumes_only_the_hit_check() {
    use game_logic::{damage::quest_fixed_hit, pseudorandom::Random};
    let mut random = Random::from_state(42);
    assert_eq!(
        quest_fixed_hit(160_000.0, 1.5, None, 0.25, &mut random),
        Ok(180_000.0)
    );
    assert_eq!(random.state(), 42);
    let mut expected = random.clone();
    let mut outcomes = [false; 2];
    for _ in 0..16 {
        let doubled = expected.probability(0.5);
        outcomes[usize::from(doubled)] = true;
        let damage = if doubled { 360_000.0 } else { 180_000.0 };
        assert_eq!(
            quest_fixed_hit(160_000.0, 1.5, Some(0.5), 0.25, &mut random),
            Ok(damage)
        );
        assert_eq!(random.state(), expected.state());
    }
    assert_eq!(outcomes, [true, true]);
}

#[test]
fn quest_queue_boundaries() {
    fixture::queue_contract();
}

#[test]
fn fixed_state_random_and_combo() {
    fixture::random_and_combo_contract();
}

#[test]
fn packed_reference_boundaries() {
    fixture::packed_reference_contract();
}

#[test]
fn final_wave_reserves_its_last_slot_for_normal_enemies_or_poor_boxes() {
    use game_logic::quest::{
        drops::Drops,
        placement::{Drop, Enemy, EnemyObjectType, FixedEnemy, Placement, prepare},
    };
    let fixed = |id: u32, last_item: u32| FixedEnemy {
        enemy: Enemy {
            id,
            drop: (1..=last_item)
                .map(|item| {
                    (
                        item,
                        Drop {
                            probability: 1.0,
                            count: 1,
                        },
                    )
                })
                .collect(),
        },
        slot: id as u8,
        multi: vec![],
    };
    let rich = fixed(1, 4);
    let poor = fixed(2, 1);
    let types = [(1, EnemyObjectType::RichBox), (2, EnemyObjectType::PoorBox)].into();
    let rich_only = prepare(&[Placement::Fixed(vec![rich.clone()])], 0, 1).unwrap();
    assert!(!rich_only.guaranteed_drop_reserved(&types).unwrap());

    let mut plan = prepare(&[Placement::Fixed(vec![rich, poor])], 0, 1).unwrap();
    assert!(plan.guaranteed_drop_reserved(&types).unwrap());
    assert!(
        plan.guaranteed_drop_reserved(&[(2, EnemyObjectType::PoorBox)].into())
            .is_err()
    );
    let mut drops = Drops::new(true);
    let mut expected_random = plan.random.clone();
    for _ in 0..4 {
        expected_random.probability(1.0);
    }
    drops
        .first_zero_hp(
            1,
            1,
            &plan.waves[0][0],
            EnemyObjectType::RichBox,
            &mut plan.random,
        )
        .unwrap();
    assert_eq!(drops.results().len(), 3);
    assert!(!drops.claimed());
    assert_eq!(plan.random.state(), expected_random.state());
    drops
        .first_zero_hp(
            1,
            1,
            &plan.waves[0][1],
            EnemyObjectType::PoorBox,
            &mut plan.random,
        )
        .unwrap();
    assert_eq!(drops.results().len(), 4);
    assert_eq!(drops.results()[3].enemy_position, 2);
    assert!(drops.claimed());
}

#[test]
fn restored_drop_ledger_skips_previously_evaluated_instances() {
    use game_logic::{
        pseudorandom::Random,
        quest::{
            drops::{Award, Drops},
            placement::{Drop, Enemy, EnemyObjectType, PlannedEnemy},
        },
    };

    let count = 4_294_967_296;
    let award = Award {
        wave_index: 1,
        enemy_position: 3,
        item_id: 2,
        count,
    };
    let mut ledger =
        Drops::from_checkpoint(vec![award.clone()], [(1, 3), (1, 4)].into(), false, false).unwrap();
    let mut random = Random::from_state(u64::MAX);
    let mut enemy = PlannedEnemy {
        instance_id: 8,
        enemy: Enemy {
            id: 9,
            drop: [(
                2,
                Drop {
                    probability: 1.0,
                    count,
                },
            )]
            .into(),
        },
        slot: 3,
        occupied_slots: vec![3],
        source_candidate_index: None,
    };
    ledger
        .first_zero_hp(1, 2, &enemy, EnemyObjectType::Normal, &mut random)
        .unwrap();
    enemy.slot = 4;
    ledger
        .first_zero_hp(1, 2, &enemy, EnemyObjectType::Normal, &mut random)
        .unwrap();
    assert_eq!(random.state(), u64::MAX);
    assert_eq!(ledger.results(), std::slice::from_ref(&award));

    enemy.slot = 5;
    ledger
        .first_zero_hp(1, 2, &enemy, EnemyObjectType::Normal, &mut random)
        .unwrap();
    assert_ne!(random.state(), u64::MAX);
    assert_eq!(ledger.results()[1].enemy_position, 5);
    assert_eq!(ledger.results()[1].count, count);
    let mut later = enemy.clone();
    later.slot = 7;
    let mut earlier = enemy.clone();
    earlier.slot = 6;
    let starting = [(0.0, &later), (1.0, &enemy), (0.0, &earlier)].map(|(hp, plan)| {
        game_logic::quest::drops::StartingEnemy {
            plan,
            object_type: EnemyObjectType::Normal,
            hp,
        }
    });
    ledger
        .initialize_wave(1, 2, &starting, &mut random)
        .unwrap();
    assert_eq!(
        ledger.results()[2..]
            .iter()
            .map(|award| award.enemy_position)
            .collect::<Vec<_>>(),
        [6, 7]
    );
    let settled = random.state();
    ledger
        .initialize_wave(1, 2, &starting, &mut random)
        .unwrap();
    assert_eq!(random.state(), settled);
    assert!(Drops::from_checkpoint(vec![award], [(1, 4)].into(), false, false).is_err());
}

#[test]
fn wave_plan_retains_original_candidate_indices_without_additional_draws() {
    use game_logic::{
        pseudorandom::Random,
        quest::{
            PANEL_COUNT, Panel,
            placement::{Enemy, FixedEnemy, Placement, prepare},
        },
    };

    let enemy = Enemy {
        id: 9,
        drop: Default::default(),
    };
    let waves = [
        Placement::Fixed(vec![FixedEnemy {
            enemy: enemy.clone(),
            slot: 5,
            multi: vec![7, 1],
        }]),
        Placement::Auto {
            min_count: 3,
            max_count: 3,
            candidates: vec![enemy; 5],
        },
    ];
    let seed = 346;
    let mut expected = Random::new(seed);
    expected.next_bounded(1);
    let indices: Vec<_> = (0..3).map(|_| Some(expected.next_bounded(5))).collect();
    for remaining in [9, 8, 7] {
        expected.next_bounded(remaining);
    }
    for _ in 0..PANEL_COUNT {
        Panel::draw(&mut expected);
    }
    let plan = prepare(&waves, seed, 11).unwrap();
    assert_eq!(plan.waves[0][0].source_candidate_index, None);
    assert_eq!(plan.waves[0][0].occupied_slots, [1, 5, 7]);
    assert_eq!(
        plan.waves[1]
            .iter()
            .map(|enemy| enemy.source_candidate_index)
            .collect::<Vec<_>>(),
        indices
    );
    assert_eq!(plan.random.state(), expected.state());
}

#[test]
fn quest_wave_entry_uses_order_draws_before_initial_zero_hp_rewards() {
    use game_logic::quest::{
        drops::Drops,
        placement::{Drop, Enemy, EnemyObjectType, PlannedEnemy},
        wave_entry::{Actor, Enemy as EntryEnemy, finalize},
    };
    let plan = |slot, drop| PlannedEnemy {
        instance_id: u32::from(slot) + 1,
        enemy: Enemy { id: 1, drop },
        slot,
        occupied_slots: vec![slot],
        source_candidate_index: None,
    };
    let alive = plan(1, Default::default());
    let defeated = plan(
        2,
        [(
            2,
            Drop {
                probability: 0.3,
                count: 1,
            },
        )]
        .into(),
    );
    let actor = |formation_slot, hp| Actor {
        formation_slot,
        hp,
        attack: 100.,
        defense: 100.,
        base_attack: 100.,
        speed_base: 3,
        speed_current: 3,
    };
    let wave = [
        EntryEnemy {
            plan: &defeated,
            object_type: EnemyObjectType::Normal,
            actor: actor(2, 0.),
        },
        EntryEnemy {
            plan: &alive,
            object_type: EnemyObjectType::Normal,
            actor: actor(1, 100.),
        },
    ];
    let mut random = game_logic::pseudorandom::Random::from_state(42);
    let mut expected = random.clone();
    expected.next_bounded(4);
    expected.next_bounded(4);
    assert!(!expected.probability(0.3));
    let mut drops = Drops::new(false);
    let entry = finalize(1, 2, &[actor(1, 100.)], &wave, &mut drops, &mut random).unwrap();
    assert_eq!(entry.ally_timing[0].remaining, 0.);
    assert_eq!(entry.enemy_timing[0].score, 0.);
    assert_eq!(entry.enemy_timing[1].remaining, 1.);
    assert!(drops.results().is_empty());
    assert!(drops.evaluated().contains(&(1, 2)));
    assert_eq!(random.state(), expected.state());
}

#[test]
fn quest_wave_end_waits_for_poor_boxes_and_prioritizes_enemy_defeat() {
    use game_logic::{
        pseudorandom::Random,
        quest::{
            PANEL_COUNT, Panel,
            placement::EnemyObjectType,
            queue::{Candidate, Queues, Side},
            wave_end::*,
        },
    };
    let poor_box = Enemy {
        instance_id: 2,
        object_type: EnemyObjectType::PoorBox,
        alive: true,
        poor_box_processed: false,
    };
    let live_enemy = Enemy {
        instance_id: 3,
        object_type: EnemyObjectType::Normal,
        alive: true,
        poor_box_processed: false,
    };
    let mut state = WaveEnd::default();
    let mut queues = Queues::new([Panel::DamageDouble; PANEL_COUNT]);
    let mut random = Random::from_state(42);
    let candidates = [Candidate {
        instance_id: 1,
        side: Side::Ally,
        slot: 1,
        ready: true,
        actable: true,
        manually_requested: true,
        speed_current: 0,
        base_attack: 100.,
    }];
    assert_eq!(
        queues
            .enqueue_ready(&candidates, false, &mut random)
            .unwrap(),
        Some(1)
    );
    let mut boundary = Boundary {
        last_wave: false,
        ally_alive: false,
        enemies: &[poor_box],
        turn_update_pending: true,
        reactions_pending: false,
        action_idle: true,
        effects_idle: true,
        living_units_idle: true,
    };
    assert_eq!(state.advance(&boundary, &mut queues).0, Decision::Wait);
    boundary.turn_update_pending = false;
    let (decision, cancelled) = state.advance(&boundary, &mut queues);
    assert_eq!(decision, Decision::BeginPreparation);
    assert_eq!(
        cancelled,
        [(1, Side::Ally)]
            .into_iter()
            .collect::<std::collections::VecDeque<_>>()
    );
    assert_eq!(
        queues
            .enqueue_ready(&candidates, false, &mut random)
            .unwrap(),
        None
    );
    assert!(
        queues
            .request_skill(1, &Default::default(), true, 100, |_| Ok(true))
            .is_err()
    );
    assert_eq!(random.state(), 42);
    assert_eq!(
        state.advance(&boundary, &mut queues).0,
        Decision::BreakPoorBoxes(vec![2])
    );
    let revived = [live_enemy];
    boundary.enemies = &revived;
    let (decision, resumable) = state.advance(&boundary, &mut queues);
    assert_eq!(decision, Decision::ResumeBattle);
    assert_eq!(resumable, cancelled);
    assert_eq!(
        queues
            .enqueue_ready(&candidates, false, &mut random)
            .unwrap(),
        Some(1)
    );
    assert_eq!(queues.panels(), &[Panel::DamageDouble; PANEL_COUNT]);
    assert_eq!(state.advance(&boundary, &mut queues).0, Decision::Defeat);
    boundary.enemies = &[];
    let mut state = WaveEnd::default();
    assert_eq!(
        state.advance(&boundary, &mut queues).0,
        Decision::BeginPreparation
    );
    boundary.enemies = &[];
    assert_eq!(state.advance(&boundary, &mut queues).0, Decision::Defeat);
    assert_eq!(state.advance(&boundary, &mut queues).0, Decision::Wait);
    assert!(state.begin_next_wave(&mut queues).is_err());
    boundary.last_wave = true;
    let mut final_wave = WaveEnd::default();
    assert_eq!(
        final_wave.advance(&boundary, &mut queues).0,
        Decision::BeginPreparation
    );
    assert_eq!(
        final_wave.advance(&boundary, &mut queues).0,
        Decision::QuestClear
    );
    assert_eq!(final_wave.advance(&boundary, &mut queues).0, Decision::Wait);
    assert!(final_wave.begin_next_wave(&mut queues).is_err());
    boundary.last_wave = false;
    boundary.ally_alive = true;
    let mut intermediate = WaveEnd::default();
    assert_eq!(
        intermediate.advance(&boundary, &mut queues).0,
        Decision::BeginPreparation
    );
    assert_eq!(
        intermediate.advance(&boundary, &mut queues).0,
        Decision::NextWave
    );
    assert_eq!(
        intermediate.advance(&boundary, &mut queues).0,
        Decision::Wait
    );
    intermediate.begin_next_wave(&mut queues).unwrap();
    assert!(intermediate.begin_next_wave(&mut queues).is_err());
    assert_eq!(queues.panels(), &[Panel::DamageDouble; PANEL_COUNT]);
    assert_eq!(queues.enemy_registration_remaining(), 1.5);
}

#[test]
fn quest_poison_ko_records_rewards_once() {
    use game_logic::{
        model::{CharacterBattle, HitPoints, StatusAbnormalityID},
        pseudorandom::Random,
        quest::{
            drops::{Drops, RewardTarget},
            placement::{Drop, Enemy, EnemyObjectType, PlannedEnemy},
            status::{self, TurnUpdate},
        },
    };
    let plan = PlannedEnemy {
        instance_id: 2,
        slot: 1,
        occupied_slots: vec![1],
        source_candidate_index: None,
        enemy: Enemy {
            id: 1,
            drop: [(
                2,
                Drop {
                    probability: 1.,
                    count: 3,
                },
            )]
            .into(),
        },
    };
    let mut character = CharacterBattle {
        hp: HitPoints {
            max_hp: 100.,
            current_hp: 1.,
        },
        ..Default::default()
    };
    status::apply(&mut character, StatusAbnormalityID::Poison);
    let mut ledger = Drops::new(false);
    let mut random = Random::from_state(42);
    let target = RewardTarget {
        wave: 1,
        final_wave: 1,
        plan: &plan,
        object_type: EnemyObjectType::Normal,
    };
    let tick = TurnUpdate {
        actor: 0,
        released: false,
        woke: false,
        poison_damage: 10.,
    };
    let hit = ledger
        .resolve_enemy_poison(
            &mut character,
            &mut tick.clone(),
            false,
            &target,
            &mut random,
        )
        .unwrap()
        .unwrap();
    assert!(hit.knocked_out);
    assert_eq!(ledger.results()[0].count, 3);
    use game_logic::quest::turn::{PoisonTarget, resolve_poison_phase};
    let mut both = [character.clone(), character.clone()];
    for actor in &mut both {
        actor.hp.current_hp = 1.;
    }
    let mut simultaneous = [
        tick.clone(),
        TurnUpdate {
            actor: 1,
            ..tick.clone()
        },
    ];
    let mut wave_drops = Drops::new(false);
    let mut wave_random = Random::from_state(42);
    let hits = resolve_poison_phase(
        &mut both,
        &[
            PoisonTarget::Ally { retired: false },
            PoisonTarget::Enemy {
                retired: false,
                reward: RewardTarget {
                    wave: 1,
                    final_wave: 1,
                    plan: &plan,
                    object_type: EnemyObjectType::Normal,
                },
            },
        ],
        &mut simultaneous,
        &mut wave_drops,
        &mut wave_random,
    )
    .unwrap();
    assert_eq!(
        hits.iter()
            .map(|(actor, hit)| (*actor, hit.knocked_out))
            .collect::<Vec<_>>(),
        [(0, true), (1, true)]
    );
    assert_eq!(wave_drops.results(), ledger.results());
    assert_eq!(wave_random.state(), random.state());

    let settled = random.state();
    character.hp.current_hp = 1.;
    let hit = ledger
        .resolve_enemy_poison(
            &mut character,
            &mut tick.clone(),
            false,
            &target,
            &mut random,
        )
        .unwrap()
        .unwrap();
    assert!(hit.knocked_out);
    assert_eq!(ledger.results().len(), 1);
    assert_eq!(random.state(), settled);
}

#[test]
fn quest_normal_turn_rewaits_before_natural_release_and_skips_interrupts() {
    use game_logic::{
        model::*,
        pseudorandom::Random,
        quest::{
            order::{self, Timing},
            turn::{self, ActionEnd},
        },
    };
    let mut random = Random::from_state(42);
    let mut actors = [CharacterBattle {
        hp: HitPoints {
            max_hp: 100.,
            current_hp: 100.,
        },
        status_abnormalities: vec![StatusAbnormalityState {
            status_id: StatusAbnormalityID::Blindness,
            elapsed_turns: 6,
            poison_cycle_turns: 0,
            poison_strength_permille: 0,
        }],
        ..Default::default()
    }];
    let mut timing = [Timing::new(3, 3).unwrap()];
    let mut turns = [0];
    assert!(
        turn::begin_update(
            ActionEnd::Interrupt,
            false,
            &mut actors,
            &mut timing,
            &mut turns,
            &mut random
        )
        .unwrap()
        .is_none()
    );
    let end = ActionEnd::Normal {
        actor: 0,
        base_attack: 100.,
    };
    assert!(
        turn::begin_update(end, true, &mut actors, &mut timing, &mut turns, &mut random)
            .unwrap()
            .is_none()
    );
    assert_eq!(random.state(), 42);
    assert_eq!(turns, [0]);
    let mut expected = random.clone();
    let wait = order::rewait(3, 1, 100., &mut expected).unwrap();
    let releases = expected.next_bounded(100) < 40;
    let updates = turn::begin_update(
        end,
        false,
        &mut actors,
        &mut timing,
        &mut turns,
        &mut random,
    )
    .unwrap()
    .unwrap();
    assert_eq!(timing[0].remaining.to_bits(), wait.to_bits());
    assert_eq!(updates[0].released, releases);
    assert_eq!(random.state(), expected.state());
    assert_eq!(turns, [1]);
}

#[test]
fn quest_poor_box_rewards_and_rich_box_retirement_keep_distinct_ledgers() {
    use game_logic::{
        model::HitPoints,
        pseudorandom::Random,
        quest::{
            drops::Drops,
            placement::{Drop, Enemy, EnemyObjectType, PlannedEnemy},
            wave_end::*,
        },
    };
    let plan = |slot| PlannedEnemy {
        instance_id: u32::from(slot),
        slot,
        occupied_slots: vec![slot],
        source_candidate_index: None,
        enemy: Enemy {
            id: 1,
            drop: [(
                2,
                Drop {
                    probability: 1.,
                    count: 1,
                },
            )]
            .into(),
        },
    };
    let rich = plan(1);
    let poor = plan(2);
    let original_hp = HitPoints {
        max_hp: 1.,
        current_hp: 1.,
    };
    let mut rich_hp = original_hp.clone();
    let mut poor_hp = original_hp;
    let mut rich_retired = false;
    let mut poor_retired = false;
    let mut objects = [
        EnemyObject {
            plan: &rich,
            object_type: EnemyObjectType::RichBox,
            hp: &mut rich_hp,
            retired_without_reward: &mut rich_retired,
        },
        EnemyObject {
            plan: &poor,
            object_type: EnemyObjectType::PoorBox,
            hp: &mut poor_hp,
            retired_without_reward: &mut poor_retired,
        },
    ];
    let mut ledger = Drops::new(true);
    let mut random = Random::from_state(42);
    assert!(break_poor_boxes(1, 1, &[2, 1], &mut objects, &mut ledger, &mut random).is_err());
    assert_eq!(random.state(), 42);
    assert!(ledger.results().is_empty());
    assert_eq!(objects[1].hp.current_hp, 1.);
    break_poor_boxes(1, 1, &[2], &mut objects, &mut ledger, &mut random).unwrap();
    assert_eq!(objects[1].hp.current_hp, 0.);
    assert_eq!(ledger.results()[0].enemy_position, 2);
    assert!(ledger.claimed());
    let settled = random.state();
    assert_eq!(retire_after_clear(&mut objects), [1]);
    assert!(rich_retired);
    assert!(!poor_retired);
    assert_eq!(random.state(), settled);
    assert_eq!(ledger.evaluated(), &[(1, 2)].into());
}

#[test]
fn quest_normal_hit_uses_new_combo_for_damage_and_prior_combo_for_gauge() {
    use game_logic::{
        damage,
        pseudorandom::Random,
        quest::{Combo, Panel, normal_attack::resolve_hit, queue::Side},
    };
    let mut combo = Combo::default();
    for _ in 0..3 {
        combo.normal_ally_hit();
    }
    let mut random = Random::from_state(42);
    let input = damage::Normal {
        attack: 1000.,
        defense: 100.,
        hp_bonus: 0.,
        multipliers: [1.; 6],
        tray: 1.,
        reduction: 0.,
    };
    assert_eq!(
        resolve_hit(
            Side::Ally,
            false,
            Panel::DamageDouble,
            input,
            &mut combo,
            &mut random
        )
        .unwrap(),
        None
    );
    assert_eq!(combo.value(), 3);
    assert_eq!(random.state(), 42);
    let mut expected = random.clone();
    let mut expected_input = input;
    expected_input.multipliers[0] = 1.3;
    expected_input.tray = 2.;
    let expected_damage = damage::normal(expected_input, &mut expected).unwrap();
    let hit = resolve_hit(
        Side::Ally,
        true,
        Panel::DamageDouble,
        input,
        &mut combo,
        &mut random,
    )
    .unwrap()
    .unwrap();
    assert_eq!(combo.value(), 4);
    assert_eq!(hit.damage.to_bits(), expected_damage.to_bits());
    assert_eq!(hit.attacker_gauge_gain, 10);
    assert_eq!(random.state(), expected.state());
    let next = resolve_hit(
        Side::Ally,
        true,
        Panel::DamageDouble,
        input,
        &mut combo,
        &mut random,
    )
    .unwrap()
    .unwrap();
    assert_eq!(next.attacker_gauge_gain, 12);
}

#[test]
fn quest_normal_damage_uses_survival_adjusted_damage_for_hp_and_gauge() {
    use game_logic::{
        model::HitPoints,
        quest::{
            normal_attack::{Hit, apply_hit},
            queue::Side,
        },
    };
    for (hp, survival, expected_hp, effective, gauge) in [
        (10., true, 1., 9., 20),
        (1., true, 1., 0., 0),
        (0.5, true, 0.5, 0., 0),
        (0.5, false, 0., 20., 20),
        (33_554_432., true, 1., 33_554_432., 20),
    ] {
        let damage = 20_f32.max(hp);
        let mut health = HitPoints {
            max_hp: hp,
            current_hp: hp,
        };
        let result = apply_hit(
            &mut health,
            Side::Ally,
            Hit {
                damage,
                attacker_gauge_gain: 10,
            },
            survival,
        )
        .unwrap();
        assert_eq!(health.current_hp, expected_hp);
        assert_eq!(result.effective_damage, effective);
        assert_eq!(result.defender_gauge_gain, gauge);
        assert_eq!(result.knocked_out, expected_hp == 0.);
    }
}

#[test]
fn quest_survival_ability_consumes_one_roll_and_activation_even_when_hp_loss_is_zero() {
    use game_logic::{
        master_data::MasterData,
        model::*,
        pseudorandom::Random,
        quest::{
            normal_attack::{Hit, apply_character_hit},
            queue::Side,
        },
    };
    let ability = AbilityMasterData {
        id: 1,
        activation_rate: 1.,
        max_activation_count: 1,
        activation_condition: AbilityActivationConditionData {
            condition_id: AbilityConditionID::LethalDamage,
            ..Default::default()
        },
        effect_id: AbilityEffectID::SurviveAtOneHp,
        target: AbilityTarget::SelfTarget,
        effect_data: Some(AbilityMasterDataEffectData::NoParameter(
            AbilityNoParameterData {},
        )),
        ..Default::default()
    };
    let master = MasterData::new(ProcessedMasterData {
        abilities: vec![ability],
        ..Default::default()
    })
    .unwrap();
    let mut actor = CharacterBattle {
        hp: HitPoints {
            max_hp: 1.,
            current_hp: 0.5,
        },
        ability_states: vec![
            AbilityBattleState::default(),
            AbilityBattleState {
                ability_id: 1,
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let hit = Hit {
        damage: 6.,
        attacker_gauge_gain: 10,
    };
    let mut random = Random::from_state(42);
    let mut expected = random.clone();
    assert!(expected.probability(1.));
    let landed = apply_character_hit(&mut actor, Side::Ally, hit, &master, &mut random).unwrap();
    assert!(landed.survived_at_one_hp);
    assert_eq!(landed.hp_loss, 0.);
    assert_eq!(landed.defender_gauge_gain, 0);
    assert_eq!(actor.ability_states[0].activation_count, 0);
    assert_eq!(actor.ability_states[1].activation_count, 1);
    assert_eq!(random.state(), expected.state());
    actor.ability_states[1].activated_this_turn = false;
    assert!(
        apply_character_hit(&mut actor, Side::Ally, hit, &master, &mut random)
            .unwrap()
            .knocked_out
    );
    assert_eq!(random.state(), expected.state());
}

#[test]
fn quest_normal_hit_commits_gauge_hp_and_first_defeat_together() {
    use game_logic::{
        damage::Normal,
        master_data::MasterData,
        model::*,
        pseudorandom::Random,
        quest::{
            Combo, Panel,
            drops::{Drops, RewardTarget},
            normal_attack::*,
            placement::{Drop, Enemy, EnemyObjectType, PlannedEnemy},
            queue::Side,
        },
    };
    let attacker = CharacterBattle {
        skill_state: SkillBattleState {
            skill_id: 1,
            activation_count: 0,
        },
        ..Default::default()
    };
    let mut target = CharacterBattle {
        hp: HitPoints {
            max_hp: 10.,
            current_hp: 10.,
        },
        ..Default::default()
    };
    let (mut attacker_gauge, mut target_gauge) = (95, 0);
    let plan = PlannedEnemy {
        instance_id: 2,
        slot: 1,
        occupied_slots: vec![1],
        source_candidate_index: None,
        enemy: Enemy {
            id: 7,
            drop: [(
                2,
                Drop {
                    probability: 1.,
                    count: 2,
                },
            )]
            .into(),
        },
    };
    let input = Normal {
        attack: 1000.,
        defense: 0.,
        hp_bonus: 0.,
        multipliers: [1.; 6],
        tray: 1.,
        reduction: 0.,
    };
    let mut combo = Combo::default();
    let mut rng = Random::from_state(42);
    let mut drops = Drops::new(false);
    let master = MasterData::new(ProcessedMasterData::default()).unwrap();
    let result = execute_hit(
        Attacker {
            side: Side::Ally,
            panel: Panel::None,
            character: &attacker,
            gauge: &mut attacker_gauge,
        },
        Defender {
            character: &mut target,
            gauge: &mut target_gauge,
            enemy: Some(RewardTarget {
                wave: 1,
                final_wave: 1,
                plan: &plan,
                object_type: EnemyObjectType::Normal,
            }),
        },
        Some(input),
        &master,
        HitSequence {
            combo: &mut combo,
            random: &mut rng,
            drops: &mut drops,
        },
    )
    .unwrap()
    .unwrap();
    assert!(result.knocked_out);
    assert_eq!(target.hp.current_hp, 0.);
    assert_eq!((attacker_gauge, target_gauge, combo.value()), (100, 0, 1));
    assert_eq!(drops.results()[0].count, 2);
}

#[test]
fn quest_enemy_skill_prefers_eligible_uf_and_charges_only_on_activation() {
    use game_logic::{
        model::{CharacterBattle, SkillBattleState},
        quest::{Combo, Panel, gauge::*},
    };
    for (ids, before, allowed, selected, after) in [
        ((1, 2), 150, [true, true], Some(Skill::Uf(2)), 0),
        ((1, 2), 150, [true, false], Some(Skill::Normal(1)), 100),
        ((1, 2), 100, [false, true], None, 150),
        ((0, 2), 50, [false, true], Some(Skill::Uf(2)), 0),
        ((0, 0), 0, [false, false], None, 0),
    ] {
        let slot = |skill_id| SkillBattleState {
            skill_id,
            activation_count: 0,
        };
        let mut actor = CharacterBattle {
            skill_state: slot(ids.0),
            uf_skill_state: (ids.1 != 0).then(|| slot(ids.1)),
            ..Default::default()
        };
        let mut combo = Combo::default();
        combo.normal_ally_hit();
        let mut gauge = before;
        let candidate =
            begin_enemy_action(&actor, Panel::SkillGaugeUp, &mut gauge, &mut combo, |id| {
                Ok(allowed[(id - 1) as usize])
            })
            .unwrap();
        assert_eq!(candidate, selected);
        assert_eq!(combo.value(), 0);
        assert_eq!(gauge, add(before, 50, limit(&actor)));
        if let Some(skill) = candidate {
            assert_eq!(actor.skill_state.activation_count, 0);
            commit_enemy_skill(&mut actor, &mut gauge, skill).unwrap();
            let activated = match skill {
                Skill::Normal(_) => &actor.skill_state,
                Skill::Uf(_) => actor.uf_skill_state.as_ref().unwrap(),
            };
            assert_eq!(activated.activation_count, 1);
        }
        assert_eq!(gauge, after);
    }
}

#[test]
fn quest_ally_skill_keeps_frozen_slot_through_gauge_changes() {
    use game_logic::{
        model::*,
        quest::{PANEL_COUNT, Panel, gauge::Skill, queue::Queues},
    };
    let mut actor = CharacterBattle {
        hp: HitPoints {
            max_hp: 100.,
            current_hp: 100.,
        },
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
    let mut queues = Queues::new([Panel::None; PANEL_COUNT]);
    for (at_request, at_start, slot, remaining) in [
        (180, 200, Skill::Normal(1), 100),
        (200, 150, Skill::Uf(2), 0),
        (200, 90, Skill::Uf(2), 90),
    ] {
        let reserved = queues
            .request_skill(10, &actor, true, at_request, |_| Ok(true))
            .unwrap()
            .unwrap();
        assert_eq!(reserved.skill, slot);
        let mut gauge = at_start;
        let activated = queues
            .start_skill(10, &mut actor, true, &mut gauge, |id| {
                Ok(id == if slot == Skill::Normal(1) { 1 } else { 2 })
            })
            .unwrap();
        assert_eq!(activated, (at_start >= 100).then_some(reserved));
        assert_eq!(gauge, remaining);
        queues.finish_skill();
    }
    assert_eq!(actor.skill_state.activation_count, 1);
    assert_eq!(actor.uf_skill_state.unwrap().activation_count, 1);
}

#[test]
fn quest_next_attack_buff_combines_increments_and_consumes_only_captured_sources() {
    use game_logic::{
        model::{CharacterBattle, SkillBattleState},
        quest::next_attack::NextAttackBuffs,
    };
    let slot = |id| SkillBattleState {
        skill_id: id,
        activation_count: 0,
    };
    let actor = CharacterBattle {
        skill_state: slot(3),
        uf_skill_state: Some(slot(1)),
        ..Default::default()
    };
    let mut buffs = NextAttackBuffs::default();
    assert!(buffs.apply(&actor, 3, 2, 0.).unwrap());
    let first = buffs.begin_action();
    assert!(!buffs.apply(&actor, 3, 7, 0.5).unwrap());
    assert!(buffs.apply(&actor, 1, 3, 0.).unwrap());
    assert!((buffs.begin_action().multiplier() - 2.05).abs() < 0.000001);
    let mut states: Vec<_> = buffs.states().collect();
    let sources = |id| match id {
        1 => Some((3, 0.)),
        3 => Some((2, 0.)),
        _ => None,
    };
    let restored = NextAttackBuffs::restore(&actor, &states, sources).unwrap();
    assert_eq!(restored.states().collect::<Vec<_>>(), states);
    states[0].damage_multiplier = f32::from_bits(states[0].damage_multiplier.to_bits() + 1);
    assert!(NextAttackBuffs::restore(&actor, &states, sources).is_err());
    assert!((first.multiplier() - 1.35).abs() < 0.000001);
    buffs.complete_action(first);
    assert!((buffs.begin_action().multiplier() - 1.7).abs() < 0.000001);
    let old = buffs.begin_action();
    buffs.clear_on_defeat();
    assert!(buffs.apply(&actor, 1, 1, 0.).unwrap());
    buffs.complete_action(old);
    assert!(!buffs.can_apply(&actor, 1));
    let neutral = buffs.begin_action();
    assert_eq!(neutral.multiplier(), 1.);
    buffs.complete_action(neutral);
    assert!(buffs.can_apply(&actor, 1));
}

#[test]
fn quest_composite_skill_requires_an_independent_effect_candidate() {
    use game_logic::{
        model::*,
        quest::{
            skill_targets::{EffectCandidates::*, can_activate},
            status,
        },
    };
    let mut actor = CharacterBattle {
        hp: HitPoints {
            max_hp: 100.,
            current_hp: 100.,
        },
        skill_state: SkillBattleState {
            skill_id: 3,
            activation_count: 0,
        },
        ..Default::default()
    };
    let full = [actor.hp.clone()];
    assert!(!can_activate(&actor, true, 3, 1, &[Heal(&full), DamageX2]));
    assert!(can_activate(
        &actor,
        true,
        3,
        1,
        &[
            Heal(&full),
            RemoveEffect {
                any_effect_to_remove: true
            }
        ]
    ));
    let injured = [HitPoints {
        max_hp: 100.,
        current_hp: 50.,
    }];
    assert!(can_activate(&actor, true, 3, 1, &[Heal(&injured)]));
    actor.skill_state.activation_count = 1;
    assert!(!can_activate(&actor, true, 3, 1, &[Heal(&injured)]));
    actor.skill_state.activation_count = 0;
    status::apply(&mut actor, StatusAbnormalityID::Silence);
    assert!(!can_activate(&actor, true, 3, 1, &[Heal(&injured)]));
}

#[test]
fn quest_target_board_keeps_every_occupied_hit_in_formation_order() {
    use game_logic::{
        formation::Position,
        model::CharacterAttribute,
        quest::targets::{HitTarget, Occupant, TargetBoard},
    };
    let board = TargetBoard::new(&[
        Occupant {
            instance_id: 7,
            occupied_slots: &[1, 2],
        },
        Occupant {
            instance_id: 3,
            occupied_slots: &[3],
        },
    ])
    .unwrap();
    let pos = |slot| Position::new(slot).unwrap();
    let result = board
        .normal_targets(CharacterAttribute::Slash, pos(1), None, false)
        .unwrap();
    assert_eq!(
        result,
        [
            HitTarget {
                slot: pos(3),
                instance_id: 3,
                first_for_instance: true
            },
            HitTarget {
                slot: pos(2),
                instance_id: 7,
                first_for_instance: true
            },
            HitTarget {
                slot: pos(1),
                instance_id: 7,
                first_for_instance: false
            },
        ]
    );
    let repeated = board.resolve_hits([pos(2), pos(2)]).unwrap();
    assert_eq!(repeated.len(), 2);
    assert!(!repeated[1].first_for_instance);
    let mut random = game_logic::pseudorandom::Random::from_state(42);
    let mut expected = random.clone();
    let count = 2 + expected.next_bounded(4);
    let expected_slots: Vec<_> = (0..count)
        .map(|_| {
            let slot = expected.next_bounded(3) + 1;
            expected.next_bounded(10_000);
            slot as u8
        })
        .collect();
    let mut slots = Vec::new();
    board
        .random_skill_hits(2, 5, &mut random, |_, hit, stream| {
            slots.push(hit.slot.value());
            stream.next_bounded(10_000);
            Ok(())
        })
        .unwrap();
    assert_eq!(slots, expected_slots);
    assert_eq!(random.state(), expected.state());
    let _ = expected.next_bounded(3);
    board
        .random_skill_hits(1, 1, &mut random, |_, _, _| Ok(()))
        .unwrap();
    assert_eq!(random.state(), expected.state());
    assert!(board.resolve_hits([pos(4)]).is_err());
}

#[test]
fn strike_target_selection_exposes_the_area_chosen_by_the_battle() {
    use game_logic::{
        formation::{Position, normal_target_selection, normal_targets},
        model::CharacterAttribute::Strike,
    };
    let pos = |slot| Position::new(slot).unwrap();
    let positions = [pos(1), pos(2), pos(4), pos(8)];
    let selection = normal_target_selection(Strike, pos(1), &positions, None, false);
    assert_eq!(selection.strike_origin, Some((1, 0)));
    assert_eq!(selection.indices, [1, 0, 2]);
    assert_eq!(
        normal_targets(Strike, pos(1), &positions, None, false),
        selection.indices
    );
    let single = normal_target_selection(Strike, pos(1), &positions, None, true);
    assert_eq!(single.indices, [0]);
    assert_eq!(single.strike_origin, None);
}

#[test]
fn character_id_validates_the_decimal_components_and_groups_party_variants() {
    use game_logic::data::character_id::{
        CharacterFlag, CharacterId, validate_distinct_characters,
    };
    for id in [1_234, 11_234, 21_234, 1_301_234, 901_234, 9_929_999] {
        let parsed = CharacterId::try_from(id).unwrap();
        assert_eq!(parsed.value(), id);
    }
    for id in [999, 31_234, 9_930_000, 10_001_234, u32::MAX] {
        assert!(CharacterId::try_from(id).is_err());
    }
    let variant = CharacterId::compose(13, CharacterFlag::Shingi, 1_234).unwrap();
    assert_eq!(variant.value(), 1_311_234);
    assert_eq!(variant.base(), 1_234);
    assert!(variant.validate_bp(13).is_ok());
    assert!(variant.validate_bp(12).is_err());
    assert!(
        CharacterId::try_from(1_234)
            .unwrap()
            .validate_bp(42)
            .is_ok()
    );
    assert!(validate_distinct_characters([1_234, 11_234]).is_err());
    assert!(validate_distinct_characters([1_234, 11_235]).is_ok());
}
