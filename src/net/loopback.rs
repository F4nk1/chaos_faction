use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, Sender};

use super::{NetError, NetEvent, NetTransport, PeerId, SendMode};

/// In-memory transport for offline singleplayer and deterministic Host-Client integration tests.
pub struct LoopbackTransport {
    local_id: PeerId,
    name: String,
    inbox_rx: Receiver<NetEvent>,
    inbox_tx: Sender<NetEvent>,
    peers: HashMap<PeerId, Sender<NetEvent>>,
    lobby_id: Option<u64>,
}

impl LoopbackTransport {
    pub fn standalone(id: u64, name: impl Into<String>) -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            local_id: PeerId(id),
            name: name.into(),
            inbox_rx: rx,
            inbox_tx: tx,
            peers: HashMap::new(),
            lobby_id: None,
        }
    }

    /// Creates a pre-wired `(host, client)` pair for automated Host-Client testing.
    pub fn connected_pair() -> (Self, Self) {
        let mut host = Self::standalone(1001, "Host");
        let mut client = Self::standalone(2002, "Client");
        host.peers.insert(client.local_id, client.inbox_tx.clone());
        client.peers.insert(host.local_id, host.inbox_tx.clone());
        let _ = host.inbox_tx.send(NetEvent::PeerConnected(client.local_id));
        let _ = client.inbox_tx.send(NetEvent::PeerConnected(host.local_id));
        (host, client)
    }
}

impl NetTransport for LoopbackTransport {
    fn local_peer_id(&self) -> PeerId {
        self.local_id
    }

    fn local_persona_name(&self) -> String {
        self.name.clone()
    }

    fn host_listen_server(&mut self, _max_players: u32) -> Result<(), NetError> {
        self.lobby_id = Some(self.local_id.0);
        let _ = self.inbox_tx.send(NetEvent::LobbyCreated {
            lobby_id: self.local_id.0,
        });
        Ok(())
    }

    fn connect_to_host(&mut self, host_id: PeerId) -> Result<(), NetError> {
        if self.peers.contains_key(&host_id) {
            Ok(())
        } else {
            Err(NetError::NotConnected(host_id))
        }
    }

    fn join_lobby(&mut self, lobby_id: u64) -> Result<(), NetError> {
        self.lobby_id = Some(lobby_id);
        Ok(())
    }

    fn poll(&mut self) -> Vec<NetEvent> {
        let mut out = Vec::new();
        while let Ok(ev) = self.inbox_rx.try_recv() {
            out.push(ev);
        }
        out
    }

    fn send(&mut self, to: PeerId, _mode: SendMode, payload: &[u8]) -> Result<(), NetError> {
        let tx = self.peers.get(&to).ok_or(NetError::NotConnected(to))?;
        tx.send(NetEvent::Packet {
            from: self.local_id,
            data: payload.to_vec(),
        })
        .map_err(|e| NetError::SendFailed(e.to_string()))
    }

    fn broadcast(&mut self, mode: SendMode, payload: &[u8]) {
        let ids: Vec<PeerId> = self.peers.keys().copied().collect();
        for id in ids {
            let _ = self.send(id, mode, payload);
        }
    }

    fn disconnect_all(&mut self) {
        for (_id, tx) in self.peers.drain() {
            let _ = tx.send(NetEvent::PeerDisconnected(self.local_id));
        }
        self.lobby_id = None;
    }

    fn connected_peers(&self) -> Vec<PeerId> {
        self.peers.keys().copied().collect()
    }

    fn active_lobby_id(&self) -> Option<u64> {
        self.lobby_id
    }

    fn transport_name(&self) -> &'static str {
        "Loopback"
    }
}
