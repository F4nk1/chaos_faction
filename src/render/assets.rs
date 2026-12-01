use std::collections::HashMap;
use std::fs;

use macroquad::audio::{load_sound, Sound};
use macroquad::models::{draw_mesh, Mesh, Vertex};
use macroquad::prelude::*;
use serde::Deserialize;

use super::animations::{mat_transform_point, mat_trs, AnimationBank, Mat2x3};

#[derive(Debug, Clone, Deserialize)]
pub struct AtlasRegion {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
    pub pivot_x: f32,
    pub pivot_y: f32,
}

#[derive(Debug, Clone, Deserialize)]
struct AtlasManifest {
    texture: String,
    #[serde(default = "default_texel_scale")]
    texel_scale: f32,
    regions: HashMap<String, AtlasRegion>,
}

fn default_texel_scale() -> f32 {
    0.5
}

pub struct SpriteAtlas {
    pub texture: Texture2D,
    pub texel_scale: f32,
    pub regions: HashMap<String, AtlasRegion>,
}

impl SpriteAtlas {
    pub async fn load(ron_path: &str) -> Result<Self, String> {
        let text = fs::read_to_string(ron_path)
            .map_err(|e| format!("Failed reading atlas manifest {ron_path}: {e}"))?;
        let manifest: AtlasManifest =
            ron::from_str(&text).map_err(|e| format!("Failed parsing {ron_path}: {e}"))?;
        let texture = load_texture(&manifest.texture)
            .await
            .map_err(|e| format!("Failed loading atlas texture {}: {e}", manifest.texture))?;
        texture.set_filter(FilterMode::Linear);
        Ok(Self {
            texture,
            texel_scale: manifest.texel_scale,
            regions: manifest.regions,
        })
    }

    /// Renders a sprite region transformed by an exact 2x3 Flash affine matrix `m`
    /// (preserving arbitrary skew, reflection, non-uniform scale, rotation, and exact Flash `(0,0)` pivot!).
    pub fn draw_affine(&self, key: &str, m: Mat2x3, tint: Color) -> bool {
        let Some(reg) = self.regions.get(key) else {
            return false;
        };

        let s = self.texel_scale;
        let x0 = -reg.pivot_x * s;
        let y0 = -reg.pivot_y * s;
        let x1 = (reg.w as f32 - reg.pivot_x) * s;
        let y1 = (reg.h as f32 - reg.pivot_y) * s;

        let tw = self.texture.width().max(1.0);
        let th = self.texture.height().max(1.0);
        // Inset UV by 0.25 texel to prevent atlas neighbor bleed under linear filtering
        let u0 = (reg.x as f32 + 0.25) / tw;
        let v0 = (reg.y as f32 + 0.25) / th;
        let u1 = (reg.x as f32 + reg.w as f32 - 0.25) / tw;
        let v1 = (reg.y as f32 + reg.h as f32 - 0.25) / th;

        let p00 = mat_transform_point(m, x0, y0);
        let p10 = mat_transform_point(m, x1, y0);
        let p11 = mat_transform_point(m, x1, y1);
        let p01 = mat_transform_point(m, x0, y1);

        let col: [u8; 4] = tint.into();
        let vertices = vec![
            Vertex {
                position: vec3(p00.0, p00.1, 0.0),
                uv: vec2(u0, v0),
                color: col,
                normal: vec4(0.0, 0.0, 1.0, 0.0),
            },
            Vertex {
                position: vec3(p10.0, p10.1, 0.0),
                uv: vec2(u1, v0),
                color: col,
                normal: vec4(0.0, 0.0, 1.0, 0.0),
            },
            Vertex {
                position: vec3(p11.0, p11.1, 0.0),
                uv: vec2(u1, v1),
                color: col,
                normal: vec4(0.0, 0.0, 1.0, 0.0),
            },
            Vertex {
                position: vec3(p01.0, p01.1, 0.0),
                uv: vec2(u0, v1),
                color: col,
                normal: vec4(0.0, 0.0, 1.0, 0.0),
            },
        ];

        let mesh = Mesh {
            vertices,
            indices: vec![0, 1, 2, 0, 2, 3],
            texture: Some(self.texture.clone()),
        };
        draw_mesh(&mesh);
        true
    }

    pub fn draw_region(
        &self,
        key: &str,
        x: f32,
        y: f32,
        scale_x: f32,
        scale_y: f32,
        rotation_deg: f32,
        tint: Color,
    ) -> bool {
        self.draw_affine(key, mat_trs(x, y, scale_x, scale_y, rotation_deg), tint)
    }
}

pub struct GameAssets {
    pub parts: Option<SpriteAtlas>,
    pub weapons: Option<SpriteAtlas>,
    pub props: Option<SpriteAtlas>,
    pub animations: AnimationBank,
    pub map_skies: HashMap<u8, Texture2D>,
    pub map_stages: HashMap<u8, Texture2D>,
    pub map_fgs: HashMap<u8, Texture2D>,
    pub sfx: HashMap<String, Sound>,
    pub music: HashMap<String, Sound>,
}

const PRELOAD_SFX: &[&str] = &[
    "punch_big",
    "slash_1",
    "slash_2",
    "slash_3",
    "explosion_1",
    "explosion_2",
    "explosion_3",
    "crate_break_1",
    "crate_impact",
    "shield_hit_1",
    "shield_hit_2",
    "drop",
    "drop_thud",
    "shotgun_load",
    "laser_fire",
    "freeze",
    "flame_snd",
    "electric_zap_1",
    "chainsaw_loop",
    "bowling_ball_hit",
    "anvil",
    "smash",
    "plunger_get",
    "select",
    "menu_select_1",
    "back",
    "button_hover",
    "cheer_1",
    "car_crash_1",
    "cow_moo_1",
    "male_hit_1",
    "male_die_1",
    "male_grunt_1",
    "male_laugh_1",
    "male_big_1",
    "kid_hit_1",
    "kid_die_1",
    "kid_grunt_1",
    "kid_laugh_1",
    "kid_big_1",
    "gruff_hit_1",
    "gruff_die_1",
    "gruff_grunt_1",
    "gruff_laugh_1",
    "gruff_big_1",
    "animal_hit_1",
    "animal_die_1",
    "animal_grunt_1",
    "animal_laugh_1",
    "animal_big_1",
    "snide_hit_1",
    "snide_die_1",
    "snide_grunt_1",
    "snide_laugh_1",
    "snide_big_1",
];

impl GameAssets {
    pub async fn load_all() -> Self {
        let parts = SpriteAtlas::load("assets/atlases/parts.ron").await.ok();
        let weapons = SpriteAtlas::load("assets/atlases/weapons.ron").await.ok();
        let props = SpriteAtlas::load("assets/atlases/props.ron").await.ok();
        let animations = AnimationBank::load_from_ron("assets/data/animations.ron")
            .unwrap_or_else(|_| AnimationBank::fallback());

        let mut map_skies = HashMap::new();
        let mut map_stages = HashMap::new();
        let mut map_fgs = HashMap::new();

        for id in 1..=15u8 {
            let sky_p = format!("assets/maps/sky_{id:02}.png");
            if let Ok(tex) = load_texture(&sky_p).await {
                tex.set_filter(FilterMode::Linear);
                map_skies.insert(id, tex);
            }
            let st_p = format!("assets/maps/stage_{id:02}.png");
            if let Ok(tex) = load_texture(&st_p).await {
                tex.set_filter(FilterMode::Linear);
                map_stages.insert(id, tex);
            }
            let fg_p = format!("assets/maps/fg_{id:02}.png");
            if let Ok(tex) = load_texture(&fg_p).await {
                tex.set_filter(FilterMode::Linear);
                map_fgs.insert(id, tex);
            }
        }

        let mut sfx = HashMap::new();
        for &name in PRELOAD_SFX {
            let p = format!("assets/audio/sfx/{name}.wav");
            if let Ok(snd) = load_sound(&p).await {
                sfx.insert(name.to_string(), snd);
            }
        }

        let mut music = HashMap::new();
        for track in [
            "menu_loop",
            "loop_1",
            "loop_2",
            "loop_3",
            "loop_4",
            "loop_5",
            "loop_6",
            "loop_7",
            "loop_8",
            "loop_9",
            "loop_10",
            "loop_11",
            "loop_12",
            "loop_13",
            "loop_14",
            "loop_15a",
        ] {
            let p = format!("assets/audio/music/{track}.ogg");
            if let Ok(snd) = load_sound(&p).await {
                music.insert(track.to_string(), snd);
            }
        }

        Self {
            parts,
            weapons,
            props,
            animations,
            map_skies,
            map_stages,
            map_fgs,
            sfx,
            music,
        }
    }
}
