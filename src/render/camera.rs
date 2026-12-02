use macroquad::prelude::*;

use crate::core::constants::{STAGE_H, STAGE_W};
use crate::core::player::Player;

/// Faithful port of `frame_903/PlaceObject2_5290_882` dynamic camera + screen shake.
pub struct ArenaCamera {
    pub target_x: f32,
    pub target_y: f32,
    pub shake_x: f32,
    pub shake_y: f32,
    pub shake_mag: f32,
    pub zoom_scale: f32,
}

impl Default for ArenaCamera {
    fn default() -> Self {
        Self {
            target_x: 0.0,
            target_y: -10.0,
            shake_x: 0.0,
            shake_y: 0.0,
            shake_mag: 0.0,
            zoom_scale: 1.06,
        }
    }
}

impl ArenaCamera {
    pub fn add_shake(&mut self, intensity: f32) {
        self.shake_mag = (self.shake_mag + intensity).min(24.0);
    }

    pub fn update(&mut self, players: &[Player], dt: f32) {
        let mut xmin = f32::INFINITY;
        let mut xmax = f32::NEG_INFINITY;
        let mut ymin = f32::INFINITY;
        let mut ymax = f32::NEG_INFINITY;

        for p in players {
            if p.ingame && !p.is_dead() && p.x > -900.0 && p.x < 900.0 && p.y > -900.0 {
                xmin = xmin.min(p.x);
                xmax = xmax.max(p.x);
                ymin = ymin.min(p.y);
                ymax = ymax.max(p.y);
            }
        }

        if !xmin.is_finite() {
            xmin = -300.0;
            xmax = 300.0;
            ymin = -200.0;
            ymax = 150.0;
        }

        let desired_x = ((xmin + xmax) * 0.18).clamp(-140.0, 140.0);
        let desired_y = ((ymin + ymax) * 0.25).clamp(-120.0, 60.0);

        let smooth = (1.0 - (-8.0 * dt).exp()).clamp(0.05, 0.5);
        self.target_x += (desired_x - self.target_x) * smooth;
        self.target_y += (desired_y - self.target_y) * smooth;

        // Slight dynamic zoom-out when fighters spread wide
        let span_x = (xmax - xmin) + 260.0;
        let span_y = (ymax - ymin) + 220.0;
        let desired_zoom = (STAGE_W / span_x.max(STAGE_W))
            .min(STAGE_H / span_y.max(STAGE_H))
            .clamp(0.78, 1.12);
        self.zoom_scale += (desired_zoom - self.zoom_scale) * (smooth * 0.6);

        // Screen shake decay
        if self.shake_mag > 0.2 {
            let phase = get_time() as f32 * 95.0;
            self.shake_x = phase.sin() * self.shake_mag;
            self.shake_y = (phase * 1.37).cos() * self.shake_mag;
            self.shake_mag *= (0.04_f32).powf(dt);
        } else {
            self.shake_x = 0.0;
            self.shake_y = 0.0;
            self.shake_mag = 0.0;
        }
    }

    pub fn view_size(&self) -> Vec2 {
        let sw = screen_width().max(1.0);
        let sh = screen_height().max(1.0);
        let aspect_win = sw / sh;
        let aspect_stage = STAGE_W / STAGE_H;

        let (view_w, view_h) = if aspect_win >= aspect_stage {
            (STAGE_H * aspect_win / self.zoom_scale, STAGE_H / self.zoom_scale)
        } else {
            (STAGE_W / self.zoom_scale, (STAGE_W / aspect_win) / self.zoom_scale)
        };
        vec2(view_w, view_h)
    }

    /// Builds a `macroquad::Camera2D` preserving the 800×600 logical coordinate system on any window size.
    pub fn to_camera2d(&self) -> Camera2D {
        let v = self.view_size();
        Camera2D {
            target: vec2(self.target_x + self.shake_x, self.target_y + self.shake_y),
            zoom: vec2(2.0 / v.x, 2.0 / v.y),
            ..Default::default()
        }
    }
}
