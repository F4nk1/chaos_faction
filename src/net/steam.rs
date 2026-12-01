//! Steamworks Networking Sockets transport (AppID 480 / Spacewar).
//! Strictly implements Host-Client Listen Server topology over Valve SDR relays
//! without requiring port forwarding or VPNs.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use steamworks::networking_sockets::{ListenSocket, NetConnection};
use steamworks::networking_types::{
    ListenSocketEvent, NetConnectionEnd, NetworkingConfigEntry, NetworkingIdentity, SendFlags,
};
use steamworks::{Client, LobbyId, LobbyType, SingleClient, SteamId};

use super::{NetError, NetEvent, NetTransport, PeerId, SendMode};

pub const SPACEWAR_APP_ID: u32 = 480;
const VIRTUAL_PORT: i32 = 0;

pub struct SteamTransport {
    client: Client,
    single: SingleClient,
    listen_socket: Option<ListenSocket<steamworks::ClientManager>>,
    connections: HashMap<PeerId, NetConnection<steamworks::ClientManager>>,
    pending_events: Arc<Mutex<Vec<NetEvent>>>,
    active_lobby: Option<LobbyId>,
}

impl SteamTransport {
    /// Initializes Steamworks with AppID 480 (Spacewar) and Valve SDR relay access.
    pub fn init() -> Result<Self, NetError> {
        let (client, single) = Client::init_app(SPACEWAR_APP_ID)
            .map_err(|e| NetError::SteamInit(e.to_string()))?;

        // Warm up Valve Steam Datagram Relay network early
        client.networking_utils().init_relay_network_access();

        Ok(Self {
            client,
            single,
            listen_socket: None,
            connections: HashMap::new(),
            pending_events: Arc::new(Mutex::new(Vec::new())),
            active_lobby: None,
        })
    }

    fn map_flags(mode: SendMode) -> SendFlags {
        match mode {
            SendMode::Reliable => SendFlags::RELIABLE,
            SendMode::UnreliableNoDelay => SendFlags::UNRELIABLE_NO_NAGLE | SendFlags::UNRELIABLE_NO_DELAY,
        }
    }
}

impl NetTransport for SteamTransport {
    fn local_peer_id(&self) -> PeerId {
        PeerId(self.client.user().steam_id().raw())
    }

    fn local_persona_name(&self) -> String {
        self.client.friends().name()
    }

    fn host_listen_server(&mut self, max_players: u32) -> Result<(), NetError> {
        self.disconnect_all();
        let sockets = self.client.networking_sockets();
        let listen = sockets
            .create_listen_socket_p2p(VIRTUAL_PORT, Vec::<NetworkingConfigEntry>::new())
            .map_err(|e| NetError::Other(format!("create_listen_socket_p2p failed: {e:?}")))?;
        self.listen_socket = Some(listen);

        let ev_sink = Arc::clone(&self.pending_events);
        self.client
            .matchmaking()
            .create_lobby(LobbyType::FriendsOnly, max_players, move |res| {
                let mut q = ev_sink.lock().unwrap();
                match res {
                    Ok(lobby_id) => q.push(NetEvent::LobbyCreated {
                        lobby_id: lobby_id.raw(),
                    }),
                    Err(e) => q.push(NetEvent::Error(format!("create_lobby failed: {e}"))),
                }
            });
        Ok(())
    }

    fn connect_to_host(&mut self, host_id: PeerId) -> Result<(), NetError> {
        self.disconnect_all();
        let sockets = self.client.networking_sockets();
        let ident = NetworkingIdentity::new_steam_id(SteamId::from_raw(host_id.0));
        let conn = sockets
            .connect_p2p(ident, VIRTUAL_PORT, Vec::<NetworkingConfigEntry>::new())
            .map_err(|e| NetError::Other(format!("connect_p2p failed: {e:?}")))?;
        self.connections.insert(host_id, conn);
        if let Ok(mut q) = self.pending_events.lock() {
            q.push(NetEvent::PeerConnected(host_id));
        }
        Ok(())
    }

    fn join_lobby(&mut self, lobby_id: u64) -> Result<(), NetError> {
        let lid = LobbyId::from_raw(lobby_id);
        let ev_sink = Arc::clone(&self.pending_events);
        let mm = self.client.matchmaking();
        self.active_lobby = Some(lid);
        mm.join_lobby(lid, move |res| {
            let mut q = ev_sink.lock().unwrap();
            match res {
                Ok(joined_id) => {
                    q.push(NetEvent::LobbyJoined {
                        lobby_id: joined_id.raw(),
                        host_peer: PeerId(0), // Resolved on next poll via lobby_owner
                    });
                }
                Err(()) => q.push(NetEvent::Error("Failed to join Steam lobby".into())),
            }
        });
        Ok(())
    }

    fn poll(&mut self) -> Vec<NetEvent> {
        self.single.run_callbacks();

        let mut events = Vec::new();
        if let Ok(mut q) = self.pending_events.lock() {
            events.append(&mut *q);
        }

        // Resolve lobby owner & auto-connect on LobbyJoined
        let mut auto_connect_host: Option<PeerId> = None;
        for ev in &mut events {
            match ev {
                NetEvent::LobbyCreated { lobby_id } => {
                    self.active_lobby = Some(LobbyId::from_raw(*lobby_id));
                }
                NetEvent::LobbyJoined { lobby_id, host_peer } => {
                    let owner = self
                        .client
                        .matchmaking()
                        .lobby_owner(LobbyId::from_raw(*lobby_id));
                    *host_peer = PeerId(owner.raw());
                    if owner.raw() != 0 && owner != self.client.user().steam_id() {
                        auto_connect_host = Some(PeerId(owner.raw()));
                    }
                }
                _ => {}
            }
        }
        if let Some(host_peer) = auto_connect_host {
            if let Err(e) = self.connect_to_host(host_peer) {
                events.push(NetEvent::Error(e.to_string()));
            }
        }

        // Process incoming ListenSocket events (Host side)
        if let Some(listen) = self.listen_socket.as_ref() {
            while let Some(ev) = listen.try_receive_event() {
                match ev {
                    ListenSocketEvent::Connecting(req) => {
                        let peer_raw = req
                            .remote()
                            .steam_id()
                            .map(|s| s.raw())
                            .unwrap_or(0);
                        if let Err(e) = req.accept() {
                            events.push(NetEvent::Error(format!(
                                "Failed to accept peer {peer_raw}: {e:?}"
                            )));
                        }
                    }
                    ListenSocketEvent::Connected(connected) => {
                        let peer_raw = connected
                            .remote()
                            .steam_id()
                            .map(|s| s.raw())
                            .unwrap_or(0);
                        let pid = PeerId(peer_raw);
                        self.connections.insert(pid, connected.take_connection());
                        events.push(NetEvent::PeerConnected(pid));
                    }
                    ListenSocketEvent::Disconnected(disconn) => {
                        let peer_raw = disconn
                            .remote()
                            .steam_id()
                            .map(|s| s.raw())
                            .unwrap_or(0);
                        let pid = PeerId(peer_raw);
                        self.connections.remove(&pid);
                        events.push(NetEvent::PeerDisconnected(pid));
                    }
                }
            }
        }

        // Receive messages on all active connections
        let peer_ids: Vec<PeerId> = self.connections.keys().copied().collect();
        for pid in peer_ids {
            if let Some(conn) = self.connections.get_mut(&pid) {
                if let Ok(msgs) = conn.receive_messages(32) {
                    for msg in msgs {
                        events.push(NetEvent::Packet {
                            from: pid,
                            data: msg.data().to_vec(),
                        });
                    }
                }
            }
        }

        events
    }

    fn send(&mut self, to: PeerId, mode: SendMode, payload: &[u8]) -> Result<(), NetError> {
        let conn = self.connections.get(&to).ok_or(NetError::NotConnected(to))?;
        conn.send_message(payload, Self::map_flags(mode))
            .map(|_| ())
            .map_err(|e| NetError::SendFailed(format!("{e:?}")))
    }

    fn broadcast(&mut self, mode: SendMode, payload: &[u8]) {
        let flags = Self::map_flags(mode);
        for conn in self.connections.values() {
            let _ = conn.send_message(payload, flags);
        }
    }

    fn disconnect_all(&mut self) {
        for (_id, conn) in self.connections.drain() {
            conn.close(NetConnectionEnd::AppGeneric, Some("disconnect"), false);
        }
        self.listen_socket = None;
        if let Some(lid) = self.active_lobby.take() {
            self.client.matchmaking().leave_lobby(lid);
        }
    }

    fn connected_peers(&self) -> Vec<PeerId> {
        self.connections.keys().copied().collect()
    }

    fn active_lobby_id(&self) -> Option<u64> {
        self.active_lobby.map(|l| l.raw())
    }

    fn transport_name(&self) -> &'static str {
        "SteamNetworkingSockets(App480)"
    }
}
