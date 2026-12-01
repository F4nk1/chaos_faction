use serde::{Deserialize, Serialize};

use super::constants::*;
use super::events::VoiceBank;

pub const PART_NONE: u8 = 50;
pub const HAT_PLUNGER: u8 = 48;
pub const HAND_GLOVES: u8 = 49;

/// Modular puppet appearance matching Chaos Faction 2's 7 customizable parts
/// (`frame_1/DoAction.as` L365..442). `50` (`PART_NONE`) means part removed/empty.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Appearance {
    pub body: u8,
    pub eyes: u8,
    pub mouth: u8,
    pub feet: u8,
    pub hands: u8,
    pub hair: u8,
    pub hat: u8,
    pub voice: VoiceBank,
}

impl Appearance {
    /// Exact canonical preset appearance for characters `1..=42` from `frame_1/DoAction.as` L381..430!
    pub fn from_character(id: u8) -> Self {
        let cid = id.clamp(1, 42);
        let has_hair = matches!(cid, 2 | 11 | 14 | 15 | 16 | 17 | 18 | 19 | 24 | 27 | 33 | 37);
        let has_hat = matches!(cid, 2 | 5 | 8 | 10 | 15 | 20 | 23 | 25);
        let no_eyes = matches!(cid, 6 | 30);
        let no_mouth = matches!(cid, 6 | 7 | 8 | 28 | 31 | 34 | 35 | 36 | 39 | 41 | 42);
        let no_feet = matches!(cid, 12 | 28 | 29);
        let hands = if matches!(cid, 2 | 17 | 18) { 14 } else { cid };

        Self {
            body: cid,
            eyes: if no_eyes { PART_NONE } else { cid },
            mouth: if no_mouth { PART_NONE } else { cid },
            feet: if no_feet { PART_NONE } else { cid },
            hands,
            hair: if has_hair { cid } else { PART_NONE },
            hat: if has_hat { cid } else { PART_NONE },
            voice: VoiceBank::from_character_id(cid),
        }
    }

    pub fn has_feet(&self) -> bool {
        self.feet != 0 && self.feet != PART_NONE
    }
}

impl Default for Appearance {
    fn default() -> Self {
        Self::from_character(15) // Zack
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AttackKind {
    Punch(u8),     // 1..=3 quick, 4 = Wind-up KAPOW!
    JumpPunch,
    Kick(u8),      // 1..=3
    JumpKick,
    RagePunch(u8), // 1..=3
    RageKick(u8),  // 1..=3
    Weapon { weapon_id: u8, alt: bool },
    Taunt,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlayerState {
    IdleWalk,
    Jump,
    Fall,
    Duck,
    Roll,
    Stomp,
    SideSwipe,
    Boost,
    WindupCharge,
    Attack { kind: AttackKind, hit_fired: bool },
    Flinch,
    Dead,
    Respawning,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct StatusEffects {
    pub cold: f32,
    pub frozen_ticks: u16,
    pub paralyzed_ticks: u16,
    pub poison_ticks: u16,
    pub burn_ticks: u16,
    pub squashed_ticks: u16,
    pub netted_ticks: u16,
    pub egged_ticks: u16,
    pub invincible_ticks: u16,
    pub rage_ticks: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Player {
    pub id: u8,
    pub name: String,
    pub team: u8,
    pub is_ai: bool,
    pub ai_level: u8,
    pub owner_peer: Option<u64>,
    pub appearance: Appearance,

    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub facing: f32,
    pub rotation: f32,
    pub scale_x: f32,
    pub scale_y: f32,

    pub on_floor: bool,
    pub plat_idx: Option<usize>,
    pub last_plat_idx: Option<usize>,
    pub over_plat_idx: Option<usize>,
    pub floor_friction: f32,
    pub air_friction: f32,
    pub l_wall: bool,
    pub r_wall: bool,
    pub can_move: bool,
    pub can_boost: bool,
    pub can_side: bool,
    pub bounce_next_land: bool,
    pub speed: f32,
    pub jump_height: f32,

    pub state: PlayerState,
    pub state_tick: u16,
    pub walk_cycle: f32,
    pub z_hold_ticks: u8,

    pub health: f32,
    pub shield: f32,
    pub lives: i16,
    pub alive: bool,
    pub ingame: bool,
    pub combo: u8,
    pub weapon_id: u8,
    pub ammo: u16,
    pub weapon_hat_override: u8,
    pub weapon_speed_delta: f32,
    pub weapon_jump_delta: f32,
    pub last_hit_by: u8,
    pub last_hit_weapon: u8,
    pub status: StatusEffects,

    pub kills: u16,
    pub deaths: u16,
    pub suicides: u16,
    pub multikill: u8,
    pub multikill_timer: u16,
    pub flag_ticks_remaining: u32,
    pub holding_plunger: bool,

    pub ai_follow_id: u8,
    pub ai_evading: bool,
    pub ai_jump_cooldown: u8,
}

impl Player {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: u8,
        name: String,
        team: u8,
        is_ai: bool,
        ai_level: u8,
        owner_peer: Option<u64>,
        appearance: Appearance,
        lives: i16,
        flag_ticks: u32,
        spawn_x: f32,
        spawn_y: f32,
    ) -> Self {
        let base_speed = if is_ai { AI_SPEED } else { HUMAN_SPEED };
        let facing = if spawn_x > 0.0 { -1.0 } else { 1.0 };
        Self {
            id,
            name,
            team,
            is_ai,
            ai_level: ai_level.clamp(1, 3),
            owner_peer,
            appearance,
            x: spawn_x,
            y: spawn_y,
            vx: 0.0,
            vy: 0.0,
            facing,
            rotation: 0.0,
            scale_x: 1.0,
            scale_y: 1.0,
            on_floor: false,
            plat_idx: None,
            last_plat_idx: None,
            over_plat_idx: None,
            floor_friction: DEFAULT_FLOOR_FRICTION,
            air_friction: AIR_CONTROL_FRICTION,
            l_wall: false,
            r_wall: false,
            can_move: true,
            can_boost: true,
            can_side: true,
            bounce_next_land: false,
            speed: base_speed,
            jump_height: BASE_JUMP_HEIGHT,
            state: PlayerState::Fall,
            state_tick: 0,
            walk_cycle: 0.0,
            z_hold_ticks: 0,
            health: MAX_HEALTH,
            shield: MAX_SHIELD,
            lives,
            alive: true,
            ingame: true,
            combo: 0,
            weapon_id: 0,
            ammo: 0,
            weapon_hat_override: 0,
            weapon_speed_delta: 0.0,
            weapon_jump_delta: 0.0,
            last_hit_by: id,
            last_hit_weapon: 0,
            status: StatusEffects {
                invincible_ticks: INVINCIBLE_RESPAWN_TICKS,
                ..Default::default()
            },
            kills: 0,
            deaths: 0,
            suicides: 0,
            multikill: 0,
            multikill_timer: 0,
            flag_ticks_remaining: flag_ticks,
            holding_plunger: false,
            ai_follow_id: if id == 1 { 2 } else { 1 },
            ai_evading: false,
            ai_jump_cooldown: 0,
        }
    }

    pub fn is_dead(&self) -> bool {
        matches!(self.state, PlayerState::Dead | PlayerState::Respawning)
    }

    pub fn is_ducking(&self) -> bool {
        self.state == PlayerState::Duck
    }

    pub fn is_attacking(&self) -> bool {
        matches!(
            self.state,
            PlayerState::Attack { .. }
                | PlayerState::Stomp
                | PlayerState::SideSwipe
                | PlayerState::WindupCharge
        )
    }

    pub fn is_rolling(&self) -> bool {
        self.state == PlayerState::Roll
    }

    pub fn is_invincible(&self) -> bool {
        self.status.invincible_ticks > 0
    }

    pub fn is_rage(&self) -> bool {
        self.status.rage_ticks > 0
    }

    pub fn is_frozen(&self) -> bool {
        self.status.frozen_ticks > 0
    }

    pub fn is_trapped(&self) -> bool {
        self.status.paralyzed_ticks > 0 || self.status.netted_ticks > 0 || self.is_frozen()
    }

    pub fn effective_speed(&self) -> f32 {
        (self.speed + self.weapon_speed_delta).max(0.35)
    }

    pub fn effective_jump_height(&self) -> f32 {
        (self.jump_height + self.weapon_jump_delta).max(8.0)
    }

    pub fn active_hat(&self) -> u8 {
        if self.holding_plunger {
            HAT_PLUNGER
        } else if self.weapon_hat_override != 0 {
            self.weapon_hat_override
        } else {
            self.appearance.hat
        }
    }

    pub fn reset_for_respawn(&mut self, spawn_x: f32, spawn_y: f32, permanent_rage: bool) {
        self.x = spawn_x;
        self.y = spawn_y - 60.0;
        self.vx = 0.0;
        self.vy = 0.0;
        self.facing = if spawn_x > 0.0 { -1.0 } else { 1.0 };
        self.rotation = 0.0;
        self.scale_x = 1.0;
        self.scale_y = 1.0;
        self.on_floor = false;
        self.plat_idx = None;
        self.floor_friction = DEFAULT_FLOOR_FRICTION;
        self.air_friction = AIR_CONTROL_FRICTION;
        self.l_wall = false;
        self.r_wall = false;
        self.can_move = true;
        self.can_boost = true;
        self.can_side = true;
        self.bounce_next_land = false;
        self.speed = if self.is_ai { AI_SPEED } else { HUMAN_SPEED };
        self.jump_height = BASE_JUMP_HEIGHT;
        self.state = PlayerState::Fall;
        self.state_tick = 0;
        self.z_hold_ticks = 0;
        self.health = MAX_HEALTH;
        self.shield = MAX_SHIELD;
        self.ingame = true;
        self.combo = 0;
        self.weapon_id = 0;
        self.ammo = 0;
        self.weapon_hat_override = 0;
        self.weapon_speed_delta = 0.0;
        self.weapon_jump_delta = 0.0;
        self.last_hit_by = self.id;
        self.last_hit_weapon = 0;
        self.holding_plunger = false;
        self.status = StatusEffects {
            invincible_ticks: INVINCIBLE_RESPAWN_TICKS,
            rage_ticks: if permanent_rage { u16::MAX / 2 } else { 0 },
            ..Default::default()
        };
    }

    pub fn set_state(&mut self, next: PlayerState) {
        if self.state == next {
            return;
        }
        if matches!(self.state, PlayerState::Roll | PlayerState::Flinch) {
            self.can_move = true;
        }
        self.state = next;
        self.state_tick = 0;
    }
}
