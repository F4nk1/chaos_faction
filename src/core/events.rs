use serde::{Deserialize, Serialize};

use super::weapon::PowerUpKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VoiceBank {
    Male,
    Gruff,
    Animal,
    Kid,
    Snide,
}

impl VoiceBank {
    pub fn from_character_id(id: u8) -> Self {
        match id {
            5 | 8 | 11 | 31 | 35 | 36 | 40 | 41 => Self::Male,
            2 | 6 | 10 | 18 | 19 | 20 | 22 | 23 | 25 | 39 => Self::Gruff,
            3 | 4 | 9 | 21 | 30 | 34 | 37 => Self::Animal,
            14 | 15 | 16 | 27 | 28 | 29 | 32 | 33 | 42 => Self::Kid,
            _ => Self::Snide,
        }
    }

    pub fn prefix(self) -> &'static str {
        match self {
            Self::Male => "male",
            Self::Gruff => "gruff",
            Self::Animal => "animal",
            Self::Kid => "kid",
            Self::Snide => "snide",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VoiceCue {
    Hit,
    Die,
    Grunt,
    Laugh,
    Big,
}

/// Pure simulation events emitted by `core::WorldState::step`.
/// Replicated to clients so rendering/audio/VFX remain 100% decoupled from simulation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum SimEvent {
    Hit {
        x: f32,
        y: f32,
        dir: f32,
        damage: f32,
        rage: bool,
        blood: bool,
        sfx: String,
    },
    ShieldBlock {
        x: f32,
        y: f32,
        dir: f32,
        shield_pct: f32,
    },
    Explosion {
        x: f32,
        y: f32,
        radius: f32,
    },
    HitscanBeam {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        weapon_id: u8,
    },
    Jump {
        x: f32,
        y: f32,
        is_boost: bool,
    },
    LandShock {
        x: f32,
        y: f32,
        strength: f32,
    },
    CrateSpawn {
        x: f32,
        y: f32,
    },
    CratePickup {
        x: f32,
        y: f32,
        player_id: u8,
        weapon_id: u8,
        sfx: String,
    },
    PowerUpPickup {
        x: f32,
        y: f32,
        player_id: u8,
        kind: PowerUpKind,
    },
    PlayerDied {
        victim_id: u8,
        killer_id: u8,
        weapon_id: u8,
        exploded: bool,
        x: f32,
        y: f32,
        multikill: u8,
    },
    RageActivated {
        player_id: u8,
        x: f32,
        y: f32,
    },
    ScreenShake {
        intensity: f32,
    },
    PlungerPicked {
        player_id: u8,
    },
    PlungerDropped {
        x: f32,
        y: f32,
    },
    Voice {
        x: f32,
        bank: VoiceBank,
        cue: VoiceCue,
    },
    Sfx {
        x: f32,
        name: String,
    },
    MatchEnded {
        winner_id: u8,
        winner_team: u8,
    },
}
