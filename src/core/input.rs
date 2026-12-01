use bitflags::bitflags;
use serde::{Deserialize, Serialize};

bitflags! {
    /// Compact 16-bit input bitmask mirroring CF2 controls c1..c10 (`frame_1/DoAction.as`).
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
    pub struct InputButtons: u16 {
        const LEFT     = 1 << 0; // c1
        const RIGHT    = 1 << 1; // c2
        const UP       = 1 << 2; // c3 (jump / double jump boost)
        const DOWN     = 1 << 3; // c4 (duck shield / air stomp / +dir roll)
        const PUNCH    = 1 << 4; // c5 (primary attack / weapon primary)
        const KICK     = 1 << 5; // c6 (secondary attack / weapon alt; +PUNCH in air = side-swipe)
        const DROP     = 1 << 6; // c9 (drop weapon)
        const TAUNT    = 1 << 7; // c8 (taunt)
        const UNARMED  = 1 << 8; // c10 (Shift: punch/kick even while holding a weapon)
    }
}

/// Network-serializable player input sample for a single simulation tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct PlayerInput {
    pub tick: u32,
    pub buttons: InputButtons,
}
