use rand::Rng;
use rand_xoshiro::Xoshiro256PlusPlus;

use super::constants::*;
use super::events::{SimEvent, VoiceCue};
use super::physics::{player_hurtbox, wall_aabb, Aabb};
use super::player::{Player, PlayerState};
use super::rules::{DeathmatchSubMode, GameMode, MatchConfig};
use super::weapon::{
    CrateEntity, PlungerEntity, ProjectileEntity, ProjectileKind, WeaponArchetype, WeaponDef,
    WeaponStatus,
};

#[derive(Debug, Clone)]
pub struct HitSpec {
    pub attacker_id: u8,
    pub attacker_team: u8,
    pub attacker_x: f32,
    pub attacker_y: f32,
    pub facing: f32,
    pub weapon_id: u8,
    pub damage: f32,
    pub kbx: f32,
    pub kby: f32,
    pub friction: f32,
    pub keep_move: bool,
    pub explosive: bool,
    pub break_shield: bool,
    pub hit_self: bool,
    pub rage_attack: bool,
    pub bounce_target: bool,
    pub blood: bool,
    pub status: WeaponStatus,
    pub sfx: String,
}

pub fn apply_damage_in_box(
    hitbox: Aabb,
    spec: &HitSpec,
    players: &mut [Player],
    plunger: &mut Option<PlungerEntity>,
    config: &MatchConfig,
    rng: &mut Xoshiro256PlusPlus,
    events: &mut Vec<SimEvent>,
) -> bool {
    let mut hit_any = false;
    let mut killed_victims: Vec<(usize, bool)> = Vec::new();
    let mut vampire_heal: f32 = 0.0;

    for idx in 0..players.len() {
        let victim = &mut players[idx];
        if !victim.ingame || victim.state == PlayerState::Respawning {
            continue;
        }
        if victim.is_invincible() || victim.is_rolling() {
            continue;
        }
        let is_self = victim.id == spec.attacker_id;
        if is_self && !spec.hit_self {
            continue;
        }
        if !is_self && victim.team == spec.attacker_team {
            continue;
        }
        if !hitbox.intersects(&player_hurtbox(victim)) {
            continue;
        }

        hit_any = true;

        if victim.is_ducking() && !spec.break_shield && !spec.explosive && victim.shield > 5.0 {
            victim.shield = (victim.shield - spec.damage * 1.1).max(0.0);
            if victim.shield <= 1.0 {
                victim.set_state(PlayerState::IdleWalk);
            }
            events.push(SimEvent::ShieldBlock {
                x: victim.x,
                y: victim.y - 20.0,
                dir: if spec.attacker_x <= victim.x { -1.0 } else { 1.0 },
                shield_pct: victim.shield / MAX_SHIELD,
            });
            continue;
        }

        if !victim.is_dead() {
            let dmg_total = spec.damage * config.damage_multi;
            victim.health -= dmg_total;

            if spec.status == WeaponStatus::Vampire {
                vampire_heal += dmg_total * 0.6;
            }
            if victim.is_frozen() && spec.damage >= 20.0 {
                victim.status.frozen_ticks = 0;
                victim.status.cold = 0.0;
            }

            match spec.status {
                WeaponStatus::Freeze => {
                    victim.status.cold = (victim.status.cold + 22.0).min(100.0);
                    if victim.status.cold >= 100.0 {
                        victim.status.frozen_ticks = 90;
                    }
                }
                WeaponStatus::Paralyze => victim.status.paralyzed_ticks = 76,
                WeaponStatus::Poison => victim.status.poison_ticks = 152,
                WeaponStatus::Burn => victim.status.burn_ticks = 76,
                WeaponStatus::Squash => victim.status.squashed_ticks = 100,
                WeaponStatus::Egg => victim.status.egged_ticks = 160,
                WeaponStatus::Net => victim.status.netted_ticks = 110,
                _ => {}
            }

            victim.last_hit_by = spec.attacker_id;
            victim.last_hit_weapon = spec.weapon_id;
            if !victim.is_rage() {
                victim.combo = 0;
            }
            if spec.bounce_target {
                victim.bounce_next_land = true;
            }

            if rng.gen_range(0..3) == 0 && spec.damage > 1.0 {
                events.push(SimEvent::Voice {
                    x: victim.x,
                    bank: victim.appearance.voice,
                    cue: VoiceCue::Hit,
                });
            }

            events.push(SimEvent::Hit {
                x: victim.x,
                y: victim.y - 20.0,
                dir: if spec.attacker_x <= victim.x { 1.0 } else { -1.0 },
                damage: dmg_total,
                rage: spec.rage_attack || spec.damage >= 30.0,
                blood: spec.blood,
                sfx: spec.sfx.clone(),
            });

            if spec.rage_attack || spec.damage >= 30.0 {
                events.push(SimEvent::ScreenShake { intensity: 10.0 });
            }

            if victim.health <= 0.0 {
                killed_victims.push((idx, spec.explosive));
            }
        }

        if spec.explosive {
            let angle = (victim.y - spec.attacker_y).atan2(victim.x - spec.attacker_x);
            victim.vx = angle.cos() * spec.kbx * config.damage_multi;
            victim.vy = (angle.sin() * spec.kby.abs() * config.damage_multi) - 8.0;
            victim.on_floor = false;
            victim.plat_idx = None;
        } else {
            if (spec.friction - KNOCKBACK_FRICTION).abs() < 0.01 && spec.kby < 0.0 {
                victim.on_floor = false;
                victim.plat_idx = None;
            }
            let rand_y = 1.25 - rng.gen::<f32>() * 0.5;
            if spec.kby.abs() > victim.vy.abs() {
                victim.vy = spec.kby * rand_y * config.damage_multi;
                if victim.vy < 0.0 {
                    victim.on_floor = false;
                    victim.plat_idx = None;
                }
            }
            let rand_x = 1.25 - rng.gen::<f32>() * 0.5;
            let kb_dir = if spec.facing < 0.0 { -1.0 } else { 1.0 };
            if kb_dir < 0.0 {
                if -spec.kbx.abs() < victim.vx {
                    victim.vx += -spec.kbx.abs() * rand_x * config.damage_multi;
                }
            } else if spec.kbx.abs() > victim.vx {
                victim.vx += spec.kbx.abs() * rand_x * config.damage_multi;
            }
        }

        if victim.holding_plunger {
            drop_plunger(victim, plunger, rng, events);
        }

        if !victim.is_dead() {
            if !(victim.vy >= 0.0 && victim.on_floor) && !spec.keep_move {
                victim.air_friction = spec.friction;
                victim.can_move = false;
                if (spec.friction - KNOCKBACK_FRICTION).abs() < 0.01 {
                    victim.set_state(PlayerState::Fall);
                }
            } else if matches!(victim.state, PlayerState::IdleWalk) && !victim.is_frozen() {
                victim.set_state(PlayerState::Flinch);
                victim.can_move = false;
            }
        }
    }

    if hit_any {
        if let Some(att) = players.iter_mut().find(|p| p.id == spec.attacker_id) {
            if vampire_heal > 0.0 && !att.is_dead() {
                att.health = (att.health + vampire_heal).min(MAX_HEALTH);
            }
            if spec.weapon_id == 0 && !spec.rage_attack {
                if att.combo + 1 >= RAGE_COMBO_THRESHOLD && !att.is_rage() {
                    att.combo = 0;
                    att.status.rage_ticks = RAGE_DURATION_TICKS;
                    events.push(SimEvent::RageActivated {
                        player_id: att.id,
                        x: att.x,
                        y: att.y - 20.0,
                    });
                } else {
                    att.combo = att.combo.saturating_add(1);
                }
            }
        }
    }

    for (vidx, exploded) in killed_victims {
        kill_player(vidx, exploded, players, plunger, config, rng, events);
    }

    hit_any
}

pub fn drop_plunger(
    p: &mut Player,
    plunger: &mut Option<PlungerEntity>,
    rng: &mut Xoshiro256PlusPlus,
    events: &mut Vec<SimEvent>,
) {
    p.holding_plunger = false;
    p.ai_evading = false;
    let angle = -0.3927 + rng.gen::<f32>() * 0.7854;
    *plunger = Some(PlungerEntity {
        x: p.x,
        y: p.y - 30.0,
        vx: angle.sin() * 15.0,
        vy: -angle.cos() * 15.0,
        rotation: 0.0,
        on_floor: false,
        grace_ticks: 22,
    });
    events.push(SimEvent::PlungerDropped {
        x: p.x,
        y: p.y - 30.0,
    });
}

pub fn kill_player(
    victim_idx: usize,
    exploded: bool,
    players: &mut [Player],
    plunger: &mut Option<PlungerEntity>,
    config: &MatchConfig,
    rng: &mut Xoshiro256PlusPlus,
    events: &mut Vec<SimEvent>,
) {
    if players[victim_idx].is_dead() {
        return;
    }

    if players[victim_idx].holding_plunger {
        drop_plunger(&mut players[victim_idx], plunger, rng, events);
    }

    let victim_id = players[victim_idx].id;
    let victim_team = players[victim_idx].team;
    let killer_id = players[victim_idx].last_hit_by;
    let killer_weapon = players[victim_idx].last_hit_weapon;
    let vx = players[victim_idx].x;
    let vy = players[victim_idx].y;
    let voice = players[victim_idx].appearance.voice;

    {
        let v = &mut players[victim_idx];
        v.health = 0.0;
        v.set_state(PlayerState::Dead);
        v.can_move = false;
        v.air_friction = KNOCKBACK_FRICTION;
        v.weapon_id = 0;
        v.ammo = 0;
        v.weapon_hat_override = 0;
        v.weapon_speed_delta = 0.0;
        v.weapon_jump_delta = 0.0;
        v.deaths += 1;
        if killer_id == victim_id || killer_id == 0 {
            v.suicides += 1;
        }
        if v.lives > 0 {
            v.lives -= 1;
            if v.lives == 0 {
                v.alive = false;
            }
        }
        v.vy -= 5.0;
    }

    let mut multikill = 0u8;
    if killer_id != victim_id && killer_id != 0 {
        if let Some(killer) = players.iter_mut().find(|p| p.id == killer_id) {
            if killer.team != victim_team {
                killer.kills += 1;
                killer.multikill = killer.multikill.saturating_add(1);
                killer.multikill_timer = 152;
                multikill = killer.multikill;
            }
        }
    }

    events.push(SimEvent::Voice {
        x: vx,
        bank: voice,
        cue: VoiceCue::Die,
    });
    events.push(SimEvent::PlayerDied {
        victim_id,
        killer_id,
        weapon_id: killer_weapon,
        exploded,
        x: vx,
        y: vy - 20.0,
        multikill,
    });

    if let GameMode::Deathmatch(DeathmatchSubMode::MostKills) = config.mode {
        if let Some(killer) = players.iter().find(|p| p.id == killer_id) {
            if killer.kills >= config.target_kills {
                events.push(SimEvent::MatchEnded {
                    winner_id: killer.id,
                    winner_team: killer.team,
                });
            }
        }
    }
}

pub fn drop_player_weapon(p: &mut Player, crates: &mut Vec<CrateEntity>, next_id: &mut u32) {
    if p.weapon_id == 0 || p.ammo == 0 {
        return;
    }
    let cid = *next_id;
    *next_id += 1;
    let dir = p.facing;
    crates.push(CrateEntity {
        id: cid,
        x: p.x + dir * 24.0,
        y: p.y - 14.0,
        vx: dir * (5.0 + p.vx.abs()),
        vy: -8.0 + p.vy * 0.5,
        on_floor: false,
        plat_idx: None,
        weapon_id: p.weapon_id,
        ammo: p.ammo,
        dropped_by: Some(p.id),
        drop_grace_ticks: 16,
        lifetime_ticks: CRATE_LIFETIME_TICKS,
        is_mystery: false,
        detonate_timer: None,
        detonate_owner: 0,
    });
    clear_player_weapon(p);
}

pub fn clear_player_weapon(p: &mut Player) {
    p.weapon_id = 0;
    p.ammo = 0;
    p.weapon_hat_override = 0;
    p.weapon_speed_delta = 0.0;
    p.weapon_jump_delta = 0.0;
}

#[allow(clippy::too_many_arguments)]
pub fn fire_weapon(
    attacker_idx: usize,
    wdef: &WeaponDef,
    alt_fire: bool,
    players: &mut [Player],
    walls: &[super::map::WallDef],
    projectiles: &mut Vec<ProjectileEntity>,
    crates: &mut [CrateEntity],
    plunger: &mut Option<PlungerEntity>,
    config: &MatchConfig,
    next_id: &mut u32,
    rng: &mut Xoshiro256PlusPlus,
    events: &mut Vec<SimEvent>,
) {
    let att_id = players[attacker_idx].id;
    let att_team = players[attacker_idx].team;
    let ax = players[attacker_idx].x;
    let ay = players[attacker_idx].y;
    let facing = players[attacker_idx].facing;
    let wid = wdef.id;
    let active_arch = if alt_fire {
        wdef.alt_archetype
    } else {
        wdef.archetype
    };
    let mut ammo_cost: u16 = 1;

    match active_arch {
        WeaponArchetype::Melee | WeaponArchetype::Beam => {
            let reach = wdef.range.max(58.0);
            let min_x = if facing > 0.0 { ax } else { ax - reach };
            let max_x = if facing > 0.0 { ax + reach } else { ax };
            let hitbox = Aabb {
                min_x,
                min_y: ay - 46.0,
                max_x,
                max_y: ay + 4.0,
            };
            let sfx = match wid {
                2 => "freeze",
                7 => "flame_snd",
                12 => "electric_zap_1",
                28 => "chainsaw_loop",
                4 | 30 | 35 => "slash_1",
                21 | 24 | 26 | 42 => "smash",
                _ => "punch_big",
            };
            // Alt melee swings have higher vertical launch (`katana3/4`, `sword3/4`, `cutlass3/4`, `plank2`, `rake2`)
            let kby = if alt_fire {
                wdef.knockback_y - 4.0
            } else {
                wdef.knockback_y
            };
            let dmg = if alt_fire { wdef.damage * 1.1 } else { wdef.damage };
            let spec = HitSpec {
                attacker_id: att_id,
                attacker_team: att_team,
                attacker_x: ax,
                attacker_y: ay,
                facing,
                weapon_id: wid,
                damage: dmg,
                kbx: wdef.knockback_x,
                kby,
                friction: if wdef.knockback_x >= 16.0 || alt_fire {
                    KNOCKBACK_FRICTION
                } else {
                    AIR_CONTROL_FRICTION
                },
                keep_move: wdef.knockback_x < 14.0 && !alt_fire,
                explosive: false,
                break_shield: wid == 26 || wid == 40 || wid == 45,
                hit_self: false,
                rage_attack: wid == 45,
                bounce_target: false,
                blood: matches!(wid, 4 | 6 | 10 | 28 | 30 | 33 | 35),
                status: if wid == 45 {
                    WeaponStatus::None
                } else {
                    wdef.status
                },
                sfx: sfx.into(),
            };
            if active_arch == WeaponArchetype::Beam {
                events.push(SimEvent::HitscanBeam {
                    x1: ax + facing * 20.0,
                    y1: ay - 24.0,
                    x2: ax + facing * reach,
                    y2: ay - 24.0,
                    weapon_id: wid,
                });
            }
            apply_damage_in_box(hitbox, &spec, players, plunger, config, rng, events);
        }

        WeaponArchetype::Hitscan => {
            let ox = ax + facing * 20.0;
            let oy = ay - 22.0;
            let mut max_d = wdef.range.max(300.0);

            for w in walls {
                if let Some(d) = wall_aabb(w).ray_horizontal(ox, oy, facing, max_d) {
                    max_d = max_d.min(d);
                }
            }

            let mut best_target: Option<(usize, f32)> = None;
            for (idx, p) in players.iter().enumerate() {
                if idx == attacker_idx || p.team == att_team || p.is_dead() || !p.ingame {
                    continue;
                }
                if let Some(d) = player_hurtbox(p).ray_horizontal(ox, oy, facing, max_d) {
                    if best_target.map_or(true, |(_, bd)| d < bd) {
                        best_target = Some((idx, d));
                    }
                }
            }

            let end_d = best_target.map(|(_, d)| d).unwrap_or(max_d);
            events.push(SimEvent::HitscanBeam {
                x1: ox,
                y1: oy,
                x2: ox + facing * end_d,
                y2: oy,
                weapon_id: wid,
            });
            let fire_sfx = match wid {
                19 => "shotgun_load",
                15 => "laser_fire",
                _ => "punch_big",
            };
            events.push(SimEvent::Sfx {
                x: ax,
                name: fire_sfx.into(),
            });

            if let Some((tidx, _)) = best_target {
                let hb = player_hurtbox(&players[tidx]);
                let spec = HitSpec {
                    attacker_id: att_id,
                    attacker_team: att_team,
                    attacker_x: ax,
                    attacker_y: ay,
                    facing,
                    weapon_id: wid,
                    damage: wdef.damage,
                    kbx: wdef.knockback_x,
                    kby: wdef.knockback_y,
                    friction: if wid == 17 || wid == 19 {
                        KNOCKBACK_FRICTION
                    } else {
                        AIR_CONTROL_FRICTION
                    },
                    keep_move: wid != 17 && wid != 19,
                    explosive: false,
                    break_shield: wid == 17,
                    hit_self: false,
                    rage_attack: false,
                    bounce_target: false,
                    blood: true,
                    status: wdef.status,
                    sfx: "none".into(),
                };
                apply_damage_in_box(hb, &spec, players, plunger, config, rng, events);
            }

            if wid == 19 || wid == 17 || wid == 18 {
                players[attacker_idx].vx -= facing * 3.0;
            }
        }

        WeaponArchetype::Projectile | WeaponArchetype::Ballistic | WeaponArchetype::Homing => {
            let (kind, vy0, bounce, max_t, sprite) = match wid {
                9 | 45 => (ProjectileKind::Straight, 0.0, 0.0, 95, "rpg"),
                13 => (ProjectileKind::Homing, -4.0, 0.0, 150, "hm"),
                3 => (ProjectileKind::Straight, -1.5, 0.0, 90, "cannon_ball"),
                6 => (ProjectileKind::Straight, 0.0, 0.0, 75, "trident_proj"),
                8 => (ProjectileKind::Straight, 0.0, 0.0, 75, "dart_proj"),
                10 => (ProjectileKind::Straight, -1.0, 0.0, 80, "spear_proj"),
                14 => (ProjectileKind::Straight, 0.0, 0.0, 65, "ninja_star"),
                20 => (ProjectileKind::Ballistic, -2.0, 0.4, 150, "bowling_ball"),
                23 => (ProjectileKind::Ballistic, -9.0, 0.65, 80, "bomb"),
                25 => (ProjectileKind::Straight, 0.0, 0.0, 80, "arrow_proj"),
                27 => (ProjectileKind::Ballistic, -10.0, 0.55, 85, "stick_bomb"),
                34 => (ProjectileKind::Ballistic, -4.0, 0.2, 80, "rock_proj"),
                38 => (ProjectileKind::Ballistic, -8.0, 0.3, 85, "egg"),
                39 => (ProjectileKind::Ballistic, -6.0, 0.0, 85, "net_proj"),
                40 => (ProjectileKind::Anvil, -6.0, 0.0, 110, "anvil"),
                41 => (ProjectileKind::Ballistic, -6.0, 0.0, 80, "snowball"),
                _ => (ProjectileKind::Straight, 0.0, 0.0, 85, "ninja_star"),
            };

            // Ninja Stars secondary (`X` = `ninja star2`) throws a 3-star fan!
            let spread_angles: &[f32] = if wid == 14 && alt_fire {
                ammo_cost = 3;
                &[-3.5, 0.0, 3.5]
            } else {
                &[0.0]
            };

            for &vy_off in spread_angles {
                let pid = *next_id;
                *next_id += 1;
                projectiles.push(ProjectileEntity {
                    id: pid,
                    owner_id: att_id,
                    owner_team: att_team,
                    weapon_id: wid,
                    kind,
                    x: ax + facing * 24.0,
                    y: ay - 22.0,
                    vx: facing * wdef.projectile_speed.max(10.0),
                    vy: vy0 + vy_off,
                    facing,
                    rotation: 0.0,
                    damage: wdef.damage,
                    knockback_x: wdef.knockback_x,
                    knockback_y: wdef.knockback_y,
                    status: wdef.status,
                    age_ticks: 0,
                    max_ticks: max_t,
                    on_floor: false,
                    armed: true,
                    bounce,
                    sprite_key: sprite.into(),
                });
            }
            // Throwing Trident (6) or Spear (10) consumes the whole weapon just like CF2!
            if wid == 6 || wid == 10 {
                ammo_cost = 999;
            }
            events.push(SimEvent::Sfx {
                x: ax,
                name: "drop".into(),
            });
        }

        WeaponArchetype::Deployable => {
            let pid = *next_id;
            *next_id += 1;
            let (kind, sprite, max_t) = match wid {
                5 => (ProjectileKind::Mine, "mine", 450),
                22 => (ProjectileKind::Trampoline, "trampoline", 450),
                29 => (ProjectileKind::MouseTrap, "mouse_trap", 450),
                31 => (ProjectileKind::DecoyCrate, "crate", 450),
                _ => (ProjectileKind::Mine, "mine", 400),
            };
            projectiles.push(ProjectileEntity {
                id: pid,
                owner_id: att_id,
                owner_team: att_team,
                weapon_id: wid,
                kind,
                x: ax + facing * 22.0,
                y: ay - 16.0,
                vx: facing * wdef.projectile_speed.max(4.0),
                vy: -6.0,
                facing,
                rotation: 0.0,
                damage: wdef.damage,
                knockback_x: wdef.knockback_x,
                knockback_y: wdef.knockback_y,
                status: wdef.status,
                age_ticks: 0,
                max_ticks: max_t,
                on_floor: false,
                armed: false,
                bounce: 0.25,
                sprite_key: sprite.into(),
            });
            events.push(SimEvent::Sfx {
                x: ax,
                name: "crate_impact".into(),
            });
        }

        WeaponArchetype::Special => {
            if wdef.status == WeaponStatus::DetonateCrates {
                for c in crates.iter_mut() {
                    if c.dropped_by.is_none() && c.detonate_timer.is_none() {
                        c.detonate_timer = Some(rng.gen_range(2..12));
                        c.detonate_owner = att_id;
                    }
                }
                events.push(SimEvent::Sfx {
                    x: ax,
                    name: "select".into(),
                });
            }
        }
    }

    if !config.inf_ammo {
        let p = &mut players[attacker_idx];
        p.ammo = p.ammo.saturating_sub(ammo_cost);
        if p.ammo == 0 {
            clear_player_weapon(p);
        }
    }
}

pub fn trigger_explosion(
    x: f32,
    y: f32,
    radius: f32,
    owner_id: u8,
    owner_team: u8,
    weapon_id: u8,
    players: &mut [Player],
    plunger: &mut Option<PlungerEntity>,
    config: &MatchConfig,
    rng: &mut Xoshiro256PlusPlus,
    events: &mut Vec<SimEvent>,
) {
    events.push(SimEvent::Explosion { x, y, radius });
    events.push(SimEvent::ScreenShake { intensity: 15.0 });
    let hb = Aabb::from_center(x, y, radius, radius);
    let spec = HitSpec {
        attacker_id: owner_id,
        attacker_team: owner_team,
        attacker_x: x,
        attacker_y: y,
        facing: 1.0,
        weapon_id,
        damage: 30.0,
        kbx: 22.0,
        kby: -22.0,
        friction: KNOCKBACK_FRICTION,
        keep_move: false,
        explosive: true,
        break_shield: true,
        hit_self: true,
        rage_attack: false,
        bounce_target: false,
        blood: true,
        status: WeaponStatus::Explosive,
        sfx: "none".into(),
    };
    apply_damage_in_box(hb, &spec, players, plunger, config, rng, events);
}
