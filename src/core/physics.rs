use super::constants::*;
use super::events::SimEvent;
use super::map::{RuntimePlatform, WallDef};
use super::player::{Player, PlayerState};

#[derive(Debug, Clone, Copy)]
pub struct Aabb {
    pub min_x: f32,
    pub min_y: f32,
    pub max_x: f32,
    pub max_y: f32,
}

impl Aabb {
    pub fn from_center(cx: f32, cy: f32, half_w: f32, half_h: f32) -> Self {
        Self {
            min_x: cx - half_w,
            min_y: cy - half_h,
            max_x: cx + half_w,
            max_y: cy + half_h,
        }
    }

    pub fn intersects(&self, other: &Aabb) -> bool {
        self.min_x <= other.max_x
            && self.max_x >= other.min_x
            && self.min_y <= other.max_y
            && self.max_y >= other.min_y
    }

    /// Horizontal ray intersection from (origin_x, origin_y) in direction `dir` (±1) up to `max_dist`.
    /// Matches `DefineSprite_2145/frame_1/DoAction.as` hitscan clipping.
    pub fn ray_horizontal(&self, origin_x: f32, origin_y: f32, dir: f32, max_dist: f32) -> Option<f32> {
        if origin_y < self.min_y || origin_y > self.max_y {
            return None;
        }
        if dir > 0.0 {
            if self.max_x < origin_x {
                return None;
            }
            let d = (self.min_x - origin_x).max(0.0);
            if d <= max_dist {
                Some(d)
            } else {
                None
            }
        } else {
            if self.min_x > origin_x {
                return None;
            }
            let d = (origin_x - self.max_x).max(0.0);
            if d <= max_dist {
                Some(d)
            } else {
                None
            }
        }
    }
}

pub fn player_hurtbox(p: &Player) -> Aabb {
    // Extracted from DefineSprite_2001 (`area` centered at (0, -21.8))
    let h_scale = if p.is_ducking() {
        0.75
    } else if p.status.squashed_ticks > 0 {
        0.4
    } else {
        1.0
    };
    let hh = PLAYER_HURTBOX_H * 0.5 * h_scale;
    Aabb::from_center(p.x, p.y - hh, PLAYER_HURTBOX_HALF_W, hh)
}

pub fn wall_aabb(w: &WallDef) -> Aabb {
    Aabb::from_center(w.x, w.y, w.width * 0.5, w.height * 0.5)
}

/// Faithful port of `genericwalk()` (`frame_903/DoAction.as`) + `DefineSprite_2000` (`f_sensor`).
pub fn step_player_physics(
    p: &mut Player,
    platforms: &[RuntimePlatform],
    walls: &[WallDef],
    over_edge: f32,
    events: &mut Vec<SimEvent>,
) {
    if p.state == PlayerState::Respawning {
        return;
    }

    // Carry player with moving platform (`platMove`)
    if let Some(pidx) = p.plat_idx {
        if let Some(plat) = platforms.get(pidx) {
            if !(p.r_wall && plat.dx > 0.0 || p.l_wall && plat.dx < 0.0) {
                p.x += plat.dx;
                p.y += plat.dy;
            }
            // Check if walked off platform edges
            if p.x + PLAYER_COLLIDER_HALF_W * 0.4 < plat.left()
                || p.x - PLAYER_COLLIDER_HALF_W * 0.4 > plat.right()
            {
                p.on_floor = false;
                p.plat_idx = None;
            }
        }
    }

    // Visual squash/stretch relaxation back toward 1.0 (from `genericwalk` L667..702)
    if p.status.squashed_ticks > 0 {
        p.scale_y = 0.35;
        p.scale_x = 1.35;
    } else {
        p.scale_x += (1.0 - p.scale_x) * 0.35;
        if p.scale_y > 0.95 && p.on_floor {
            p.scale_y = 1.0;
        } else {
            p.scale_y += (1.0 - p.scale_y) * 0.2;
        }
    }

    let prev_y = p.y;

    // Position integration + gravity
    p.x += p.vx;
    p.y += p.vy;
    p.vy += PLAYER_GRAVITY;

    // Knockback tumble spin (`friction == 1` in `genericwalk` L706..726)
    if (p.air_friction - KNOCKBACK_FRICTION).abs() < 0.01
        && !p.is_dead()
        && !(p.on_floor && p.vy >= 0.0)
        && !p.is_frozen()
    {
        if p.vx >= 0.0 {
            p.rotation += 10.0;
        } else {
            p.rotation -= 10.0;
        }
    } else if p.rotation.abs() > 1.0 {
        p.rotation *= 0.5;
    } else {
        p.rotation = 0.0;
    }

    // Wall collisions (`DefineSprite_2000` L93..128)
    p.l_wall = false;
    p.r_wall = false;
    let body_box = Aabb {
        min_x: p.x - PLAYER_COLLIDER_HALF_W,
        min_y: p.y - PLAYER_COLLIDER_H,
        max_x: p.x + PLAYER_COLLIDER_HALF_W,
        max_y: p.y - 2.0,
    };
    for w in walls {
        let wb = wall_aabb(w);
        if body_box.intersects(&wb) {
            if p.vx < 0.0 && p.x > w.x {
                p.l_wall = true;
                p.x = wb.max_x + PLAYER_COLLIDER_HALF_W + 0.5;
                if p.is_dead() && p.vx.abs() > 1.0 {
                    p.facing *= -1.0;
                    p.vx *= -0.4;
                } else {
                    p.vx = 0.0;
                }
                break;
            } else if p.vx > 0.0 && p.x < w.x {
                p.r_wall = true;
                p.x = wb.min_x - PLAYER_COLLIDER_HALF_W - 0.5;
                if p.is_dead() && p.vx.abs() > 1.0 {
                    p.facing *= -1.0;
                    p.vx *= -0.4;
                } else {
                    p.vx = 0.0;
                }
                break;
            }
        }
    }

    // Horizontal friction (`genericwalk` L744..772)
    if p.vx.abs() > 1.0 || p.is_frozen() {
        if !p.is_dead() {
            if p.on_floor {
                if p.is_frozen() {
                    p.vx /= FROZEN_FLOOR_FRICTION;
                } else {
                    p.vx /= p.floor_friction;
                }
            } else {
                p.vx /= p.air_friction;
            }
        } else {
            p.vx /= p.air_friction;
        }
    } else {
        p.vx = 0.0;
    }

    // Track `over_plat` for AI navigation & check one-way platform landing (`DefineSprite_2000` L32..87)
    if !p.on_floor && p.vy >= 0.0 {
        p.over_plat_idx = None;
        let mut best_over_y = f32::INFINITY;

        for (idx, plat) in platforms.iter().enumerate() {
            if p.y <= plat.y + 4.0
                && p.x > plat.left() - 20.0
                && p.x < plat.right() + 20.0
                && plat.y < best_over_y
            {
                best_over_y = plat.y;
                p.over_plat_idx = Some(idx);
            }

            // One-way sweep test: feet crossed platform top surface from above
            let within_x = p.x + PLAYER_COLLIDER_HALF_W * 0.4 >= plat.left()
                && p.x - PLAYER_COLLIDER_HALF_W * 0.4 <= plat.right();
            let crossed_y = prev_y <= plat.y + 8.0 && p.y >= plat.y - 2.0;

            if within_x && crossed_y {
                let impact_vy = p.vy;
                p.y = plat.y;
                p.plat_idx = Some(idx);
                p.last_plat_idx = Some(idx);
                p.over_plat_idx = Some(idx);
                p.floor_friction = plat.friction;

                if plat.bounce > 0.0 && p.ingame && !p.is_dead() {
                    let bvy = (-impact_vy * plat.bounce).clamp(-30.0, -10.0);
                    p.vy = bvy;
                    p.on_floor = false;
                    p.plat_idx = None;
                    p.can_boost = true;
                    p.can_side = true;
                    p.air_friction = AIR_CONTROL_FRICTION;
                    p.can_move = true;
                    events.push(SimEvent::Jump {
                        x: p.x,
                        y: p.y,
                        is_boost: true,
                    });
                } else {
                    p.on_floor = true;
                    if impact_vy > 20.0 {
                        events.push(SimEvent::LandShock {
                            x: p.x,
                            y: p.y,
                            strength: impact_vy,
                        });
                    }
                    if p.bounce_next_land {
                        p.vy = -impact_vy * 0.5;
                        p.bounce_next_land = false;
                        p.on_floor = false;
                        p.plat_idx = None;
                    } else {
                        p.vy = 0.0;
                    }

                    if !p.is_dead() {
                        // Landing restores mobility & aerial options (`Drop()` in frame_903)
                        p.air_friction = AIR_CONTROL_FRICTION;
                        p.can_move = true;
                        p.can_boost = true;
                        p.can_side = true;
                        if matches!(
                            p.state,
                            PlayerState::Jump | PlayerState::Fall | PlayerState::Boost | PlayerState::Stomp
                        ) {
                            p.set_state(PlayerState::IdleWalk);
                            p.scale_y = 0.75;
                            p.scale_x = 1.2;
                        }
                    }
                }
                break;
            }
        }
    } else if p.on_floor {
        if let Some(pidx) = p.plat_idx {
            if let Some(plat) = platforms.get(pidx) {
                p.y = plat.y;
                p.over_plat_idx = Some(pidx);
                p.vy = 0.0;
            }
        }
    }

    // Shield regeneration (`genericwalk` L820..823)
    if !p.is_ducking() && p.shield < MAX_SHIELD {
        p.shield = (p.shield + 1.0).min(MAX_SHIELD);
    }

    // Walk animation phase
    if p.on_floor && p.vx.abs() > 0.6 && !p.is_dead() {
        p.walk_cycle += p.vx.abs() * 0.14;
    }

    // Keep track of over-edge fall death (handled cleanly by world/combat step)
    let _ = over_edge;
}

/// Unified port of `genericPhys()` (`frame_903/DoAction.as` L2319..2415) for crates, powerups, bombs, traps, etc.
/// Returns `true` if the body fell past `over_edge` and should be removed.
pub fn step_body_physics(
    x: &mut f32,
    y: &mut f32,
    vx: &mut f32,
    vy: &mut f32,
    on_floor: &mut bool,
    plat_idx: &mut Option<usize>,
    half_w: f32,
    bounce: f32,
    no_x_drag: bool,
    platforms: &[RuntimePlatform],
    walls: &[WallDef],
    over_edge: f32,
) -> bool {
    if let Some(idx) = *plat_idx {
        if let Some(plat) = platforms.get(idx) {
            *x += plat.dx;
            *y += plat.dy;
            if *x + half_w < plat.left() || *x - half_w > plat.right() {
                *on_floor = false;
                *plat_idx = None;
            }
        } else {
            *on_floor = false;
            *plat_idx = None;
        }
    }

    let prev_y = *y;
    if !*on_floor {
        *vy += OBJECT_GRAVITY;
        if !no_x_drag {
            *vx *= 0.99;
        }
        *x += *vx;
        *y += *vy;
    }

    // Wall bounce (`walls()` L1218..1269)
    let body_box = Aabb::from_center(*x, *y - half_w, half_w, half_w);
    for w in walls {
        let wb = wall_aabb(w);
        if body_box.intersects(&wb) {
            if *vx > 0.0 && *x < w.x {
                *x = wb.min_x - half_w;
                *vx *= -0.5;
            } else if *vx < 0.0 && *x > w.x {
                *x = wb.max_x + half_w;
                *vx *= -0.5;
            }
        }
    }

    // Platform landing
    if *vy >= 0.0 && !*on_floor {
        for (idx, plat) in platforms.iter().enumerate() {
            let within_x = *x + half_w >= plat.left() && *x - half_w <= plat.right();
            let crossed_y = prev_y <= plat.y + 8.0 && *y >= plat.y - 2.0;
            if within_x && crossed_y {
                *y = plat.y;
                if bounce > 0.0 {
                    *vy = -(*vy) * bounce;
                    *vx *= 0.8;
                    if vx.abs() < 1.0 && vy.abs() < 2.0 {
                        *vx = 0.0;
                        *vy = 0.0;
                        *on_floor = true;
                        *plat_idx = Some(idx);
                    }
                } else {
                    *vx = 0.0;
                    *vy = 0.0;
                    *on_floor = true;
                    *plat_idx = Some(idx);
                }
                break;
            }
        }
    }

    *y > over_edge
}
