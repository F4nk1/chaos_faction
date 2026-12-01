use rand::Rng;
use rand_xoshiro::Xoshiro256PlusPlus;

use super::input::{InputButtons, PlayerInput};
use super::map::{MapBounds, RuntimePlatform};
use super::player::Player;
use super::rules::{DeathmatchSubMode, GameMode};
use super::weapon::{CrateEntity, PlungerEntity, PowerUpEntity};

/// Faithful port of `choose()` (`frame_903/DoAction.as` L521..599) + `AIwalk()` (L1337..1634).
/// Runs strictly on the authoritative Host and outputs standard `PlayerInput` bitflags.
#[allow(clippy::too_many_arguments)]
pub fn compute_ai_input(
    idx: usize,
    tick: u32,
    players: &[Player],
    platforms: &[RuntimePlatform],
    bounds: &MapBounds,
    over_edge: f32,
    crates: &[CrateEntity],
    powerups: &[PowerUpEntity],
    plunger: &Option<PlungerEntity>,
    mode: GameMode,
    rng: &mut Xoshiro256PlusPlus,
) -> PlayerInput {
    let me = &players[idx];
    let mut buttons = InputButtons::empty();

    if me.is_dead() || !me.ingame || !me.can_move {
        return PlayerInput { tick, buttons };
    }

    // 1. Edge / pit recovery (highest priority — mirrors `AIwalk` L1353..1369)
    if me.y > over_edge - 60.0 || me.y > bounds.low_plat + 25.0 {
        buttons.insert(InputButtons::UP);
        if me.x < 0.0 {
            buttons.insert(InputButtons::RIGHT);
        } else {
            buttons.insert(InputButtons::LEFT);
        }
        if !me.on_floor && !me.can_boost && me.can_side && me.vy > 0.0 {
            buttons.insert(InputButtons::PUNCH | InputButtons::KICK);
        }
        return PlayerInput { tick, buttons };
    }

    if me.x < bounds.l_plat - 15.0 && !me.can_boost {
        buttons.insert(InputButtons::RIGHT | InputButtons::UP);
        return PlayerInput { tick, buttons };
    }
    if me.x > bounds.r_plat + 15.0 && !me.can_boost {
        buttons.insert(InputButtons::LEFT | InputButtons::UP);
        return PlayerInput { tick, buttons };
    }
    if me.over_plat_idx.is_none() && me.vy > 2.0 {
        buttons.insert(InputButtons::UP);
        let safe_x = me
            .last_plat_idx
            .and_then(|i| platforms.get(i))
            .map(|p| p.x)
            .unwrap_or(0.0);
        if me.x < safe_x {
            buttons.insert(InputButtons::RIGHT);
        } else {
            buttons.insert(InputButtons::LEFT);
        }
        return PlayerInput { tick, buttons };
    }

    // 2. Plunger evasion mode (holding plunger -> flee nearest enemy)
    if mode == GameMode::Deathmatch(DeathmatchSubMode::CaptureThePlunger) && me.holding_plunger {
        let mut closest_enemy: Option<&Player> = None;
        let mut best_d2 = f32::INFINITY;
        for other in players {
            if other.id != me.id && other.team != me.team && !other.is_dead() && other.ingame {
                let d2 = (other.x - me.x).powi(2) + (other.y - me.y).powi(2);
                if d2 < best_d2 {
                    best_d2 = d2;
                    closest_enemy = Some(other);
                }
            }
        }
        if let Some(en) = closest_enemy {
            if best_d2 < 400.0 * 400.0 {
                if me.x < en.x {
                    if me.x > bounds.l_plat + 80.0 {
                        buttons.insert(InputButtons::LEFT);
                    } else {
                        buttons.insert(InputButtons::RIGHT | InputButtons::UP);
                    }
                } else if me.x < bounds.r_plat - 80.0 {
                    buttons.insert(InputButtons::RIGHT);
                } else {
                    buttons.insert(InputButtons::LEFT | InputButtons::UP);
                }
            }
        }
        if me.l_wall || me.r_wall {
            buttons.insert(InputButtons::UP);
        }
        return PlayerInput { tick, buttons };
    }

    // 3. Target selection (`choose()`): Plunger > PowerUp > Crate (if unarmed) > Enemy player
    let mut target_pos: Option<(f32, f32)> = None;
    let mut target_player: Option<&Player> = None;
    let mut chasing_item = false;

    if mode == GameMode::Deathmatch(DeathmatchSubMode::CaptureThePlunger) {
        if let Some(pl) = plunger {
            target_pos = Some((pl.x, pl.y));
            chasing_item = true;
        } else if let Some(holder) = players
            .iter()
            .find(|p| p.holding_plunger && p.team != me.team && !p.is_dead())
        {
            target_player = Some(holder);
            target_pos = Some((holder.x, holder.y));
        }
    }

    if target_pos.is_none() && !me.is_rage() {
        if let Some(pu) = powerups.first() {
            target_pos = Some((pu.x, pu.y));
            chasing_item = true;
        } else if me.weapon_id == 0 {
            if let Some(cr) = crates
                .iter()
                .find(|c| c.dropped_by != Some(me.id) && c.y <= bounds.low_plat)
            {
                target_pos = Some((cr.x, cr.y));
                chasing_item = true;
            }
        }
    }

    if target_pos.is_none() {
        // Pick nearest valid enemy
        let mut best_d2 = f32::INFINITY;
        for other in players {
            if other.id != me.id && other.team != me.team && !other.is_dead() && other.ingame {
                let d2 = (other.x - me.x).powi(2) + (other.y - me.y).powi(2);
                if d2 < best_d2 {
                    best_d2 = d2;
                    target_player = Some(other);
                    target_pos = Some((other.x, other.y));
                }
            }
        }
    }

    let Some((tx, ty)) = target_pos else {
        if rng.gen_range(0..200) == 0 && me.weapon_id == 0 {
            buttons.insert(InputButtons::TAUNT);
        }
        return PlayerInput { tick, buttons };
    };

    // Drop weapon if in Rage (original CF2 AI drops weapon to use Rage punches)
    if me.is_rage() && me.weapon_id != 0 {
        buttons.insert(InputButtons::DROP);
    }

    // 4. Navigation toward target
    let dx = tx - me.x;
    let dy = ty - me.y;
    let attack_zone = if me.weapon_id != 0 { 220.0 } else { 75.0 };

    if dy > 24.0 && me.on_floor {
        // Target is below: walk off nearest edge of current platform
        if let Some(plat) = me.plat_idx.and_then(|i| platforms.get(i)) {
            let dist_r = (plat.right() - tx).abs() + (plat.right() - me.x).abs();
            let dist_l = (plat.left() - tx).abs() + (plat.left() - me.x).abs();
            if dist_r < dist_l {
                buttons.insert(InputButtons::RIGHT);
            } else {
                buttons.insert(InputButtons::LEFT);
            }
        }
    } else if dx.abs() > if chasing_item { 12.0 } else { 42.0 } {
        if dx < 0.0 {
            buttons.insert(InputButtons::LEFT);
        } else {
            buttons.insert(InputButtons::RIGHT);
        }
    }

    // Jump when target is higher or blocked by a wall
    if (dy < -32.0 && dx.abs() < 140.0) || me.l_wall || me.r_wall {
        if me.ai_jump_cooldown == 0 {
            buttons.insert(InputButtons::UP);
        }
    }

    // 5. Combat & Defense decisions
    if !chasing_item {
        if let Some(enemy) = target_player {
            let facing_enemy = me.facing * dx > 0.0;

            // Reactive shield block / dodge roll (`AIwalk` L1618..1628)
            if me.on_floor && me.shield > 95.0 && enemy.is_attacking() && dx.abs() < 150.0 && dy.abs() < 35.0 {
                let defend_roll = match me.ai_level {
                    1 => rng.gen_range(0..28) == 0,
                    2 => rng.gen_range(0..10) == 0,
                    _ => rng.gen_range(0..4) == 0,
                };
                if defend_roll {
                    if rng.gen_range(0..2) == 0 {
                        buttons.insert(InputButtons::DOWN);
                    } else {
                        buttons.insert(InputButtons::DOWN | if dx > 0.0 { InputButtons::RIGHT } else { InputButtons::LEFT });
                    }
                    return PlayerInput { tick, buttons };
                }
            }

            // Air stomp or side-swipe (AIlevel >= 2)
            if !me.on_floor && me.ai_level >= 2 {
                if dx.abs() < 26.0 && dy > 50.0 && enemy.on_floor && me.vy > 2.0 {
                    buttons.insert(InputButtons::DOWN);
                    return PlayerInput { tick, buttons };
                }
                if dy.abs() < 14.0 && dx.abs() < 105.0 && !enemy.on_floor && me.can_side && rng.gen_range(0..4) == 0 {
                    buttons.insert(InputButtons::PUNCH | InputButtons::KICK);
                    return PlayerInput { tick, buttons };
                }
            }

            // Ground attack trigger
            let in_range = dx.abs() <= attack_zone && dy.abs() <= 45.0;
            if in_range && facing_enemy && (!enemy.is_ducking() || me.ai_level == 1) {
                let fire_chance = match me.ai_level {
                    1 => rng.gen_range(0..14) == 0,
                    2 => rng.gen_range(0..6) == 0,
                    _ => rng.gen_range(0..2) == 0,
                };
                if fire_chance || me.is_rage() {
                    if rng.gen_range(0..2) == 0 {
                        buttons.insert(InputButtons::PUNCH);
                    } else {
                        buttons.insert(InputButtons::KICK);
                    }
                }
            } else if in_range && !facing_enemy {
                // Turn toward target
                if dx > 0.0 {
                    buttons.insert(InputButtons::RIGHT);
                } else {
                    buttons.insert(InputButtons::LEFT);
                }
            }
        }
    }

    PlayerInput { tick, buttons }
}
