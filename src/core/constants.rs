//! Core simulation constants directly extracted from Chaos Faction 2 (frame_903/DoAction.as & SWF header).

/// Original SWF frame rate: 38.0 FPS. Keeping fixed simulation at 38 Hz preserves
/// exact physics trajectories, jump arcs, knockback curves, and weapon frame data.
pub const TICK_HZ: u32 = 38;
pub const TICK_DT: f32 = 1.0 / 38.0;

/// Original Flash Stage dimensions (world origin is centered at 0,0 inside `_root.all`).
pub const STAGE_W: f32 = 800.0;
pub const STAGE_H: f32 = 600.0;

/// Physics constants from `genericwalk` and `genericPhys`.
pub const PLAYER_GRAVITY: f32 = 1.3;
pub const OBJECT_GRAVITY: f32 = 1.0;
pub const BASE_JUMP_HEIGHT: f32 = 17.0;
pub const HUMAN_SPEED: f32 = 1.2;
pub const AI_SPEED: f32 = 0.8;
pub const WALK_ACCEL_BONUS: f32 = 0.3;
pub const DEFAULT_FLOOR_FRICTION: f32 = 1.2;
pub const FROZEN_FLOOR_FRICTION: f32 = 1.05;
pub const AIR_CONTROL_FRICTION: f32 = 1.2;
pub const KNOCKBACK_FRICTION: f32 = 1.0;

/// Collision dimensions extracted from `DefineSprite_2000` (`f_sensor`) and `DefineSprite_2001` (`area`).
pub const PLAYER_COLLIDER_HALF_W: f32 = 18.0;
pub const PLAYER_COLLIDER_H: f32 = 40.0;
pub const PLAYER_HURTBOX_HALF_W: f32 = 24.0;
pub const PLAYER_HURTBOX_H: f32 = 38.0;

/// Combat & gameplay rules constants.
pub const MAX_PLAYERS: usize = 6;
pub const MAX_HEALTH: f32 = 100.0;
pub const MAX_SHIELD: f32 = 100.0;
pub const RAGE_COMBO_THRESHOLD: u8 = 4;
pub const RAGE_DURATION_TICKS: u16 = 380; // ~10s at 38 Hz
pub const INVINCIBLE_RESPAWN_TICKS: u16 = 76; // 2s spawn invincibility
pub const INVINCIBLE_PU_TICKS: u16 = 216; // Matches DefineSprite_1226_invincible pu (216f)
pub const RESPAWN_DELAY_TICKS: u16 = 60;
pub const CRATE_LIFETIME_TICKS: u16 = 300;
pub const POWERUP_LIFETIME_TICKS: u16 = 300;

/// Reconstructed character names from `frame_1/DoAction.as` (`pNames1..3`).
pub const CHARACTER_NAMES: [&str; 42] = [
    "Monkey",
    "Douglas",
    "Zombie",
    "Tiger",
    "Guardsman",
    "Knight",
    "Alien",
    "Gladiator",
    "Lion",
    "Cap'n Black",
    "Vladimir",
    "Spectre",
    "Fox",
    "Dexter",
    "Zack",
    "Punk",
    "Kevin",
    "Derek",
    "Bruce",
    "Eskimo Joe",
    "Polar Bear",
    "Carbonite",
    "Builder",
    "Scientist",
    "Hybrid",
    "Robot",
    "Umbungo",
    "Weebl",
    "Futility",
    "Ragin' Brain",
    "Madness",
    "Awesome Face",
    "Hominid",
    "Gorilli",
    "Mechalo",
    "Vortigon",
    "Bitey",
    "Salad Fingers",
    "Dad 'n' Me",
    "Tank Man",
    "Hypergon",
    "Minigon",
];

pub fn character_name(id: u8) -> &'static str {
    let idx = id.saturating_sub(1) as usize;
    CHARACTER_NAMES.get(idx).copied().unwrap_or("Fighter")
}
