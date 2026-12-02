use std::collections::{HashMap, VecDeque};

use crate::core::constants::{character_name, MAX_PLAYERS};
use crate::core::events::SimEvent;
use crate::core::input::PlayerInput;
use crate::core::map::MapCatalog;
use crate::core::player::Appearance;
use crate::core::rules::{CampaignCatalog, FighterSlot, GameMode, MatchConfig};
use crate::core::weapon::WeaponCatalog;
use crate::core::world::{WorldSnapshot, WorldState};
use crate::net::protocol::{
    decode_packet, encode_packet, ClientPacket, LobbyMember, ServerPacket,
};
use crate::net::{NetError, NetEvent, NetTransport, PeerId, SendMode};

pub struct HostSession<T: NetTransport> {
    pub transport: T,
    pub config: MatchConfig,
    pub members: Vec<LobbyMember>,
    pub world: Option<WorldState>,
    pub prev_snapshot: Option<WorldSnapshot>,
    pub curr_snapshot: Option<WorldSnapshot>,
    pub latest_peer_inputs: HashMap<PeerId, PlayerInput>,
    pub bot_count: usize,
    pub bot_ai_level: u8,
    pub status_message: String,
}

impl<T: NetTransport> HostSession<T> {
    pub fn new(transport: T, local_appearance: Appearance) -> Self {
        let local_id = transport.local_peer_id();
        let local_name = transport.local_persona_name();
        let host_member = LobbyMember {
            peer_id: local_id.0,
            player_id: 1,
            name: local_name,
            team: 1,
            appearance: local_appearance,
            ready: true,
        };
        Self {
            transport,
            config: MatchConfig::default(),
            members: vec![host_member],
            world: None,
            prev_snapshot: None,
            curr_snapshot: None,
            latest_peer_inputs: HashMap::new(),
            bot_count: 2,
            bot_ai_level: 2,
            status_message: "Ready to host".into(),
        }
    }

    pub fn open_lobby(&mut self) -> Result<(), NetError> {
        self.transport.host_listen_server(MAX_PLAYERS as u32)?;
        self.status_message = format!(
            "Hosting via {} | SteamID: {}",
            self.transport.transport_name(),
            self.transport.local_peer_id().0
        );
        Ok(())
    }

    pub fn update_host_appearance(&mut self, appearance: Appearance) {
        if let Some(m) = self.members.first_mut() {
            m.appearance = appearance;
        }
        self.broadcast_lobby_update();
    }

    pub fn broadcast_lobby_update(&mut self) {
        let pkt = ServerPacket::LobbyUpdate {
            config: self.config.clone(),
            members: self.members.clone(),
        };
        if let Ok(bytes) = encode_packet(&pkt) {
            self.transport.broadcast(SendMode::Reliable, &bytes);
        }
    }

    pub fn poll_network(&mut self) {
        let events = self.transport.poll();
        for ev in events {
            match ev {
                NetEvent::LobbyCreated { lobby_id } => {
                    self.status_message = format!(
                        "Lobby ID: {} | Host ID: {}",
                        lobby_id,
                        self.transport.local_peer_id().0
                    );
                }
                NetEvent::PeerConnected(peer) => {
                    self.status_message = format!("Peer {} connected", peer.0);
                }
                NetEvent::PeerDisconnected(peer) => {
                    self.members.retain(|m| m.peer_id != peer.0);
                    self.latest_peer_inputs.remove(&peer);
                    self.status_message = format!("Peer {} disconnected", peer.0);
                    self.broadcast_lobby_update();
                }
                NetEvent::Packet { from, data } => {
                    if let Ok(pkt) = decode_packet::<ClientPacket>(&data) {
                        self.handle_client_packet(from, pkt);
                    }
                }
                NetEvent::Error(e) => {
                    self.status_message = format!("Net error: {e}");
                }
                NetEvent::LobbyJoined { .. } => {}
            }
        }
    }

    fn handle_client_packet(&mut self, from: PeerId, pkt: ClientPacket) {
        match pkt {
            ClientPacket::JoinRequest {
                player_name,
                appearance,
            } => {
                if !self.members.iter().any(|m| m.peer_id == from.0)
                    && self.members.len() < MAX_PLAYERS
                {
                    let pid = (self.members.len() + 1) as u8;
                    self.members.push(LobbyMember {
                        peer_id: from.0,
                        player_id: pid,
                        name: player_name,
                        team: pid,
                        appearance,
                        ready: true,
                    });
                }
                let assigned = self
                    .members
                    .iter()
                    .find(|m| m.peer_id == from.0)
                    .map(|m| m.player_id)
                    .unwrap_or(2);
                let welcome = ServerPacket::Welcome {
                    assigned_player_id: assigned,
                    config: self.config.clone(),
                    members: self.members.clone(),
                };
                if let Ok(bytes) = encode_packet(&welcome) {
                    let _ = self.transport.send(from, SendMode::Reliable, &bytes);
                }
                self.broadcast_lobby_update();
            }
            ClientPacket::UpdateProfile {
                player_name,
                appearance,
                ready,
            } => {
                if let Some(m) = self.members.iter_mut().find(|m| m.peer_id == from.0) {
                    m.name = player_name;
                    m.appearance = appearance;
                    m.ready = ready;
                }
                self.broadcast_lobby_update();
            }
            ClientPacket::InputFrame { input } => {
                self.latest_peer_inputs.insert(from, input);
            }
            ClientPacket::Ping { nonce } => {
                if let Ok(bytes) = encode_packet(&ServerPacket::Pong { nonce }) {
                    let _ = self
                        .transport
                        .send(from, SendMode::UnreliableNoDelay, &bytes);
                }
            }
        }
    }

    pub fn start_match(&mut self, maps: &MapCatalog, weapons: &WeaponCatalog) {
        let mut slots: Vec<FighterSlot> = Vec::new();
        for m in &self.members {
            slots.push(FighterSlot {
                name: m.name.clone(),
                team: m.team,
                is_ai: false,
                ai_level: 1,
                appearance: m.appearance,
                custom_lives: None,
                owner_peer: Some(m.peer_id),
            });
        }
        let max_bots = if self.config.mode == GameMode::Survival {
            1
        } else {
            MAX_PLAYERS.saturating_sub(slots.len())
        };
        let bots_to_add = if self.config.mode == GameMode::Survival {
            1
        } else {
            self.bot_count.min(max_bots)
        };
        for b in 0..bots_to_add {
            let team = (slots.len() + 1) as u8;
            let char_id = ((self.config.map_id as usize * 3 + b * 5 + 14) % 42 + 1) as u8;
            slots.push(FighterSlot {
                name: format!("{} [CPU]", character_name(char_id)),
                team,
                is_ai: true,
                ai_level: self.bot_ai_level,
                appearance: Appearance::from_character(char_id),
                custom_lives: None,
                owner_peer: None,
            });
        }

        self.launch_world_with_slots(slots, maps, weapons);
    }

    /// Starts an authentic 15-stage Campaign level (`DefineSprite_1922_vs` + `DefineSprite_1891`).
    pub fn start_campaign_level(
        &mut self,
        level_id: u8,
        campaign: &CampaignCatalog,
        maps: &MapCatalog,
        weapons: &WeaponCatalog,
    ) {
        let lvl = campaign
            .get(level_id)
            .cloned()
            .unwrap_or_else(|| CampaignCatalog::fallback().levels.remove(0));

        self.config.map_id = lvl.level_id;
        self.config.mode = GameMode::Campaign {
            level_id: lvl.level_id,
        };
        self.config.lives = lvl.p1_lives;
        self.config.mirror_map = false;

        let mut slots = Vec::new();
        // Team 1: Human Player(s)
        for m in &self.members {
            slots.push(FighterSlot {
                name: m.name.clone(),
                team: 1,
                is_ai: false,
                ai_level: 1,
                appearance: m.appearance,
                custom_lives: Some(lvl.p1_lives),
                owner_peer: Some(m.peer_id),
            });
        }
        // Optional Campaign AI Ally (Team 1)
        if let Some((ally_char, ally_lives)) = lvl.ally {
            if slots.len() < MAX_PLAYERS {
                slots.push(FighterSlot {
                    name: format!("{} [ALLY]", character_name(ally_char)),
                    team: 1,
                    is_ai: true,
                    ai_level: 2,
                    appearance: Appearance::from_character(ally_char),
                    custom_lives: Some(ally_lives),
                    owner_peer: None,
                });
            }
        }
        // Team 2: Stage Enemies / Bosses
        for en in &lvl.enemies {
            if slots.len() >= MAX_PLAYERS {
                break;
            }
            slots.push(FighterSlot {
                name: character_name(en.char_id).to_string(),
                team: 2,
                is_ai: true,
                ai_level: en.ai_level,
                appearance: Appearance::from_character(en.char_id),
                custom_lives: Some(en.lives),
                owner_peer: None,
            });
        }

        self.launch_world_with_slots(slots, maps, weapons);
    }

    fn launch_world_with_slots(
        &mut self,
        slots: Vec<FighterSlot>,
        maps: &MapCatalog,
        weapons: &WeaponCatalog,
    ) {
        let map = maps.get(self.config.map_id).clone();
        let world = WorldState::new(self.config.clone(), map, weapons.clone(), &slots);
        let initial_snapshot = world.snapshot();

        let start_pkt = ServerPacket::MatchStart {
            config: self.config.clone(),
            slots,
            initial_snapshot: initial_snapshot.clone(),
        };
        if let Ok(bytes) = encode_packet(&start_pkt) {
            self.transport.broadcast(SendMode::Reliable, &bytes);
        }

        self.prev_snapshot = Some(initial_snapshot.clone());
        self.curr_snapshot = Some(initial_snapshot);
        self.world = Some(world);
    }

    pub fn return_to_lobby(&mut self) {
        self.world = None;
        if let Ok(bytes) = encode_packet(&ServerPacket::ReturnToLobby) {
            self.transport.broadcast(SendMode::Reliable, &bytes);
        }
    }

    pub fn step_tick(&mut self, local_input: PlayerInput) -> Vec<SimEvent> {
        self.poll_network();

        let local_peer = self.transport.local_peer_id().0;
        let Some(world) = self.world.as_mut() else {
            return Vec::new();
        };

        let mut inputs = Vec::with_capacity(world.players.len());
        for p in &world.players {
            if p.is_ai {
                inputs.push(None);
            } else if p.owner_peer == Some(local_peer) {
                inputs.push(Some(local_input));
            } else if let Some(pid) = p.owner_peer {
                inputs.push(self.latest_peer_inputs.get(&PeerId(pid)).copied());
            } else {
                inputs.push(None);
            }
        }

        let events = world.step(&inputs);
        let snap = world.snapshot();

        self.prev_snapshot = self.curr_snapshot.take().or_else(|| Some(snap.clone()));
        self.curr_snapshot = Some(snap.clone());

        let peers = self.transport.connected_peers();
        if !peers.is_empty() {
            let has_critical = events.iter().any(|e| {
                matches!(
                    e,
                    SimEvent::PlayerDied { .. }
                        | SimEvent::MatchEnded { .. }
                        | SimEvent::CratePickup { .. }
                        | SimEvent::PowerUpPickup { .. }
                )
            });
            let mode = if has_critical {
                SendMode::Reliable
            } else {
                SendMode::UnreliableNoDelay
            };

            for peer in peers {
                let ack = self
                    .latest_peer_inputs
                    .get(&peer)
                    .map(|i| i.tick)
                    .unwrap_or(0);
                let pkt = ServerPacket::TickState {
                    snapshot: snap.clone(),
                    events: events.clone(),
                    ack_input_tick: ack,
                };
                if let Ok(bytes) = encode_packet(&pkt) {
                    let _ = self.transport.send(peer, mode, &bytes);
                }
            }
        }

        events
    }
}

pub struct ClientSession<T: NetTransport> {
    pub transport: T,
    pub host_peer: Option<PeerId>,
    pub assigned_player_id: u8,
    pub config: MatchConfig,
    pub members: Vec<LobbyMember>,
    pub prev_snapshot: Option<WorldSnapshot>,
    pub curr_snapshot: Option<WorldSnapshot>,
    pub local_input_tick: u32,
    pub last_ack_tick: u32,
    pub predicted_inputs: VecDeque<PlayerInput>,
    pub in_match: bool,
    pub status_message: String,
    local_appearance: Appearance,
}

impl<T: NetTransport> ClientSession<T> {
    pub fn new(transport: T, local_appearance: Appearance) -> Self {
        Self {
            transport,
            host_peer: None,
            assigned_player_id: 2,
            config: MatchConfig::default(),
            members: Vec::new(),
            prev_snapshot: None,
            curr_snapshot: None,
            local_input_tick: 0,
            last_ack_tick: 0,
            predicted_inputs: VecDeque::new(),
            in_match: false,
            status_message: "Idle".into(),
            local_appearance,
        }
    }

    pub fn connect_host_id(&mut self, host_id: u64) -> Result<(), NetError> {
        let peer = PeerId(host_id);
        self.transport.connect_to_host(peer)?;
        self.host_peer = Some(peer);
        self.status_message = format!("Connecting to host {}...", host_id);
        self.send_join_request();
        Ok(())
    }

    pub fn join_lobby_id(&mut self, lobby_id: u64) -> Result<(), NetError> {
        self.transport.join_lobby(lobby_id)?;
        self.status_message = format!("Joining Steam lobby {}...", lobby_id);
        Ok(())
    }

    pub fn send_join_request(&mut self) {
        if let Some(host) = self.host_peer {
            let pkt = ClientPacket::JoinRequest {
                player_name: self.transport.local_persona_name(),
                appearance: self.local_appearance,
            };
            if let Ok(bytes) = encode_packet(&pkt) {
                let _ = self.transport.send(host, SendMode::Reliable, &bytes);
            }
        }
    }

    pub fn update_appearance(&mut self, appearance: Appearance) {
        self.local_appearance = appearance;
        if let Some(host) = self.host_peer {
            let pkt = ClientPacket::UpdateProfile {
                player_name: self.transport.local_persona_name(),
                appearance,
                ready: true,
            };
            if let Ok(bytes) = encode_packet(&pkt) {
                let _ = self.transport.send(host, SendMode::Reliable, &bytes);
            }
        }
    }

    pub fn poll_network(&mut self) -> Vec<SimEvent> {
        let mut received_events = Vec::new();
        let net_events = self.transport.poll();

        for ev in net_events {
            match ev {
                NetEvent::LobbyJoined {
                    lobby_id,
                    host_peer,
                } => {
                    if host_peer.0 != 0 {
                        self.host_peer = Some(host_peer);
                        self.status_message =
                            format!("Joined lobby {} (Host {})", lobby_id, host_peer.0);
                        self.send_join_request();
                    }
                }
                NetEvent::PeerConnected(peer) => {
                    self.host_peer = Some(peer);
                    self.status_message = format!("Connected to Host {}", peer.0);
                    self.send_join_request();
                }
                NetEvent::PeerDisconnected(_) => {
                    self.status_message = "Disconnected from Host".into();
                    self.in_match = false;
                    self.host_peer = None;
                }
                NetEvent::Packet { data, .. } => {
                    if let Ok(pkt) = decode_packet::<ServerPacket>(&data) {
                        match pkt {
                            ServerPacket::Welcome {
                                assigned_player_id,
                                config,
                                members,
                            } => {
                                self.assigned_player_id = assigned_player_id;
                                self.config = config;
                                self.members = members;
                                self.status_message =
                                    format!("In Lobby (Player {})", assigned_player_id);
                            }
                            ServerPacket::LobbyUpdate { config, members } => {
                                self.config = config;
                                self.members = members;
                            }
                            ServerPacket::MatchStart {
                                config,
                                initial_snapshot,
                                ..
                            } => {
                                self.config = config;
                                self.prev_snapshot = Some(initial_snapshot.clone());
                                self.curr_snapshot = Some(initial_snapshot);
                                self.in_match = true;
                                self.predicted_inputs.clear();
                                self.status_message = "Match started!".into();
                            }
                            ServerPacket::TickState {
                                snapshot,
                                mut events,
                                ack_input_tick,
                            } => {
                                self.last_ack_tick = ack_input_tick;
                                while let Some(front) = self.predicted_inputs.front() {
                                    if front.tick <= ack_input_tick {
                                        self.predicted_inputs.pop_front();
                                    } else {
                                        break;
                                    }
                                }
                                self.prev_snapshot =
                                    self.curr_snapshot.take().or_else(|| Some(snapshot.clone()));
                                self.curr_snapshot = Some(snapshot);
                                received_events.append(&mut events);
                            }
                            ServerPacket::ReturnToLobby => {
                                self.in_match = false;
                                self.status_message = "Returned to Lobby".into();
                            }
                            ServerPacket::Pong { .. } => {}
                        }
                    }
                }
                NetEvent::Error(e) => {
                    self.status_message = format!("Net error: {e}");
                }
                NetEvent::LobbyCreated { .. } => {}
            }
        }

        received_events
    }

    pub fn send_input_tick(&mut self, mut input: PlayerInput) {
        self.local_input_tick = self.local_input_tick.wrapping_add(1);
        input.tick = self.local_input_tick;
        self.predicted_inputs.push_back(input);
        while self.predicted_inputs.len() > 32 {
            self.predicted_inputs.pop_front();
        }
        if let Some(host) = self.host_peer {
            if let Ok(bytes) = encode_packet(&ClientPacket::InputFrame { input }) {
                let _ = self
                    .transport
                    .send(host, SendMode::UnreliableNoDelay, &bytes);
            }
        }
    }
}
