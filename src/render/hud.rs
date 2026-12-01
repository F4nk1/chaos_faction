use macroquad::prelude::*;

use crate::core::constants::{MAX_HEALTH, MAX_SHIELD, TICK_HZ};
use crate::core::events::SimEvent;
use crate::core::rules::{DeathmatchSubMode, GameMode, MatchConfig};
use crate::core::weapon::WeaponCatalog;
use crate::core::world::WorldSnapshot;

use super::puppet::team_color;

pub struct KillFeedEntry {
    pub text: String,
    pub life: f32,
}

#[derive(Default)]
pub struct HudState {
    pub killfeed: Vec<KillFeedEntry>,
}

impl HudState {
    pub fn ingest_events(&mut self, events: &[SimEvent], snap: &WorldSnapshot) {
        for ev in events {
            if let SimEvent::PlayerDied {
                victim_id,
                killer_id,
                ..
            } = ev
            {
                let vname = snap
                    .players
                    .iter()
                    .find(|p| p.id == *victim_id)
                    .map(|p| p.name.as_str())
                    .unwrap_or("Fighter");
                let msg = if *killer_id == 0 || *killer_id == *victim_id {
                    format!("{vname} fell!")
                } else {
                    let kname = snap
                        .players
                        .iter()
                        .find(|p| p.id == *killer_id)
                        .map(|p| p.name.as_str())
                        .unwrap_or("Fighter");
                    format!("{kname} KO'd {vname}")
                };
                self.killfeed.insert(0, KillFeedEntry { text: msg, life: 4.5 });
                if self.killfeed.len() > 4 {
                    self.killfeed.pop();
                }
            }
        }
    }

    pub fn update(&mut self, dt: f32) {
        for k in &mut self.killfeed {
            k.life -= dt;
        }
        self.killfeed.retain(|k| k.life > 0.0);
    }

    pub fn draw(
        &self,
        snap: &WorldSnapshot,
        config: &MatchConfig,
        weapons: &WeaponCatalog,
        net_label: &str,
        cam: &Camera2D,
    ) {
        let sw = screen_width();
        let sh = screen_height();

        // Top bar: Mode, Map, Net/FPS info
        draw_rectangle(0.0, 0.0, sw, 32.0, Color::new(0.05, 0.06, 0.1, 0.72));
        let mode_txt = match config.mode {
            GameMode::Deathmatch(DeathmatchSubMode::LastStanding) => "DEATHMATCH: LAST STANDING",
            GameMode::Deathmatch(DeathmatchSubMode::MostKills) => "DEATHMATCH: MOST KILLS",
            GameMode::Deathmatch(DeathmatchSubMode::CaptureThePlunger) => "CAPTURE THE PLUNGER",
            GameMode::Survival => "SURVIVAL MODE",
        };
        draw_text(mode_txt, 14.0, 22.0, 18.0, GOLD);
        if config.mode == GameMode::Survival {
            draw_text(
                &format!("WAVE {}", snap.survival_wave),
                sw * 0.5 - 40.0,
                22.0,
                20.0,
                ORANGE,
            );
        }
        let info = format!(
            "{} | Tick {} | {} FPS | [ESC] Lobby",
            net_label,
            snap.tick,
            get_fps()
        );
        let tw = measure_text(&info, None, 16, 1.0).width;
        draw_text(&info, sw - tw - 14.0, 21.0, 16.0, LIGHTGRAY);

        // Killfeed (top-right)
        for (i, kf) in self.killfeed.iter().enumerate() {
            let y = 50.0 + i as f32 * 24.0;
            let w = measure_text(&kf.text, None, 17, 1.0).width + 18.0;
            draw_rectangle(sw - w - 12.0, y - 16.0, w, 22.0, Color::new(0.0, 0.0, 0.0, 0.65));
            draw_text(&kf.text, sw - w - 3.0, y, 17.0, WHITE);
        }

        // Offscreen pointers (`DefineSprite_485_offScreen`)
        for p in &snap.players {
            if p.is_dead() || !p.ingame {
                continue;
            }
            let sp = cam.world_to_screen(vec2(p.x, p.y - 20.0));
            if sp.x < 0.0 || sp.x > sw || sp.y < 32.0 || sp.y > sh - 84.0 {
                let px = sp.x.clamp(22.0, sw - 22.0);
                let py = sp.y.clamp(48.0, sh - 96.0);
                let col = team_color(p.team);
                draw_circle(px, py, 14.0, Color::new(0.0, 0.0, 0.0, 0.75));
                draw_circle_lines(px, py, 14.0, 2.5, col);
                draw_text(&format!("P{}", p.id), px - 9.0, py + 5.0, 16.0, col);
            }
        }

        // Bottom fighter status cards (`p stats`)
        let n = snap.players.len().max(1);
        let card_w = ((sw - 40.0) / n as f32).min(210.0);
        let total_w = card_w * n as f32 + (n.saturating_sub(1) as f32) * 8.0;
        let start_x = (sw - total_w) * 0.5;
        let card_y = sh - 78.0;

        for (i, p) in snap.players.iter().enumerate() {
            let cx = start_x + i as f32 * (card_w + 8.0);
            let col = team_color(p.team);
            draw_rectangle(cx, card_y, card_w, 70.0, Color::new(0.06, 0.07, 0.11, 0.84));
            draw_rectangle_lines(
                cx,
                card_y,
                card_w,
                70.0,
                if p.is_rage() { 3.0 } else { 2.0 },
                if p.is_rage() { GOLD } else { col },
            );

            // Name & Lives / Kills / Flag Timer
            let short_name: String = p.name.chars().take(13).collect();
            draw_text(&short_name, cx + 8.0, card_y + 18.0, 16.0, WHITE);

            let stat_str = match config.mode {
                GameMode::Deathmatch(DeathmatchSubMode::CaptureThePlunger) => {
                    let secs = p.flag_ticks_remaining / TICK_HZ;
                    format!("{:02}:{:02}", secs / 60, secs % 60)
                }
                GameMode::Deathmatch(DeathmatchSubMode::MostKills) => format!("{} KO", p.kills),
                _ => {
                    if p.lives >= 0 {
                        format!("x{} | {}K", p.lives, p.kills)
                    } else {
                        format!("{}K", p.kills)
                    }
                }
            };
            let sw_stat = measure_text(&stat_str, None, 15, 1.0).width;
            draw_text(&stat_str, cx + card_w - sw_stat - 8.0, card_y + 18.0, 15.0, YELLOW);

            // Health bar
            let bar_w = card_w - 16.0;
            let hp_pct = (p.health / MAX_HEALTH).clamp(0.0, 1.0);
            draw_rectangle(cx + 8.0, card_y + 25.0, bar_w, 12.0, Color::new(0.2, 0.05, 0.05, 1.0));
            let hp_col = if hp_pct > 0.45 { GREEN } else if hp_pct > 0.2 { ORANGE } else { RED };
            draw_rectangle(cx + 8.0, card_y + 25.0, bar_w * hp_pct, 12.0, hp_col);

            // Shield bar
            let sh_pct = (p.shield / MAX_SHIELD).clamp(0.0, 1.0);
            draw_rectangle(cx + 8.0, card_y + 40.0, bar_w, 6.0, Color::new(0.08, 0.14, 0.22, 1.0));
            draw_rectangle(cx + 8.0, card_y + 40.0, bar_w * sh_pct, 6.0, SKYBLUE);

            // Weapon & Ammo
            let wep_txt = if p.weapon_id != 0 {
                let wname = weapons
                    .get(p.weapon_id)
                    .map(|w| w.name.as_str())
                    .unwrap_or("Weapon");
                format!("{} ({})", wname, p.ammo)
            } else if p.is_rage() {
                "RAGE ACTIVE!".into()
            } else {
                format!("Unarmed | Combo {}/4", p.combo)
            };
            draw_text(&wep_txt, cx + 8.0, card_y + 62.0, 14.0, LIGHTGRAY);
        }

        // Match over overlay
        if snap.match_over {
            draw_rectangle(0.0, 0.0, sw, sh, Color::new(0.0, 0.0, 0.0, 0.55));
            let winner_name = snap
                .players
                .iter()
                .find(|p| p.id == snap.winner_id)
                .map(|p| format!("{} WINS!", p.name))
                .unwrap_or_else(|| "MATCH OVER!".into());
            let tw = measure_text(&winner_name, None, 48, 1.0).width;
            draw_text(&winner_name, (sw - tw) * 0.5, sh * 0.44, 48.0, GOLD);
            let sub = "Press [ENTER] for Rematch or [ESC] to return to Lobby";
            let sw2 = measure_text(sub, None, 22, 1.0).width;
            draw_text(sub, (sw - sw2) * 0.5, sh * 0.54, 22.0, WHITE);
        }
    }
}
