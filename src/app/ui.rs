use macroquad::prelude::*;

use crate::core::constants::character_name;
use crate::core::map::MapCatalog;
use crate::core::player::Appearance;
use crate::core::rules::{DeathmatchSubMode, GameMode};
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
use crate::render::puppet::draw_world;
use crate::render::vfx::VfxSystem;

use super::session::{ClientSession, HostSession};

/// Dynamic transport wrapper so the UI can switch cleanly between Steam and Loopback at runtime.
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
    pub assets: GameAssets,
    pub audio: AudioManager,
    pub camera: ArenaCamera,
    pub vfx: VfxSystem,
    pub hud: HudState,
    pub session: ActiveSession,
    pub local_char_id: u8,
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
        let assets = GameAssets::load_all().await;

        Self {
            maps,
            weapons,
            assets,
            audio: AudioManager::default(),
            camera: ArenaCamera::default(),
            vfx: VfxSystem::default(),
            hud: HudState::default(),
            session: ActiveSession::None,
            local_char_id: 15, // Zack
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
                        "{e}. Make sure Steam is running and steam_appid.txt contains 480."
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

    fn draw_main_menu(&mut self) {
        clear_background(Color::from_rgba(16, 18, 28, 255));
        let sw = screen_width();
        let sh = screen_height();

        // Title banner
        let title = "CHAOS FACTION 2 // NATIVE RUST";
        let tw = measure_text(title, None, 44, 1.0).width;
        draw_text(title, (sw - tw) * 0.5 + 3.0, 88.0 + 3.0, 44.0, BLACK);
        draw_text(title, (sw - tw) * 0.5, 88.0, 44.0, GOLD);

        let sub = "Fixed 38 Hz Authoritative Listen Server | macroquad + Steam Networking Sockets (AppID 480)";
        let sw_sub = measure_text(sub, None, 18, 1.0).width;
        draw_text(sub, (sw - sw_sub) * 0.5, 118.0, 18.0, LIGHTGRAY);

        let cx = sw * 0.5;
        let btn_w = 340.0;
        let btn_h = 46.0;

        // Character selector strip
        let char_y = 152.0;
        draw_rectangle(cx - 210.0, char_y, 420.0, 56.0, Color::from_rgba(26, 30, 46, 255));
        draw_rectangle_lines(cx - 210.0, char_y, 420.0, 56.0, 2.0, DARKGRAY);
        if ui_button(cx - 200.0, char_y + 10.0, 44.0, 36.0, "<") {
            self.local_char_id = if self.local_char_id <= 1 { 42 } else { self.local_char_id - 1 };
        }
        if ui_button(cx + 156.0, char_y + 10.0, 44.0, 36.0, ">") {
            self.local_char_id = if self.local_char_id >= 42 { 1 } else { self.local_char_id + 1 };
        }
        let cname = format!(
            "Fighter #{:02}: {}",
            self.local_char_id,
            character_name(self.local_char_id)
        );
        let cw = measure_text(&cname, None, 22, 1.0).width;
        draw_text(&cname, cx - cw * 0.5, char_y + 35.0, 22.0, WHITE);

        // Main actions
        if ui_button(cx - btn_w * 0.5, 232.0, btn_w, btn_h, "PLAY SOLO / LOCAL LOBBY (BOTS)") {
            let t = ActiveTransport::Loopback(LoopbackTransport::standalone(1, "Player 1"));
            let mut host = HostSession::new(t, Appearance::from_character(self.local_char_id));
            let _ = host.open_lobby();
            self.session = ActiveSession::Host(host);
            self.banner_error = None;
            return;
        }

        if ui_button(cx - btn_w * 0.5, 290.0, btn_w, btn_h, "HOST STEAM LISTEN SERVER (APP 480)") {
            if let Some(t) = self.try_create_steam_transport() {
                let mut host = HostSession::new(t, Appearance::from_character(self.local_char_id));
                match host.open_lobby() {
                    Ok(()) => {
                        self.session = ActiveSession::Host(host);
                        return;
                    }
                    Err(e) => self.banner_error = Some(e.to_string()),
                }
            }
        }

        // Join via Steam Lobby ID or Host SteamID64
        draw_text(
            "Join Steam Host (type digits of Lobby ID or Host SteamID64):",
            cx - 240.0,
            372.0,
            18.0,
            LIGHTGRAY,
        );
        // Capture numeric text input
        while let Some(ch) = get_char_pressed() {
            if ch.is_ascii_digit() && self.join_id_input.len() < 22 {
                self.join_id_input.push(ch);
            }
        }
        if is_key_pressed(KeyCode::Backspace) {
            self.join_id_input.pop();
        }
        draw_rectangle(cx - 240.0, 382.0, 300.0, 38.0, Color::from_rgba(10, 12, 20, 255));
        draw_rectangle_lines(cx - 240.0, 382.0, 300.0, 38.0, 2.0, SKYBLUE);
        let display_id = if self.join_id_input.is_empty() {
            "<enter Steam ID>".to_string()
        } else {
            self.join_id_input.clone()
        };
        draw_text(&display_id, cx - 230.0, 407.0, 20.0, WHITE);

        let mode_lbl = if self.join_as_lobby { "LOBBY" } else { "HOST ID" };
        if ui_button(cx + 68.0, 382.0, 82.0, 38.0, mode_lbl) {
            self.join_as_lobby = !self.join_as_lobby;
        }
        if ui_button(cx + 158.0, 382.0, 82.0, 38.0, "JOIN") {
            if let Ok(parsed_id) = self.join_id_input.parse::<u64>() {
                if let Some(t) = self.try_create_steam_transport() {
                    let mut client =
                        ClientSession::new(t, Appearance::from_character(self.local_char_id));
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
                self.banner_error = Some("Enter a valid numeric Steam Lobby ID or SteamID64.".into());
            }
        }

        if let Some(err) = &self.banner_error {
            draw_rectangle(cx - 320.0, 434.0, 640.0, 34.0, Color::new(0.45, 0.08, 0.08, 0.9));
            draw_text(err, cx - 310.0, 456.0, 17.0, WHITE);
        }

        // Controls guide at bottom
        draw_rectangle(0.0, sh - 86.0, sw, 86.0, Color::new(0.05, 0.06, 0.1, 0.85));
        draw_text(
            "CONTROLS: Arrows/WASD = Move & Double Jump | Z/J = Punch / Weapon | X/K = Kick | Z+X (Air) = Side-Swipe",
            20.0,
            sh - 56.0,
            17.0,
            LIGHTGRAY,
        );
        draw_text(
            "          Down = Shield / Air Stomp | Down+Left/Right = Dodge Roll | Q/E = Drop Weapon | Shift = Unarmed | T = Taunt | M = Mute",
            20.0,
            sh - 28.0,
            17.0,
            LIGHTGRAY,
        );
    }

    fn update_and_draw_host_lobby(&mut self) {
        let mut go_back = false;
        let mut start_now = false;

        if let ActiveSession::Host(host) = &mut self.session {
            host.poll_network();

            clear_background(Color::from_rgba(18, 20, 32, 255));
            let sw = screen_width();
            draw_text("HOST LOBBY (AUTHORITATIVE LISTEN SERVER)", 28.0, 44.0, 30.0, GOLD);
            draw_text(&host.status_message, 28.0, 72.0, 18.0, SKYBLUE);

            // Map picker (1..15)
            let map = self.maps.get(host.config.map_id);
            let y0 = 104.0;
            draw_text(&format!("Arena ({}/15): {} [{}]", map.id, map.name, map.theme), 28.0, y0 + 24.0, 22.0, WHITE);
            if ui_button(430.0, y0, 44.0, 34.0, "<") {
                host.config.map_id = if host.config.map_id <= 1 { 15 } else { host.config.map_id - 1 };
                host.broadcast_lobby_update();
            }
            if ui_button(482.0, y0, 44.0, 34.0, ">") {
                host.config.map_id = if host.config.map_id >= 15 { 1 } else { host.config.map_id + 1 };
                host.broadcast_lobby_update();
            }

            // Mode picker
            let y1 = 150.0;
            let mode_name = match host.config.mode {
                GameMode::Deathmatch(DeathmatchSubMode::LastStanding) => "Deathmatch: Last Standing",
                GameMode::Deathmatch(DeathmatchSubMode::MostKills) => "Deathmatch: Most Kills",
                GameMode::Deathmatch(DeathmatchSubMode::CaptureThePlunger) => "Capture The Plunger",
                GameMode::Survival => "Survival Mode",
            };
            draw_text(&format!("Mode: {mode_name}"), 28.0, y1 + 24.0, 22.0, WHITE);
            if ui_button(430.0, y1, 96.0, 34.0, "NEXT MODE") {
                host.config.mode = match host.config.mode {
                    GameMode::Deathmatch(DeathmatchSubMode::LastStanding) => {
                        GameMode::Deathmatch(DeathmatchSubMode::MostKills)
                    }
                    GameMode::Deathmatch(DeathmatchSubMode::MostKills) => {
                        GameMode::Deathmatch(DeathmatchSubMode::CaptureThePlunger)
                    }
                    GameMode::Deathmatch(DeathmatchSubMode::CaptureThePlunger) => GameMode::Survival,
                    GameMode::Survival => GameMode::Deathmatch(DeathmatchSubMode::LastStanding),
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
            if ui_button(446.0, y2, 80.0, 34.0, "AI LVL") {
                host.bot_ai_level = (host.bot_ai_level % 3) + 1;
            }

            // Modifiers row
            let y3 = 244.0;
            if ui_button(28.0, y3, 120.0, 34.0, &format!("DMG {}x", host.config.damage_multi as u8)) {
                host.config.damage_multi = match host.config.damage_multi as u8 {
                    1 => 2.0,
                    2 => 5.0,
                    _ => 1.0,
                };
                host.broadcast_lobby_update();
            }
            if ui_button(158.0, y3, 130.0, 34.0, if host.config.rage_mode { "RAGE: ON" } else { "RAGE: OFF" }) {
                host.config.rage_mode = !host.config.rage_mode;
                host.broadcast_lobby_update();
            }
            if ui_button(298.0, y3, 140.0, 34.0, if host.config.inf_ammo { "INF AMMO: ON" } else { "INF AMMO: OFF" }) {
                host.config.inf_ammo = !host.config.inf_ammo;
                host.broadcast_lobby_update();
            }
            if ui_button(448.0, y3, 130.0, 34.0, if host.config.hazards_enabled { "HAZARDS: ON" } else { "HAZARDS: OFF" }) {
                host.config.hazards_enabled = !host.config.hazards_enabled;
                host.broadcast_lobby_update();
            }

            // Connected human players list
            draw_text("Connected Humans:", 28.0, 316.0, 22.0, GOLD);
            for (i, m) in host.members.iter().enumerate() {
                draw_text(
                    &format!(
                        "  P{} - {} ({}) [Team {}]",
                        m.player_id,
                        m.name,
                        character_name(m.appearance.body),
                        m.team
                    ),
                    28.0,
                    344.0 + i as f32 * 26.0,
                    19.0,
                    WHITE,
                );
            }

            if ui_button(28.0, 500.0, 240.0, 50.0, "START MATCH [ENTER]")
                || is_key_pressed(KeyCode::Enter)
            {
                start_now = true;
            }
            if ui_button(sw - 190.0, 500.0, 160.0, 50.0, "LEAVE [ESC]")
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
                    &format!("  P{} - {} ({})", m.player_id, m.name, character_name(m.appearance.body)),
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

        // Fixed 38 Hz simulation / input ticks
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

        // Also poll incoming client packets between simulation ticks for minimal latency
        if let ActiveSession::Client(client) = &mut self.session {
            let mut evs = client.poll_network();
            all_events.append(&mut evs);
        }

        // Ingest SimEvents into VFX, Audio, Camera Shake, and HUD
        for ev in &all_events {
            if let crate::core::events::SimEvent::ScreenShake { intensity } = ev {
                self.camera.add_shake(*intensity);
            }
        }
        self.vfx.ingest_events(&all_events);
        self.audio.ingest_events(&self.assets, &all_events);
        self.vfx.update(dt);
        self.hud.update(dt);

        // Render interpolated world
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

        if let Some(curr_snap) = curr {
            let map = self.maps.get(curr_snap.map_id).clone();
            self.audio.play_music(&self.assets, &map.music);
            self.hud.ingest_events(&all_events, curr_snap);
            self.camera.update(&curr_snap.players, dt);

            let (r, g, b) = map.sky_rgb;
            clear_background(Color::from_rgba(r, g, b, 255));

            let cam = self.camera.to_camera2d();
            set_camera(&cam);
            draw_world(&map, prev, curr_snap, alpha, &self.assets, local_pid);
            self.vfx.draw();

            set_default_camera();
            self.hud
                .draw(curr_snap, &config, &self.weapons, &net_label, &cam);

            if rematch && curr_snap.match_over {
                if let ActiveSession::Host(h) = &mut self.session {
                    h.config.seed = h.config.seed.wrapping_add(1);
                    h.start_match(&self.maps, &self.weapons);
                    self.vfx = VfxSystem::default();
                    self.hud = HudState::default();
                }
            }
        }

        if return_lobby {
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

fn ui_button(x: f32, y: f32, w: f32, h: f32, label: &str) -> bool {
    let (mx, my) = mouse_position();
    let hovered = mx >= x && mx <= x + w && my >= y && my <= y + h;
    let bg = if hovered {
        Color::from_rgba(60, 88, 145, 255)
    } else {
        Color::from_rgba(34, 42, 66, 255)
    };
    draw_rectangle(x, y, w, h, bg);
    draw_rectangle_lines(x, y, w, h, 2.0, if hovered { GOLD } else { GRAY });
    let tw = measure_text(label, None, 19, 1.0).width;
    draw_text(label, x + (w - tw) * 0.5, y + h * 0.62, 19.0, WHITE);
    hovered && is_mouse_button_pressed(MouseButton::Left)
}
