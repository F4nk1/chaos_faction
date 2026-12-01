use macroquad::audio::{play_sound, stop_sound, PlaySoundParams};

use crate::core::events::{SimEvent, VoiceCue};

use super::assets::GameAssets;

pub struct AudioManager {
    pub master_vol: f32,
    pub music_vol: f32,
    pub muted: bool,
    current_music: Option<String>,
}

impl Default for AudioManager {
    fn default() -> Self {
        Self {
            master_vol: 0.7,
            music_vol: 0.45,
            muted: false,
            current_music: None,
        }
    }
}

impl AudioManager {
    pub fn play_music(&mut self, assets: &GameAssets, track: &str) {
        if self.current_music.as_deref() == Some(track) {
            return;
        }
        if let Some(prev) = self.current_music.take() {
            if let Some(snd) = assets.music.get(&prev) {
                stop_sound(snd);
            }
        }
        if self.muted {
            return;
        }
        if let Some(snd) = assets.music.get(track) {
            play_sound(
                snd,
                PlaySoundParams {
                    looped: true,
                    volume: self.music_vol * self.master_vol,
                },
            );
            self.current_music = Some(track.to_string());
        }
    }

    pub fn play_sfx(&self, assets: &GameAssets, name: &str, vol_scale: f32) {
        if self.muted || name == "none" {
            return;
        }
        if let Some(snd) = assets.sfx.get(name) {
            play_sound(
                snd,
                PlaySoundParams {
                    looped: false,
                    volume: (self.master_vol * vol_scale).clamp(0.0, 1.0),
                },
            );
        }
    }

    pub fn ingest_events(&self, assets: &GameAssets, events: &[SimEvent]) {
        for ev in events {
            match ev {
                SimEvent::Hit { sfx, rage, .. } => {
                    self.play_sfx(assets, sfx, if *rage { 0.95 } else { 0.7 });
                    if *rage {
                        self.play_sfx(assets, "cheer_1", 0.55);
                    }
                }
                SimEvent::ShieldBlock { .. } => {
                    self.play_sfx(assets, "shield_hit_1", 0.75);
                }
                SimEvent::Explosion { .. } => {
                    self.play_sfx(assets, "explosion_1", 0.9);
                }
                SimEvent::CratePickup { sfx, .. } => {
                    self.play_sfx(assets, "crate_break_1", 0.65);
                    self.play_sfx(assets, sfx, 0.7);
                }
                SimEvent::PowerUpPickup { .. } => {
                    self.play_sfx(assets, "select", 0.75);
                }
                SimEvent::PlungerPicked { .. } => {
                    self.play_sfx(assets, "plunger_get", 0.85);
                }
                SimEvent::Voice { bank, cue, .. } => {
                    let suffix = match cue {
                        VoiceCue::Hit => "hit_1",
                        VoiceCue::Die => "die_1",
                        VoiceCue::Grunt => "grunt_1",
                        VoiceCue::Laugh => "laugh_1",
                        VoiceCue::Big => "big_1",
                    };
                    let key = format!("{}_{}", bank.prefix(), suffix);
                    self.play_sfx(assets, &key, 0.6);
                }
                SimEvent::Sfx { name, .. } => {
                    self.play_sfx(assets, name, 0.65);
                }
                SimEvent::LandShock { .. } => {
                    self.play_sfx(assets, "drop_thud", 0.65);
                }
                _ => {}
            }
        }
    }
}
