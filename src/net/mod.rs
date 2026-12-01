//! Network transport abstraction (`net/`).
//! Decouples all Host-Client messaging from Steamworks so tests, offline play,
//! and future Android builds compile cleanly without Steam.

pub mod loopback;
pub mod protocol;
#[cfg(feature = "steam")]
pub mod steam;

use thiserror::Error;

/// Opaque peer identifier (raw SteamID64 when using `SteamTransport`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PeerId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SendMode {
    Reliable,
    UnreliableNoDelay,
}

#[derive(Debug, Clone)]
pub enum NetEvent {
    PeerConnected(PeerId),
    PeerDisconnected(PeerId),
    Packet { from: PeerId, data: Vec<u8> },
    LobbyCreated { lobby_id: u64 },
    LobbyJoined { lobby_id: u64, host_peer: PeerId },
    Error(String),
}

#[derive(Debug, Error)]
pub enum NetError {
    #[error("Steam initialization failed: {0}")]
    SteamInit(String),
    #[error("Not connected to peer {0:?}")]
    NotConnected(PeerId),
    #[error("Transport send failed: {0}")]
    SendFailed(String),
    #[error("Transport error: {0}")]
    Other(String),
}

/// Abstract transport layer implemented by `SteamTransport` (Steam Networking Sockets)
/// and `LoopbackTransport` (in-memory for offline play and integration tests).
pub trait NetTransport {
    fn local_peer_id(&self) -> PeerId;
    fn local_persona_name(&self) -> String;
    fn host_listen_server(&mut self, max_players: u32) -> Result<(), NetError>;
    fn connect_to_host(&mut self, host_id: PeerId) -> Result<(), NetError>;
    fn join_lobby(&mut self, lobby_id: u64) -> Result<(), NetError>;
    fn poll(&mut self) -> Vec<NetEvent>;
    fn send(&mut self, to: PeerId, mode: SendMode, payload: &[u8]) -> Result<(), NetError>;
    fn broadcast(&mut self, mode: SendMode, payload: &[u8]);
    fn disconnect_all(&mut self);
    fn connected_peers(&self) -> Vec<PeerId>;
    fn active_lobby_id(&self) -> Option<u64>;
    fn transport_name(&self) -> &'static str;
}
