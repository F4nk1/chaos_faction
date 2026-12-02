use std::path::Path;

use chaos_faction_rs::app::session::{ClientSession, HostSession};
use chaos_faction_rs::core::events::SimEvent;
use chaos_faction_rs::core::input::{InputButtons, PlayerInput};
use chaos_faction_rs::core::map::{MapCatalog, WallDef};
use chaos_faction_rs::core::player::Appearance;
use chaos_faction_rs::core::rules::{
    CampaignCatalog, DeathmatchSubMode, FighterSlot, GameMode, MatchConfig,
};
use chaos_faction_rs::core::weapon::WeaponCatalog;
use chaos_faction_rs::core::world::WorldState;
use chaos_faction_rs::net::loopback::LoopbackTransport;
use chaos_faction_rs::net::NetTransport;
use chaos_faction_rs::render::animations::AnimationBank;

fn two_human_slots() -> Vec<FighterSlot> {
    vec![
        FighterSlot {
            name: "P1".into(),
            team: 1,
            is_ai: false,
            ai_level: 1,
            appearance: Appearance::from_character(15),
            custom_lives: None,
            owner_peer: Some(1),
        },
        FighterSlot {
            name: "P2".into(),
            team: 2,
            is_ai: false,
            ai_level: 1,
            appearance: Appearance::from_character(16),
            custom_lives: None,
            owner_peer: Some(2),
        },
    ]
}

#[test]
fn loads_all_hd_maps_weapons_animations_and_campaign() {
    let maps = MapCatalog::load_from_ron("assets/data/maps.ron").expect("maps.ron must parse");
    assert_eq!(maps.maps.len(), 15, "Expected all 15 official CF2 arenas");
    for m in &maps.maps {
        assert!(!m.platforms.is_empty(), "Map {} must have platforms", m.name);
        assert!(!m.spawns.is_empty(), "Map {} must have spawn points", m.name);
        let st = m.stage_layer.as_ref().expect("stage_layer must exist");
        assert!(
            Path::new(&st.path).exists(),
            "Stage PNG missing on disk: {}",
            st.path
        );
    }

    let weapons =
        WeaponCatalog::load_from_ron("assets/data/weapons.ron").expect("weapons.ron must parse");
    assert_eq!(weapons.weapons.len(), 45, "Expected all 45 CF2 weapons");
    // Tommy Gun (1) must have extracted hand grip matrices
    assert!(
        !weapons.get(1).unwrap().hand_grips.is_empty(),
        "Tommy Gun must include extracted custom hand grips"
    );

    let anims = AnimationBank::load_from_ron("assets/data/animations.ron")
        .expect("animations.ron must parse");
    assert!(
        anims.clips.len() >= 115,
        "Expected all ~118 DefineSprite_2326_p animation clips, got {}",
        anims.clips.len()
    );
    assert_eq!(anims.walk_lleg.len(), 23);

    let campaign =
        CampaignCatalog::load_from_ron("assets/data/campaign.ron").expect("campaign.ron must parse");
    assert_eq!(campaign.levels.len(), 15);
}

#[test]
fn physics_landing_jump_and_combat_knockback() {
    let maps = MapCatalog::fallback_test_catalog();
    let weapons = WeaponCatalog::fallback_test_catalog();
    let mut world = WorldState::new(
        MatchConfig::default(),
        maps.get(1).clone(),
        weapons,
        &two_human_slots(),
    );

    world.players[0].status.invincible_ticks = 0;
    world.players[1].status.invincible_ticks = 0;
    world.players[0].x = -20.0;
    world.players[0].y = 120.0;
    world.players[0].on_floor = true;
    world.players[0].plat_idx = Some(0);
    world.players[0].facing = 1.0;

    world.players[1].x = 18.0;
    world.players[1].y = 120.0;
    world.players[1].on_floor = true;
    world.players[1].plat_idx = Some(0);
    world.players[1].facing = -1.0;

    let punch_in = PlayerInput {
        tick: 1,
        buttons: InputButtons::PUNCH,
    };
    let mut hit_seen = false;
    for t in 0..14 {
        let inp = if t == 0 { Some(punch_in) } else { None };
        let evs = world.step(&[inp, None]);
        if evs.iter().any(|e| matches!(e, SimEvent::Hit { .. })) {
            hit_seen = true;
        }
    }
    assert!(hit_seen, "P1 punch must register Hit event on P2");
    assert!(world.players[1].health < 100.0);
    assert!(world.players[1].x > 18.0);
}

#[test]
fn secondary_weapon_attack_and_footless_kick_rules() {
    let maps = MapCatalog::fallback_test_catalog();
    let weapons = WeaponCatalog::fallback_test_catalog();
    let mut slots = two_human_slots();
    // P2 is Spectre (character 12 -> footless!)
    slots[1].appearance = Appearance::from_character(12);
    assert!(!slots[1].appearance.has_feet(), "Spectre must default to footless");

    let mut world = WorldState::new(MatchConfig::default(), maps.get(1).clone(), weapons, &slots);
    for i in 0..2 {
        world.players[i].status.invincible_ticks = 0;
        world.players[i].y = 120.0;
        world.players[i].on_floor = true;
        world.players[i].plat_idx = Some(0);
    }
    world.players[0].x = -120.0;
    world.players[0].facing = 1.0;
    world.players[0].weapon_id = 6; // Trident (Z = stab, X = throw!)
    world.players[0].ammo = 5;

    // P1 presses X (KICK -> secondary throw!), P2 presses X (footless kick -> ignored!)
    for t in 0..8u32 {
        let p1_in = if t == 0 {
            Some(PlayerInput {
                tick: t,
                buttons: InputButtons::KICK,
            })
        } else {
            None
        };
        let p2_in = if t == 0 {
            Some(PlayerInput {
                tick: t,
                buttons: InputButtons::KICK,
            })
        } else {
            None
        };
        world.step(&[p1_in, p2_in]);
        if t == 1 {
            assert!(
                !world.players[1].is_attacking(),
                "Footless Spectre must not enter kick attack state"
            );
        }
    }
    assert_eq!(
        world.projectiles.len(),
        1,
        "Trident secondary attack (X) must spawn thrown trident projectile"
    );
    assert_eq!(
        world.players[0].weapon_id, 0,
        "Throwing Trident must consume the weapon"
    );
}

#[test]
fn duck_shield_blocks_attack_and_drains_shield() {
    let maps = MapCatalog::fallback_test_catalog();
    let weapons = WeaponCatalog::fallback_test_catalog();
    let mut world = WorldState::new(
        MatchConfig::default(),
        maps.get(1).clone(),
        weapons,
        &two_human_slots(),
    );

    for (i, x) in [(-20.0, 1.0), (16.0, -1.0)].iter().enumerate() {
        world.players[i].status.invincible_ticks = 0;
        world.players[i].x = x.0;
        world.players[i].y = 120.0;
        world.players[i].on_floor = true;
        world.players[i].plat_idx = Some(0);
        world.players[i].facing = x.1;
    }

    let mut blocked = false;
    for t in 0..14u32 {
        let p1_in = if t == 1 {
            Some(PlayerInput {
                tick: t,
                buttons: InputButtons::PUNCH,
            })
        } else {
            None
        };
        let p2_in = Some(PlayerInput {
            tick: t,
            buttons: InputButtons::DOWN,
        });
        let evs = world.step(&[p1_in, p2_in]);
        if evs.iter().any(|e| matches!(e, SimEvent::ShieldBlock { .. })) {
            blocked = true;
        }
    }

    assert!(blocked);
    assert_eq!(world.players[1].health, 100.0);
    assert!(world.players[1].shield < 95.0);
}

#[test]
fn hitscan_weapon_respects_wall_occlusion() {
    let maps = MapCatalog::fallback_test_catalog();
    let weapons = WeaponCatalog::fallback_test_catalog();
    let mut map = maps.get(1).clone();
    map.walls.push(WallDef {
        x: 0.0,
        y: 80.0,
        width: 30.0,
        height: 120.0,
    });

    let mut world = WorldState::new(MatchConfig::default(), map, weapons, &two_human_slots());
    for i in 0..2 {
        world.players[i].status.invincible_ticks = 0;
        world.players[i].y = 120.0;
        world.players[i].on_floor = true;
        world.players[i].plat_idx = Some(0);
    }
    world.players[0].x = -120.0;
    world.players[0].facing = 1.0;
    world.players[0].weapon_id = 1;
    world.players[0].ammo = 15;
    world.players[1].x = 120.0;

    let mut beam_clipped = false;
    for t in 0..10u32 {
        let p1_in = Some(PlayerInput {
            tick: t,
            buttons: InputButtons::PUNCH,
        });
        let evs = world.step(&[p1_in, None]);
        for ev in evs {
            if let SimEvent::HitscanBeam { x2, .. } = ev {
                assert!(x2 <= 0.0, "Hitscan beam must stop at wall x=0, got x2={x2}");
                beam_clipped = true;
            }
        }
    }
    assert!(beam_clipped);
    assert_eq!(world.players[1].health, 100.0);
}

#[test]
fn all_15_official_maps_and_campaign_boss_simulate_cleanly() {
    let maps = MapCatalog::load_from_ron("assets/data/maps.ron").expect("maps.ron");
    let weapons = WeaponCatalog::load_from_ron("assets/data/weapons.ron").expect("weapons.ron");
    let campaign = CampaignCatalog::load_from_ron("assets/data/campaign.ron").expect("campaign.ron");

    // Verify Level 15 Campaign (Chaos Tower vs Minigons + Hypergon)
    let t = LoopbackTransport::standalone(1, "Hero");
    let mut host = HostSession::new(t, Appearance::from_character(15));
    host.start_campaign_level(15, &campaign, &maps, &weapons);
    for tick in 1..=60u32 {
        host.step_tick(PlayerInput {
            tick,
            buttons: InputButtons::RIGHT,
        });
    }
    let snap = host.curr_snapshot.as_ref().unwrap();
    assert_eq!(snap.players.len(), 4, "Hero + 2 Minigons + Hypergon");

    let slots: Vec<FighterSlot> = (1..=4u8)
        .map(|i| FighterSlot {
            name: format!("CPU {i}"),
            team: i,
            is_ai: true,
            ai_level: 2,
            appearance: Appearance::from_character(i * 5),
            custom_lives: None,
            owner_peer: None,
        })
        .collect();

    for map in &maps.maps {
        let cfg = MatchConfig {
            map_id: map.id,
            mode: match map.id % 4 {
                0 => GameMode::Deathmatch(DeathmatchSubMode::LastStanding),
                1 => GameMode::Deathmatch(DeathmatchSubMode::MostKills),
                2 => GameMode::Deathmatch(DeathmatchSubMode::CaptureThePlunger),
                _ => GameMode::Survival,
            },
            seed: 1000 + map.id as u64,
            ..MatchConfig::default()
        };
        let mut world = WorldState::new(cfg, map.clone(), weapons.clone(), &slots);
        for _ in 0..60 {
            world.step(&[None, None, None, None]);
        }
        for p in &world.players {
            assert!(p.x.is_finite() && p.y.is_finite());
        }
    }
}

#[test]
fn simulation_is_strictly_deterministic() {
    let maps = MapCatalog::fallback_test_catalog();
    let weapons = WeaponCatalog::fallback_test_catalog();
    let slots = vec![
        FighterSlot {
            name: "Bot1".into(),
            team: 1,
            is_ai: true,
            ai_level: 3,
            appearance: Appearance::from_character(1),
            custom_lives: None,
            owner_peer: None,
        },
        FighterSlot {
            name: "Bot2".into(),
            team: 2,
            is_ai: true,
            ai_level: 3,
            appearance: Appearance::from_character(2),
            custom_lives: None,
            owner_peer: None,
        },
    ];

    let cfg = MatchConfig {
        mode: GameMode::Deathmatch(DeathmatchSubMode::MostKills),
        seed: 0xDEAD_BEEF_1234,
        ..MatchConfig::default()
    };

    let mut w1 = WorldState::new(cfg.clone(), maps.get(1).clone(), weapons.clone(), &slots);
    let mut w2 = WorldState::new(cfg, maps.get(1).clone(), weapons, &slots);

    for _ in 0..200 {
        w1.step(&[None, None]);
        w2.step(&[None, None]);
    }

    assert_eq!(w1.tick, w2.tick);
    assert_eq!(w1.players[0].x, w2.players[0].x);
    assert_eq!(w1.players[0].y, w2.players[0].y);
    assert_eq!(w1.players[1].health, w2.players[1].health);
}

#[test]
fn host_client_listen_server_synchronizes_two_entities() {
    let maps = MapCatalog::fallback_test_catalog();
    let weapons = WeaponCatalog::fallback_test_catalog();

    let (host_t, client_t) = LoopbackTransport::connected_pair();
    let host_peer_id = host_t.local_peer_id().0;

    let mut host = HostSession::new(host_t, Appearance::from_character(15));
    host.bot_count = 0;
    let mut client = ClientSession::new(client_t, Appearance::from_character(16));

    client.connect_host_id(host_peer_id).expect("connect");
    host.poll_network();
    client.poll_network();

    assert_eq!(host.members.len(), 2);
    assert_eq!(client.assigned_player_id, 2);

    host.start_match(&maps, &weapons);
    client.poll_network();
    assert!(client.in_match);

    let initial_p2_x = client
        .curr_snapshot
        .as_ref()
        .unwrap()
        .players
        .iter()
        .find(|p| p.id == 2)
        .unwrap()
        .x;

    for tick in 1..=30u32 {
        client.send_input_tick(PlayerInput {
            tick,
            buttons: InputButtons::RIGHT | InputButtons::UP,
        });
        host.step_tick(PlayerInput {
            tick,
            buttons: InputButtons::LEFT,
        });
        client.poll_network();
    }

    let snap = client.curr_snapshot.as_ref().expect("client snapshot");
    assert_eq!(snap.tick, 30);
    let p2 = snap.players.iter().find(|p| p.id == 2).unwrap();
    assert!(p2.x > initial_p2_x + 20.0);
}
