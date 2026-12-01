use macroquad::prelude::*;

use crate::core::input::{InputButtons, PlayerInput};

/// Captures local keyboard input (Arrows + Z/X/D/T/Shift OR WASD + J/K/E/T/Shift) into `PlayerInput`.
pub fn capture_local_input(tick: u32) -> PlayerInput {
    let mut b = InputButtons::empty();

    if is_key_down(KeyCode::Left) || is_key_down(KeyCode::A) {
        b.insert(InputButtons::LEFT);
    }
    if is_key_down(KeyCode::Right) || is_key_down(KeyCode::D) {
        b.insert(InputButtons::RIGHT);
    }
    if is_key_down(KeyCode::Up) || is_key_down(KeyCode::W) || is_key_down(KeyCode::Space) {
        b.insert(InputButtons::UP);
    }
    if is_key_down(KeyCode::Down) || is_key_down(KeyCode::S) {
        b.insert(InputButtons::DOWN);
    }
    if is_key_down(KeyCode::Z) || is_key_down(KeyCode::J) {
        b.insert(InputButtons::PUNCH);
    }
    if is_key_down(KeyCode::X) || is_key_down(KeyCode::K) {
        b.insert(InputButtons::KICK);
    }
    if is_key_pressed(KeyCode::Q) || is_key_pressed(KeyCode::E) || is_key_pressed(KeyCode::G) {
        b.insert(InputButtons::DROP);
    }
    if is_key_pressed(KeyCode::T) {
        b.insert(InputButtons::TAUNT);
    }
    if is_key_down(KeyCode::LeftShift) || is_key_down(KeyCode::RightShift) {
        b.insert(InputButtons::UNARMED);
    }

    PlayerInput { tick, buttons: b }
}
