use macroquad::prelude::*;

use crate::core::constants::character_name;
use crate::core::events::VoiceBank;
use crate::core::map::MapCatalog;
use crate::core::player::{Appearance, PART_NONE};
use crate::core::rules::{CampaignCatalog, DeathmatchSubMode, GameMode};
use crate::core::weapon::WeaponCatalog;
use crate::net::loopback::LoopbackTransport;
#[cfg(feature = "steam")]
use crate::net::steam::SteamTransport;
use crate::net::NetTransport;
use crate::render::assets::GameAssets;
use crate::render::audio::AudioManager;
use crate::render::camera::ArenaCamera;
use crate::render::hud::HudState;
use crate::render::input_capture::capture_local_input;
use crate::render::puppet::{draw_puppet_preview, draw_world};
use crate::render::vfx::VfxSystem;

use super::session::{ClientSession, HostSession};

pub enum ActiveTransport {
    Loopback(LoopbackTransport),
    #[cfg(feature = "steam")]
    Steam(SteamTransport),
}

impl NetTransport for ActiveTransport {
    fn local_peer_id(&self) -> crate::net::PeerId {
        match self {
            Self::Loopback(t) => t.local_peer_id(),
            #[cfg(feature = "steam")]
            Self::Steam(t) => t.local_peer_id(),
        }
    }

    fn local_persona_name(&self) -> String {
        match self {
            Self::Loopback(t) => t.local_persona_name(),
            #[cfg(feature = "steam")]
            Self::Steam(t) => t.local_persona_name(),
        }
    }

    fn host_listen_server(&mut self, max_players: u32) -> Result<(), crate::net::NetError> {
        match self {
            Self::Loopback(t) => t.host_listen_server(max_players),
            #[cfg(feature = "steam")]
            Self::Steam(t) => t.host_listen_server(max_players),
        }
    }

    fn connect_to_host(&mut self, host_id: crate::net::PeerId) -> Result<(), crate::net::NetError> {
        match self {
            Self::Loopback(t) => t.connect_to_host(host_id),
            #[cfg(feature = "steam")]
            Self::Steam(t) => t.connect_to_host(host_id),
        }
    }

    fn join_lobby(&mut self, lobby_id: u64) -> Result<(), crate::net::NetError> {
        match self {
            Self::Loopback(t) => t.join_lobby(lobby_id),
            #[cfg(feature = "steam")]
            Self::Steam(t) => t.join_lobby(lobby_id),
        }
    }

    fn poll(&mut self) -> Vec<crate::net::NetEvent> {
        match self {
            Self::Loopback(t) => t.poll(),
            #[cfg(feature = "steam")]
            Self::Steam(t) => t.poll(),
        }
    }

    fn send(
        &mut self,
        to: crate::net::PeerId,
        mode: crate::net::SendMode,
        payload: &[u8],
    ) -> Result<(), crate::net::NetError> {
        match self {
            Self::Loopback(t) => t.send(to, mode, payload),
            #[cfg(feature = "steam")]
            Self::Steam(t) => t.send(to, mode, payload),
        }
    }

    fn broadcast(&mut self, mode: crate::net::SendMode, payload: &[u8]) {
        match self {
            Self::Loopback(t) => t.broadcast(mode, payload),
            #[cfg(feature = "steam")]
            Self::Steam(t) => t.broadcast(mode, payload),
        }
    }

    fn disconnect_all(&mut self) {
        match self {
            Self::Loopback(t) => t.disconnect_all(),
            #[cfg(feature = "steam")]
            Self::Steam(t) => t.disconnect_all(),
        }
    }

    fn connected_peers(&self) -> Vec<crate::net::PeerId> {
        match self {
            Self::Loopback(t) => t.connected_peers(),
            #[cfg(feature = "steam")]
            Self::Steam(t) => t.connected_peers(),
        }
    }

    fn active_lobby_id(&self) -> Option<u64> {
        match self {
            Self::Loopback(t) => t.active_lobby_id(),
            #[cfg(feature = "steam")]
            Self::Steam(t) => t.active_lobby_id(),
        }
    }

    fn transport_name(&self) -> &'static str {
        match self {
            Self::Loopback(t) => t.transport_name(),
            #[cfg(feature = "steam")]
            Self::Steam(t) => t.transport_name(),
        }
    }
}

pub enum ActiveSession {
    None,
    Host(HostSession<ActiveTransport>),
    Client(ClientSession<ActiveTransport>),
}

pub struct GameApp {
    pub maps: MapCatalog,
    pub weapons: WeaponCatalog,
    pub campaign: CampaignCatalog,
    pub assets: GameAssets,
    pub audio: AudioManager,
    pub camera: ArenaCamera,
    pub vfx: VfxSystem,
    pub hud: HudState,
    pub session: ActiveSession,
    pub local_preset_id: u8,
    pub local_appearance: Appearance,
    pub preview_weapon_id: u8,
    pub selected_campaign_level: u8,
    pub show_debug_hitboxes: bool,
    pub join_id_input: String,
    pub join_as_lobby: bool,
    pub banner_error: Option<String>,
    pub accumulator: f32,
    pub local_tick: u32,
}

impl GameApp {
    pub async fn new() -> Self {
        let maps = MapCatalog::load_from_ron("assets/data/maps.ron")
            .unwrap_or_else(|_| MapCatalog::fallback_test_catalog());
        let weapons = WeaponCatalog::load_from_ron("assets/data/weapons.ron")
            .unwrap_or_else(|_| WeaponCatalog::fallback_test_catalog());
        let campaign = CampaignCatalog::load_from_ron("assets/data/campaign.ron")
            .unwrap_or_else(|_| CampaignCatalog::fallback());
        let assets = GameAssets::load_all().await;

        Self {
            maps,
            weapons,
            campaign,
            assets,
            audio: AudioManager::default(),
            camera: ArenaCamera::default(),
            vfx: VfxSystem::default(),
            hud: HudState::default(),
            session: ActiveSession::None,
            local_preset_id: 15,
            local_appearance: Appearance::from_character(15),
            preview_weapon_id: 0,
            selected_campaign_level: 1,
            show_debug_hitboxes: false,
            join_id_input: String::new(),
            join_as_lobby: true,
            banner_error: None,
            accumulator: 0.0,
            local_tick: 0,
        }
    }

    fn try_create_steam_transport(&mut self) -> Option<ActiveTransport> {
        #[cfg(feature = "steam")]
        {
            match SteamTransport::init() {
                Ok(st) => {
                    self.banner_error = None;
                    Some(ActiveTransport::Steam(st))
                }
                Err(e) => {
                    self.banner_error = Some(format!(
                        "{e}. Ensure Steam is running and steam_appid.txt contains 480."
                    ));
                    None
                }
            }
        }
        #[cfg(not(feature = "steam"))]
        {
            self.banner_error = Some("Built without `steam` feature enabled.".into());
            None
        }
    }

    pub fn update_and_draw(&mut self) {
        let dt = get_frame_time().min(0.1);

        if is_key_pressed(KeyCode::M) {
            self.audio.muted = !self.audio.muted;
        }
        if is_key_pressed(KeyCode::F3) {
            self.show_debug_hitboxes = !self.show_debug_hitboxes;
        }

        match &self.session {
            ActiveSession::None => {
                self.audio.play_music(&self.assets, "menu_loop");
                self.draw_main_menu();
            }
            ActiveSession::Host(h) if h.world.is_none() => {
                self.audio.play_music(&self.assets, "menu_loop");
                self.update_and_draw_host_lobby();
            }
            ActiveSession::Client(c) if !c.in_match => {
                self.audio.play_music(&self.assets, "menu_loop");
                self.update_and_draw_client_lobby();
            }
            _ => {
                self.update_and_draw_match(dt);
            }
        }
    }

    fn cycle_part(val: &mut u8, max_id: u8, allow_none: bool, delta: i32) {
        let mut cur = if *val == PART_NONE { 0i32 } else { *val as i32 };
        let min_v = if allow_none { 0 } else { 1 };
        let max_v = max_id as i32;
        cur += delta;
        if cur < min_v {
            cur = max_v;
        } else if cur > max_v {
            cur = min_v;
        }
        *val = if cur == 0 { PART_NONE } else { cur as u8 };
    }

    fn fmt_part(val: u8) -> String {
        if val == 0 || val == PART_NONE {
            "NONE".into()
        } else {
            format!("#{val:02}")
        }
    }

    fn draw_main_menu(&mut self) {
        clear_background(Color::from_rgba(14, 17, 27, 255));
        let sw = screen_width();
        let sh = screen_height();

        // Header
        let title = "CHAOS FACTION 2 // HD NATIVE EDITION";
        let tw = measure_text(title, None, 40, 1.0).width;
        draw_text(title, (sw - tw) * 0.5 + 3.0, 56.0 + 3.0, 40.0, BLACK);
        draw_text(title, (sw - tw) * 0.5, 56.0, 40.0, GOLD);

        let sub = "2x Vector HD Assets | Exact SWF Matrix Rig | 38 Hz Authoritative Listen Server (Steam AppID 480)";
        let sw_sub = measure_text(sub, None, 16, 1.0).width;
        draw_text(sub, (sw - sw_sub) * 0.5, 82.0, 16.0, LIGHTGRAY);

        // Left column: Game Modes & Steam Multiplayer
        let lx = sw * 0.5 - 480.0;
        let lx = lx.max(24.0);
        let btn_w = 410.0;
        let btn_h = 42.0;

        // 1. Campaign Mode Box (Zones 1..3, 15 stages -> Hypergon)
        draw_rectangle(lx, 106.0, btn_w, 96.0, Color::from_rgba(24, 29, 45, 255));
        draw_rectangle_lines(lx, 106.0, btn_w, 96.0, 2.0, GOLD);
        let camp_def = self.campaign.get(self.selected_campaign_level);
        let (zone_num, stage_title) = camp_def
            .map(|c| (c.zone, c.title.as_str()))
            .unwrap_or((1, "Town Tussle"));
        draw_text(
            &format!(
                "CAMPAIGN (Zone {} - Stage {}/15): {}",
                zone_num, self.selected_campaign_level, stage_title
            ),
            lx + 12.0,
            132.0,
            18.0,
            GOLD,
        );
        if ui_button(lx + 12.0, 146.0, 44.0, 42.0, "<") {
            self.selected_campaign_level = if self.selected_campaign_level <= 1 {
                15
            } else {
                self.selected_campaign_level - 1
            };
        }
        if ui_button(lx + 62.0, 146.0, 44.0, 42.0, ">") {
            self.selected_campaign_level = if self.selected_campaign_level >= 15 {
                1
            } else {
                self.selected_campaign_level + 1
            };
        }
        if ui_button(lx + 116.0, 146.0, 282.0, 42.0, "PLAY CAMPAIGN STAGE") {
            let t = ActiveTransport::Loopback(LoopbackTransport::standalone(1, "Player 1"));
            let mut host = HostSession::new(t, self.local_appearance);
            let _ = host.open_lobby();
            host.start_campaign_level(
                self.selected_campaign_level,
                &self.campaign,
                &self.maps,
                &self.weapons,
            );
            self.session = ActiveSession::Host(host);
            self.vfx = VfxSystem::default();
            self.hud = HudState::default();
            self.accumulator = 0.0;
            return;
        }

        // 2. Local Deathmatch / Survival Lobby
        if ui_button(lx, 218.0, btn_w, btn_h, "CUSTOM MATCH / DEATHMATCH / SURVIVAL (LOCAL)") {
            let t = ActiveTransport::Loopback(LoopbackTransport::standalone(1, "Player 1"));
            let mut host = HostSession::new(t, self.local_appearance);
            let _ = host.open_lobby();
            self.session = ActiveSession::Host(host);
            self.banner_error = None;
            return;
        }

        // 3. Steam Host Listen Server
        if ui_button(lx, 272.0, btn_w, btn_h, "HOST STEAM LISTEN SERVER (APPID 480)") {
            if let Some(t) = self.try_create_steam_transport() {
                let mut host = HostSession::new(t, self.local_appearance);
                match host.open_lobby() {
                    Ok(()) => {
                        self.session = ActiveSession::Host(host);
                        return;
                    }
                    Err(e) => self.banner_error = Some(e.to_string()),
                }
            }
        }

        // 4. Steam Join Box
        draw_text(
            "Join Friend's Steam Lobby ID or Host SteamID64:",
            lx,
            344.0,
            17.0,
            LIGHTGRAY,
        );
        while let Some(ch) = get_char_pressed() {
            if ch.is_ascii_digit() && self.join_id_input.len() < 22 {
                self.join_id_input.push(ch);
            }
        }
        if is_key_pressed(KeyCode::Backspace) {
            self.join_id_input.pop();
        }
        draw_rectangle(lx, 354.0, 236.0, 38.0, Color::from_rgba(9, 11, 18, 255));
        draw_rectangle_lines(lx, 354.0, 236.0, 38.0, 2.0, SKYBLUE);
        let display_id = if self.join_id_input.is_empty() {
            "<type Steam ID>".to_string()
        } else {
            self.join_id_input.clone()
        };
        draw_text(&display_id, lx + 10.0, 379.0, 19.0, WHITE);

        let mode_lbl = if self.join_as_lobby { "LOBBY" } else { "HOST ID" };
        if ui_button(lx + 244.0, 354.0, 82.0, 38.0, mode_lbl) {
            self.join_as_lobby = !self.join_as_lobby;
        }
        if ui_button(lx + 332.0, 354.0, 78.0, 38.0, "JOIN") {
            if let Ok(parsed_id) = self.join_id_input.parse::<u64>() {
                if let Some(t) = self.try_create_steam_transport() {
                    let mut client = ClientSession::new(t, self.local_appearance);
                    let res = if self.join_as_lobby {
                        client.join_lobby_id(parsed_id)
                    } else {
                        client.connect_host_id(parsed_id)
                    };
                    match res {
                        Ok(()) => {
                            self.session = ActiveSession::Client(client);
                            return;
                        }
                        Err(e) => self.banner_error = Some(e.to_string()),
                    }
                }
            } else {
                self.banner_error = Some("Enter numeric Steam Lobby ID or SteamID64.".into());
            }
        }

        if let Some(err) = &self.banner_error {
            draw_rectangle(lx, 404.0, btn_w, 52.0, Color::new(0.45, 0.08, 0.08, 0.92));
            draw_text(err, lx + 8.0, 434.0, 15.0, WHITE);
        }

        // Right column: Full 7-Part Character Customizer + Live 2.5x HD Puppet Preview!
        let rx = (lx + btn_w + 36.0).min(sw - 510.0);
        let rw = 486.0;
        draw_rectangle(rx, 106.0, rw, 388.0, Color::from_rgba(22, 26, 40, 255));
        draw_rectangle_lines(rx, 106.0, rw, 388.0, 2.0, SKYBLUE);
        draw_text("CHARACTER EDITOR (7 MODULAR PARTS)", rx + 16.0, 134.0, 20.0, SKYBLUE);

        // Preset selector
        if ui_button(rx + 16.0, 146.0, 38.0, 32.0, "<") {
            self.local_preset_id = if self.local_preset_id <= 1 {
                42
            } else {
                self.local_preset_id - 1
            };
            self.local_appearance = Appearance::from_character(self.local_preset_id);
        }
        if ui_button(rx + 236.0, 146.0, 38.0, 32.0, ">") {
            self.local_preset_id = if self.local_preset_id >= 42 {
                1
            } else {
                self.local_preset_id + 1
            };
            self.local_appearance = Appearance::from_character(self.local_preset_id);
        }
        let preset_txt = format!(
            "Preset #{:02}: {}",
            self.local_preset_id,
            character_name(self.local_preset_id)
        );
        draw_text(&preset_txt, rx + 62.0, 168.0, 18.0, GOLD);

        // 7 individual part rows
        let rows: [(&str, u8, bool); 7] = [
            ("Body", 42, false),
            ("Eyes", 49, true),
            ("Mouth", 49, true),
            ("Hair", 49, true),
            ("Hat", 49, true),
            ("Hands", 48, false),
            ("Feet", 49, true),
        ];

        for (idx, (lbl, max_id, allow_none)) in rows.iter().enumerate() {
            let ry = 190.0 + idx as f32 * 36.0;
            draw_text(lbl, rx + 18.0, ry + 21.0, 18.0, LIGHTGRAY);
            let minus = ui_button(rx + 104.0, ry, 34.0, 28.0, "-");
            let plus = ui_button(rx + 224.0, ry, 34.0, 28.0, "+");
            let delta = if minus { -1 } else if plus { 1 } else { 0 };

            let val_str = match idx {
                0 => {
                    if delta != 0 {
                        Self::cycle_part(&mut self.local_appearance.body, *max_id, *allow_none, delta);
                        self.local_appearance.voice =
                            VoiceBank::from_character_id(self.local_appearance.body);
                    }
                    Self::fmt_part(self.local_appearance.body)
                }
                1 => {
                    if delta != 0 {
                        Self::cycle_part(&mut self.local_appearance.eyes, *max_id, *allow_none, delta);
                    }
                    Self::fmt_part(self.local_appearance.eyes)
                }
                2 => {
                    if delta != 0 {
                        Self::cycle_part(&mut self.local_appearance.mouth, *max_id, *allow_none, delta);
                    }
                    Self::fmt_part(self.local_appearance.mouth)
                }
                3 => {
                    if delta != 0 {
                        Self::cycle_part(&mut self.local_appearance.hair, *max_id, *allow_none, delta);
                    }
                    Self::fmt_part(self.local_appearance.hair)
                }
                4 => {
                    if delta != 0 {
                        Self::cycle_part(&mut self.local_appearance.hat, *max_id, *allow_none, delta);
                    }
                    Self::fmt_part(self.local_appearance.hat)
                }
                5 => {
                    if delta != 0 {
                        Self::cycle_part(&mut self.local_appearance.hands, *max_id, *allow_none, delta);
                    }
                    Self::fmt_part(self.local_appearance.hands)
                }
                _ => {
                    if delta != 0 {
                        Self::cycle_part(&mut self.local_appearance.feet, *max_id, *allow_none, delta);
                    }
                    Self::fmt_part(self.local_appearance.feet)
                }
            };
            draw_text(&val_str, rx + 154.0, ry + 21.0, 18.0, WHITE);
        }

        // Live 2.5x HD Puppet Preview Box + Weapon Tester!
        let px_box = rx + 280.0;
        draw_rectangle(px_box, 146.0, 190.0, 270.0, Color::from_rgba(14, 17, 26, 255));
        draw_rectangle_lines(px_box, 146.0, 190.0, 270.0, 1.5, DARKGRAY);
        draw_puppet_preview(
            px_box + 95.0,
            325.0,
            2.4,
            &self.local_appearance,
            self.preview_weapon_id,
            &self.weapons,
            &self.assets,
        );
        if !self.local_appearance.has_feet() {
            draw_text("(Footless: Kicks Off)", px_box + 20.0, 406.0, 14.0, ORANGE);
        }

        // Weapon tester below preview
        if ui_button(px_box, 424.0, 34.0, 30.0, "<") {
            self.preview_weapon_id = if self.preview_weapon_id == 0 {
                45
            } else {
                self.preview_weapon_id - 1
            };
        }
        if ui_button(px_box + 156.0, 424.0, 34.0, 30.0, ">") {
            self.preview_weapon_id = (self.preview_weapon_id + 1) % 46;
        }
        let wname = if self.preview_weapon_id == 0 {
            "Unarmed"
        } else {
            self.weapons
                .get(self.preview_weapon_id)
                .map(|w| w.name.as_str())
                .unwrap_or("Weapon")
        };
        draw_text(wname, px_box + 40.0, 445.0, 15.0, YELLOW);
        draw_text("Test Weapon Grip", px_box + 40.0, 472.0, 14.0, GRAY);

        // Controls footer
        draw_rectangle(0.0, sh - 76.0, sw, 76.0, Color::new(0.04, 0.05, 0.09, 0.90));
        draw_text(
            "CONTROLS: Arrows/WASD = Move & Double-Jump | Z/J = Primary / Hold for KAPOW! | X/K = Kick / Alt Weapon | Z+X (Air) = Side-Swipe",
            20.0,
            sh - 46.0,
            16.0,
            LIGHTGRAY,
        );
        draw_text(
            "          Down = Shield / Air Stomp | Down+Dir = Dodge Roll | Q/E = Drop Weapon | Shift = Unarmed | T = Taunt | F3 = Hitboxes | M = Mute",
            20.0,
            sh - 20.0,
            16.0,
            LIGHTGRAY,
        );
    }

    fn update_and_draw_host_lobby(&mut self) {
        let mut go_back = false;
        let mut start_now = false;

        if let ActiveSession::Host(host) = &mut self.session {
            host.poll_network();

            clear_background(Color::from_rgba(16, 19, 30, 255));
            let sw = screen_width();
            draw_text("MATCH LOBBY (AUTHORITATIVE LISTEN SERVER)", 28.0, 44.0, 30.0, GOLD);
            draw_text(&host.status_message, 28.0, 72.0, 18.0, SKYBLUE);

            // Arena selector (1..15)
            let map = self.maps.get(host.config.map_id);
            let y0 = 104.0;
            draw_text(
                &format!("Arena ({}/15): {} [{}]", map.id, map.name, map.theme),
                28.0,
                y0 + 24.0,
                22.0,
                WHITE,
            );
            if ui_button(450.0, y0, 44.0, 34.0, "<") {
                host.config.map_id = if host.config.map_id <= 1 {
                    15
                } else {
                    host.config.map_id - 1
                };
                host.broadcast_lobby_update();
            }
            if ui_button(502.0, y0, 44.0, 34.0, ">") {
                host.config.map_id = if host.config.map_id >= 15 {
                    1
                } else {
                    host.config.map_id + 1
                };
                host.broadcast_lobby_update();
            }

            // Mode selector
            let y1 = 150.0;
            let mode_name = match host.config.mode {
                GameMode::Deathmatch(DeathmatchSubMode::LastStanding) => "Deathmatch: Last Standing",
                GameMode::Deathmatch(DeathmatchSubMode::MostKills) => "Deathmatch: Most Kills",
                GameMode::Deathmatch(DeathmatchSubMode::CaptureThePlunger) => "Capture The Plunger",
                GameMode::Survival => "Survival (Endless Waves)",
                GameMode::Campaign { .. } => "Campaign Stage",
            };
            draw_text(&format!("Mode: {mode_name}"), 28.0, y1 + 24.0, 22.0, WHITE);
            if ui_button(450.0, y1, 96.0, 34.0, "NEXT MODE") {
                host.config.mode = match host.config.mode {
                    GameMode::Deathmatch(DeathmatchSubMode::LastStanding) => {
                        GameMode::Deathmatch(DeathmatchSubMode::MostKills)
                    }
                    GameMode::Deathmatch(DeathmatchSubMode::MostKills) => {
                        GameMode::Deathmatch(DeathmatchSubMode::CaptureThePlunger)
                    }
                    GameMode::Deathmatch(DeathmatchSubMode::CaptureThePlunger) => GameMode::Survival,
                    _ => GameMode::Deathmatch(DeathmatchSubMode::LastStanding),
                };
                host.broadcast_lobby_update();
            }

            // Bots & AI difficulty
            let y2 = 196.0;
            draw_text(
                &format!("CPU Bots: {} (AI Level {})", host.bot_count, host.bot_ai_level),
                28.0,
                y2 + 24.0,
                22.0,
                WHITE,
            );
            if ui_button(340.0, y2, 44.0, 34.0, "-B") {
                host.bot_count = host.bot_count.saturating_sub(1);
            }
            if ui_button(390.0, y2, 44.0, 34.0, "+B") {
                host.bot_count = (host.bot_count + 1).min(5);
            }
            if ui_button(446.0, y2, 100.0, 34.0, "AI LEVEL") {
                host.bot_ai_level = (host.bot_ai_level % 3) + 1;
            }

            // Modifiers row
            let y3 = 244.0;
            if ui_button(
                28.0,
                y3,
                110.0,
                34.0,
                &format!("DMG {}x", host.config.damage_multi as u8),
            ) {
                host.config.damage_multi = match host.config.damage_multi as u8 {
                    1 => 2.0,
                    2 => 5.0,
                    _ => 1.0,
                };
                host.broadcast_lobby_update();
            }
            if ui_button(
                146.0,
                y3,
                122.0,
                34.0,
                if host.config.rage_mode { "RAGE: ON" } else { "RAGE: OFF" },
            ) {
                host.config.rage_mode = !host.config.rage_mode;
                host.broadcast_lobby_update();
            }
            if ui_button(
                276.0,
                y3,
                136.0,
                34.0,
                if host.config.inf_ammo {
                    "INF AMMO: ON"
                } else {
                    "INF AMMO: OFF"
                },
            ) {
                host.config.inf_ammo = !host.config.inf_ammo;
                host.broadcast_lobby_update();
            }
            if ui_button(
                420.0,
                y3,
                126.0,
                34.0,
                if host.config.hazards_enabled {
                    "HAZARDS: ON"
                } else {
                    "HAZARDS: OFF"
                },
            ) {
                host.config.hazards_enabled = !host.config.hazards_enabled;
                host.broadcast_lobby_update();
            }
            if ui_button(
                554.0,
                y3,
                126.0,
                34.0,
                if host.config.mirror_map {
                    "MIRROR: ON"
                } else {
                    "MIRROR: OFF"
                },
            ) {
                host.config.mirror_map = !host.config.mirror_map;
                host.broadcast_lobby_update();
            }

            // Arena stage preview thumbnail on right side
            if let Some(st_tex) = self.assets.map_stages.get(&host.config.map_id) {
                let pw = 340.0;
                let ph = (pw * st_tex.height() / st_tex.width().max(1.0)).min(210.0);
                let px = sw - pw - 36.0;
                let py = 104.0;
                let (sr, sg, sb) = map.sky_rgb;
                draw_rectangle(px, py, pw, ph, Color::from_rgba(sr, sg, sb, 255));
                if let Some(sky_tex) = self.assets.map_skies.get(&host.config.map_id) {
                    draw_texture_ex(
                        sky_tex,
                        px,
                        py,
                        WHITE,
                        DrawTextureParams {
                            dest_size: Some(vec2(pw, ph)),
                            ..Default::default()
                        },
                    );
                }
                draw_texture_ex(
                    st_tex,
                    px,
                    py,
                    WHITE,
                    DrawTextureParams {
                        dest_size: Some(vec2(pw, ph)),
                        ..Default::default()
                    },
                );
                draw_rectangle_lines(px, py, pw, ph, 2.0, GOLD);
            }

            // Players list
            draw_text("Lobby Fighters:", 28.0, 316.0, 22.0, GOLD);
            for (i, m) in host.members.iter().enumerate() {
                draw_text(
                    &format!(
                        "  P{} - {} (Body #{:02}) [Team {}]",
                        m.player_id, m.name, m.appearance.body, m.team
                    ),
                    28.0,
                    346.0 + i as f32 * 26.0,
                    19.0,
                    WHITE,
                );
            }

            if ui_button(28.0, 500.0, 240.0, 50.0, "START MATCH [ENTER]")
                || is_key_pressed(KeyCode::Enter)
            {
                start_now = true;
            }
            if ui_button(sw - 190.0, 500.0, 160.0, 50.0, "BACK [ESC]")
                || is_key_pressed(KeyCode::Escape)
            {
                host.transport.disconnect_all();
                go_back = true;
            }
        }

        if start_now {
            if let ActiveSession::Host(host) = &mut self.session {
                host.start_match(&self.maps, &self.weapons);
                self.vfx = VfxSystem::default();
                self.hud = HudState::default();
                self.accumulator = 0.0;
            }
        }
        if go_back {
            self.session = ActiveSession::None;
        }
    }

    fn update_and_draw_client_lobby(&mut self) {
        let mut go_back = false;
        if let ActiveSession::Client(client) = &mut self.session {
            let _ = client.poll_network();
            clear_background(Color::from_rgba(18, 22, 34, 255));
            draw_text("CLIENT LOBBY (CONNECTED TO HOST)", 28.0, 44.0, 30.0, SKYBLUE);
            draw_text(&client.status_message, 28.0, 78.0, 20.0, WHITE);
            let map = self.maps.get(client.config.map_id);
            draw_text(&format!("Selected Arena: {}", map.name), 28.0, 118.0, 22.0, GOLD);
            draw_text("Waiting for Host to start match...", 28.0, 154.0, 20.0, LIGHTGRAY);

            for (i, m) in client.members.iter().enumerate() {
                draw_text(
                    &format!("  P{} - {} (Body #{:02})", m.player_id, m.name, m.appearance.body),
                    28.0,
                    196.0 + i as f32 * 26.0,
                    19.0,
                    WHITE,
                );
            }

            if ui_button(28.0, 480.0, 180.0, 46.0, "DISCONNECT [ESC]")
                || is_key_pressed(KeyCode::Escape)
            {
                client.transport.disconnect_all();
                go_back = true;
            }
        }
        if go_back {
            self.session = ActiveSession::None;
        }
    }

    fn update_and_draw_match(&mut self, dt: f32) {
        use crate::core::constants::TICK_DT;

        self.accumulator += dt;
        let mut all_events = Vec::new();
        let mut return_lobby = false;
        let mut rematch = false;

        if is_key_pressed(KeyCode::Escape) {
            return_lobby = true;
        }
        if is_key_pressed(KeyCode::Enter) {
            rematch = true;
        }

        while self.accumulator >= TICK_DT {
            self.accumulator -= TICK_DT;
            self.local_tick = self.local_tick.wrapping_add(1);
            let input = capture_local_input(self.local_tick);

            match &mut self.session {
                ActiveSession::Host(host) => {
                    let mut evs = host.step_tick(input);
                    all_events.append(&mut evs);
                }
                ActiveSession::Client(client) => {
                    client.send_input_tick(input);
                    let mut evs = client.poll_network();
                    all_events.append(&mut evs);
                }
                ActiveSession::None => break,
            }
        }

        if let ActiveSession::Client(client) = &mut self.session {
            let mut evs = client.poll_network();
            all_events.append(&mut evs);
        }

        for ev in &all_events {
            if let crate::core::events::SimEvent::ScreenShake { intensity } = ev {
                self.camera.add_shake(*intensity);
            }
        }
        self.vfx.ingest_events(&all_events);
        self.audio.ingest_events(&self.assets, &all_events);
        self.vfx.update(dt);
        self.hud.update(dt);

        let alpha = (self.accumulator / TICK_DT).clamp(0.0, 1.0);
        let (prev, curr, config, local_pid, net_label) = match &self.session {
            ActiveSession::Host(h) => (
                h.prev_snapshot.as_ref(),
                h.curr_snapshot.as_ref(),
                h.config.clone(),
                1u8,
                format!("HOST ({})", h.transport.transport_name()),
            ),
            ActiveSession::Client(c) => (
                c.prev_snapshot.as_ref(),
                c.curr_snapshot.as_ref(),
                c.config.clone(),
                c.assigned_player_id,
                format!("CLIENT ({})", c.transport.transport_name()),
            ),
            ActiveSession::None => return,
        };

        let mut next_action: Option<bool> = None; // Some(true) = advance campaign, Some(false) = rematch

        if let Some(curr_snap) = curr {
            let map = self.maps.get(curr_snap.map_id).clone();
            self.audio.play_music(&self.assets, &map.music);
            self.hud.ingest_events(&all_events, curr_snap);
            self.camera.update(&curr_snap.players, dt);

            let (r, g, b) = map.sky_rgb;
            clear_background(Color::from_rgba(r, g, b, 255));

            let cam = self.camera.to_camera2d();
            set_camera(&cam);
            draw_world(
                &map,
                prev,
                curr_snap,
                alpha,
                vec2(self.camera.target_x, self.camera.target_y),
                config.mirror_map,
                self.show_debug_hitboxes,
                &self.weapons,
                &self.assets,
                local_pid,
            );
            self.vfx.draw();

            set_default_camera();
            self.hud
                .draw(curr_snap, &config, &map.name, &self.weapons, &net_label, &cam);

            if rematch && curr_snap.match_over {
                let won_campaign = matches!(config.mode, GameMode::Campaign { .. })
                    && curr_snap.winner_team == 1;
                next_action = Some(won_campaign);
            }
        }

        if let Some(won_camp) = next_action {
            if let ActiveSession::Host(h) = &mut self.session {
                h.config.seed = h.config.seed.wrapping_add(1);
                if let GameMode::Campaign { level_id } = h.config.mode {
                    let next_lvl = if won_camp && level_id < 15 {
                        level_id + 1
                    } else {
                        level_id
                    };
                    self.selected_campaign_level = next_lvl;
                    h.start_campaign_level(next_lvl, &self.campaign, &self.maps, &self.weapons);
                } else {
                    h.start_match(&self.maps, &self.weapons);
                }
                self.vfx = VfxSystem::default();
                self.hud = HudState::default();
            }
        }

        if return_lobby {
            let is_campaign = match &self.session {
                ActiveSession::Host(h) => matches!(h.config.mode, GameMode::Campaign { .. }),
                _ => false,
            };
            if is_campaign {
                if let ActiveSession::Host(h) = &mut self.session {
                    h.transport.disconnect_all();
                }
                self.session = ActiveSession::None;
            } else {
                match &mut self.session {
                    ActiveSession::Host(h) => h.return_to_lobby(),
                    ActiveSession::Client(c) => {
                        c.transport.disconnect_all();
                        self.session = ActiveSession::None;
                    }
                    ActiveSession::None => {}
                }
            }
        }
    }
}

fn ui_button(x: f32, y: f32, w: f32, h: f32, label: &str) -> bool {
    let (mx, my) = mouse_position();
    let hovered = mx >= x && mx <= x + w && my >= y && my <= y + h;
    let bg = if hovered {
        Color::from_rgba(62, 92, 152, 255)
    } else {
        Color::from_rgba(34, 42, 66, 255)
    };
    draw_rectangle(x, y, w, h, bg);
    draw_rectangle_lines(x, y, w, h, 2.0, if hovered { GOLD } else { GRAY });
    let tw = measure_text(label, None, 18, 1.0).width;
    draw_text(label, x + (w - tw) * 0.5, y + h * 0.63, 18.0, WHITE);
    hovered && is_mouse_button_pressed(MouseButton::Left)
}
