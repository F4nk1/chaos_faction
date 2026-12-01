use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HazardKind {
    None,
    TownCars,
    Cows,
    CastleArrows,
    Meteors,
    WaterSplash,
    LabLasers,
    LavaEruption,
    SlipperyIce,
    CrateChutes,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MapLayerDef {
    pub path: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlatformDef {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub friction: f32,
    pub bounce: f32,
    pub move_amp_x: f32,
    pub move_amp_y: f32,
    pub move_speed: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WallDef {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MapDef {
    pub id: u8,
    pub name: String,
    pub theme: String,
    pub over_edge: f32,
    pub music: String,
    pub hazard: HazardKind,
    pub sky_rgb: (u8, u8, u8),
    pub sky_layer: Option<MapLayerDef>,
    pub stage_layer: Option<MapLayerDef>,
    pub fg_layer: Option<MapLayerDef>,
    pub platforms: Vec<PlatformDef>,
    pub walls: Vec<WallDef>,
    pub spawns: Vec<(f32, f32)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MapCatalog {
    pub maps: Vec<MapDef>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuntimePlatform {
    pub base_x: f32,
    pub base_y: f32,
    pub x: f32,
    pub y: f32,
    pub dx: f32,
    pub dy: f32,
    pub width: f32,
    pub height: f32,
    pub friction: f32,
    pub bounce: f32,
    pub move_amp_x: f32,
    pub move_amp_y: f32,
    pub move_speed: f32,
}

impl RuntimePlatform {
    pub fn from_def(def: &PlatformDef, mirror: bool) -> Self {
        let bx = if mirror { -def.x } else { def.x };
        Self {
            base_x: bx,
            base_y: def.y,
            x: bx,
            y: def.y,
            dx: 0.0,
            dy: 0.0,
            width: def.width,
            height: def.height,
            friction: def.friction,
            bounce: def.bounce,
            move_amp_x: def.move_amp_x,
            move_amp_y: def.move_amp_y,
            move_speed: def.move_speed,
        }
    }

    pub fn update(&mut self, tick: u32, idx: usize) {
        if self.move_speed > 0.0 && (self.move_amp_x != 0.0 || self.move_amp_y != 0.0) {
            let phase = tick as f32 * self.move_speed + idx as f32 * 1.5;
            let nx = self.base_x + phase.sin() * self.move_amp_x;
            let ny = self.base_y + phase.cos() * self.move_amp_y;
            self.dx = nx - self.x;
            self.dy = ny - self.y;
            self.x = nx;
            self.y = ny;
        } else {
            self.dx = 0.0;
            self.dy = 0.0;
        }
    }

    pub fn left(&self) -> f32 {
        self.x - self.width * 0.5
    }

    pub fn right(&self) -> f32 {
        self.x + self.width * 0.5
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct MapBounds {
    pub l_plat: f32,
    pub r_plat: f32,
    pub low_plat: f32,
    pub high_plat: f32,
}

impl MapBounds {
    pub fn compute(platforms: &[RuntimePlatform], over_edge: f32, level_id: u8) -> Self {
        let mut l_plat = 0.0_f32;
        let mut r_plat = 0.0_f32;
        let mut low_plat = 0.0_f32;
        let mut high_plat = 0.0_f32;
        for p in platforms {
            if p.y < over_edge {
                l_plat = l_plat.min(p.left());
                r_plat = r_plat.max(p.right());
                low_plat = low_plat.max(p.y + 10.0);
                high_plat = high_plat.min(p.y);
            }
        }
        if level_id == 15 {
            low_plat = low_plat.max(330.0);
        }
        Self {
            l_plat,
            r_plat,
            low_plat,
            high_plat,
        }
    }
}

impl MapCatalog {
    pub fn load_from_ron<P: AsRef<Path>>(path: P) -> Result<Self, String> {
        let text = fs::read_to_string(path.as_ref())
            .map_err(|e| format!("Failed to read map catalog {:?}: {e}", path.as_ref()))?;
        ron::from_str(&text).map_err(|e| format!("Failed to parse map catalog RON: {e}"))
    }

    pub fn get(&self, id: u8) -> &MapDef {
        self.maps
            .iter()
            .find(|m| m.id == id)
            .unwrap_or(&self.maps[0])
    }

    pub fn fallback_test_catalog() -> Self {
        Self {
            maps: vec![MapDef {
                id: 1,
                name: "Test Arena".into(),
                theme: "Town".into(),
                over_edge: 500.0,
                music: "loop_1".into(),
                hazard: HazardKind::None,
                sky_rgb: (90, 140, 200),
                sky_layer: None,
                stage_layer: None,
                fg_layer: None,
                platforms: vec![
                    PlatformDef {
                        x: 0.0,
                        y: 120.0,
                        width: 640.0,
                        height: 28.0,
                        friction: 1.2,
                        bounce: 0.0,
                        move_amp_x: 0.0,
                        move_amp_y: 0.0,
                        move_speed: 0.0,
                    },
                    PlatformDef {
                        x: -180.0,
                        y: -10.0,
                        width: 180.0,
                        height: 24.0,
                        friction: 1.2,
                        bounce: 0.0,
                        move_amp_x: 0.0,
                        move_amp_y: 0.0,
                        move_speed: 0.0,
                    },
                    PlatformDef {
                        x: 180.0,
                        y: -10.0,
                        width: 180.0,
                        height: 24.0,
                        friction: 1.2,
                        bounce: 0.0,
                        move_amp_x: 0.0,
                        move_amp_y: 0.0,
                        move_speed: 0.0,
                    },
                ],
                walls: vec![],
                spawns: vec![
                    (-150.0, 90.0),
                    (150.0, 90.0),
                    (-180.0, -40.0),
                    (180.0, -40.0),
                ],
            }],
        }
    }
}
