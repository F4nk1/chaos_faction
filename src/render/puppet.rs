use macroquad::prelude::*;

use crate::core::map::{MapDef, MapLayerDef};
use crate::core::physics::player_hurtbox;
use crate::core::player::{Appearance, AttackKind, Player, PlayerState, HAND_GLOVES, PART_NONE};
use crate::core::weapon::WeaponCatalog;
use crate::core::world::{HazardEntitySnapshot, WorldSnapshot};

use super::animations::{mat_mul, mat_trs, Mat2x3, PuppetFramePose};
use super::assets::GameAssets;

const TEAM_COLORS: [Color; 6] = [
    Color::new(0.24, 0.72, 1.0, 1.0),
    Color::new(1.0, 0.30, 0.30, 1.0),
    Color::new(0.28, 0.90, 0.42, 1.0),
    Color::new(1.0, 0.80, 0.20, 1.0),
    Color::new(0.78, 0.35, 1.0, 1.0),
    Color::new(1.0, 0.55, 0.18, 1.0),
];

pub fn team_color(team: u8) -> Color {
    TEAM_COLORS[((team.saturating_sub(1)) as usize) % TEAM_COLORS.len()]
}

fn draw_map_layer_tex(tex: &Texture2D, layer: &MapLayerDef, offset_x: f32, offset_y: f32, mirror: bool) {
    let draw_x = if mirror {
        -(layer.x + layer.w) + offset_x
    } else {
        layer.x + offset_x
    };
    draw_texture_ex(
        tex,
        draw_x,
        layer.y + offset_y,
        WHITE,
        DrawTextureParams {
            dest_size: Some(vec2(layer.w, layer.h)),
            flip_x: mirror,
            ..Default::default()
        },
    );
}

/// Renders all 3 authentic 2x HD map layers (`sky` parallax -> `stage` -> entities & puppets -> `fg` overlay).
#[allow(clippy::too_many_arguments)]
pub fn draw_world(
    map: &MapDef,
    prev: Option<&WorldSnapshot>,
    curr: &WorldSnapshot,
    alpha: f32,
    cam_target: Vec2,
    mirror: bool,
    show_debug_hitboxes: bool,
    weapons: &WeaponCatalog,
    assets: &GameAssets,
    local_player_id: u8,
) {
    // 1. Layer 0: Parallax Sky / Backdrop (`DefineSprite_4720`, follows 2/3 of camera -> 1/3 relative parallax!)
    if let (Some(sky_tex), Some(sky_def)) = (assets.map_skies.get(&map.id), map.sky_layer.as_ref()) {
        draw_map_layer_tex(sky_tex, sky_def, cam_target.x * 0.66, cam_target.y * 0.66, mirror);
    }

    // 2. Layer 1: Authentic Illustrated Stage & Walkable Art (`DefineSprite_5290` / `3375`)
    if let (Some(st_tex), Some(st_def)) = (assets.map_stages.get(&map.id), map.stage_layer.as_ref()) {
        draw_map_layer_tex(st_tex, st_def, 0.0, 0.0, mirror);
    } else {
        // Fallback only for synthetic unit-test arenas without stage PNG
        for plat in &curr.platforms {
            draw_rectangle(
                plat.left(),
                plat.y,
                plat.width,
                plat.height,
                Color::from_rgba(120, 110, 98, 255),
            );
        }
    }

    // 3. Crates
    for c in &curr.crates {
        let drawn = assets.props.as_ref().is_some_and(|at| {
            at.draw_region("crate", c.x, c.y - 14.0, 1.0, 1.0, 0.0, WHITE)
        });
        if !drawn {
            draw_rectangle(c.x - 14.0, c.y - 28.0, 28.0, 28.0, BROWN);
        }
        if c.detonate_timer.is_some() {
            draw_circle(c.x, c.y - 16.0, 20.0, Color::new(1.0, 0.2, 0.1, 0.45));
        }
        if c.is_mystery {
            draw_text("?", c.x - 5.0, c.y - 8.0, 22.0, YELLOW);
        }
    }

    // 4. Power-ups
    for pu in &curr.powerups {
        let bob = (get_time() as f32 * 5.0 + pu.id as f32).sin() * 3.0;
        let drawn = assets.props.as_ref().is_some_and(|at| {
            at.draw_region("powerup", pu.x, pu.y - 14.0 + bob, 1.0, 1.0, 0.0, WHITE)
        });
        if !drawn {
            draw_circle(pu.x, pu.y - 14.0 + bob, 13.0, GOLD);
        }
    }

    // 5. Loose Plunger
    if let Some(pl) = &curr.plunger {
        let drawn = assets.props.as_ref().is_some_and(|at| {
            at.draw_region("plunger", pl.x, pl.y - 10.0, 1.0, 1.0, pl.rotation, WHITE)
        });
        if !drawn {
            draw_circle(pl.x, pl.y - 12.0, 10.0, RED);
        }
    }

    // 6. Projectiles & Deployables
    for pr in &curr.projectiles {
        let drawn = assets.props.as_ref().is_some_and(|at| {
            at.draw_region(
                &pr.sprite_key,
                pr.x,
                pr.y - 6.0,
                pr.facing,
                1.0,
                pr.rotation,
                WHITE,
            )
        });
        if !drawn {
            draw_circle(pr.x, pr.y - 6.0, 7.0, ORANGE);
        }
    }

    // 7. Environmental Hazards (real extracted HD sprites!)
    draw_hazards(&curr.hazards, assets);

    // 8. Players (exact 2D affine matrix puppet rig!)
    for p in &curr.players {
        if !p.ingame && p.state == PlayerState::Respawning {
            continue;
        }
        let prev_p = prev.and_then(|ps| ps.players.iter().find(|pp| pp.id == p.id));
        draw_player_puppet(p, prev_p, alpha, weapons, assets, p.id == local_player_id);
    }

    // 9. Layer 2: Foreground Overlay IN FRONT OF fighters (`fg`, jungle leaves, lava glow, mansion candles!)
    if let (Some(fg_tex), Some(fg_def)) = (assets.map_fgs.get(&map.id), map.fg_layer.as_ref()) {
        draw_map_layer_tex(fg_tex, fg_def, 0.0, 0.0, mirror);
    }

    // 10. Optional F3 Debug Hitboxes Overlay
    if show_debug_hitboxes {
        for plat in &curr.platforms {
            draw_rectangle_lines(
                plat.left(),
                plat.y,
                plat.width,
                plat.height,
                1.5,
                Color::new(0.0, 1.0, 0.4, 0.85),
            );
        }
        for w in &map.walls {
            let wx = if mirror { -w.x } else { w.x };
            draw_rectangle_lines(
                wx - w.width * 0.5,
                w.y - w.height * 0.5,
                w.width,
                w.height,
                1.5,
                Color::new(1.0, 0.6, 0.0, 0.85),
            );
        }
        for p in &curr.players {
            if !p.is_dead() && p.ingame {
                let hb = player_hurtbox(p);
                draw_rectangle_lines(
                    hb.min_x,
                    hb.min_y,
                    hb.max_x - hb.min_x,
                    hb.max_y - hb.min_y,
                    1.5,
                    Color::new(0.2, 0.9, 1.0, 0.9),
                );
            }
        }
    }
}

fn draw_hazards(hazards: &[HazardEntitySnapshot], assets: &GameAssets) {
    for h in hazards {
        if h.sprite_key == "hazard_laser" {
            draw_rectangle(
                h.x - h.half_w,
                h.y - h.half_h,
                h.half_w * 2.0,
                h.half_h * 2.0,
                Color::new(1.0, 0.12, 0.12, 0.92),
            );
            draw_rectangle(
                h.x - h.half_w,
                h.y - h.half_h * 0.4,
                h.half_w * 2.0,
                h.half_h * 0.8,
                WHITE,
            );
            continue;
        }
        let dir = if h.vx < 0.0 { -1.0 } else { 1.0 };
        let drawn = assets.props.as_ref().is_some_and(|at| {
            at.draw_region(&h.sprite_key, h.x, h.y, dir, 1.0, 0.0, WHITE)
        });
        if !drawn {
            draw_rectangle(
                h.x - h.half_w,
                h.y - h.half_h,
                h.half_w * 2.0,
                h.half_h * 2.0,
                ORANGE,
            );
        }
    }
}

fn resolve_player_clip<'a>(p: &Player, weapons: &'a WeaponCatalog) -> (&'a str, bool) {
    match p.state {
        PlayerState::IdleWalk => ("walk", true),
        PlayerState::Duck => ("duck", false),
        PlayerState::Jump => ("jump", false),
        PlayerState::Fall => ("fall", true),
        PlayerState::Boost => ("boost", false),
        PlayerState::Stomp => ("stomp", false),
        PlayerState::SideSwipe => ("side", false),
        PlayerState::Roll => ("roll", false),
        PlayerState::Flinch => ("flinch", false),
        PlayerState::WindupCharge => ("punch4", false),
        PlayerState::Dead | PlayerState::Respawning => ("die2", false),
        PlayerState::Attack { kind, .. } => match kind {
            AttackKind::Punch(1) => ("punch1", false),
            AttackKind::Punch(2) => ("punch2", false),
            AttackKind::Punch(3) => ("punch3", false),
            AttackKind::Punch(_) => ("punch4", false),
            AttackKind::JumpPunch => ("jump punch", false),
            AttackKind::Kick(1) => ("kick1", false),
            AttackKind::Kick(2) => ("kick2", false),
            AttackKind::Kick(_) => ("kick3", false),
            AttackKind::JumpKick => ("jump kick", false),
            AttackKind::RagePunch(1) => ("ragepunch1", false),
            AttackKind::RagePunch(2) => ("ragepunch2", false),
            AttackKind::RagePunch(_) => ("ragepunch3", false),
            AttackKind::RageKick(1) => ("ragekick1", false),
            AttackKind::RageKick(2) => ("ragekick2", false),
            AttackKind::RageKick(_) => ("ragekick3", false),
            AttackKind::Taunt => ("taunt1", true),
            AttackKind::Weapon { weapon_id, alt } => {
                if let Some(w) = weapons.get(weapon_id) {
                    if alt {
                        (w.anim_secondary.as_str(), false)
                    } else {
                        (w.anim_primary.as_str(), false)
                    }
                } else {
                    ("punch1", false)
                }
            }
        },
    }
}

fn facial_suffix(p: &Player) -> &'static str {
    if p.is_dead() {
        "_dead"
    } else if p.state == PlayerState::Flinch
        || (!p.on_floor && (p.air_friction - 1.0).abs() < 0.02)
    {
        "_fall"
    } else if p.is_attacking() || p.is_rage() {
        "_attack"
    } else {
        ""
    }
}

fn draw_player_puppet(
    p: &Player,
    prev: Option<&Player>,
    alpha: f32,
    weapons: &WeaponCatalog,
    assets: &GameAssets,
    is_local: bool,
) {
    let (x, y, rot) = if let Some(pp) = prev {
        if (p.x - pp.x).abs() < 120.0 && (p.y - pp.y).abs() < 120.0 {
            (
                pp.x + (p.x - pp.x) * alpha,
                pp.y + (p.y - pp.y) * alpha,
                pp.rotation + (p.rotation - pp.rotation) * alpha,
            )
        } else {
            (p.x, p.y, p.rotation)
        }
    } else {
        (p.x, p.y, p.rotation)
    };

    let t = get_time() as f32;
    let mut tint = WHITE;
    if p.is_frozen() || p.status.cold > 15.0 {
        tint = Color::new(0.65, 0.88, 1.0, 1.0);
    } else if p.status.poison_ticks > 0 {
        tint = Color::new(0.62, 1.0, 0.58, 1.0);
    } else if p.status.burn_ticks > 0 {
        tint = Color::new(1.0, 0.62, 0.45, 1.0);
    } else if p.status.paralyzed_ticks > 0 && ((t * 20.0) as i32 % 2 == 0) {
        tint = YELLOW;
    }
    if p.is_invincible() && ((t * 16.0) as i32 % 2 == 0) {
        tint.a = 0.55;
    }

    // Rage aura
    if p.is_rage() && !p.is_dead() {
        let pulse = 26.0 + (t * 14.0).sin() * 5.0;
        draw_circle(x, y - 22.0, pulse, Color::new(1.0, 0.22, 0.08, 0.32));
        draw_circle_lines(x, y - 22.0, pulse + 2.0, 2.5, Color::new(1.0, 0.65, 0.1, 0.85));
    }

    let (clip_name, loop_clip) = resolve_player_clip(p, weapons);
    let tick_idx = if p.state == PlayerState::WindupCharge {
        (p.state_tick as usize).min(6)
    } else {
        p.state_tick as usize
    };
    let mut pose = assets.animations.sample_clip(clip_name, tick_idx, loop_clip);

    // Real 23-frame Flash walk cycle on legs when moving on ground!
    if p.state == PlayerState::IdleWalk && p.on_floor && p.vx.abs() > 0.55 {
        let n_l = assets.animations.walk_lleg.len().max(1);
        let n_r = assets.animations.walk_rleg.len().max(1);
        let frame_l = (p.walk_cycle * 3.2) as usize % n_l;
        let frame_r = (frame_l + n_r / 2) % n_r;
        pose.lleg = Some(assets.animations.walk_lleg[frame_l]);
        pose.rleg = Some(assets.animations.walk_rleg[frame_r]);
    }

    let root_m = mat_trs(x, y, p.facing * p.scale_x, p.scale_y, rot);
    let expr = facial_suffix(p);

    render_assembled_puppet(
        root_m,
        &pose,
        &p.appearance,
        p.active_hat(),
        p.weapon_id,
        expr,
        p.on_floor,
        tint,
        weapons,
        assets,
    );

    // Sniper Rifle laser sight (drawn dynamically in world space when holding weapon 17!)
    if p.weapon_id == 17 && !p.is_dead() && !p.is_ducking() {
        draw_line(
            x + p.facing * 26.0,
            y - 24.0,
            x + p.facing * 620.0,
            y - 24.0,
            1.2,
            Color::new(1.0, 0.1, 0.1, 0.55),
        );
    }

    // Frozen ice block overlay
    if p.is_frozen() {
        draw_rectangle(
            x - 22.0,
            y - 44.0,
            44.0,
            44.0,
            Color::new(0.45, 0.88, 1.0, 0.45),
        );
        draw_rectangle_lines(x - 22.0, y - 44.0, 44.0, 44.0, 2.0, WHITE);
    }

    // Ducking shield bubble
    if p.is_ducking() && !p.is_dead() {
        let r = 24.0 + (p.shield / 100.0) * 8.0;
        let alpha_s = 0.16 + (p.shield / 100.0) * 0.34;
        draw_circle(x, y - 18.0, r, Color::new(0.3, 0.82, 1.0, alpha_s));
        draw_circle_lines(x, y - 18.0, r, 2.5, Color::new(0.75, 0.96, 1.0, 0.9));
    }

    // Overhead tag
    if !p.is_dead() {
        let tag_y = y - 54.0;
        let tag_col = if is_local { YELLOW } else { team_color(p.team) };
        if p.holding_plunger {
            draw_text("PLUNGER!", x - 28.0, tag_y - 13.0, 16.0, GOLD);
        }
        let label = if is_local {
            format!("P{} (YOU)", p.id)
        } else {
            format!("P{}", p.id)
        };
        let tw = measure_text(&label, None, 15, 1.0).width;
        draw_text(&label, x - tw * 0.5 + 1.0, tag_y + 1.0, 15.0, BLACK);
        draw_text(&label, x - tw * 0.5, tag_y, 15.0, tag_col);
    }
}

/// Renders a crisp, large live preview of any `Appearance` + `weapon_id` for the Menu / Lobby Customizer!
pub fn draw_puppet_preview(
    screen_x: f32,
    screen_y: f32,
    scale: f32,
    appearance: &Appearance,
    weapon_id: u8,
    weapons: &WeaponCatalog,
    assets: &GameAssets,
) {
    let bob = (get_time() as f32 * 3.5).sin() * 1.5;
    let root_m = mat_trs(screen_x, screen_y + bob, scale, scale, 0.0);
    let pose = assets.animations.sample_clip("walk", 0, true);
    let hat = if weapon_id != 0 {
        weapons
            .get(weapon_id)
            .map(|w| if w.hat_override != 0 { w.hat_override } else { appearance.hat })
            .unwrap_or(appearance.hat)
    } else {
        appearance.hat
    };
    render_assembled_puppet(
        root_m,
        &pose,
        appearance,
        hat,
        weapon_id,
        "",
        true,
        WHITE,
        weapons,
        assets,
    );
}

#[allow(clippy::too_many_arguments)]
fn render_assembled_puppet(
    root_m: Mat2x3,
    pose: &PuppetFramePose,
    app: &Appearance,
    active_hat: u8,
    weapon_id: u8,
    expr_suffix: &str,
    draw_shadow: bool,
    tint: Color,
    weapons: &WeaponCatalog,
    assets: &GameAssets,
) {
    let Some(parts) = &assets.parts else {
        draw_circle(root_m.4, root_m.5 - 20.0, 16.0, SKYBLUE);
        return;
    };

    // 1. Ground shadow (`DefineSprite_1997`: `[1.52, 0, 0, 0.49, 2.05, 2.65]`)
    if draw_shadow {
        let m_sh = mat_mul(root_m, (1.52, 0.0, 0.0, 0.49, 2.05, 2.65));
        parts.draw_affine("shadow", m_sh, Color::new(1.0, 1.0, 1.0, 0.45 * tint.a));
    }

    // 2. Back leg (`lleg`)
    if app.has_feet() {
        if let Some(m_lleg) = pose.lleg {
            parts.draw_affine(&format!("feet_{}", app.feet), mat_mul(root_m, m_lleg), tint);
        }
    }

    // 3. Body + Hair + Hat (locked to `bodyclip` transform, zero duplicate hats!)
    if let Some(m_body) = pose.body {
        let mb = mat_mul(root_m, m_body);
        parts.draw_affine(&format!("body_{}", app.body), mb, tint);
        if app.hair != 0 && app.hair != PART_NONE {
            parts.draw_affine(&format!("hair_{}", app.hair), mb, tint);
        }
        if active_hat != 0 && active_hat != PART_NONE {
            parts.draw_affine(&format!("hat_{active_hat}"), mb, tint);
        }
    }

    // 4. Eyes + Mouth (locked to `eyesclip` transform, with dynamic facial expression!)
    if let Some(m_eyes) = pose.eyes {
        let me = mat_mul(root_m, m_eyes);
        if app.eyes != 0 && app.eyes != PART_NONE {
            let ekey = format!("eyes_{}{}", app.eyes, expr_suffix);
            if !parts.draw_affine(&ekey, me, tint) {
                parts.draw_affine(&format!("eyes_{}", app.eyes), me, tint);
            }
        }
        if app.mouth != 0 && app.mouth != PART_NONE {
            let mkey = format!("mouth_{}{}", app.mouth, expr_suffix);
            if !parts.draw_affine(&mkey, me, tint) {
                parts.draw_affine(&format!("mouth_{}", app.mouth), me, tint);
            }
        }
    }

    // 5. Front leg (`rleg`)
    if app.has_feet() {
        if let Some(m_rleg) = pose.rleg {
            parts.draw_affine(&format!("feet_{}", app.feet), mat_mul(root_m, m_rleg), tint);
        }
    }

    // 6. Equipped Weapon + Character's OWN Custom Hands gripping it! (Or unarmed `lh` / `rarm`)
    let hand_id = if weapon_id == 32 {
        HAND_GLOVES
    } else {
        app.hands.clamp(1, 48)
    };
    let hand_key = format!("hand_{hand_id}");

    if weapon_id != 0 && weapon_id != 32 {
        let mw_local = pose.weapon.unwrap_or((1.0, 0.0, 0.0, 1.0, 8.8, -32.5));
        let mw = mat_mul(root_m, mw_local);
        let wdef = weapons.get(weapon_id);

        if let Some(wd) = wdef {
            for g in wd.hand_grips.iter().filter(|g| !g.in_front) {
                parts.draw_affine(&hand_key, mat_mul(mw, g.m), tint);
            }
        }
        if let Some(weps_atlas) = &assets.weapons {
            weps_atlas.draw_affine(&format!("weapon_{weapon_id}"), mw, tint);
        }
        if let Some(wd) = wdef {
            for g in wd.hand_grips.iter().filter(|g| g.in_front) {
                parts.draw_affine(&hand_key, mat_mul(mw, g.m), tint);
            }
        }
    } else {
        if let Some(m_lh) = pose.lh {
            parts.draw_affine(&hand_key, mat_mul(root_m, m_lh), tint);
        }
        if let Some(m_rarm) = pose.rarm {
            parts.draw_affine(&hand_key, mat_mul(root_m, m_rarm), tint);
        }
    }
}
