use rand::{Rng, SeedableRng};
use rand_xoshiro::Xoshiro256PlusPlus;
use serde::{Deserialize, Serialize};

use super::ai::compute_ai_input;
use super::combat::{
    apply_damage_in_box, drop_player_weapon, fire_weapon, kill_player, trigger_explosion, HitSpec,
};
use super::constants::*;
use super::events::{SimEvent, VoiceCue};
use super::input::{InputButtons, PlayerInput};
use super::map::{HazardKind, MapBounds, MapDef, RuntimePlatform, WallDef};
use super::physics::{player_hurtbox, step_body_physics, step_player_physics, wall_aabb, Aabb};
use super::player::{Appearance, AttackKind, Player, PlayerState};
use super::rules::{DeathmatchSubMode, FighterSlot, GameMode, MatchConfig};
use super::weapon::{
    CrateEntity, PlungerEntity, PowerUpEntity, PowerUpKind, ProjectileEntity, ProjectileKind,
    WeaponCatalog, WeaponStatus,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorldSnapshot {
    pub tick: u32,
    pub map_id: u8,
    pub match_over: bool,
    pub winner_id: u8,
    pub winner_team: u8,
    pub survival_wave: u16,
    pub players: Vec<Player>,
    pub platforms: Vec<RuntimePlatform>,
    pub crates: Vec<CrateEntity>,
    pub powerups: Vec<PowerUpEntity>,
    pub projectiles: Vec<ProjectileEntity>,
    pub plunger: Option<PlungerEntity>,
    pub hazards: Vec<HazardEntitySnapshot>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HazardEntitySnapshot {
    pub id: u32,
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub half_w: f32,
    pub half_h: f32,
    pub sprite_key: String,
}

pub struct WorldState {
    pub tick: u32,
    pub config: MatchConfig,
    pub map: MapDef,
    pub weapons: WeaponCatalog,
    pub platforms: Vec<RuntimePlatform>,
    pub walls: Vec<WallDef>,
    pub bounds: MapBounds,
    pub players: Vec<Player>,
    pub crates: Vec<CrateEntity>,
    pub powerups: Vec<PowerUpEntity>,
    pub projectiles: Vec<ProjectileEntity>,
    pub plunger: Option<PlungerEntity>,
    pub hazards: Vec<super::weapon::HazardEntity>,
    pub match_over: bool,
    pub winner_id: u8,
    pub winner_team: u8,
    pub survival_wave: u16,
    pub next_entity_id: u32,
    pub rng: Xoshiro256PlusPlus,
}

impl WorldState {
    pub fn new(
        config: MatchConfig,
        map: MapDef,
        weapons: WeaponCatalog,
        slots: &[FighterSlot],
    ) -> Self {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(config.seed);
        let platforms: Vec<RuntimePlatform> = map
            .platforms
            .iter()
            .map(|p| RuntimePlatform::from_def(p, config.mirror_map))
            .collect();
        let walls: Vec<WallDef> = map
            .walls
            .iter()
            .map(|w| WallDef {
                x: if config.mirror_map { -w.x } else { w.x },
                ..w.clone()
            })
            .collect();
        let bounds = MapBounds::compute(&platforms, map.over_edge, map.id);

        let default_lives = match config.mode {
            GameMode::Deathmatch(DeathmatchSubMode::LastStanding) | GameMode::Campaign { .. } => {
                config.lives.max(1)
            }
            GameMode::Deathmatch(_) => -1,
            GameMode::Survival => 5,
        };
        let flag_ticks = config.flag_seconds as u32 * TICK_HZ;

        let mut players = Vec::with_capacity(slots.len().min(MAX_PLAYERS));
        for (i, slot) in slots.iter().take(MAX_PLAYERS).enumerate() {
            let pid = (i + 1) as u8;
            let (sx, sy) = map
                .spawns
                .get(i % map.spawns.len().max(1))
                .copied()
                .unwrap_or((-120.0 + i as f32 * 60.0, 60.0));
            let spawn_x = if config.mirror_map { -sx } else { sx };
            let lives = slot.custom_lives.unwrap_or(if config.mode == GameMode::Survival && slot.is_ai {
                1
            } else {
                default_lives
            });
            let mut p = Player::new(
                pid,
                slot.name.clone(),
                slot.team,
                slot.is_ai,
                slot.ai_level,
                slot.owner_peer,
                slot.appearance,
                lives,
                flag_ticks,
                spawn_x,
                sy,
            );
            if config.rage_mode {
                p.status.rage_ticks = u16::MAX / 2;
            }
            if config.spawn_with_weapon && !weapons.weapons.is_empty() {
                let w = &weapons.weapons[rng.gen_range(0..weapons.weapons.len())];
                p.weapon_id = w.id;
                p.ammo = w.ammo;
                p.weapon_hat_override = w.hat_override;
                p.weapon_speed_delta = w.speed_delta;
                p.weapon_jump_delta = w.jump_delta;
            }
            players.push(p);
        }

        let plunger = if config.mode == GameMode::Deathmatch(DeathmatchSubMode::CaptureThePlunger) {
            Some(PlungerEntity {
                x: 0.0,
                y: -120.0,
                vx: 0.0,
                vy: 0.0,
                rotation: 0.0,
                on_floor: false,
                grace_ticks: 0,
            })
        } else {
            None
        };

        Self {
            tick: 0,
            config,
            map,
            weapons,
            platforms,
            walls,
            bounds,
            players,
            crates: Vec::new(),
            powerups: Vec::new(),
            projectiles: Vec::new(),
            plunger,
            hazards: Vec::new(),
            match_over: false,
            winner_id: 0,
            winner_team: 0,
            survival_wave: 1,
            next_entity_id: 1,
            rng,
        }
    }

    pub fn snapshot(&self) -> WorldSnapshot {
        WorldSnapshot {
            tick: self.tick,
            map_id: self.map.id,
            match_over: self.match_over,
            winner_id: self.winner_id,
            winner_team: self.winner_team,
            survival_wave: self.survival_wave,
            players: self.players.clone(),
            platforms: self.platforms.clone(),
            crates: self.crates.clone(),
            powerups: self.powerups.clone(),
            projectiles: self.projectiles.clone(),
            plunger: self.plunger.clone(),
            hazards: self
                .hazards
                .iter()
                .map(|h| HazardEntitySnapshot {
                    id: h.id,
                    x: h.x,
                    y: h.y,
                    vx: h.vx,
                    half_w: h.half_w,
                    half_h: h.half_h,
                    sprite_key: h.sprite_key.clone(),
                })
                .collect(),
        }
    }

    pub fn step(&mut self, human_inputs: &[Option<PlayerInput>]) -> Vec<SimEvent> {
        let mut events = Vec::new();
        self.tick = self.tick.wrapping_add(1);

        for (i, plat) in self.platforms.iter_mut().enumerate() {
            plat.update(self.tick, i);
        }

        if self.match_over {
            return events;
        }

        let mut resolved_inputs = Vec::with_capacity(self.players.len());
        for idx in 0..self.players.len() {
            if self.players[idx].is_ai {
                let ai_in = compute_ai_input(
                    idx,
                    self.tick,
                    &self.players,
                    &self.platforms,
                    &self.bounds,
                    self.map.over_edge,
                    &self.crates,
                    &self.powerups,
                    &self.plunger,
                    self.config.mode,
                    &mut self.rng,
                );
                resolved_inputs.push(ai_in);
            } else {
                let inp = human_inputs.get(idx).and_then(|o| *o).unwrap_or_default();
                resolved_inputs.push(inp);
            }
        }

        for idx in 0..self.players.len() {
            self.tick_player_status(idx, &mut events);
            self.apply_player_input(idx, resolved_inputs[idx].buttons, &mut events);
            self.step_player_fsm(idx, &mut events);
        }

        for idx in 0..self.players.len() {
            step_player_physics(
                &mut self.players[idx],
                &self.platforms,
                &self.walls,
                self.map.over_edge,
                &mut events,
            );
            if !self.players[idx].is_dead() && self.players[idx].y > self.map.over_edge {
                kill_player(
                    idx,
                    false,
                    &mut self.players,
                    &mut self.plunger,
                    &self.config,
                    &mut self.rng,
                    &mut events,
                );
            }
        }

        self.step_projectiles(&mut events);
        self.step_crates_and_powerups(&mut events);
        self.step_plunger(&mut events);
        if self.config.hazards_enabled {
            self.step_hazards(&mut events);
        }
        self.step_spawners(&mut events);
        self.evaluate_rules(&mut events);

        events
    }

    fn tick_player_status(&mut self, idx: usize, events: &mut Vec<SimEvent>) {
        let mut died_from_dot = false;
        {
            let p = &mut self.players[idx];
            p.ai_jump_cooldown = p.ai_jump_cooldown.saturating_sub(1);
            if p.multikill_timer > 0 {
                p.multikill_timer -= 1;
                if p.multikill_timer == 0 {
                    p.multikill = 0;
                }
            }
            p.status.invincible_ticks = p.status.invincible_ticks.saturating_sub(1);
            if !self.config.rage_mode {
                p.status.rage_ticks = p.status.rage_ticks.saturating_sub(1);
            }
            p.status.frozen_ticks = p.status.frozen_ticks.saturating_sub(1);
            p.status.paralyzed_ticks = p.status.paralyzed_ticks.saturating_sub(1);
            p.status.squashed_ticks = p.status.squashed_ticks.saturating_sub(1);
            p.status.netted_ticks = p.status.netted_ticks.saturating_sub(1);
            p.status.egged_ticks = p.status.egged_ticks.saturating_sub(1);

            if p.status.cold > 0.0 && p.status.frozen_ticks == 0 {
                p.status.cold = (p.status.cold - 0.5).max(0.0);
            }

            if !p.is_dead() {
                if p.status.poison_ticks > 0 {
                    p.status.poison_ticks -= 1;
                    if p.status.poison_ticks % 12 == 0 {
                        p.health -= 2.0 * self.config.damage_multi;
                        if p.health <= 0.0 {
                            died_from_dot = true;
                        }
                    }
                }
                if p.status.burn_ticks > 0 {
                    p.status.burn_ticks -= 1;
                    if p.status.burn_ticks % 8 == 0 {
                        p.health -= 2.5 * self.config.damage_multi;
                        if p.health <= 0.0 {
                            died_from_dot = true;
                        }
                    }
                }
            }
        }
        if died_from_dot {
            kill_player(
                idx,
                false,
                &mut self.players,
                &mut self.plunger,
                &self.config,
                &mut self.rng,
                events,
            );
        }
    }

    fn apply_player_input(&mut self, idx: usize, buttons: InputButtons, events: &mut Vec<SimEvent>) {
        let p = &mut self.players[idx];
        if p.is_dead() || !p.ingame || !p.can_move {
            return;
        }

        // Wind-up punch (`punch4` / KAPOW!) charge hold/release
        if p.state == PlayerState::WindupCharge {
            if buttons.contains(InputButtons::PUNCH) && p.state_tick < 22 {
                p.vx *= 0.8;
                return;
            } else {
                p.set_state(PlayerState::Attack {
                    kind: AttackKind::Punch(4),
                    hit_fired: false,
                });
                return;
            }
        }

        if p.state == PlayerState::Duck {
            if !buttons.contains(InputButtons::DOWN) || !p.on_floor || p.shield <= 1.0 {
                p.set_state(PlayerState::IdleWalk);
            } else {
                p.shield = (p.shield - 0.35).max(0.0);
                return;
            }
        }

        let left = buttons.contains(InputButtons::LEFT);
        let right = buttons.contains(InputButtons::RIGHT);
        if (left ^ right) && !p.is_trapped() && !p.is_ducking() && !p.is_rolling() {
            let mut dir = if right { 1.0 } else { -1.0 };
            if p.status.egged_ticks > 0 {
                dir = -dir;
            }
            if !p.is_attacking() && dir * p.facing < 0.0 {
                p.facing = dir;
                p.scale_x = 0.6;
            }
            if ((!p.l_wall && dir < 0.0) || (!p.r_wall && dir > 0.0))
                && (p.air_friction - AIR_CONTROL_FRICTION).abs() < 0.05
            {
                if p.on_floor {
                    p.last_hit_by = p.id;
                }
                if p.status.cold > 0.0 {
                    p.vx += dir * 1.1 * (1.0 - p.status.cold / 500.0);
                } else {
                    p.vx += dir * (p.effective_speed() + WALK_ACCEL_BONUS);
                }
            }
        }

        if buttons.contains(InputButtons::DROP) && !p.is_attacking() && !p.is_ducking() {
            drop_player_weapon(p, &mut self.crates, &mut self.next_entity_id);
        }

        if buttons.contains(InputButtons::DOWN)
            && (left || right)
            && p.on_floor
            && !p.is_attacking()
            && !p.is_rolling()
            && !p.is_trapped()
        {
            p.set_state(PlayerState::Roll);
            p.can_move = false;
            p.can_side = false;
            p.vy = 0.0;
            events.push(SimEvent::Voice {
                x: p.x,
                bank: p.appearance.voice,
                cue: VoiceCue::Grunt,
            });
            return;
        }

        if buttons.contains(InputButtons::DOWN) && !p.is_attacking() && !p.is_trapped() {
            if p.on_floor && p.shield >= 25.0 && !left && !right {
                p.set_state(PlayerState::Duck);
                return;
            } else if !p.on_floor {
                p.set_state(PlayerState::Stomp);
                p.vx = 0.0;
                p.vy = 0.0;
                return;
            }
        }

        if buttons.contains(InputButtons::UP) && !p.is_trapped() && p.vy >= 0.0 {
            if p.on_floor {
                let jh = p.effective_jump_height() / (p.status.cold / 80.0 + 1.0);
                p.vy = -jh;
                p.y += p.vy;
                p.on_floor = false;
                p.plat_idx = None;
                p.scale_x = 0.7;
                p.scale_y = 1.45;
                p.ai_jump_cooldown = 8;
                if !p.is_attacking() {
                    p.set_state(PlayerState::Jump);
                }
                events.push(SimEvent::Jump {
                    x: p.x,
                    y: p.y,
                    is_boost: false,
                });
            } else if p.can_boost && !p.is_attacking() {
                p.can_boost = false;
                let jh = p.effective_jump_height() / (p.status.cold / 80.0 + 1.0);
                p.vy = -jh;
                p.scale_x = 0.75;
                p.scale_y = 1.35;
                p.ai_jump_cooldown = 8;
                p.set_state(PlayerState::Boost);
                events.push(SimEvent::Jump {
                    x: p.x,
                    y: p.y,
                    is_boost: true,
                });
            }
        }

        if !p.on_floor
            && p.can_side
            && buttons.contains(InputButtons::PUNCH)
            && buttons.contains(InputButtons::KICK)
            && !p.is_attacking()
            && !p.is_trapped()
        {
            p.can_side = false;
            p.vx = 0.0;
            p.vy = 0.0;
            p.set_state(PlayerState::SideSwipe);
            events.push(SimEvent::Voice {
                x: p.x,
                bank: p.appearance.voice,
                cue: VoiceCue::Grunt,
            });
            return;
        }

        let punch = buttons.contains(InputButtons::PUNCH);
        let kick = buttons.contains(InputButtons::KICK);

        // Track Z-hold for Wind-up Punch (`punch4`) when unarmed
        if punch && p.weapon_id == 0 && !p.is_rage() && p.on_floor {
            p.z_hold_ticks = p.z_hold_ticks.saturating_add(1);
            if p.z_hold_ticks >= 14 && !p.is_attacking() {
                p.z_hold_ticks = 0;
                p.set_state(PlayerState::WindupCharge);
                return;
            }
        } else {
            p.z_hold_ticks = 0;
        }

        if (punch || kick) && !p.is_attacking() && !p.is_ducking() && !p.is_rolling() && !p.is_trapped() {
            let force_unarmed = buttons.contains(InputButtons::UNARMED) && !p.is_rage();
            let use_weapon = p.weapon_id != 0 && p.weapon_id != 32 && !force_unarmed && !p.is_rage();

            if !use_weapon && kick && !punch && !p.appearance.has_feet() {
                // Footless characters (Spectre, Weebl, Futility, or custom footless) cannot kick! (`frame_903` L2084)
                return;
            }

            let kind = if use_weapon {
                AttackKind::Weapon {
                    weapon_id: p.weapon_id,
                    alt: kick && !punch,
                }
            } else if p.vy < 0.0 && !p.on_floor {
                if punch {
                    AttackKind::JumpPunch
                } else {
                    AttackKind::JumpKick
                }
            } else if p.is_rage() {
                events.push(SimEvent::Voice {
                    x: p.x,
                    bank: p.appearance.voice,
                    cue: VoiceCue::Big,
                });
                let variant = self.rng.gen_range(1..=3);
                if punch {
                    AttackKind::RagePunch(variant)
                } else {
                    AttackKind::RageKick(variant)
                }
            } else if punch {
                AttackKind::Punch(self.rng.gen_range(1..=3))
            } else {
                AttackKind::Kick(self.rng.gen_range(1..=3))
            };

            p.set_state(PlayerState::Attack {
                kind,
                hit_fired: false,
            });
            return;
        }

        if buttons.contains(InputButtons::TAUNT)
            && p.state == PlayerState::IdleWalk
            && p.weapon_id == 0
            && p.on_floor
        {
            p.set_state(PlayerState::Attack {
                kind: AttackKind::Taunt,
                hit_fired: true,
            });
            events.push(SimEvent::Voice {
                x: p.x,
                bank: p.appearance.voice,
                cue: VoiceCue::Laugh,
            });
        }
    }

    fn step_player_fsm(&mut self, idx: usize, events: &mut Vec<SimEvent>) {
        self.players[idx].state_tick = self.players[idx].state_tick.saturating_add(1);
        let state = self.players[idx].state;
        let st = self.players[idx].state_tick;

        match state {
            PlayerState::Dead => {
                if st >= RESPAWN_DELAY_TICKS {
                    if self.players[idx].alive {
                        let s_idx = self.rng.gen_range(0..self.map.spawns.len().max(1));
                        let (sx, sy) = self.map.spawns.get(s_idx).copied().unwrap_or((0.0, -80.0));
                        let spawn_x = if self.config.mirror_map { -sx } else { sx };
                        self.players[idx].reset_for_respawn(spawn_x, sy, self.config.rage_mode);
                    } else {
                        self.players[idx].set_state(PlayerState::Respawning);
                        self.players[idx].ingame = false;
                    }
                }
            }

            PlayerState::Flinch => {
                if st >= 9 {
                    self.players[idx].set_state(PlayerState::IdleWalk);
                }
            }

            PlayerState::Roll => {
                let p = &mut self.players[idx];
                if !p.l_wall && !p.r_wall {
                    p.x += p.facing * 10.0;
                    p.vx = p.facing * 0.5;
                }
                if st >= 10 {
                    p.set_state(PlayerState::IdleWalk);
                }
            }

            PlayerState::Stomp => {
                if st < 6 {
                    self.players[idx].vx = 0.0;
                    self.players[idx].vy = 0.0;
                } else if st == 6 {
                    self.players[idx].vy = 50.0;
                } else if st % 2 == 0 {
                    let p = &self.players[idx];
                    let hb = Aabb::from_center(p.x, p.y - 6.0, 28.0, 18.0);
                    let spec = HitSpec {
                        attacker_id: p.id,
                        attacker_team: p.team,
                        attacker_x: p.x,
                        attacker_y: p.y,
                        facing: p.facing,
                        weapon_id: 0,
                        damage: 16.0,
                        kbx: 6.0,
                        kby: -18.0,
                        friction: KNOCKBACK_FRICTION,
                        keep_move: false,
                        explosive: false,
                        break_shield: true,
                        hit_self: false,
                        rage_attack: false,
                        bounce_target: false,
                        blood: false,
                        status: WeaponStatus::None,
                        sfx: "smash".into(),
                    };
                    apply_damage_in_box(
                        hb,
                        &spec,
                        &mut self.players,
                        &mut self.plunger,
                        &self.config,
                        &mut self.rng,
                        events,
                    );
                }
            }

            PlayerState::SideSwipe => {
                if st < 5 {
                    self.players[idx].vx = 0.0;
                    self.players[idx].vy = 0.0;
                } else if st == 5 {
                    let p = &mut self.players[idx];
                    if p.l_wall {
                        p.facing = 1.0;
                    }
                    if p.r_wall {
                        p.facing = -1.0;
                    }
                    p.vy = 0.0;
                    p.vx = p.facing * 45.0;
                } else if st <= 12 {
                    self.players[idx].vy = 0.0;
                    if st % 2 == 1 {
                        let p = &self.players[idx];
                        let hb = Aabb::from_center(p.x + p.facing * 20.0, p.y - 20.0, 26.0, 20.0);
                        let spec = HitSpec {
                            attacker_id: p.id,
                            attacker_team: p.team,
                            attacker_x: p.x,
                            attacker_y: p.y,
                            facing: p.facing,
                            weapon_id: 0,
                            damage: 18.0,
                            kbx: 12.0,
                            kby: -14.0,
                            friction: KNOCKBACK_FRICTION,
                            keep_move: false,
                            explosive: false,
                            break_shield: false,
                            hit_self: false,
                            rage_attack: false,
                            bounce_target: false,
                            blood: false,
                            status: WeaponStatus::None,
                            sfx: "punch_big".into(),
                        };
                        apply_damage_in_box(
                            hb,
                            &spec,
                            &mut self.players,
                            &mut self.plunger,
                            &self.config,
                            &mut self.rng,
                            events,
                        );
                    }
                } else {
                    self.players[idx].set_state(PlayerState::Fall);
                }
            }

            PlayerState::Attack { kind, hit_fired } => {
                let (startup, total) = match kind {
                    AttackKind::Punch(4) => (4, 16),
                    AttackKind::Punch(_) => (4, 12),
                    AttackKind::JumpPunch => (3, 12),
                    AttackKind::Kick(_) => (5, 14),
                    AttackKind::JumpKick => (4, 13),
                    AttackKind::RagePunch(_) | AttackKind::RageKick(_) => (8, 22),
                    AttackKind::Taunt => (99, 32),
                    AttackKind::Weapon { weapon_id, .. } => {
                        if let Some(w) = self.weapons.get(weapon_id) {
                            (w.startup_ticks.max(1), w.startup_ticks + w.fire_rate_ticks.max(2))
                        } else {
                            (4, 12)
                        }
                    }
                };

                if !hit_fired && st >= startup {
                    self.players[idx].state = PlayerState::Attack {
                        kind,
                        hit_fired: true,
                    };
                    match kind {
                        AttackKind::Weapon { weapon_id, alt } => {
                            if let Some(wdef) = self.weapons.get(weapon_id).cloned() {
                                fire_weapon(
                                    idx,
                                    &wdef,
                                    alt,
                                    &mut self.players,
                                    &self.walls,
                                    &mut self.projectiles,
                                    &mut self.crates,
                                    &mut self.plunger,
                                    &self.config,
                                    &mut self.next_entity_id,
                                    &mut self.rng,
                                    events,
                                );
                            }
                        }
                        AttackKind::Taunt => {}
                        _ => {
                            let gloves = self.players[idx].weapon_id == 32;
                            let (mut dmg, mut kbx, kby, fric, keep_m, rage, reach, lunge) = match kind {
                                AttackKind::Punch(4) => (26.0, 28.0, -14.0, KNOCKBACK_FRICTION, false, true, 64.0, 12.0),
                                AttackKind::Punch(_) => (8.0, 6.0, -2.0, AIR_CONTROL_FRICTION, true, false, 54.0, 2.0),
                                AttackKind::JumpPunch => (10.0, 10.0, -8.0, AIR_CONTROL_FRICTION, true, false, 56.0, 4.0),
                                AttackKind::Kick(_) => (12.0, 14.0, -8.0, KNOCKBACK_FRICTION, false, false, 60.0, 4.0),
                                AttackKind::JumpKick => (14.0, 16.0, -6.0, KNOCKBACK_FRICTION, false, false, 62.0, 6.0),
                                AttackKind::RagePunch(_) | AttackKind::RageKick(_) => {
                                    (42.0, 32.0, -14.0, KNOCKBACK_FRICTION, false, true, 76.0, 18.0)
                                }
                                _ => (8.0, 6.0, -2.0, AIR_CONTROL_FRICTION, true, false, 54.0, 0.0),
                            };
                            if gloves {
                                dmg *= 2.0;
                                kbx *= 2.2;
                            }
                            let p = &mut self.players[idx];
                            p.vx += p.facing * lunge;
                            let min_x = if p.facing > 0.0 { p.x } else { p.x - reach };
                            let max_x = if p.facing > 0.0 { p.x + reach } else { p.x };
                            let hb = Aabb {
                                min_x,
                                min_y: p.y - 44.0,
                                max_x,
                                max_y: p.y + 4.0,
                            };
                            let spec = HitSpec {
                                attacker_id: p.id,
                                attacker_team: p.team,
                                attacker_x: p.x,
                                attacker_y: p.y,
                                facing: p.facing,
                                weapon_id: p.weapon_id,
                                damage: dmg,
                                kbx,
                                kby,
                                friction: if gloves { KNOCKBACK_FRICTION } else { fric },
                                keep_move: keep_m && !gloves,
                                explosive: false,
                                break_shield: rage,
                                hit_self: false,
                                rage_attack: rage,
                                bounce_target: rage,
                                blood: false,
                                status: WeaponStatus::None,
                                sfx: "punch_big".into(),
                            };
                            apply_damage_in_box(
                                hb,
                                &spec,
                                &mut self.players,
                                &mut self.plunger,
                                &self.config,
                                &mut self.rng,
                                events,
                            );
                            if gloves && !self.config.inf_ammo {
                                let p = &mut self.players[idx];
                                p.ammo = p.ammo.saturating_sub(1);
                                if p.ammo == 0 {
                                    super::combat::clear_player_weapon(p);
                                }
                            }
                        }
                    }
                }

                if st >= total {
                    let next = if self.players[idx].on_floor {
                        PlayerState::IdleWalk
                    } else {
                        PlayerState::Fall
                    };
                    self.players[idx].set_state(next);
                }
            }

            PlayerState::Jump | PlayerState::Boost => {
                if self.players[idx].vy > 2.0 {
                    self.players[idx].set_state(PlayerState::Fall);
                }
            }

            _ => {}
        }
    }

    fn step_projectiles(&mut self, events: &mut Vec<SimEvent>) {
        let mut explosions: Vec<(f32, f32, f32, u8, u8, u8)> = Vec::new();
        let mut teleports: Vec<(u8, f32, f32)> = Vec::new();
        let mut i = 0;

        while i < self.projectiles.len() {
            let mut remove = false;
            self.projectiles[i].age_ticks += 1;

            if self.projectiles[i].age_ticks >= self.projectiles[i].max_ticks {
                if self.projectiles[i].status == WeaponStatus::Explosive {
                    let pr = &self.projectiles[i];
                    explosions.push((pr.x, pr.y, 82.0, pr.owner_id, pr.owner_team, pr.weapon_id));
                }
                self.projectiles.swap_remove(i);
                continue;
            }

            if !self.projectiles[i].armed && self.projectiles[i].age_ticks >= 16 {
                self.projectiles[i].armed = true;
            }

            match self.projectiles[i].kind {
                ProjectileKind::Straight => {
                    self.projectiles[i].x += self.projectiles[i].vx;
                    self.projectiles[i].y += self.projectiles[i].vy;
                    if self.projectiles[i].weapon_id == 14 {
                        self.projectiles[i].rotation += self.projectiles[i].facing * 24.0;
                    }
                    let pr = &self.projectiles[i];
                    if pr.x < -700.0 || pr.x > 700.0 || pr.y > self.map.over_edge {
                        remove = true;
                    } else {
                        let pb = Aabb::from_center(pr.x, pr.y, 12.0, 10.0);
                        for w in &self.walls {
                            if pb.intersects(&wall_aabb(w)) {
                                if pr.status == WeaponStatus::Explosive {
                                    explosions.push((pr.x, pr.y, 86.0, pr.owner_id, pr.owner_team, pr.weapon_id));
                                } else if pr.status == WeaponStatus::Teleport {
                                    teleports.push((pr.owner_id, pr.x - pr.facing * 24.0, pr.y));
                                }
                                remove = true;
                                break;
                            }
                        }
                    }
                }

                ProjectileKind::Homing => {
                    if self.projectiles[i].age_ticks < 16 {
                        self.projectiles[i].x += self.projectiles[i].vx * 0.45;
                        self.projectiles[i].y += self.projectiles[i].vy;
                        self.projectiles[i].vx *= 0.92;
                        self.projectiles[i].vy *= 0.92;
                    } else {
                        let (px, py, owner_team) = (
                            self.projectiles[i].x,
                            self.projectiles[i].y,
                            self.projectiles[i].owner_team,
                        );
                        let mut best: Option<(f32, f32)> = None;
                        let mut best_d2 = f32::INFINITY;
                        for pl in &self.players {
                            if pl.team != owner_team && !pl.is_dead() && pl.ingame {
                                let d2 = (pl.x - px).powi(2) + (pl.y - 20.0 - py).powi(2);
                                if d2 < best_d2 {
                                    best_d2 = d2;
                                    best = Some((pl.x, pl.y - 20.0));
                                }
                            }
                        }
                        if let Some((tx, ty)) = best {
                            let ang = (ty - py).atan2(tx - px);
                            self.projectiles[i].vx = self.projectiles[i].vx * 0.84 + ang.cos() * 2.4;
                            self.projectiles[i].vy = self.projectiles[i].vy * 0.84 + ang.sin() * 2.4;
                            self.projectiles[i].rotation =
                                self.projectiles[i].vy.atan2(self.projectiles[i].vx).to_degrees();
                        }
                        self.projectiles[i].x += self.projectiles[i].vx;
                        self.projectiles[i].y += self.projectiles[i].vy;
                    }
                }

                ProjectileKind::Ballistic
                | ProjectileKind::Mine
                | ProjectileKind::Trampoline
                | ProjectileKind::MouseTrap
                | ProjectileKind::DecoyCrate
                | ProjectileKind::Anvil => {
                    let mut p_idx_tmp = None;
                    let pr = &mut self.projectiles[i];
                    let fell = step_body_physics(
                        &mut pr.x,
                        &mut pr.y,
                        &mut pr.vx,
                        &mut pr.vy,
                        &mut pr.on_floor,
                        &mut p_idx_tmp,
                        12.0,
                        pr.bounce,
                        false,
                        &self.platforms,
                        &self.walls,
                        self.map.over_edge,
                    );
                    if self.projectiles[i].kind == ProjectileKind::Ballistic {
                        self.projectiles[i].rotation += self.projectiles[i].vx * 2.0;
                    }
                    if fell {
                        remove = true;
                    }
                }
            }

            if !remove && self.projectiles[i].armed {
                let pr = self.projectiles[i].clone();
                let pb = Aabb::from_center(pr.x, pr.y - 6.0, 16.0, 16.0);

                if pr.kind == ProjectileKind::Trampoline {
                    for p in &mut self.players {
                        if !p.is_dead() && p.vy >= 0.0 && pb.intersects(&player_hurtbox(p)) {
                            p.vy = -26.0;
                            p.on_floor = false;
                            p.plat_idx = None;
                            p.can_boost = true;
                            p.can_side = true;
                            events.push(SimEvent::Jump {
                                x: p.x,
                                y: p.y,
                                is_boost: true,
                            });
                        }
                    }
                } else {
                    let mut hit_someone = false;
                    for p in &self.players {
                        if p.is_dead() || !p.ingame || p.is_invincible() {
                            continue;
                        }
                        if p.id == pr.owner_id && !matches!(pr.kind, ProjectileKind::Mine) {
                            continue;
                        }
                        if p.team == pr.owner_team && p.id != pr.owner_id {
                            continue;
                        }
                        if pb.intersects(&player_hurtbox(p)) {
                            hit_someone = true;
                            break;
                        }
                    }

                    if hit_someone {
                        if pr.status == WeaponStatus::Explosive {
                            explosions.push((pr.x, pr.y, 84.0, pr.owner_id, pr.owner_team, pr.weapon_id));
                            remove = true;
                        } else if pr.status == WeaponStatus::Teleport {
                            teleports.push((pr.owner_id, pr.x, pr.y));
                            remove = true;
                        } else {
                            let spec = HitSpec {
                                attacker_id: pr.owner_id,
                                attacker_team: pr.owner_team,
                                attacker_x: pr.x,
                                attacker_y: pr.y,
                                facing: if pr.vx >= 0.0 { 1.0 } else { -1.0 },
                                weapon_id: pr.weapon_id,
                                damage: pr.damage,
                                kbx: pr.knockback_x,
                                kby: pr.knockback_y,
                                friction: KNOCKBACK_FRICTION,
                                keep_move: false,
                                explosive: false,
                                break_shield: pr.kind == ProjectileKind::Anvil,
                                hit_self: false,
                                rage_attack: false,
                                bounce_target: false,
                                blood: false,
                                status: pr.status,
                                sfx: if pr.weapon_id == 20 {
                                    "bowling_ball_hit"
                                } else if pr.weapon_id == 40 {
                                    "anvil"
                                } else {
                                    "smash"
                                }
                                .into(),
                            };
                            apply_damage_in_box(
                                pb,
                                &spec,
                                &mut self.players,
                                &mut self.plunger,
                                &self.config,
                                &mut self.rng,
                                events,
                            );
                            if pr.weapon_id != 20 {
                                remove = true;
                            }
                        }
                    }
                }
            }

            if remove {
                self.projectiles.swap_remove(i);
            } else {
                i += 1;
            }
        }

        for (ex, ey, rad, oid, oteam, wid) in explosions {
            trigger_explosion(
                ex,
                ey,
                rad,
                oid,
                oteam,
                wid,
                &mut self.players,
                &mut self.plunger,
                &self.config,
                &mut self.rng,
                events,
            );
        }

        for (oid, tx, ty) in teleports {
            if let Some(p) = self.players.iter_mut().find(|p| p.id == oid && !p.is_dead()) {
                p.x = tx;
                p.y = ty;
                p.vx = 0.0;
                p.vy = -4.0;
                p.on_floor = false;
                p.plat_idx = None;
            }
        }
    }

    fn step_crates_and_powerups(&mut self, events: &mut Vec<SimEvent>) {
        let mut crate_explosions: Vec<(f32, f32, u8, u8)> = Vec::new();
        let mut i = 0;
        while i < self.crates.len() {
            let cr = &mut self.crates[i];
            let fell = step_body_physics(
                &mut cr.x,
                &mut cr.y,
                &mut cr.vx,
                &mut cr.vy,
                &mut cr.on_floor,
                &mut cr.plat_idx,
                16.0,
                0.3,
                false,
                &self.platforms,
                &self.walls,
                self.map.over_edge,
            );
            self.crates[i].drop_grace_ticks = self.crates[i].drop_grace_ticks.saturating_sub(1);
            self.crates[i].lifetime_ticks = self.crates[i].lifetime_ticks.saturating_sub(1);

            if let Some(dt) = self.crates[i].detonate_timer.as_mut() {
                if *dt == 0 {
                    let c = &self.crates[i];
                    let team = self
                        .players
                        .iter()
                        .find(|p| p.id == c.detonate_owner)
                        .map(|p| p.team)
                        .unwrap_or(0);
                    crate_explosions.push((c.x, c.y, c.detonate_owner, team));
                    self.crates.swap_remove(i);
                    continue;
                }
                *dt -= 1;
            }

            if fell || self.crates[i].lifetime_ticks == 0 {
                self.crates.swap_remove(i);
                continue;
            }

            let cb = Aabb::from_center(self.crates[i].x, self.crates[i].y - 16.0, 20.0, 20.0);
            let mut picked = false;
            for p in &mut self.players {
                if p.is_dead() || !p.ingame || !p.can_move {
                    continue;
                }
                if self.crates[i].dropped_by == Some(p.id) && self.crates[i].drop_grace_ticks > 0 {
                    continue;
                }
                if cb.intersects(&player_hurtbox(p)) {
                    let wid = self.crates[i].weapon_id;
                    let ammo = self.crates[i].ammo;
                    let cx = self.crates[i].x;
                    let cy = self.crates[i].y;
                    if let Some(wdef) = self.weapons.get(wid) {
                        p.weapon_id = wid;
                        p.ammo = if self.config.inf_ammo { 999 } else { ammo };
                        p.weapon_hat_override = wdef.hat_override;
                        p.weapon_speed_delta = wdef.speed_delta;
                        p.weapon_jump_delta = wdef.jump_delta;
                        events.push(SimEvent::CratePickup {
                            x: cx,
                            y: cy - 16.0,
                            player_id: p.id,
                            weapon_id: wid,
                            sfx: wdef.pickup_sfx.clone(),
                        });
                    }
                    picked = true;
                    break;
                }
            }
            if picked {
                self.crates.swap_remove(i);
            } else {
                i += 1;
            }
        }

        for (x, y, oid, team) in crate_explosions {
            trigger_explosion(
                x,
                y,
                90.0,
                oid,
                team,
                44,
                &mut self.players,
                &mut self.plunger,
                &self.config,
                &mut self.rng,
                events,
            );
        }

        let mut j = 0;
        while j < self.powerups.len() {
            let pu = &mut self.powerups[j];
            let fell = step_body_physics(
                &mut pu.x,
                &mut pu.y,
                &mut pu.vx,
                &mut pu.vy,
                &mut pu.on_floor,
                &mut pu.plat_idx,
                14.0,
                0.25,
                false,
                &self.platforms,
                &self.walls,
                self.map.over_edge,
            );
            self.powerups[j].lifetime_ticks = self.powerups[j].lifetime_ticks.saturating_sub(1);
            if fell || self.powerups[j].lifetime_ticks == 0 {
                self.powerups.swap_remove(j);
                continue;
            }

            let pb = Aabb::from_center(self.powerups[j].x, self.powerups[j].y - 14.0, 18.0, 18.0);
            let mut picked = false;
            for p in &mut self.players {
                if p.is_dead() || !p.ingame || !p.can_move {
                    continue;
                }
                if pb.intersects(&player_hurtbox(p)) {
                    let kind = self.powerups[j].kind;
                    match kind {
                        PowerUpKind::Health50 => {
                            p.status.poison_ticks = 0;
                            p.health = (p.health + 50.0).min(MAX_HEALTH);
                        }
                        PowerUpKind::FullHealth => {
                            p.status.poison_ticks = 0;
                            p.health = MAX_HEALTH;
                        }
                        PowerUpKind::JumpBoost => p.jump_height = (p.jump_height + 5.0).min(27.0),
                        PowerUpKind::SpeedBoost => p.speed = (p.speed + 0.6).min(2.6),
                        PowerUpKind::Invincible => p.status.invincible_ticks = INVINCIBLE_PU_TICKS,
                        PowerUpKind::ExtraLife => {
                            if p.lives > 0 {
                                p.lives += 1;
                            }
                        }
                        PowerUpKind::Rage => {
                            p.status.rage_ticks = RAGE_DURATION_TICKS;
                            events.push(SimEvent::RageActivated {
                                player_id: p.id,
                                x: p.x,
                                y: p.y - 20.0,
                            });
                        }
                    }
                    events.push(SimEvent::PowerUpPickup {
                        x: self.powerups[j].x,
                        y: self.powerups[j].y - 14.0,
                        player_id: p.id,
                        kind,
                    });
                    picked = true;
                    break;
                }
            }
            if picked {
                self.powerups.swap_remove(j);
            } else {
                j += 1;
            }
        }
    }

    fn step_plunger(&mut self, events: &mut Vec<SimEvent>) {
        if self.config.mode != GameMode::Deathmatch(DeathmatchSubMode::CaptureThePlunger) {
            return;
        }
        if let Some(pl) = self.plunger.as_mut() {
            pl.grace_ticks = pl.grace_ticks.saturating_sub(1);
            let mut p_idx = None;
            let fell = step_body_physics(
                &mut pl.x,
                &mut pl.y,
                &mut pl.vx,
                &mut pl.vy,
                &mut pl.on_floor,
                &mut p_idx,
                12.0,
                0.45,
                false,
                &self.platforms,
                &self.walls,
                self.map.over_edge,
            );
            if fell {
                pl.x = 0.0;
                pl.y = -150.0;
                pl.vx = 0.0;
                pl.vy = 0.0;
            }
            if pl.grace_ticks == 0 {
                let pb = Aabb::from_center(pl.x, pl.y - 10.0, 18.0, 18.0);
                for p in &mut self.players {
                    if !p.is_dead() && p.ingame && pb.intersects(&player_hurtbox(p)) {
                        p.holding_plunger = true;
                        events.push(SimEvent::PlungerPicked { player_id: p.id });
                        self.plunger = None;
                        break;
                    }
                }
            }
        } else {
            for p in &mut self.players {
                if p.holding_plunger && !p.is_dead() {
                    p.flag_ticks_remaining = p.flag_ticks_remaining.saturating_sub(1);
                    if p.flag_ticks_remaining == 0 {
                        self.match_over = true;
                        self.winner_id = p.id;
                        self.winner_team = p.team;
                        events.push(SimEvent::MatchEnded {
                            winner_id: p.id,
                            winner_team: p.team,
                        });
                    }
                }
            }
        }
    }

    fn step_hazards(&mut self, events: &mut Vec<SimEvent>) {
        match self.map.hazard {
            HazardKind::TownCars | HazardKind::Cows => {
                if self.tick % 260 == 120 {
                    let from_left = self.rng.gen_bool(0.5);
                    let id = self.next_entity_id;
                    self.next_entity_id += 1;
                    let y = self.bounds.low_plat - 28.0;
                    let is_car = self.map.hazard == HazardKind::TownCars;
                    self.hazards.push(super::weapon::HazardEntity {
                        id,
                        x: if from_left { -520.0 } else { 520.0 },
                        y,
                        vx: if from_left { 16.0 } else { -16.0 },
                        vy: 0.0,
                        half_w: 44.0,
                        half_h: 22.0,
                        damage: 25.0,
                        kbx: 24.0,
                        kby: -18.0,
                        age_ticks: 0,
                        max_ticks: 90,
                        sprite_key: if is_car { "hazard_car" } else { "hazard_cow" }.into(),
                    });
                    events.push(SimEvent::Sfx {
                        x: 0.0,
                        name: if is_car { "car_crash_1" } else { "cow_moo_1" }.into(),
                    });
                }
            }
            HazardKind::CastleArrows | HazardKind::Meteors => {
                if self.tick % 110 == 55 {
                    let id = self.next_entity_id;
                    self.next_entity_id += 1;
                    let rx = self
                        .rng
                        .gen_range(self.bounds.l_plat.min(-100.0)..=self.bounds.r_plat.max(100.0));
                    let is_meteor = self.map.hazard == HazardKind::Meteors;
                    self.hazards.push(super::weapon::HazardEntity {
                        id,
                        x: rx,
                        y: -360.0,
                        vx: self.rng.gen_range(-2.5..=2.5),
                        vy: 11.0,
                        half_w: 16.0,
                        half_h: 18.0,
                        damage: 18.0,
                        kbx: 10.0,
                        kby: -12.0,
                        age_ticks: 0,
                        max_ticks: 90,
                        sprite_key: if is_meteor {
                            "hazard_meteor"
                        } else {
                            "hazard_arrow"
                        }
                        .into(),
                    });
                }
            }
            HazardKind::LabLasers => {
                if self.tick % 200 == 100 {
                    let id = self.next_entity_id;
                    self.next_entity_id += 1;
                    let ry = self.rng.gen_range(-140.0..=80.0);
                    self.hazards.push(super::weapon::HazardEntity {
                        id,
                        x: -460.0,
                        y: ry,
                        vx: 28.0,
                        vy: 0.0,
                        half_w: 50.0,
                        half_h: 7.0,
                        damage: 20.0,
                        kbx: 16.0,
                        kby: -8.0,
                        age_ticks: 0,
                        max_ticks: 45,
                        sprite_key: "hazard_laser".into(),
                    });
                    events.push(SimEvent::Sfx {
                        x: 0.0,
                        name: "laser_fire".into(),
                    });
                }
            }
            HazardKind::LavaEruption => {
                if self.tick % 190 == 95 {
                    let id = self.next_entity_id;
                    self.next_entity_id += 1;
                    let rx = self
                        .rng
                        .gen_range(self.bounds.l_plat.min(-100.0)..=self.bounds.r_plat.max(100.0));
                    self.hazards.push(super::weapon::HazardEntity {
                        id,
                        x: rx,
                        y: self.map.over_edge,
                        vx: 0.0,
                        vy: -16.0,
                        half_w: 18.0,
                        half_h: 28.0,
                        damage: 22.0,
                        kbx: 8.0,
                        kby: -22.0,
                        age_ticks: 0,
                        max_ticks: 45,
                        sprite_key: "hazard_lava".into(),
                    });
                }
            }
            _ => {}
        }

        let mut i = 0;
        while i < self.hazards.len() {
            self.hazards[i].age_ticks += 1;
            self.hazards[i].x += self.hazards[i].vx;
            self.hazards[i].y += self.hazards[i].vy;
            if self.hazards[i].sprite_key == "hazard_lava" {
                self.hazards[i].vy += 0.7;
            }
            if self.hazards[i].age_ticks >= self.hazards[i].max_ticks {
                self.hazards.swap_remove(i);
                continue;
            }
            let h = self.hazards[i].clone();
            let hb = Aabb::from_center(h.x, h.y, h.half_w, h.half_h);
            let spec = HitSpec {
                attacker_id: 0,
                attacker_team: 255,
                attacker_x: h.x,
                attacker_y: h.y,
                facing: if h.vx >= 0.0 { 1.0 } else { -1.0 },
                weapon_id: 0,
                damage: h.damage,
                kbx: h.kbx,
                kby: h.kby,
                friction: KNOCKBACK_FRICTION,
                keep_move: false,
                explosive: false,
                break_shield: false,
                hit_self: false,
                rage_attack: false,
                bounce_target: false,
                blood: false,
                status: WeaponStatus::None,
                sfx: "smash".into(),
            };
            apply_damage_in_box(
                hb,
                &spec,
                &mut self.players,
                &mut self.plunger,
                &self.config,
                &mut self.rng,
                events,
            );
            i += 1;
        }
    }

    fn step_spawners(&mut self, events: &mut Vec<SimEvent>) {
        if self.config.crates_enabled
            && self.crates.len() < 5
            && !self.weapons.weapons.is_empty()
            && self.rng.gen_range(0..2280) < self.config.crate_rate
        {
            if let Some((sx, sy)) = self.pick_spawn_above_platform() {
                let w = &self.weapons.weapons[self.rng.gen_range(0..self.weapons.weapons.len())];
                let id = self.next_entity_id;
                self.next_entity_id += 1;
                self.crates.push(CrateEntity {
                    id,
                    x: sx,
                    y: sy,
                    vx: 0.0,
                    vy: 0.0,
                    on_floor: false,
                    plat_idx: None,
                    weapon_id: w.id,
                    ammo: w.ammo,
                    dropped_by: None,
                    drop_grace_ticks: 0,
                    lifetime_ticks: CRATE_LIFETIME_TICKS,
                    is_mystery: self.rng.gen_range(0..10) == 0,
                    detonate_timer: None,
                    detonate_owner: 0,
                });
                events.push(SimEvent::CrateSpawn { x: sx, y: sy });
            }
        }

        if self.config.powerups_enabled
            && self.powerups.len() < 3
            && self.rng.gen_range(0..2280) < self.config.powerup_rate
        {
            if let Some((sx, sy)) = self.pick_spawn_above_platform() {
                let allow_life = self.config.mode
                    == GameMode::Deathmatch(DeathmatchSubMode::LastStanding);
                let kind = PowerUpKind::from_index(self.rng.gen_range(0..7), allow_life);
                let id = self.next_entity_id;
                self.next_entity_id += 1;
                self.powerups.push(PowerUpEntity {
                    id,
                    x: sx,
                    y: sy,
                    vx: 0.0,
                    vy: 0.0,
                    on_floor: false,
                    plat_idx: None,
                    kind,
                    lifetime_ticks: POWERUP_LIFETIME_TICKS,
                    is_mystery: self.rng.gen_range(0..10) == 0,
                });
            }
        }
    }

    fn pick_spawn_above_platform(&mut self) -> Option<(f32, f32)> {
        if self.platforms.is_empty() {
            return None;
        }
        let idx = self.rng.gen_range(0..self.platforms.len());
        let p = &self.platforms[idx];
        let half = (p.width * 0.4).max(8.0);
        let sx = p.x + self.rng.gen_range(-half..=half);
        let sy = (p.y - 160.0).min(self.bounds.high_plat - 40.0);
        Some((sx, sy))
    }

    fn evaluate_rules(&mut self, events: &mut Vec<SimEvent>) {
        match self.config.mode {
            GameMode::Deathmatch(DeathmatchSubMode::LastStanding) | GameMode::Campaign { .. } => {
                // In Campaign, if P1 dies completely, Team 2 wins immediately
                if matches!(self.config.mode, GameMode::Campaign { .. }) {
                    if let Some(p1) = self.players.first() {
                        if !p1.alive {
                            self.match_over = true;
                            self.winner_id = 2;
                            self.winner_team = 2;
                            events.push(SimEvent::MatchEnded {
                                winner_id: 2,
                                winner_team: 2,
                            });
                            return;
                        }
                    }
                }

                let mut alive_teams: Vec<(u8, u8)> = Vec::new();
                for p in &self.players {
                    if p.alive && !alive_teams.iter().any(|(_, t)| *t == p.team) {
                        alive_teams.push((p.id, p.team));
                    }
                }
                if alive_teams.len() <= 1 && self.players.len() > 1 {
                    self.match_over = true;
                    if let Some((wid, wteam)) = alive_teams.first().copied() {
                        self.winner_id = wid;
                        self.winner_team = wteam;
                        events.push(SimEvent::MatchEnded {
                            winner_id: wid,
                            winner_team: wteam,
                        });
                    }
                }
            }
            GameMode::Deathmatch(DeathmatchSubMode::MostKills) => {
                if let Some(p) = self
                    .players
                    .iter()
                    .find(|p| p.kills >= self.config.target_kills)
                {
                    self.match_over = true;
                    self.winner_id = p.id;
                    self.winner_team = p.team;
                    events.push(SimEvent::MatchEnded {
                        winner_id: p.id,
                        winner_team: p.team,
                    });
                }
            }
            GameMode::Survival => {
                if let Some(p1) = self.players.first() {
                    if !p1.alive {
                        self.match_over = true;
                        self.winner_id = 0;
                        self.winner_team = 0;
                        events.push(SimEvent::MatchEnded {
                            winner_id: 0,
                            winner_team: 0,
                        });
                        return;
                    }
                }
                if let Some(challenger) = self.players.get_mut(1) {
                    if !challenger.alive && challenger.state == PlayerState::Respawning {
                        self.survival_wave += 1;
                        let char_id = self.rng.gen_range(1..=42);
                        challenger.appearance = Appearance::from_character(char_id);
                        challenger.name = character_name(char_id).to_string();
                        challenger.ai_level = match self.survival_wave {
                            1..=3 => 1,
                            4..=6 => 2,
                            _ => 3,
                        };
                        challenger.lives = 1;
                        challenger.alive = true;
                        let (sx, sy) = self.map.spawns.get(1).copied().unwrap_or((140.0, -40.0));
                        challenger.reset_for_respawn(sx, sy, false);
                    }
                }
            }
            GameMode::Deathmatch(DeathmatchSubMode::CaptureThePlunger) => {}
        }
    }
}
