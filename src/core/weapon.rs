use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WeaponArchetype {
    Melee,
    Hitscan,
    Projectile,
    Ballistic,
    Homing,
    Beam,
    Deployable,
    Special,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WeaponStatus {
    None,
    Freeze,
    Burn,
    Poison,
    Paralyze,
    Explosive,
    Trampoline,
    Trap,
    Squash,
    Vampire,
    Egg,
    Net,
    Teleport,
    DetonateCrates,
}

/// Exact 2x3 SWF affine matrix `(a, b, c, d, tx, ty)` for placing a character's custom hand on a weapon.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct HandGripDef {
    pub m: (f32, f32, f32, f32, f32, f32),
    pub in_front: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WeaponDef {
    pub id: u8,
    pub name: String,
    pub ammo: u16,
    pub archetype: WeaponArchetype,
    pub alt_archetype: WeaponArchetype,
    pub anim_primary: String,
    pub anim_secondary: String,
    pub damage: f32,
    pub knockback_x: f32,
    pub knockback_y: f32,
    pub startup_ticks: u16,
    pub fire_rate_ticks: u16,
    pub recovery_ticks: u16,
    pub projectile_speed: f32,
    pub range: f32,
    pub status: WeaponStatus,
    pub hat_override: u8,
    pub speed_delta: f32,
    pub jump_delta: f32,
    pub pickup_sfx: String,
    pub hand_grips: Vec<HandGripDef>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WeaponCatalog {
    pub weapons: Vec<WeaponDef>,
}

impl WeaponCatalog {
    pub fn load_from_ron<P: AsRef<Path>>(path: P) -> Result<Self, String> {
        let text = fs::read_to_string(path.as_ref())
            .map_err(|e| format!("Failed to read weapons catalog {:?}: {e}", path.as_ref()))?;
        ron::from_str(&text).map_err(|e| format!("Failed to parse weapons RON: {e}"))
    }

    pub fn get(&self, id: u8) -> Option<&WeaponDef> {
        self.weapons.iter().find(|w| w.id == id)
    }

    pub fn fallback_test_catalog() -> Self {
        Self {
            weapons: vec![
                WeaponDef {
                    id: 1,
                    name: "Tommy Gun".into(),
                    ammo: 15,
                    archetype: WeaponArchetype::Hitscan,
                    alt_archetype: WeaponArchetype::Hitscan,
                    anim_primary: "rifle1".into(),
                    anim_secondary: "rifle1".into(),
                    damage: 8.0,
                    knockback_x: 4.0,
                    knockback_y: -1.0,
                    startup_ticks: 1,
                    fire_rate_ticks: 3,
                    recovery_ticks: 2,
                    projectile_speed: 0.0,
                    range: 540.0,
                    status: WeaponStatus::None,
                    hat_override: 0,
                    speed_delta: 0.0,
                    jump_delta: 0.0,
                    pickup_sfx: "rifle1_load".into(),
                    hand_grips: vec![],
                },
                WeaponDef {
                    id: 4,
                    name: "Katana".into(),
                    ammo: 12,
                    archetype: WeaponArchetype::Melee,
                    alt_archetype: WeaponArchetype::Melee,
                    anim_primary: "katana1".into(),
                    anim_secondary: "katana3".into(),
                    damage: 25.0,
                    knockback_x: 12.0,
                    knockback_y: -5.0,
                    startup_ticks: 4,
                    fire_rate_ticks: 12,
                    recovery_ticks: 6,
                    projectile_speed: 0.0,
                    range: 74.0,
                    status: WeaponStatus::None,
                    hat_override: 47,
                    speed_delta: 0.0,
                    jump_delta: 0.0,
                    pickup_sfx: "slash_1".into(),
                    hand_grips: vec![],
                },
                WeaponDef {
                    id: 6,
                    name: "Trident".into(),
                    ammo: 5,
                    archetype: WeaponArchetype::Melee,
                    alt_archetype: WeaponArchetype::Projectile,
                    anim_primary: "trident1".into(),
                    anim_secondary: "trident2".into(),
                    damage: 22.0,
                    knockback_x: 14.0,
                    knockback_y: -6.0,
                    startup_ticks: 4,
                    fire_rate_ticks: 14,
                    recovery_ticks: 6,
                    projectile_speed: 19.0,
                    range: 80.0,
                    status: WeaponStatus::None,
                    hat_override: 0,
                    speed_delta: 0.0,
                    jump_delta: 0.0,
                    pickup_sfx: "trident_hit".into(),
                    hand_grips: vec![],
                },
                WeaponDef {
                    id: 9,
                    name: "RPG".into(),
                    ammo: 3,
                    archetype: WeaponArchetype::Projectile,
                    alt_archetype: WeaponArchetype::Projectile,
                    anim_primary: "RPG".into(),
                    anim_secondary: "RPG".into(),
                    damage: 30.0,
                    knockback_x: 20.0,
                    knockback_y: -20.0,
                    startup_ticks: 6,
                    fire_rate_ticks: 22,
                    recovery_ticks: 10,
                    projectile_speed: 16.0,
                    range: 700.0,
                    status: WeaponStatus::Explosive,
                    hat_override: 0,
                    speed_delta: 0.0,
                    jump_delta: 0.0,
                    pickup_sfx: "crate_break_1".into(),
                    hand_grips: vec![],
                },
            ],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PowerUpKind {
    Health50,
    FullHealth,
    JumpBoost,
    SpeedBoost,
    Invincible,
    ExtraLife,
    Rage,
}

impl PowerUpKind {
    pub fn from_index(idx: u8, allow_extra_life: bool) -> Self {
        match idx % 7 {
            0 => Self::Health50,
            1 => Self::FullHealth,
            2 => Self::JumpBoost,
            3 => Self::SpeedBoost,
            4 => Self::Invincible,
            5 => {
                if allow_extra_life {
                    Self::ExtraLife
                } else {
                    Self::Health50
                }
            }
            _ => Self::Rage,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CrateEntity {
    pub id: u32,
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub on_floor: bool,
    pub plat_idx: Option<usize>,
    pub weapon_id: u8,
    pub ammo: u16,
    pub dropped_by: Option<u8>,
    pub drop_grace_ticks: u16,
    pub lifetime_ticks: u16,
    pub is_mystery: bool,
    pub detonate_timer: Option<u16>,
    pub detonate_owner: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PowerUpEntity {
    pub id: u32,
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub on_floor: bool,
    pub plat_idx: Option<usize>,
    pub kind: PowerUpKind,
    pub lifetime_ticks: u16,
    pub is_mystery: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProjectileKind {
    Straight,
    Ballistic,
    Homing,
    Mine,
    Trampoline,
    MouseTrap,
    DecoyCrate,
    Anvil,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectileEntity {
    pub id: u32,
    pub owner_id: u8,
    pub owner_team: u8,
    pub weapon_id: u8,
    pub kind: ProjectileKind,
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub facing: f32,
    pub rotation: f32,
    pub damage: f32,
    pub knockback_x: f32,
    pub knockback_y: f32,
    pub status: WeaponStatus,
    pub age_ticks: u16,
    pub max_ticks: u16,
    pub on_floor: bool,
    pub armed: bool,
    pub bounce: f32,
    pub sprite_key: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlungerEntity {
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub rotation: f32,
    pub on_floor: bool,
    pub grace_ticks: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HazardEntity {
    pub id: u32,
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub half_w: f32,
    pub half_h: f32,
    pub damage: f32,
    pub kbx: f32,
    pub kby: f32,
    pub age_ticks: u16,
    pub max_ticks: u16,
    pub sprite_key: String,
}
