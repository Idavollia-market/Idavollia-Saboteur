//! 中文存档的实物牌量、典型局面、私密演出及完整三轮回归。
use plugin_sdk::{AtpPlugin, PluginRng, abi::*};
use serde_json::{Value, json};

use crate::{
    Saboteur,
    cards::{self, E, GOLD, HIDDEN, Mark, Mode, N, ROCK_NE, ROCK_NW, S, START, W},
    mine::{GOALS, Mine, ORIGIN, Pos, Tile},
    presentation,
    state::{Board, Card, Stage},
};

struct Seeded(u64);

impl PluginRng for Seeded {
    fn next_u64(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 ^ self.0.rotate_left(31)
    }
}

fn seats(count: usize) -> Vec<PlayerSeatView> {
    (1..=count)
        .map(|i| PlayerSeatView {
            actor_id: format!("p{i}"),
            seat_no: i as u32,
            display_name: format!("矿工 {i}"),
        })
        .collect()
}
fn board(count: usize, mode: Mode, rng: &mut impl PluginRng) -> Board {
    let mut b = Board::new("test".into(), seats(count), mode);
    b.deal(rng, &mut Vec::new());
    b
}
fn viewer(id: &str, access: ViewerAccess) -> ViewerContext {
    ViewerContext {
        viewer_id: id.into(),
        role_id: None,
        team_id: None,
        access,
    }
}
fn seat_view(b: &Board, i: usize) -> ProjectedView {
    b.project(viewer(&b.players[i].seat.actor_id, ViewerAccess::Player))
}
fn card(id: &str, face: u16) -> Card {
    Card {
        id: id.into(),
        face,
    }
}
fn choose(b: &Board, action_type: &str, key: &str) -> GameAction {
    let opts = b.offers(Some(action_type));
    let offer = opts.first().expect("动作可用");
    let choice = offer
        .choices
        .iter()
        .find(|c| c.key == key)
        .expect("所选目标可用");
    offer.action(choice)
}
fn perform(b: &mut Board, action_type: &str, key: &str) -> Vec<NewEvent> {
    let op = b.resolve(b.actor(), &choose(b, action_type, key)).unwrap();
    b.apply(op, &mut Seeded(8)).unwrap()
}
fn visible(events: &[NewEvent], id: &str) -> Vec<GameEvent> {
    events
        .iter()
        .enumerate()
        .filter(|(_, e)| match &e.visibility {
            VisibilityScope::Public => true,
            VisibilityScope::Players { targets } => targets.iter().any(|t| t == id),
            _ => false,
        })
        .map(|(i, e)| GameEvent {
            seq: i as u64 + 1,
            event_type: e.event_type.clone(),
            actor_id: e.actor_id.clone(),
            payload: e.payload.clone(),
            visibility: e.visibility.clone(),
            created_at_ms: 0,
        })
        .collect()
}

#[test]
fn source_decks_and_seats_match_both_editions() {
    for (mode, n, hand, total, roles) in [
        (Mode::Base, 3, 6, 67, 4),
        (Mode::Base, 6, 5, 67, 7),
        (Mode::Base, 10, 4, 67, 11),
        (Mode::Expansion, 2, 6, 108, 15),
        (Mode::Expansion, 12, 6, 108, 15),
    ] {
        let b = board(n, mode, &mut Seeded(22));
        assert_eq!(b.deck.len(), total - n * hand);
        assert!(b.players.iter().all(|p| p.hand.len() == hand));
        assert_eq!(b.unused_roles.len() + n, roles);
        let mut ids = std::collections::BTreeSet::new();
        assert!(
            b.players
                .iter()
                .flat_map(|p| &p.hand)
                .all(|c| ids.insert(&c.id))
        );
    }
    assert_eq!(cards::draw_pile(Mode::Expansion).len(), 118);
    let b = board(3, Mode::Base, &mut Seeded(10));
    assert_eq!(
        [1, 2, 3].map(|v| b.gold_deck.iter().filter(|x| **x == v).count()),
        [16, 8, 4]
    );
    let mut p: Vec<_> = seats(3)
        .into_iter()
        .rev()
        .map(|s| RoomPlayer {
            id: s.actor_id,
            seat_no: s.seat_no,
            display_name: s.display_name,
            player_type: PlayerType::Ai,
        })
        .collect();
    let init = |players| {
        Saboteur.init_game(
            InitGameInput {
                room_id: "test".into(),
                config: json!({}),
                players,
                rng_seed: 0,
            },
            &mut Seeded(0),
        )
    };
    p.push(RoomPlayer {
        id: "gm".into(),
        seat_no: 0,
        display_name: "主持".into(),
        player_type: PlayerType::Gm,
    });
    let init_state = init(p.clone()).unwrap().state;
    assert_eq!(init_state.phase.active_speaker_id.as_deref(), Some("p1"));
    assert_eq!(init_state.identities.len(), 3);
    p[0].seat_no = p[1].seat_no;
    assert!(init(p).is_err());
    for n in [2, 3, 10, 11, 12] {
        let roster = seats(n).into_iter().map(|s| RoomPlayer {
            id: s.actor_id, display_name: s.display_name, seat_no: s.seat_no, player_type: PlayerType::Ai,
        }).collect();
        let b = crate::decode(init(roster).unwrap().state.data).unwrap();
        assert_eq!(b.mode, if (3..=10).contains(&n) { Mode::Base } else { Mode::Expansion });
        assert_eq!(b.stage, Stage::Dig);
    }
}

#[test]
fn bridge_dead_ends_and_ladders_preserve_separate_passages() {
    let bridge = [
        Tile::new(ORIGIN, START),
        Tile::new(Pos(1, 0), 1908),
        Tile::new(Pos(1, 1), 211),
    ];
    let live = Mine::new(&bridge).reachable(None);
    assert_eq!(live[&Pos(1, 0)], E | W);
    assert!(!live.contains_key(&Pos(1, 1)));
    let dead = [
        Tile::new(ORIGIN, START),
        Tile::new(Pos(1, 0), 225),
        Tile::new(Pos(2, 0), 220),
    ];
    let mine = Mine::new(&dead);
    assert_eq!(mine.reachable(None)[&Pos(1, 0)], W);
    assert!(!mine.reachable(None).contains_key(&Pos(2, 0)));
    let mut board = dead.to_vec();
    board.push(Tile::new(Pos(3, 0), 1924));
    assert_eq!(Mine::new(&board).reachable(None)[&Pos(2, 0)], E | W);
    board.push(Tile::new(Pos(6, 0), 220));
    board.push(Tile::new(GOALS[1], HIDDEN));
    let edges = Mine::new(&board).borders();
    let ladders = Mine::placements(&edges, 1924);
    assert!(ladders.iter().any(|t| t.pos == Pos(5, 0) && t.flipped));
    assert!(ladders.iter().all(|t| t.pos != Pos(7, 0)));
    assert!(
        Mine::placements(&edges, 220)
            .iter()
            .all(|t| t.pos != Pos(5, 0))
    );
    let fork = [Tile::new(ORIGIN, START), Tile::new(Pos(1, 0), 1910)];
    assert_eq!(Mine::new(&fork).reachable(None)[&Pos(1, 0)], S | W);
    let mut turned = fork;
    turned[1].face = 1911;
    assert_eq!(Mine::new(&turned).reachable(None)[&Pos(1, 0)], N | W);
}

#[test]
fn goal_orientation_and_collapse_respect_real_connections() {
    let mut b = board(3, Mode::Base, &mut Seeded(4));
    b.goals = [GOLD, ROCK_NE, ROCK_NW];
    b.tiles.extend((1..=7).map(|x| Tile::new(Pos(x, 0), 220)));
    let exposed = Mine::reveal(&mut b.tiles, &b.goals);
    assert_eq!(exposed.len(), 1);
    assert_eq!(
        (exposed[0].pos, exposed[0].face, exposed[0].flipped),
        (GOALS[1], ROCK_NE, true)
    );
    assert_eq!(b.tiles.iter().filter(|t| t.face == HIDDEN).count(), 2);
    b.players[0].hand = vec![card("rockfall", 209)];
    let choices = b.offers(Some("play_1"));
    assert_eq!(choices[0].choices.len(), 7);
    perform(&mut b, "play_1", "4,0");
    assert_eq!(b.discarded, 2);
    assert!(!Mine::new(&b.tiles).reachable(None).contains_key(&GOALS[1]));
}

#[test]
fn chinese_notebook_payout_excludes_traps_and_newly_stolen_gold() {
    // 存档“获胜与举例”：奸商挖通，一扇蓝门、两颗水晶，蓝方一人被困。
    let mut b = board(7, Mode::Expansion, &mut Seeded(3));
    for (p, face) in b
        .players
        .iter_mut()
        .zip([2621, 2621, 2624, 2622, 2625, 2623, 2626])
    {
        p.role_face = face;
    }
    b.players[1].marks.push(Mark::Trap);
    b.players[2].marks.push(Mark::Theft);
    b.players[6].marks.push(Mark::Theft);
    b.last_thief = Some(2);
    b.tiles.iter_mut().find(|t| t.pos == GOALS[1]).unwrap().face = GOLD;
    b.tiles.extend((1..=7).map(|x| {
        Tile::new(
            Pos(x, 0),
            match x {
                3 => 1914,
                4 | 5 => 1917,
                _ => 220,
            },
        )
    }));
    b.turn = 4;
    b.after_turn(true, &mut Vec::new()).unwrap();
    assert_eq!(
        b.players.iter().map(|p| p.gold).collect::<Vec<_>>(),
        [3, 0, 0, 2, 1, 2, 0]
    );
    assert_eq!((b.stage, b.turn), (Stage::Steal, 2));
    perform(&mut b, "take_gold", "1");
    assert_eq!((b.turn, b.players[2].gold), (6, 1));
    assert!(!b.offers(None)[0].choices.iter().any(|c| c.key == "3"));
    perform(&mut b, "take_gold", "5");
    assert_eq!(b.players[4].gold, 0);
    assert_eq!(b.players[6].gold, 1);
    assert_eq!((b.stage, b.turn), (Stage::Rest, 5));
}

#[test]
fn base_gold_draft_runs_counterclockwise_and_is_private() {
    let mut b = board(4, Mode::Base, &mut Seeded(44));
    for (p, f) in b.players.iter_mut().zip([2417, 2411, 2412, 2413]) {
        p.role_face = f;
    }
    b.turn = 0;
    b.gold_deck = vec![1, 2, 3];
    b.after_turn(true, &mut Vec::new()).unwrap();
    assert_eq!((b.turn, b.stage), (3, Stage::Draft));
    assert_eq!(seat_view(&b, 3).private_state["draft"], json!([1, 2, 3]));
    assert!(seat_view(&b, 1).private_state.get("draft").is_none());
    for (seat, pick) in [(3, "3"), (2, "2"), (1, "1")] {
        assert_eq!(b.turn, seat);
        perform(&mut b, "choose_gold", pick);
    }
    assert_eq!(
        b.players.iter().map(|p| p.gold).collect::<Vec<_>>(),
        [0, 1, 2, 3]
    );
    assert_eq!((b.stage, b.turn), (Stage::Rest, 1));
}

#[test]
fn tools_and_exchange_actions_use_current_hand_and_public_counts() {
    let mut b = board(3, Mode::Expansion, &mut Seeded(4));
    b.players[0].hand = vec![card("own", 220), card("swap", 1907)];
    b.players[1].hand = vec![card("theirs", 200)];
    let mut stale = choose(&b, "play_2", "2");
    stale.payload["card_id"] = json!("old");
    assert!(b.resolve(b.actor(), &stale).is_err());
    assert!(b.resolve("p3", &choose(&b, "play_2", "2")).is_err());
    let deck = b.deck.len();
    let events = perform(&mut b, "play_2", "2");
    assert_eq!(b.deck.len(), deck - 1);
    assert_eq!(b.players[0].hand, vec![card("theirs", 200)]);
    assert_eq!(b.players[1].hand[0], card("own", 220));
    assert_eq!(b.players[1].hand.len(), 2);
    for (id, owned, other) in [("p1", "theirs", "own"), ("p2", "own", "theirs")] {
        let transferred = visible(&events, id)
            .into_iter()
            .find(|e| e.event_type == "hand_received")
            .unwrap();
        assert_eq!(transferred.payload["card_ids"], json!([owned]));
        let hand = b.project(viewer(id, ViewerAccess::Player)).private_state["hand"].clone();
        assert!(
            hand.as_array()
                .unwrap()
                .iter()
                .all(|c| c["card_id"] != other)
        );
    }
    for id in ["p3", "spectator"] {
        assert!(
            !visible(&events, id)
                .iter()
                .any(|e| e.event_type == "hand_received")
        );
    }
    b.players[1].marks = vec![Mark::Pick, Mark::Cart];
    assert!(b.offers(Some("play_1")).is_empty());
    let events = perform(&mut b, "remove_202", "1,2");
    assert_eq!(b.players[1].marks, vec![Mark::Cart]);
    assert_eq!(b.players[1].hand.len(), 1);
    assert_eq!(b.discarded, 4);
    let motion =
        presentation::project(&viewer("p3", ViewerAccess::Player), &visible(&events, "p3"))
            .unwrap();
    assert_eq!(motion.cues.len(), 2);
    assert!(
        motion
            .cues
            .iter()
            .all(|cue| cue.face == Some(CardFace::Down))
    );
    assert!(!serde_json::to_string(&motion).unwrap().contains("\"own\""));
}

#[test]
fn private_checks_stay_with_the_inspector_and_hats_invalidate_old_information() {
    let mut b = board(3, Mode::Expansion, &mut Seeded(9));
    b.players[0].hand = vec![card("map", 210)];
    let events = perform(&mut b, "play_1", "8,-2");
    assert_eq!(b.players[0].maps[0], Some(b.goals[0]));
    assert!(
        visible(&events, "p1")
            .iter()
            .any(|e| e.event_type == "inspected")
    );
    assert!(
        !visible(&events, "p2")
            .iter()
            .any(|e| e.event_type == "inspected")
    );
    assert_eq!(b.tiles.iter().filter(|t| t.face == HIDDEN).count(), 3);
    b.players[1].hand = vec![card("spy", 1905)];
    perform(&mut b, "play_1", "1");
    assert_eq!(b.players[1].inspected[&0], b.players[0].role_face);
    assert!(matches!(
        &seat_view(&b, 1).ui_directives[1],
        UiDirective::SecretDrawer { entries, press_to_reveal: true }
            if entries.len() == 1 && entries[0].label.starts_with("侦查")
    ));
    let next_role = *b.unused_roles.last().unwrap();
    b.players[2].hand = vec![card("hat", 1906)];
    let events = perform(&mut b, "play_1", "1");
    assert_eq!(b.players[0].role_face, next_role);
    assert!(b.players[1].inspected.is_empty());
    assert!(
        !visible(&events, "p3")
            .iter()
            .any(|e| e.event_type == "identity_dealt")
    );
    let spec = viewer("p1", ViewerAccess::Spectator);
    let projected = b.project(spec);
    assert_eq!(projected.private_state, json!({}));
    assert!(projected.allowed_actions.is_empty());
    assert!(
        !projected
            .ui_directives
            .iter()
            .any(|ui| matches!(ui, UiDirective::SecretDrawer { .. }))
    );
    assert!(
        projected.public_state["seats"]
            .as_array()
            .unwrap()
            .iter()
            .all(|p| p.get("role").is_none() && p.get("score").is_none())
    );
    let p1_view = seat_view(&b, 0);
    assert_eq!(p1_view.private_state["role"], next_role);
    assert_eq!(p1_view.private_state["maps"][0], b.goals[0]);
    assert!(matches!(
        &p1_view.ui_directives[1],
        UiDirective::SecretDrawer { entries, press_to_reveal: true }
            if entries.len() == 1 && entries[0].label.starts_with("藏宝图")
    ));
    let p2_view = seat_view(&b, 1);
    assert_eq!(p2_view.ui_directives.len(), 1);
    assert!(p2_view.private_state["maps"][0].is_null());
    assert!(p2_view.private_state.get("inspected").is_none());
    assert!(p2_view.public_state["seats"][0]["count"].is_number());
    let replay = b.project(viewer("gm", ViewerAccess::AuthorizedReplay));
    assert_eq!(replay.private_state["goals"], json!(b.goals));
    assert_eq!(
        replay.private_state["all_players"].as_array().unwrap().len(),
        3
    );
    assert!(replay.allowed_actions.is_empty());
    assert_eq!(replay.ui_directives[0], projected.ui_directives[0]);
    assert!(matches!(
        &replay.ui_directives[1],
        UiDirective::SecretDrawer { entries, .. }
            if entries.iter().filter(|e| e.label.ends_with("本轮身份")).count() == 3
    ));
}

#[test]
fn mine_includes_supplies_and_keeps_actions_scoped_to_the_acting_seat() {
    let mut b = board(3, Mode::Expansion, &mut Seeded(4));
    b.players[0].marks.push(Mark::Theft);
    b.players[0].hand = vec![card("own-map", 210), card("own-tunnel", 220)];
    let acting = seat_view(&b, 0);
    assert_eq!(acting.ui_directives.len(), 1);
    assert_eq!(acting.private_state["role"], b.players[0].role_face);
    assert!(
        acting
            .allowed_actions
            .iter()
            .any(|a| a.action_type == "discard")
    );
    let clear = acting
        .allowed_actions
        .iter()
        .find(|a| a.action_type.starts_with("remove_"))
        .unwrap();
    let option = &clear.payload_schema["properties"]["option"]["oneOf"][0]["const"];
    assert_eq!(option, "1,2");
    let projected = b.project(viewer("p1", ViewerAccess::Spectator));
    assert_eq!(projected.private_state, json!({}));
    assert_eq!(projected.ui_directives.len(), 1);
    let layout = serde_json::to_value(&projected.ui_directives[0]).unwrap();
    let panels = layout["root"]["children"].as_array().unwrap();
    assert_eq!(panels.len(), 1);
    assert_eq!(panels[0]["content"]["panel_id"], "mine");
    assert_eq!(panels[0]["height"], json!({"vh": 80}));
    let waiting = seat_view(&b, 1);
    assert_eq!(waiting.ui_directives, acting.ui_directives);
    assert_eq!(waiting.private_state["role"], b.players[1].role_face);
    for other in [&waiting, &projected] {
        assert!(other.allowed_actions.is_empty());
        assert!(!serde_json::to_string(&other).unwrap().contains("own-map"));
    }

    perform(&mut b, &clear.action_type, option.as_str().unwrap());
    assert!(!b.players[0].marks.contains(&Mark::Theft));
    for stage in [Stage::Draft, Stage::Steal, Stage::Rest, Stage::Over] {
        b.stage = stage;
        let end = seat_view(&b, 0);
        assert_eq!(end.ui_directives, acting.ui_directives);
        let spec = b.project(viewer("public", ViewerAccess::Spectator));
        assert_eq!(spec.ui_directives, projected.ui_directives);
        if stage == Stage::Over {
            assert_eq!(end.public_state["seats"][0]["score"], b.players[0].gold);
        }
    }
}

#[test]
fn mine_projection_lists_every_tile_and_each_private_hand_card_once() {
    let mut b = board(3, Mode::Base, &mut Seeded(5));
    b.tiles.extend((1..=6).map(|x| Tile::new(Pos(x, 0), 220)));
    let view = seat_view(&b, 0);
    let wire = serde_json::to_value(&view.ui_directives).unwrap();
    let panels = wire[0]["root"]["children"].as_array().unwrap();
    assert_eq!(panels.len(), 2);
    assert_eq!(panels[0]["content"]["panel_id"], "mine");
    assert_eq!(panels[1]["content"]["panel_id"], "identity");
    assert_eq!(panels[0]["height"], json!({"vh": 80}));
    assert_eq!(panels[1]["height"], "auto");
    let tiles = view.public_state["tiles"].as_array().unwrap();
    assert_eq!(tiles.len(), b.tiles.len());
    for t in &b.tiles {
        let shown = tiles
            .iter()
            .find(|row| row["pos"] == json!([t.pos.0, t.pos.1]))
            .unwrap();
        assert_eq!(shown["face"], json!(t.face));
        assert_eq!(shown["flipped"], json!(t.flipped));
    }
    let hand = view.private_state["hand"].as_array().unwrap();
    assert_eq!(hand.len(), b.players[0].hand.len());
    for (shown, card) in hand.iter().zip(&b.players[0].hand) {
        assert_eq!(shown["card_id"], json!(card.id));
        assert_eq!(shown["face"], json!(card.face));
    }
}

#[test]
fn tile_play_tracks_only_the_actors_instance_to_the_public_cell() {
    let mut b = board(3, Mode::Base, &mut Seeded(8));
    b.players[0].hand = vec![card("private-path-id", 220)];
    let before = b.deck.len();
    let events = perform(&mut b, "play_1", "(1,0) · 倒放");
    assert_eq!(b.deck.len(), before - 1);
    assert_eq!(
        b.tiles.last(),
        Some(&Tile {
            pos: Pos(1, 0),
            face: 220,
            flipped: true
        })
    );
    for (id, from) in [
        ("p1", BoardAnchor::instance("private-path-id")),
        ("p2", BoardAnchor::seat("p1")),
        ("spectator", BoardAnchor::seat("p1")),
    ] {
        let access = if id == "spectator" {
            ViewerAccess::Spectator
        } else {
            ViewerAccess::Player
        };
        let motion = presentation::project(&viewer(id, access), &visible(&events, id)).unwrap();
        assert_eq!(motion.cues.len(), 1);
        let cue = &motion.cues[0];
        assert_eq!(cue.from, Some(from));
        assert_eq!(cue.to, Some(BoardAnchor::instance("cell:1,0")));
        assert_eq!(cue.face, Some(CardFace::Up));
        assert_eq!(
            serde_json::to_value(&cue.subject).unwrap()["asset_id"],
            "f220_r"
        );
        if id != "p1" {
            assert!(
                !serde_json::to_string(&motion)
                    .unwrap()
                    .contains("private-path-id")
            );
        }
    }
    // 全局画面获得该步完整的本人追踪事件，仍须从可见的席位飞出。
    for access in [
        ViewerAccess::AuthorizedSpectator,
        ViewerAccess::AuthorizedReplay,
    ] {
        let full_step = visible(&events, "p1");
        assert!(full_step.iter().any(|e| e.event_type == "tracked"));
        let global = presentation::project(&viewer("god", access), &full_step).unwrap();
        assert_eq!(global.cues[0].from, Some(BoardAnchor::seat("p1")));
        assert!(
            !serde_json::to_string(&global)
                .unwrap()
                .contains("private-path-id")
        );
    }
}

#[test]
fn fallback_finishes_three_rounds_reproducibly_in_all_boundary_sizes() {
    fn finish(count: usize, mode: Mode, seed: u64) -> Value {
        let mut rng = Seeded(seed);
        let mut b = board(count, mode, &mut rng);
        for _ in 0..380 {
            if let Some(result) = b.victory() {
                assert_eq!(b.round, 3);
                assert!(!result.winner_ids.is_empty());
                return serde_json::to_value(b).unwrap();
            }
            let action = b.fallback(b.actor()).expect("行动者有兜底动作");
            let op = b.resolve(b.actor(), &action).expect("兜底合法");
            b.apply(op, &mut rng).unwrap();
        }
        panic!("三轮对局应已收束");
    }
    for (count, mode) in [
        (3, Mode::Base),
        (10, Mode::Base),
        (2, Mode::Expansion),
        (12, Mode::Expansion),
    ] {
        assert_eq!(finish(count, mode, 100), finish(count, mode, 100));
    }
}

#[test]
fn port_hints_follow_legal_placements_and_ignore_hidden_goals() {
    let mut b = board(3, Mode::Base, &mut Seeded(5));
    b.players[0].hand = vec![card("my-road", 220)];
    let directions = |b:&Board| seat_view(b,0).private_state["hand"][0]["directions"].clone();
    let hints = directions(&b);
    let frontier = crate::mine::Mine::new(&b.tiles).borders();
    let placements = crate::mine::Mine::placements(&frontier, 220);
    for (i,flip) in [false,true].into_iter().enumerate() {
        assert_eq!(hints[i][1]==0, placements.iter().any(|t| t.flipped==flip));
    }
    b.goals.swap(0,1);
    assert_eq!(hints,directions(&b));
    let observer = b.project(viewer("viewer",ViewerAccess::Spectator));
    assert!(observer.private_state.get("hand").is_none());
}
#[test]
fn placement_form_keeps_wire_keys_and_displays_directions() {
    use crate::actions::{Choice, Move, Offer, Target};
    let tile = Tile { pos: Pos(-1, 2), face: START, flipped: true };
    let action = Offer {
        id: "play_2".into(), label: "手牌 2".into(), field: "to_2".into(), card_id: Some("r1-c2".into()),
        choices: vec![Choice { key: "(-1,2) · 倒放".into(), label: "".into(), op: Move::Play(1, Target::Tile(tile)) }],
    }.into_allowed();
    let props = &action.payload_schema["properties"];
    assert_eq!(props["card_id"]["oneOf"][0], json!({"const":"r1-c2","title":"手牌 2"}));
    assert_eq!(props["to_2"]["oneOf"][0], json!({"const":"(-1,2) · 倒放","title":"入口左1格下2格 · 倒放"}));
}
