use super::*;

fn offer(recommended: &[u16], collection: &[u16]) -> HandOffer {
    HandOffer {
        recommended: recommended.to_vec(),
        collection: collection.to_vec(),
        tutorial: false,
    }
}

const STARTERS: [u16; 6] = [0, 12, 15, 29, 46, 53];

/// openspec AS.555: Play on the hand as offered plays the recommended hand,
/// and back on Play backs out of the page.
#[test]
fn play_on_the_offer_is_the_recommended_hand_and_back_backs_out() {
    let mut e = HandEdit::new(offer(&[0, 12, 15, 29, 46], &STARTERS));
    assert_eq!(e.focus, HandFocus::Begin);
    assert_eq!(e.clone().input(TvInput::Back), Some(HandOutcome::BackOut));
    assert_eq!(
        e.input(TvInput::Activate),
        Some(HandOutcome::Play(HandChoice::Recommended))
    );
}

/// openspec AS.555: a slot changed through Custom plays as the player's own
/// hand, its new stone one the hand didn't hold, never a stone twice.
#[test]
fn a_slot_changed_plays_as_a_custom_hand_never_holding_a_stone_twice() {
    let mut e = HandEdit::new(offer(&[0, 12, 15, 29, 46], &STARTERS));
    assert!(e.can_custom());
    assert_eq!(e.input(TvInput::Move(CompassOctant::East)), None);
    assert_eq!(e.focus, HandFocus::Custom);
    assert_eq!(e.input(TvInput::Activate), None);
    assert_eq!(e.focus, HandFocus::Slot(0));
    // Slot 0's stone 0 forward: 12, 15, 29 and 46 are held, so 53.
    e.input(TvInput::Move(CompassOctant::North));
    assert_eq!(e.hand, [53, 12, 15, 29, 46]);
    // And back: past the held ones to 0 again.
    e.input(TvInput::Move(CompassOctant::South));
    assert_eq!(e.hand, [0, 12, 15, 29, 46]);
    e.input(TvInput::Move(CompassOctant::North));
    e.input(TvInput::Move(CompassOctant::East));
    assert_eq!(e.focus, HandFocus::Slot(1));
    e.input(TvInput::Activate);
    assert_eq!(e.focus, HandFocus::Begin);
    let out = e.input(TvInput::Activate);
    assert_eq!(
        out,
        Some(HandOutcome::Play(HandChoice::Custom(vec![
            53, 12, 15, 29, 46
        ])))
    );
    if let Some(HandOutcome::Play(HandChoice::Custom(h))) = out {
        assert!(card_game::hand_takes(&h, &STARTERS));
    }
}

/// openspec AS.555: with fewer than five stones collected (a first game's
/// five of stone 0) Custom isn't offered and the focus stays on Play.
#[test]
fn custom_isnt_offered_under_five_stones() {
    let mut e = HandEdit::new(offer(&[0, 0, 0, 0, 0], &[]));
    assert!(!e.can_custom());
    e.input(TvInput::Move(CompassOctant::East));
    assert_eq!(e.focus, HandFocus::Begin);
    assert_eq!(
        e.input(TvInput::Activate),
        Some(HandOutcome::Play(HandChoice::Recommended))
    );
}

/// openspec AS.555: the build-hand page's own rule, a hand of five
/// collected stones, none twice.
#[test]
fn a_custom_hand_takes_five_collected_stones_none_twice() {
    assert!(card_game::hand_takes(&[0, 12, 15, 29, 46], &STARTERS));
    assert!(!card_game::hand_takes(&[0, 0, 15, 29, 46], &STARTERS));
    assert!(!card_game::hand_takes(&[0, 12, 15, 29, 47], &STARTERS));
    assert!(!card_game::hand_takes(&[0, 12, 15, 29], &STARTERS));
}

/// openspec AS.555: a kid who presses nothing gets the hand played after
/// [`IDLE_PLAY`], not before.
#[test]
fn an_unpressed_hand_select_plays_after_the_idle_wait() {
    let open = Duration::from_secs(100);
    assert!(!idle_due(open, open + IDLE_PLAY - Duration::from_millis(1)));
    assert!(idle_due(open, open + IDLE_PLAY));
    assert!(!idle_due(open, open));
}

/// openspec AS.557: Start over a board brings the confirm up on No; it
/// stays while both hold, and goes once the level carries on or the board
/// does; Start with no board brings nothing.
#[test]
fn the_quit_confirm_comes_with_start_over_a_board_on_no() {
    assert_eq!(quit_shown(None, true, true), Some(QuitFocus::No));
    assert_eq!(
        quit_shown(Some(QuitFocus::Yes), true, true),
        Some(QuitFocus::Yes)
    );
    assert_eq!(quit_shown(Some(QuitFocus::Yes), true, false), None);
    assert_eq!(quit_shown(Some(QuitFocus::No), false, true), None);
    assert_eq!(quit_shown(None, false, true), None);
}

/// openspec AS.930: the quit is asked by the board player's own Start (the
/// walking pad's) alone: a second pad's Start over the board pauses the
/// level and asks no quit of the first kid's game; no pause, or the walking
/// pad gone (the controller message), asks none.
#[test]
fn only_the_walking_pads_start_asks_the_quit() {
    use crate::pad::Pause;
    assert!(asks_quit(Some(Pause::Start { by: 1 }), Some(1)));
    assert!(
        !asks_quit(Some(Pause::Start { by: 2 }), Some(1)),
        "another pad's"
    );
    assert!(!asks_quit(Some(Pause::Start { by: 1 }), None), "no walker");
    assert!(!asks_quit(Some(Pause::<u8>::NoPad), Some(1)));
    assert!(!asks_quit(None, Some(1u8)));
}

/// openspec AS.581: a stone's picture, in the hand select's slots and on the
/// loot panel, draws its interface image the right way up (the interface's
/// images run bottom row first), at its template's size times the scale.
#[test]
fn a_stones_picture_draws_upright_at_its_size() {
    let p = crate::completion::Piece {
        image: Handle::default(),
        size: Vec2::new(40.0, 50.0),
    };
    for scale in [1.0, 2.0] {
        let (node, image) = stone_picture(&p, scale);
        assert!(image.flip_y, "upright at {scale}");
        assert_eq!(node.width, px(40.0 * UNIT * scale));
        assert_eq!(node.height, px(50.0 * UNIT * scale));
    }
}

/// openspec AS.581: the buttons' disc art and the score boxes' caps draw
/// upright, the right cap mirrored across as well.
#[test]
fn the_buttons_and_score_caps_draw_upright() {
    let p = crate::completion::Piece {
        image: Handle::default(),
        size: Vec2::new(120.0, 30.0),
    };
    let (node, image) = button_art(&p);
    assert!(image.flip_y, "a button upright");
    assert_eq!(node.width, px(120.0 * UNIT));
    for mirrored in [false, true] {
        let (_, cap) = score_cap(&p, 88.0, Color::WHITE, mirrored);
        assert!(cap.flip_y, "a cap upright");
        assert_eq!(cap.flip_x, mirrored);
    }
}

/// openspec AS.875, AS.879: the strip asks over a finished board and at a
/// tutorial stop that waits on the accept: after a loss its two choices (A
/// again, B leave), after a win and at each such stop A alone; nothing
/// mid-game, at a timed stop or with no board.
#[test]
fn the_end_of_game_strip_asks_only_over_a_finished_board() {
    use crate::pad::Face;
    assert_eq!(game_over(Some("lost")), Some(Strip::Lost));
    assert_eq!(game_over(Some("won")), Some(Strip::Won));
    // The tutorial's stops by the names its manager gives them.
    for b in [
        "wait for tutorial - stone intro",
        "wait for tutorial - board intro",
        "wait for tutorial - goal of game",
        "wait for tutorial - opponent plays first",
        "wait for tutorial - explain strengths",
        "tutorial 2 - explain board blockers",
        "tutorial 3 - explain elemental spaces",
    ] {
        assert_eq!(game_over(Some(b)), Some(Strip::Tutorial), "{b}");
    }
    let faces = |s| choices(s).iter().map(|(f, _)| *f).collect::<Vec<Face>>();
    assert_eq!(faces(Strip::Lost), [Face::South, Face::East]);
    assert_eq!(faces(Strip::Won), [Face::South]);
    assert_eq!(faces(Strip::Tutorial), [Face::South]);
    for b in [
        None,
        Some("player turn - wait for player card selection"),
        Some("check for winner"),
        Some("delay after updating score header"),
        Some("tutorial setup"),
        // The two stops that go on by themselves ask nothing (as-cards-first).
        Some("wait for tutorial - wait for turn intro"),
        Some("wait for tutorial - wait for hand explanation"),
    ] {
        assert_eq!(game_over(b), None, "{b:?}");
    }
    assert_ne!(PLAY_AGAIN, LEAVE);
}

/// An app over the screens' `show`, the TV's pen with no disc art.
fn show_app() -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        bevy::asset::AssetPlugin::default(),
        bevy::image::ImagePlugin::default(),
    ));
    let stars =
        crate::starfield::Sprites::new(&mut app.world_mut().resource_mut::<Assets<Image>>());
    app.insert_resource(TvAssets {
        font: Handle::default(),
        qr: None,
        stars,
    })
    .insert_resource(TvTheme::default())
    .init_resource::<CardScreens>()
    .init_resource::<CardRead>()
    .add_message::<Redrawn>()
    .add_systems(Update, show);
    app
}

/// The board's read at `behaviour` with the tutorial's line `line` up.
fn at_stop(app: &mut App, behaviour: &str, line: Option<&str>) {
    let mut read = app.world_mut().resource_mut::<CardRead>();
    read.board = true;
    read.pick = Some(card_game::BoardRead {
        behaviour: Some(behaviour.to_owned()),
        ..Default::default()
    });
    read.tutorial = line.map(str::to_owned);
}

/// openspec AS.877: a tutorial stop's line is drawn on the screen's own
/// root at the left, clear of the board (as-cards-first's f4: a child of the
/// strip's root at the bottom put it under the screen); a timed stop draws
/// the line with no strip; no line, no box.
#[test]
fn a_tutorial_stops_line_draws_at_the_screens_left() {
    let mut app = show_app();
    at_stop(
        &mut app,
        "wait for tutorial - board intro",
        Some("Stones go on squares"),
    );
    app.update();
    let world = app.world_mut();
    let mut q = world.query::<(Entity, &CardScreenRoot, &Node, Option<&ChildOf>)>();
    let all: Vec<(Entity, &'static str, Node, Option<Entity>)> = q
        .iter(world)
        .map(|(e, r, n, p)| (e, r.0, n.clone(), p.map(ChildOf::parent)))
        .collect();
    let over = all
        .iter()
        .find(|r| r.1 == "over")
        .expect("the strip's root");
    assert_eq!(
        (over.2.top, over.2.height),
        (px(0), percent(100)),
        "the whole screen"
    );
    let line = all
        .iter()
        .find(|r| r.1 == "tutorial line")
        .expect("the line's box");
    assert_eq!(line.3, Some(over.0), "on the screen's root");
    assert_eq!(
        (line.2.left, line.2.top),
        (px(TUTORIAL_LEFT), px(TUTORIAL_TOP))
    );
    let mut texts = world.query::<&Text>();
    assert!(
        texts.iter(world).any(|t| t.0 == "Stones go on squares"),
        "its words"
    );
    // A timed stop: the line, no strip's choices.
    at_stop(
        &mut app,
        "wait for tutorial - wait for hand explanation",
        Some("Pick one"),
    );
    app.update();
    let world = app.world_mut();
    let mut texts = world.query::<&Text>();
    let words: Vec<String> = texts.iter(world).map(|t| t.0.clone()).collect();
    assert!(words.iter().any(|w| w == "Pick one"), "{words:?}");
    assert!(
        !words.iter().any(|w| w == crate::collected_box::CONTINUE),
        "{words:?}"
    );
    // Mid-turn with no box up: nothing.
    at_stop(
        &mut app,
        "player turn - wait for player card selection",
        None,
    );
    app.update();
    let world = app.world_mut();
    let mut roots = world.query::<&CardScreenRoot>();
    assert!(
        !roots
            .iter(world)
            .any(|r| r.0 == "tutorial line" || r.0 == "over"),
        "nothing drawn"
    );
}

/// openspec AS.934: B at the card game's quit confirm is No, the board
/// player's alone (the confirm is the walking pad's, AS.930): another pad's
/// B leaves it up; the walking pad's B (or a Back no pad made: Esc, a
/// posted press) answers No, the level going on.
#[test]
fn the_quit_confirm_takes_the_board_players_b_as_no() {
    assert!(back_is_walkers(Some(1), &[1]));
    assert!(back_is_walkers(Some(1), &[2, 1]), "both at once");
    assert!(!back_is_walkers(Some(1), &[2]), "another pad's");
    assert!(back_is_walkers(Some(1u8), &[]), "Esc or a posted press");
    assert!(!back_is_walkers(None, &[2u8]), "no walker");

    let mut app = App::new();
    app.init_resource::<CardScreensOpen>()
        .init_resource::<CardScreens>()
        .init_resource::<CardAsk>()
        .init_resource::<LevelPads>()
        .init_resource::<Time<Real>>()
        .add_message::<TvInput>()
        .add_systems(Update, presses);
    let walker = app.world_mut().spawn(Gamepad::default()).id();
    let other = app.world_mut().spawn(Gamepad::default()).id();
    {
        let mut pads = app.world_mut().resource_mut::<LevelPads>();
        pads.show();
        let frame = |id| crate::pad::PadFrame {
            id,
            stick: Vec2::ZERO,
            pressed: Vec::new(),
            held: [false; 4],
            shoulders: [false; 4],
            right: Vec2::ZERO,
            clicks: [false; 2],
        };
        pads.seat_mut()
            .unwrap()
            .step(&[frame(walker), frame(other)]);
        assert_eq!(pads.seat().unwrap().walking(), Some(walker));
    }
    app.world_mut().resource_mut::<CardScreensOpen>().0 = true;
    app.world_mut().resource_mut::<CardScreens>().quit = Some(QuitFocus::No);
    let back_by = |app: &mut App, pad: Entity| {
        for e in [walker, other] {
            app.world_mut()
                .get_mut::<Gamepad>(e)
                .unwrap()
                .digital_mut()
                .clear();
        }
        app.world_mut()
            .get_mut::<Gamepad>(pad)
            .unwrap()
            .digital_mut()
            .press(GamepadButton::East);
        app.world_mut().write_message(TvInput::Back);
        app.update();
    };
    back_by(&mut app, other);
    assert_eq!(
        app.world().resource::<CardScreens>().quit,
        Some(QuitFocus::No),
        "another pad's B leaves it up"
    );
    assert!(app.world().resource::<CardScreens>().answered.is_empty());
    back_by(&mut app, walker);
    assert_eq!(app.world().resource::<CardScreens>().quit, None);
    assert!(!app.world().resource::<CardAsk>().quit, "no, not quit");
    assert_eq!(app.world().resource::<CardScreens>().answered, ["quit: no"]);
}

/// openspec AS.911: the hand select's names are read once an offer, each
/// stone it can deal once (the recommended hand first, then the
/// collection), an unread name left out; the focused slot's stone is named
/// while the hand is being changed, nothing on Play or Custom.
#[test]
fn the_hand_select_names_the_focused_slots_stone() {
    let o = offer(&[3, 1, 2, 4, 5], &[1, 2, 3, 4, 5, 6, 6]);
    let names = offer_names(Some(&o), |s| (s != 4).then(|| format!("stone {s}")));
    let read: Vec<u16> = names.iter().map(|(s, _)| *s).collect();
    assert_eq!(read, [3, 1, 2, 5, 6], "each once, the unread one out");
    assert!(offer_names(None, |s| Some(s.to_string())).is_empty());
    let read = CardRead {
        names,
        ..Default::default()
    };
    let mut edit = HandEdit::new(o);
    assert_eq!(focused_name(&edit, &read), None, "on Play");
    edit.focus = HandFocus::Custom;
    assert_eq!(focused_name(&edit, &read), None, "on Custom");
    edit.focus = HandFocus::Slot(1);
    assert_eq!(focused_name(&edit, &read).as_deref(), Some("stone 1"));
    edit.focus = HandFocus::Slot(3);
    assert_eq!(focused_name(&edit, &read), None, "its name unread");
    edit.focus = HandFocus::Slot(0);
    assert_eq!(focused_name(&edit, &read).as_deref(), Some("stone 3"));
}

/// openspec AS.911: while the board's name box is up over a landing stone,
/// its words are drawn in a box at the top of the screen, mid-turn, with
/// no strip; with no box up, none.
#[test]
fn a_landing_stones_name_draws_at_the_top() {
    let mut app = show_app();
    at_stop(&mut app, "general turn - wait for card placement", None);
    app.world_mut().resource_mut::<CardRead>().stone_name = Some("The test's stone".into());
    app.update();
    let world = app.world_mut();
    let mut q = world.query::<(&CardScreenRoot, &Node)>();
    let boxes: Vec<(&'static str, Node)> = q.iter(world).map(|(r, n)| (r.0, n.clone())).collect();
    let name = boxes
        .iter()
        .find(|b| b.0 == "stone name")
        .expect("the name's box");
    assert_eq!((name.1.top, name.1.width), (px(NAME_TOP), percent(100)));
    let mut texts = world.query::<&Text>();
    let words: Vec<String> = texts.iter(world).map(|t| t.0.clone()).collect();
    assert!(words.iter().any(|w| w == "The test's stone"), "{words:?}");
    assert!(
        !words.iter().any(|w| w == crate::collected_box::CONTINUE),
        "no strip mid-turn: {words:?}"
    );
    app.world_mut().resource_mut::<CardRead>().stone_name = None;
    app.update();
    let world = app.world_mut();
    let mut roots = world.query::<&CardScreenRoot>();
    assert!(
        roots.iter(world).all(|r| r.0 != "stone name"),
        "gone with its box"
    );
}

/// A run of no scripts of its own (`yes_no`'s tests' run): no board's
/// controller anywhere.
fn a_run() -> ScriptRuntime {
    use std::sync::Arc;

    use guac_formats::igz::Igz;
    use guac_formats::script::{Graph, builder};
    use guac_script::{Config, Generator, Mode, Program, Role, Unit, Vm};
    let bytes = builder::ui_containers();
    let igz = Igz::parse(&bytes).unwrap();
    let graph = Graph::read(&igz).unwrap();
    let unit = Unit {
        name: "global",
        role: Role::Other,
        igz: &igz,
        graph: &graph,
    };
    let program = Arc::new(Program::link(&[unit]).unwrap());
    ScriptRuntime {
        vm: Vm::new(program, Config::new(Mode::Strict)),
        generator: Generator::seeded(1),
        player_loop: Default::default(),
        steps: 0,
        stopped: Vec::new(),
        entry_stopped: None,
    }
}

/// openspec AS.876: after the scripts' step the screens' read takes the
/// board again, so a board its own step took down (its controller out of
/// play) reads down before the camera draws the frame; a run that plays no
/// game is left alone.
#[test]
fn the_board_is_read_again_after_the_step() {
    for plays in [true, false] {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<CardAsk>()
            .init_resource::<CardRead>()
            .add_systems(Update, answer_and_read);
        let mut world = ScriptWorld::new(
            &guacamole::scripts::Files::default(),
            &std::collections::HashMap::new(),
            [1, 2, 3, 4, 5, 6, 7],
        );
        if plays {
            world.card_streams.play_games();
        }
        world.card_streams.set_board_up(true);
        app.insert_resource(world).insert_resource(a_run());
        app.update();
        assert_eq!(
            app.world()
                .resource::<ScriptWorld>()
                .card_streams
                .board_up(),
            !plays,
            "plays games: {plays}"
        );
    }
}

/// openspec AS.1321 (chotchki's playtest of 2026-11-29, capture
/// `2026-11-29T20-26-40.587Z-pad`: a line through each score box): laid
/// out at the TV's 2560 by 1440, each box's tile reaches under both its
/// caps by a whole pixel or more, so no pixel between them shows what's
/// behind, however each node's edge rounds.
#[test]
fn a_score_boxs_tile_runs_under_its_caps_at_the_tvs_scale() {
    use crate::test_support::tv::portal_app_scaled;
    use guac_server::config::WindowMode;
    // openspec AS.1321: his TV's window was 2560 by 1440 at scale factor 2
    // (UiScale 2/3), where the caps stood 2 px short of the tile top and
    // bottom; the offscreen shots are scale factor 1. AS.2050: his window of
    // 2026-12-04, 1561 by 939 at 2, and the same pixels at 1.
    for (w, h, sf, scores) in [
        (2560, 1440, 1.0),
        (1920, 1080, 1.0),
        (3840, 2160, 1.0),
        (2560, 1440, 2.0),
        (3840, 2160, 2.0),
        (1920, 1080, 2.0),
        (2880, 1620, 1.5),
        (1561, 939, 2.0),
        (3122, 1878, 1.0),
        (1561, 939, 1.0),
        (1280, 720, 1.0),
        (2560, 1080, 1.0),
        (3440, 1440, 1.0),
        (7680, 3240, 1.0),
    ]
    .into_iter()
    // AS.2050's review: 720, 21:9 and his first frame's 7680 by 3240
    // too, one digit a box and two.
    .flat_map(|(w, h, sf)| [(w, h, sf, (3, 2)), (w, h, sf, (12, 10))])
    {
        let mut app = portal_app_scaled(w, h, sf, WindowMode::Tv, Default::default());
        let piece = |x: f32, y: f32| crate::completion::Piece {
            image: Handle::default(),
            size: Vec2::new(x, y),
        };
        let art = CardArt {
            hand: None,
            score: Some(crate::completion::Art::for_tests(
                [
                    (SCORE_CAP, piece(16.0, 44.0)),
                    (SCORE_TILE, piece(1.0, 44.0)),
                ]
                .into_iter()
                .collect(),
            )),
            prompt: None,
            report: None,
        };
        let pen = {
            let world = app.world();
            Pen::new(world.resource::<TvAssets>(), world.resource::<TvTheme>())
        };
        {
            let mut commands = app.world_mut().commands();
            spawn_score(&mut commands, &pen, &art, scores);
        }
        for _ in 0..3 {
            app.update();
        }
        let world = app.world_mut();
        // openspec AS.2050 (point 23 of the 2026-12-04 playtest): every
        // piece's image fills its node; `Auto` fits a cap's 32 by 87 texture
        // inside its 32 by 88 node, drawn short of the tile top and bottom.
        let mut modes = world.query::<(&ScorePiece, &ImageNode)>();
        let drawn: Vec<_> = modes
            .iter(world)
            .map(|(p, i)| (p.cap, i.image_mode.clone()))
            .collect();
        assert_eq!(drawn.len(), 6, "every piece an image at {w} x{sf}");
        for (cap, mode) in drawn {
            assert!(
                matches!(mode, NodeImageMode::Stretch),
                "a {} drawn {mode:?}, not stretched to its node, at {w} x{sf}",
                if cap { "cap" } else { "tile" }
            );
        }
        let mut q = world.query::<(&ScorePiece, &ComputedNode, &UiGlobalTransform)>();
        // Left, right, top, bottom in physical px.
        let mut pieces: Vec<(bool, [f32; 4])> = q
            .iter(world)
            .map(|(p, n, t)| {
                let c = t.translation;
                let half = n.size() / 2.0;
                (
                    p.cap,
                    [c.x - half.x, c.x + half.x, c.y - half.y, c.y + half.y],
                )
            })
            .collect();
        pieces.sort_by(|a, b| a.1[0].total_cmp(&b.1[0]));
        assert_eq!(
            pieces.len(),
            6,
            "two boxes of three at {w} x{sf}: {pieces:?}"
        );
        for b in pieces.chunks(3) {
            let [(true, lc), (false, t), (true, rc)] = [b[0], b[1], b[2]] else {
                panic!("cap, tile, cap at {w} x{sf}: {b:?}");
            };
            assert!(
                t[0] <= lc[1] - 1.0,
                "under the left cap by a pixel at {w} x{sf}: {b:?}"
            );
            assert!(
                t[1] >= rc[0] + 1.0,
                "under the right cap by a pixel at {w} x{sf}: {b:?}"
            );
            for c in [lc, rc] {
                assert_eq!(
                    (c[2], c[3]),
                    (t[2], t[3]),
                    "a cap's top and bottom are the tile's at {w} x{sf}: {b:?}"
                );
                assert_eq!(c[2], c[2].round(), "on a whole pixel at {w} x{sf}: {b:?}");
                assert_eq!(c[3], c[3].round(), "on a whole pixel at {w} x{sf}: {b:?}");
            }
        }
    }
}

/// openspec AS.1322 and AS.1370 (capture `2026-11-29T19-55-36.823Z-pad`:
/// bare stones at the pick): a stone as the 2D sprites' `CardGame UI -
/// Create Card Sprite` lays it out: the tile at the back scale, the picture
/// centred at its own size, the badge at the tile's bottom left, a pip
/// strip for each edge's strength turned to face out; the picture bare
/// where the record holds no tile.
#[test]
fn a_stone_stands_on_its_tile_with_its_pips_and_badge() {
    let l = stone_layout(256.0, 128.0, Vec2::new(256.0, 37.0));
    let close = |a: f32, b: f32| (a - b).abs() < 0.01;
    // The tile 151 units, the strips standing 18.3 out of each edge.
    assert!(close(l.back, 151.04), "{l:?}");
    assert!(close(l.back_at, 18.29), "{l:?}");
    assert!(close(l.side, 187.62), "{l:?}");
    assert!(close(l.picture_at, (l.side - 128.0) / 2.0), "{l:?}");
    assert!(close(l.badge_at.x, l.back_at) && close(l.badge_at.y + BADGE, l.back_at + l.back));
    // Each strip's inner edge over the tile by the pip offset.
    let [n, e, so, w] = l.pips;
    assert!(close(n.0.y + l.pip.y / 2.0, l.back_at + PIP_OFFSET) && n.1 == 0.0);
    assert!(close(e.0.x - l.pip.y / 2.0, l.back_at + l.back - PIP_OFFSET) && e.1 == 90.0);
    assert!(close(so.0.y - l.pip.y / 2.0, l.back_at + l.back - PIP_OFFSET) && so.1 == 180.0);
    assert!(close(w.0.x + l.pip.y / 2.0, l.back_at + PIP_OFFSET) && w.1 == 270.0);

    let piece = |x: f32, y: f32| crate::completion::Piece {
        image: Handle::default(),
        size: Vec2::new(x, y),
    };
    let mut pieces: std::collections::HashMap<&'static str, crate::completion::Piece> =
        [(STONE_TILE, piece(256.0, 256.0))].into_iter().collect();
    // Only the strips and badge this stone uses: one taken by the wrong
    // strength or element draws nothing and fails below.
    for name in ["CardArt_Pip1", "CardArt_Pip2", "CardArt_Pip4"] {
        pieces.insert(name, piece(256.0, 37.0));
    }
    pieces.insert("CardArt_ElementalIcon_(05)", piece(64.0, 64.0));
    let art = crate::completion::Art::for_tests(pieces);
    let p = piece(128.0, 128.0);
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    let look = card_game::StoneLook {
        strengths: [2, 0, 4, 1],
        element: Some(5),
    };
    let root = app.world_mut().spawn(Node::default()).id();
    app.world_mut().commands().entity(root).with_children(|r| {
        stone_on_tile(r, Some(&art), &p, 1.0, Some(look));
        stone_on_tile(r, None, &p, 1.0, Some(look));
    });
    app.update();
    let world = app.world_mut();
    let kids = world.get::<Children>(root).unwrap().to_vec();
    let stone = kids[0];
    assert!(world.get::<StoneTile>(stone).is_some());
    // The whole stone in the bare picture's place.
    assert_eq!(world.get::<Node>(stone).unwrap().width, px(256.0));
    let f = 256.0 / l.side;
    let mut got: Vec<(StonePiece, Node, f32)> = world
        .get::<Children>(stone)
        .unwrap()
        .to_vec()
        .into_iter()
        .map(|c| {
            let turn = world
                .get::<UiTransform>(c)
                .map_or(0.0, |t| t.rotation.as_degrees());
            (
                *world.get::<StonePiece>(c).unwrap(),
                world.get::<Node>(c).unwrap().clone(),
                turn,
            )
        })
        .collect();
    got.sort_by_key(|(p, _, _)| format!("{p:?}"));
    let kinds: Vec<StonePiece> = got.iter().map(|g| g.0).collect();
    assert_eq!(
        kinds,
        vec![
            StonePiece::Badge(5),
            StonePiece::Picture,
            StonePiece::Pips(0, 2),
            StonePiece::Pips(2, 4),
            StonePiece::Pips(3, 1),
            StonePiece::Tile,
        ],
        "a strip for each edge with a strength, none for the east's 0"
    );
    let near = |v: Val, want: f32| matches!(v, Val::Px(x) if (x - want).abs() < 0.01);
    for (kind, node, turn) in &got {
        match kind {
            StonePiece::Tile => {
                assert!(near(node.left, l.back_at * f) && near(node.width, l.back * f))
            }
            StonePiece::Picture => {
                assert!(near(node.width, 128.0 * f) && near(node.left, l.picture_at * f))
            }
            StonePiece::Badge(_) => {
                assert!(near(node.width, BADGE * f) && near(node.top, l.badge_at.y * f))
            }
            StonePiece::Pips(edge, _) => {
                let (c, t) = l.pips[*edge as usize];
                assert!(
                    near(node.left, (c.x - l.pip.x / 2.0) * f),
                    "{kind:?} {node:?}"
                );
                assert!(
                    near(node.top, (c.y - l.pip.y / 2.0) * f),
                    "{kind:?} {node:?}"
                );
                let off = (turn - t).rem_euclid(360.0);
                assert!(off < 0.01 || off > 359.99, "{kind:?} {turn}");
            }
        }
    }
    let bare = kids[1];
    assert!(world.get::<StoneTile>(bare).is_none(), "no tile, bare");
    assert_eq!(world.get::<Node>(bare).unwrap().width, px(256.0));
}

/// The words drawn and the card screens' roots up, after a frame.
fn drawn(app: &mut App) -> (Vec<String>, Vec<&'static str>) {
    app.update();
    let world = app.world_mut();
    let mut texts = world.query::<&Text>();
    let words = texts.iter(world).map(|t| t.0.clone()).collect();
    let mut roots = world.query::<&CardScreenRoot>();
    (words, roots.iter(world).map(|r| r.0).collect())
}

/// openspec AS.1323 (chotchki's playtest of 2026-11-29, capture
/// `2026-11-29T20-28-43.168Z-pad`: the announcer's call at a win and no
/// banner): over a won board the board's own report is drawn as its stage
/// raises it, the bar first, its two lines from stage 6, the box from 7
/// and the score line in it from 9 (openspec AS.1520), the strip still under it; no report,
/// no banner.
#[test]
fn a_won_boards_report_raises_its_banner_by_its_stages() {
    let mut app = show_app();
    at_stop(&mut app, "won", None);
    let (words, roots) = drawn(&mut app);
    assert!(!roots.contains(&"report"), "no report yet: {roots:?}");
    assert!(words.iter().any(|w| w == crate::collected_box::CONTINUE));
    let report = |stage| ReportShown {
        won: true,
        stage,
        line: Some("Test won".into()),
        name: Some("Test pirate".into()),
        score: Some("Test 5 : 4".into()),
    };
    app.world_mut().resource_mut::<CardRead>().report = Some(report(1));
    let (words, roots) = drawn(&mut app);
    assert!(roots.contains(&"report bar"), "{roots:?}");
    assert!(
        !words.iter().any(|w| w == "Test won"),
        "lines wait: {words:?}"
    );
    assert!(!roots.contains(&"report box"));
    // Branch 5 spawns the lines and moves the stage on (openspec AS.1520):
    // at 5 its wait still runs.
    app.world_mut().resource_mut::<CardRead>().report = Some(report(5));
    let (words, _) = drawn(&mut app);
    assert!(!words.iter().any(|w| w == "Test won"), "{words:?}");
    app.world_mut().resource_mut::<CardRead>().report = Some(report(6));
    let (words, roots) = drawn(&mut app);
    assert!(words.iter().any(|w| w == "Test won") && words.iter().any(|w| w == "Test pirate"));
    assert!(!roots.contains(&"report box"), "{roots:?}");
    app.world_mut().resource_mut::<CardRead>().report = Some(report(7));
    let (_, roots) = drawn(&mut app);
    assert!(roots.contains(&"report box") && !roots.contains(&"report score"));
    app.world_mut().resource_mut::<CardRead>().report = Some(report(8));
    let (_, roots) = drawn(&mut app);
    assert!(!roots.contains(&"report score"), "{roots:?}");
    app.world_mut().resource_mut::<CardRead>().report = Some(report(9));
    let (words, roots) = drawn(&mut app);
    assert!(roots.contains(&"report score"), "{roots:?}");
    assert!(
        words.iter().any(|w| w == crate::collected_box::CONTINUE),
        "the strip: {words:?}"
    );
    app.world_mut().resource_mut::<CardRead>().report = None;
    let (_, roots) = drawn(&mut app);
    assert!(!roots.contains(&"report"), "gone with its reporter");
}

/// openspec AS.1324 (capture `2026-11-29T19-58-05.194Z-pad`: a box of two
/// letters and Continue after a game): the coins' report draws the total
/// counting up and the gain, never its title (the reporter's default
/// string, which the coins' layout never shows).
#[test]
fn the_coins_report_draws_its_count_not_its_title() {
    let mut app = show_app();
    let coins = |stage| card_game::CoinCounts {
        start: 120,
        gained: 35,
        stage,
    };
    let loot = |stage| LootShown {
        coins_title: Some("ZZ".into()),
        coins: Some(coins(stage)),
        waiting: true,
        ..Default::default()
    };
    app.world_mut().resource_mut::<CardRead>().loot = Some(loot(3));
    let (words, roots) = drawn(&mut app);
    assert!(roots.contains(&"coins"), "{roots:?}");
    assert!(!words.iter().any(|w| w == "ZZ"), "no title: {words:?}");
    assert!(roots.contains(&"coins total") && !roots.contains(&"coins gained"));
    app.world_mut().resource_mut::<CardRead>().loot = Some(loot(9));
    let (words, roots) = drawn(&mut app);
    assert!(roots.contains(&"coins gained"), "{roots:?}");
    assert!(!words.iter().any(|w| w == "ZZ"), "{words:?}");
    assert_eq!(coins(3).shown(), 120);
    assert_eq!(coins(7).shown(), 120, "counting");
    assert_eq!(coins(8).shown(), 155);
    assert!(!coins(6).gain_up() && coins(7).gain_up());
    // A gain of 0 (openspec AS.1520: a repeat win's empty reward tiers):
    // his total and the gain both, as the update shows them.
    app.world_mut().resource_mut::<CardRead>().loot = Some(LootShown {
        coins: Some(card_game::CoinCounts {
            start: 41,
            gained: 0,
            stage: 9,
        }),
        ..loot(9)
    });
    let (words, roots) = drawn(&mut app);
    assert!(
        roots.contains(&"coins total") && roots.contains(&"coins gained"),
        "{roots:?}"
    );
    assert!(words.iter().any(|w| w == "41"), "his total: {words:?}");
    // The reward card's title is drawn as before.
    app.world_mut().resource_mut::<CardRead>().loot = Some(LootShown {
        card_title: Some("Test collected".into()),
        ..loot(9)
    });
    let (words, _) = drawn(&mut app);
    assert!(words.iter().any(|w| w == "Test collected"), "{words:?}");
    assert!(!words.iter().any(|w| w == "ZZ"));
}

/// The physical rect (left, right, top, bottom) of every node `of` names,
/// and of every glyph (an image cut from an atlas) under it.
fn rects_of(world: &mut World, of: &'static str) -> (Vec<[f32; 4]>, Vec<[f32; 4]>) {
    let rect = |n: &ComputedNode, t: &UiGlobalTransform| {
        let (c, half) = (t.translation, n.size() / 2.0);
        [c.x - half.x, c.x + half.x, c.y - half.y, c.y + half.y]
    };
    let mut roots = world.query::<(Entity, &CardScreenRoot, &ComputedNode, &UiGlobalTransform)>();
    let named: Vec<(Entity, [f32; 4])> = roots
        .iter(world)
        .filter(|r| r.1.0 == of)
        .map(|(e, _, n, t)| (e, rect(n, t)))
        .collect();
    let mut glyphs = world.query::<(Entity, &ImageNode, &ComputedNode, &UiGlobalTransform)>();
    let mut parents = world.query::<&ChildOf>();
    let mut under = |world: &World, mut e: Entity, top: Entity| loop {
        if e == top {
            return true;
        }
        match parents.get(world, e) {
            Ok(p) => e = p.parent(),
            Err(_) => return false,
        }
    };
    let cut: Vec<(Entity, [f32; 4])> = glyphs
        .iter(world)
        .filter(|g| g.1.rect.is_some())
        .map(|(e, _, n, t)| (e, rect(n, t)))
        .collect();
    let inside = cut
        .into_iter()
        .filter(|(e, _)| named.iter().any(|(top, _)| under(world, *e, *top)))
        .map(|(_, r)| r)
        .collect();
    (named.into_iter().map(|(_, r)| r).collect(), inside)
}

/// openspec AS.1410 (the review's `t1`: the score line drawn through the
/// disc's bitmap font showed nothing in the report's box): laid out at the
/// TV's size, the board report's score line and lines and the coins'
/// numbers in the bitmap font each lay out a glyph a character, each glyph
/// with a size and inside its box.
#[test]
fn the_reports_bitmap_lines_lay_out_inside_their_boxes() {
    use crate::test_support::tv::portal_app_scaled;
    use guac_server::config::WindowMode;
    let mut app = portal_app_scaled(1920, 1080, 1.0, WindowMode::Tv, Default::default());
    let font = crate::completion::Art::for_tests_with_glyphs(
        std::collections::HashMap::new(),
        "TestwonpiraBx0123456789:+",
    );
    let art = CardArt {
        hand: None,
        score: None,
        prompt: Some(font),
        report: None,
    };
    let pen = {
        let world = app.world();
        Pen::new(world.resource::<TvAssets>(), world.resource::<TvTheme>())
    };
    let report = ReportShown {
        won: true,
        stage: 9,
        line: Some("Test won".into()),
        name: Some("Test pirate".into()),
        score: Some("Test 5 : 4".into()),
    };
    let coins = card_game::CoinCounts {
        start: 120,
        gained: 35,
        stage: 9,
    };
    {
        let mut commands = app.world_mut().commands();
        spawn_report(&mut commands, &pen, &art, &report);
        commands
            .spawn((Node::default(), CardScreenRoot("coins panel")))
            .with_children(|p| spawn_coins(p, &pen, &art, coins));
    }
    for _ in 0..3 {
        app.update();
    }
    let world = app.world_mut();
    // openspec AS.1520: the line and the name each where the update hangs
    // it, the name's glyphs wholly under the line's, their middles the
    // update's 32 units (64 px at the TV's 1080) apart.
    let (_, line) = rects_of(world, "report line");
    let (_, name) = rects_of(world, "report name");
    let mid = |g: &[[f32; 4]]| (g[0][2] + g[0][3]) / 2.0;
    let line_bottom = line.iter().map(|g| g[3]).fold(f32::MIN, f32::max);
    let name_top = name.iter().map(|g| g[2]).fold(f32::MAX, f32::min);
    assert!(
        name_top >= line_bottom,
        "the name under the line: {line:?} {name:?}"
    );
    assert!(
        (mid(&name) - mid(&line) - (REPORT_NAME_Y - REPORT_LINE_Y) * UNIT).abs() < 1.5,
        "{line:?} {name:?}"
    );
    let (boxes, _) = rects_of(world, "report box");
    let [bx] = boxes[..] else {
        panic!("one report box: {boxes:?}");
    };
    for (of, text, within) in [
        ("report score", "Test5:4", Some(bx)),
        ("report line", "Testwon", None),
        ("report name", "Testpirate", None),
        ("coins total", "155", None),
        ("coins gained", "+35", None),
    ] {
        let (named, glyphs) = rects_of(world, of);
        assert_eq!(named.len(), 1, "{of} drawn once: {named:?}");
        assert_eq!(
            glyphs.len(),
            text.len(),
            "{of}: a glyph a character: {glyphs:?}"
        );
        for g in &glyphs {
            assert!(
                g[1] - g[0] > 1.0 && g[3] - g[2] > 1.0,
                "{of}: a glyph laid out: {g:?}"
            );
            if let Some(b) = within {
                assert!(
                    g[0] >= b[0] && g[1] <= b[1] && g[2] >= b[2] && g[3] <= b[3],
                    "{of}: inside its box {b:?}: {g:?}"
                );
            }
        }
    }
}

/// openspec AS.1411 (chotchki's capture `2026-11-29T20-28-43.168Z-pad`: a
/// banner?): the report's pieces slide as `UI - Theatrical Report - Card
/// Game - Update` slides them, each from its stage's coming: the bar up from
/// below and settling, the lines in from the left (the name slower), the box
/// up and settling, the bar down again from stage 12.
#[test]
fn the_reports_pieces_slide_by_their_stages() {
    let mut clock = ReportClock::default();
    let at = |c: &ReportClock, p, t| report_offset(p, c, t);
    let near = |a: Vec2, b: Vec2| a.distance(b) < 0.01;
    clock.note(Some(0), 10.0);
    assert!(near(
        at(&clock, ReportPiece::Bar, 10.0),
        Vec2::new(0.0, 735.0)
    ));
    let mid = at(&clock, ReportPiece::Bar, 10.25).y;
    assert!(mid < 735.0 && mid > -15.0, "rising: {mid}");
    assert!(near(
        at(&clock, ReportPiece::Bar, 10.5),
        Vec2::new(0.0, -15.0)
    ));
    assert!(near(
        at(&clock, ReportPiece::Bar, 10.6),
        Vec2::new(0.0, 5.0)
    ));
    assert!(
        near(at(&clock, ReportPiece::Bar, 11.0), Vec2::ZERO),
        "at rest"
    );
    // Branch 4's wait (stage 5): the lines not spawned yet (openspec
    // AS.1520).
    clock.note(Some(5), 11.5);
    assert!(near(
        at(&clock, ReportPiece::Line, 11.9),
        Vec2::new(-900.0, 0.0)
    ));
    // The lines from stage 6, the name slower than the line.
    clock.note(Some(6), 12.0);
    assert!(near(
        at(&clock, ReportPiece::Line, 12.0),
        Vec2::new(-900.0, 0.0)
    ));
    assert!(near(at(&clock, ReportPiece::Line, 12.3), Vec2::ZERO));
    assert!(
        at(&clock, ReportPiece::Name, 12.3).x < -1.0,
        "the name still coming"
    );
    assert!(near(at(&clock, ReportPiece::Name, 12.7), Vec2::ZERO));
    // A later stage's respawn doesn't start them again.
    clock.note(Some(7), 13.0);
    assert!(near(at(&clock, ReportPiece::Line, 13.0), Vec2::ZERO));
    assert!(near(
        at(&clock, ReportPiece::Box, 13.0),
        Vec2::new(0.0, 985.0)
    ));
    assert!(near(
        at(&clock, ReportPiece::Box, 13.5),
        Vec2::new(0.0, -15.0)
    ));
    clock.note(Some(8), 13.6);
    assert!(near(at(&clock, ReportPiece::Box, 13.7), Vec2::ZERO));
    assert!(near(at(&clock, ReportPiece::Bar, 14.0), Vec2::ZERO));
    clock.note(Some(12), 20.0);
    assert!(
        near(at(&clock, ReportPiece::Bar, 20.5), Vec2::new(0.0, 1035.0)),
        "out"
    );
    // Gone: the clock starts again with the next report.
    clock.note(None, 30.0);
    assert!(clock.came.is_empty());
}

/// openspec AS.1411: the drawn report's pieces carry their slides (the bar
/// on the report's root, so all on it rides with it).
#[test]
fn the_drawn_reports_pieces_carry_their_slides() {
    let mut app = show_app();
    app.init_resource::<ReportClock>();
    at_stop(&mut app, "won", None);
    app.world_mut().resource_mut::<CardRead>().report = Some(ReportShown {
        won: true,
        stage: 8,
        line: Some("Test won".into()),
        name: Some("Test pirate".into()),
        score: Some("Test 5 : 4".into()),
    });
    app.update();
    let world = app.world_mut();
    let mut q = world.query::<(&ReportPiece, Option<&CardScreenRoot>)>();
    let mut got: Vec<(ReportPiece, Option<&'static str>)> =
        q.iter(world).map(|(p, r)| (*p, r.map(|r| r.0))).collect();
    got.sort_by_key(|g| g.0 as u8);
    assert_eq!(
        got,
        vec![
            (ReportPiece::Bar, Some("report")),
            (ReportPiece::Line, None),
            (ReportPiece::Name, None),
            (ReportPiece::Box, Some("report box")),
        ]
    );
}

/// openspec AS.2051 and AS.2059 (point 7 of chotchki's 2026-12-04 playtest,
/// capture `2026-12-05T03-49-07.677Z-pad`: the hand select's second button
/// a white bar with its word cut through, under it an empty gold box twice
/// its height): laid out at his window and at the TV's 1080, each button's
/// ring hugs its own button (the second's half-height bar no longer in a
/// ring of the first's height), focused or not, and each title carries its
/// drop shadow, down and right of it, at the layout's 32 points (64 design
/// px, inside the second bar's 100).
#[test]
fn the_hand_selects_buttons_each_sit_in_a_ring_of_their_own_size() {
    use crate::test_support::tv::portal_app_scaled;
    use guac_server::config::WindowMode;
    for (w, h, sf) in [(1561, 939, 2.0), (1920, 1080, 1.0), (3840, 2160, 1.0)] {
        for focus in [HandFocus::Begin, HandFocus::Custom] {
            let mut app = portal_app_scaled(w, h, sf, WindowMode::Tv, Default::default());
            let piece = |x: f32, y: f32| crate::completion::Piece {
                image: Handle::default(),
                size: Vec2::new(x, y),
            };
            // The record's two templates' sizes, in its units.
            let art = CardArt {
                hand: Some(crate::completion::Art::for_tests_with_glyphs(
                    [(BEGIN, piece(397.0, 102.0)), (CUSTOM, piece(370.0, 50.0))]
                        .into_iter()
                        .collect(),
                    &('A'..='z').collect::<String>(),
                )),
                score: None,
                prompt: None,
                report: None,
            };
            let pen = {
                let world = app.world();
                Pen::new(world.resource::<TvAssets>(), world.resource::<TvTheme>())
            };
            {
                let mut commands = app.world_mut().commands();
                spawn_hand(
                    &mut commands,
                    &pen,
                    &art,
                    (&[1, 2, 3, 4, 5], &[None, None, None, None, None]),
                    focus,
                    (true, None),
                );
            }
            for _ in 0..3 {
                app.update();
            }
            let world = app.world_mut();
            let k = world
                .query::<&ComputedNode>()
                .iter(world)
                .next()
                .map_or(1.0, |n| 1.0 / n.inverse_scale_factor());
            let row = world
                .query_filtered::<&Children, With<HandButtons>>()
                .single(world)
                .expect("one row of buttons")
                .to_vec();
            assert_eq!(row.len(), 2, "both buttons at {w} x{sf}");
            let mut heights = Vec::new();
            for ring in row {
                let ring_h = world.get::<ComputedNode>(ring).unwrap().size().y;
                let art_e = world.get::<Children>(ring).unwrap()[0];
                let art_h = world.get::<ComputedNode>(art_e).unwrap().size().y;
                // The ring's border and padding, 6 and 4 a side.
                assert!(
                    (ring_h - art_h - 20.0 * k).abs() <= 1.0,
                    "a ring {ring_h} round a button {art_h} at {w} x{sf}, {focus:?}"
                );
                heights.push(art_h);
            }
            assert!(
                (heights[0] / heights[1] - 102.0 / 50.0).abs() < 0.05,
                "each button its template's height: {heights:?} at {w} x{sf}"
            );
            // Each title over a shadow of itself, down and right.
            let shadows: Vec<_> = world
                .query_filtered::<(&ComputedNode, &UiGlobalTransform), With<LabelShadow>>()
                .iter(world)
                .map(|(n, t)| (n.size(), t.translation))
                .collect();
            assert_eq!(
                shadows.len(),
                2,
                "a shadow a title at {w} x{sf}: {shadows:?}"
            );
            for (size, _) in &shadows {
                assert!(
                    // 32 points, a unit each, 2 design px a unit.
                    size.x > 1.0 && (size.y - 64.0 * k).abs() <= 1.0,
                    "a title 64 design px high at {w} x{sf}: {shadows:?}"
                );
                assert!(
                    size.y < heights[1],
                    "a title inside the second bar: {shadows:?} {heights:?}"
                );
            }
        }
    }
}
