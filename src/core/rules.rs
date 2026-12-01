use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

use super::player::Appearance;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DeathmatchSubMode {
    LastStanding,
    MostKills,
    CaptureThePlunger,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GameMode {
    Deathmatch(DeathmatchSubMode),
    Survival,
    Campaign { level_id: u8 },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CampaignEnemyDef {
    pub char_id: u8,
    pub lives: i16,
    pub ai_level: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CampaignLevelDef {
    pub level_id: u8,
    pub zone: u8,
    pub title: String,
    pub p1_lives: i16,
    pub ally: Option<(u8, i16)>,
    pub enemies: Vec<CampaignEnemyDef>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CampaignCatalog {
    pub levels: Vec<CampaignLevelDef>,
}

impl CampaignCatalog {
    pub fn load_from_ron<P: AsRef<Path>>(path: P) -> Result<Self, String> {
        let text = fs::read_to_string(path.as_ref())
            .map_err(|e| format!("Failed reading campaign catalog {:?}: {e}", path.as_ref()))?;
        ron::from_str(&text).map_err(|e| format!("Failed parsing campaign RON: {e}"))
    }

    pub fn get(&self, level_id: u8) -> Option<&CampaignLevelDef> {
        self.levels.iter().find(|l| l.level_id == level_id)
    }

    pub fn fallback() -> Self {
        Self {
            levels: vec![CampaignLevelDef {
                level_id: 1,
                zone: 1,
                title: "Town Tussle".into(),
                p1_lives: 5,
                ally: Some((14, 5)),
                enemies: vec![CampaignEnemyDef {
                    char_id: 17,
                    lives: 2,
                    ai_level: 1,
                }],
            }],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FighterSlot {
    pub name: String,
    pub team: u8,
    pub is_ai: bool,
    pub ai_level: u8,
    pub appearance: Appearance,
    pub custom_lives: Option<i16>,
    pub owner_peer: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MatchConfig {
    pub map_id: u8,
    pub mode: GameMode,
    pub lives: i16,
    pub target_kills: u16,
    pub flag_seconds: u16,
    pub damage_multi: f32,
    pub crates_enabled: bool,
    pub powerups_enabled: bool,
    pub crate_rate: u16,
    pub powerup_rate: u16,
    pub rage_mode: bool,
    pub inf_ammo: bool,
    pub spawn_with_weapon: bool,
    pub hazards_enabled: bool,
    pub mirror_map: bool,
    pub seed: u64,
}

impl Default for MatchConfig {
    fn default() -> Self {
        Self {
            map_id: 1,
            mode: GameMode::Deathmatch(DeathmatchSubMode::LastStanding),
            lives: 5,
            target_kills: 10,
            flag_seconds: 45,
            damage_multi: 1.0,
            crates_enabled: true,
            powerups_enabled: true,
            crate_rate: 20,
            powerup_rate: 5,
            rage_mode: false,
            inf_ammo: false,
            spawn_with_weapon: false,
            hazards_enabled: true,
            mirror_map: false,
            seed: 0xCF2_0000_0001,
        }
    }
}
