use serde::{Deserialize, Serialize};

use crate::core::events::SimEvent;
use crate::core::input::PlayerInput;
use crate::core::player::Appearance;
use crate::core::rules::{FighterSlot, MatchConfig};
use crate::core::world::WorldSnapshot;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LobbyMember {
    pub peer_id: u64,
    pub player_id: u8,
    pub name: String,
    pub team: u8,
    pub appearance: Appearance,
    pub ready: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ClientPacket {
    JoinRequest {
        player_name: String,
        appearance: Appearance,
    },
    UpdateProfile {
        player_name: String,
        appearance: Appearance,
        ready: bool,
    },
    InputFrame {
        input: PlayerInput,
    },
    Ping {
        nonce: u32,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ServerPacket {
    Welcome {
        assigned_player_id: u8,
        config: MatchConfig,
        members: Vec<LobbyMember>,
    },
    LobbyUpdate {
        config: MatchConfig,
        members: Vec<LobbyMember>,
    },
    MatchStart {
        config: MatchConfig,
        slots: Vec<FighterSlot>,
        initial_snapshot: WorldSnapshot,
    },
    TickState {
        snapshot: WorldSnapshot,
        events: Vec<SimEvent>,
        ack_input_tick: u32,
    },
    ReturnToLobby,
    Pong {
        nonce: u32,
    },
}

pub fn encode_packet<T: Serialize>(pkt: &T) -> Result<Vec<u8>, String> {
    postcard::to_allocvec(pkt).map_err(|e| format!("Packet encode error: {e}"))
}

pub fn decode_packet<T: for<'de> Deserialize<'de>>(bytes: &[u8]) -> Result<T, String> {
    postcard::from_bytes(bytes).map_err(|e| format!("Packet decode error: {e}"))
}
