use std::collections::HashMap;
use std::fs;
use std::path::Path;

use serde::Deserialize;

/// Exact 2x3 affine matrix `(a, b, c, d, tx, ty)` matching Flash `flash.geom.Matrix`:
/// `x' = a * x + c * y + tx`
/// `y' = b * x + d * y + ty`
pub type Mat2x3 = (f32, f32, f32, f32, f32, f32);

pub const IDENTITY_MAT: Mat2x3 = (1.0, 0.0, 0.0, 1.0, 0.0, 0.0);

#[inline]
pub fn mat_mul(m1: Mat2x3, m2: Mat2x3) -> Mat2x3 {
    let (a1, b1, c1, d1, tx1, ty1) = m1;
    let (a2, b2, c2, d2, tx2, ty2) = m2;
    (
        a1 * a2 + c1 * b2,
        b1 * a2 + d1 * b2,
        a1 * c2 + c1 * d2,
        b1 * c2 + d1 * d2,
        a1 * tx2 + c1 * ty2 + tx1,
        b1 * tx2 + d1 * ty2 + ty1,
    )
}

#[inline]
pub fn mat_trs(tx: f32, ty: f32, sx: f32, sy: f32, rot_deg: f32) -> Mat2x3 {
    let rad = rot_deg.to_radians();
    let (s, c) = rad.sin_cos();
    // Translate(tx, ty) * Rotate(rad) * Scale(sx, sy)
    (c * sx, s * sx, -s * sy, c * sy, tx, ty)
}

#[inline]
pub fn mat_transform_point(m: Mat2x3, x: f32, y: f32) -> (f32, f32) {
    (m.0 * x + m.2 * y + m.4, m.1 * x + m.3 * y + m.5)
}

#[derive(Debug, Clone, Copy, Deserialize)]
pub struct PuppetFramePose {
    pub body: Option<Mat2x3>,
    pub eyes: Option<Mat2x3>,
    pub lleg: Option<Mat2x3>,
    pub rleg: Option<Mat2x3>,
    pub rarm: Option<Mat2x3>,
    pub lh: Option<Mat2x3>,
    pub weapon: Option<Mat2x3>,
}

impl Default for PuppetFramePose {
    fn default() -> Self {
        // Exact frame 1 rest matrices of DefineSprite_2326_p
        Self {
            body: Some((1.0, 0.0, 0.0, 1.0, 0.65, -22.05)),
            eyes: Some((1.26, -0.1, 0.1, 1.26, 5.9, -20.75)),
            lleg: Some((0.48, 0.87, -0.87, 0.48, 19.4, -24.85)),
            rleg: Some((0.48, 0.87, -0.87, 0.48, 19.2, -25.6)),
            rarm: Some((0.98, 0.21, -0.21, 0.98, -5.4, -10.05)),
            lh: None,
            weapon: Some((1.0, 0.0, 0.0, 1.0, 8.8, -32.5)),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct AnimationBank {
    pub walk_lleg: Vec<Mat2x3>,
    pub walk_rleg: Vec<Mat2x3>,
    pub clips: HashMap<String, Vec<PuppetFramePose>>,
}

impl AnimationBank {
    pub fn load_from_ron<P: AsRef<Path>>(path: P) -> Result<Self, String> {
        let text = fs::read_to_string(path.as_ref())
            .map_err(|e| format!("Failed reading animations {:?}: {e}", path.as_ref()))?;
        ron::from_str(&text).map_err(|e| format!("Failed parsing animations RON: {e}"))
    }

    pub fn fallback() -> Self {
        Self {
            walk_lleg: vec![(0.48, 0.87, -0.87, 0.48, 19.4, -24.85)],
            walk_rleg: vec![(0.48, 0.87, -0.87, 0.48, 19.2, -25.6)],
            clips: HashMap::new(),
        }
    }

    pub fn sample_clip(&self, name: &str, tick: usize, loop_clip: bool) -> PuppetFramePose {
        if let Some(frames) = self.clips.get(name) {
            if !frames.is_empty() {
                let idx = if loop_clip {
                    tick % frames.len()
                } else {
                    tick.min(frames.len() - 1)
                };
                return frames[idx];
            }
        }
        if let Some(walk) = self.clips.get("walk").and_then(|v| v.first()).copied() {
            return walk;
        }
        PuppetFramePose::default()
    }
}
