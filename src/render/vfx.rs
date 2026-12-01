use macroquad::prelude::*;

use crate::core::events::SimEvent;

struct Particle {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    radius: f32,
    color: Color,
    life: f32,
    max_life: f32,
    gravity: f32,
}

struct BeamFlash {
    x1: f32,
    y1: f32,
    x2: f32,
    y2: f32,
    color: Color,
    life: f32,
}

struct RingEffect {
    x: f32,
    y: f32,
    max_radius: f32,
    color: Color,
    life: f32,
    max_life: f32,
}

struct FloatingText {
    x: f32,
    y: f32,
    text: String,
    color: Color,
    life: f32,
}

#[derive(Default)]
pub struct VfxSystem {
    particles: Vec<Particle>,
    beams: Vec<BeamFlash>,
    rings: Vec<RingEffect>,
    texts: Vec<FloatingText>,
}

impl VfxSystem {
    pub fn ingest_events(&mut self, events: &[SimEvent]) {
        for ev in events {
            match ev {
                SimEvent::Hit {
                    x,
                    y,
                    dir,
                    damage,
                    rage,
                    blood,
                    ..
                } => {
                    let count = if *rage { 16 } else { 8 };
                    let col = if *blood {
                        Color::from_rgba(215, 24, 30, 255)
                    } else if *rage {
                        Color::from_rgba(255, 180, 30, 255)
                    } else {
                        Color::from_rgba(255, 240, 180, 255)
                    };
                    for i in 0..count {
                        let a = (i as f32 / count as f32) * std::f32::consts::TAU;
                        let spd = 60.0 + (i as f32 * 23.0 % 140.0);
                        self.particles.push(Particle {
                            x: *x,
                            y: *y,
                            vx: a.cos() * spd + dir * 70.0,
                            vy: a.sin() * spd - 40.0,
                            radius: if *rage { 4.5 } else { 3.0 },
                            color: col,
                            life: 0.35,
                            max_life: 0.35,
                            gravity: 340.0,
                        });
                    }
                    if *rage {
                        self.rings.push(RingEffect {
                            x: *x,
                            y: *y,
                            max_radius: 64.0,
                            color: ORANGE,
                            life: 0.28,
                            max_life: 0.28,
                        });
                    }
                    if *damage >= 18.0 {
                        self.texts.push(FloatingText {
                            x: *x - 10.0,
                            y: *y - 18.0,
                            text: format!("-{:.0}", damage),
                            color: if *rage { YELLOW } else { RED },
                            life: 0.65,
                        });
                    }
                }
                SimEvent::ShieldBlock { x, y, .. } => {
                    self.rings.push(RingEffect {
                        x: *x,
                        y: *y,
                        max_radius: 36.0,
                        color: SKYBLUE,
                        life: 0.20,
                        max_life: 0.20,
                    });
                }
                SimEvent::Explosion { x, y, radius } => {
                    self.rings.push(RingEffect {
                        x: *x,
                        y: *y,
                        max_radius: *radius * 1.15,
                        color: Color::from_rgba(255, 120, 20, 255),
                        life: 0.42,
                        max_life: 0.42,
                    });
                    for i in 0..24 {
                        let a = (i as f32 / 24.0) * std::f32::consts::TAU;
                        let spd = 90.0 + (i as f32 * 37.0 % 180.0);
                        self.particles.push(Particle {
                            x: *x,
                            y: *y,
                            vx: a.cos() * spd,
                            vy: a.sin() * spd - 50.0,
                            radius: 5.5,
                            color: if i % 2 == 0 { ORANGE } else { YELLOW },
                            life: 0.48,
                            max_life: 0.48,
                            gravity: 220.0,
                        });
                    }
                }
                SimEvent::HitscanBeam {
                    x1,
                    y1,
                    x2,
                    y2,
                    weapon_id,
                } => {
                    let col = match weapon_id {
                        2 => SKYBLUE,
                        7 => ORANGE,
                        12 => YELLOW,
                        15 => GREEN,
                        _ => Color::new(1.0, 0.96, 0.65, 0.9),
                    };
                    self.beams.push(BeamFlash {
                        x1: *x1,
                        y1: *y1,
                        x2: *x2,
                        y2: *y2,
                        color: col,
                        life: 0.10,
                    });
                }
                SimEvent::Jump { x, y, is_boost } => {
                    let col = if *is_boost { WHITE } else { LIGHTGRAY };
                    for i in 0..6 {
                        self.particles.push(Particle {
                            x: *x + (i as f32 - 2.5) * 6.0,
                            y: *y,
                            vx: (i as f32 - 2.5) * 28.0,
                            vy: -20.0,
                            radius: if *is_boost { 4.5 } else { 3.0 },
                            color: col,
                            life: 0.25,
                            max_life: 0.25,
                            gravity: 40.0,
                        });
                    }
                }
                SimEvent::LandShock { x, y, .. } => {
                    self.rings.push(RingEffect {
                        x: *x,
                        y: *y,
                        max_radius: 42.0,
                        color: WHITE,
                        life: 0.22,
                        max_life: 0.22,
                    });
                }
                SimEvent::RageActivated { x, y, .. } => {
                    self.rings.push(RingEffect {
                        x: *x,
                        y: *y,
                        max_radius: 80.0,
                        color: RED,
                        life: 0.45,
                        max_life: 0.45,
                    });
                    self.texts.push(FloatingText {
                        x: *x - 26.0,
                        y: *y - 34.0,
                        text: "RAGE!".into(),
                        color: GOLD,
                        life: 0.9,
                    });
                }
                SimEvent::PlayerDied {
                    x,
                    y,
                    multikill,
                    exploded,
                    ..
                } => {
                    if *exploded {
                        self.rings.push(RingEffect {
                            x: *x,
                            y: *y,
                            max_radius: 75.0,
                            color: RED,
                            life: 0.4,
                            max_life: 0.4,
                        });
                    }
                    if *multikill >= 2 {
                        self.texts.push(FloatingText {
                            x: *x - 36.0,
                            y: *y - 40.0,
                            text: format!("{}x MULTIKILL!", multikill),
                            color: YELLOW,
                            life: 1.2,
                        });
                    }
                }
                SimEvent::CratePickup { x, y, .. } => {
                    for i in 0..8 {
                        let a = (i as f32 / 8.0) * std::f32::consts::TAU;
                        self.particles.push(Particle {
                            x: *x,
                            y: *y,
                            vx: a.cos() * 90.0,
                            vy: a.sin() * 90.0 - 40.0,
                            radius: 4.0,
                            color: Color::from_rgba(180, 125, 65, 255),
                            life: 0.35,
                            max_life: 0.35,
                            gravity: 360.0,
                        });
                    }
                }
                _ => {}
            }
        }
    }

    pub fn update(&mut self, dt: f32) {
        for p in &mut self.particles {
            p.x += p.vx * dt;
            p.y += p.vy * dt;
            p.vy += p.gravity * dt;
            p.life -= dt;
        }
        self.particles.retain(|p| p.life > 0.0);

        for b in &mut self.beams {
            b.life -= dt;
        }
        self.beams.retain(|b| b.life > 0.0);

        for r in &mut self.rings {
            r.life -= dt;
        }
        self.rings.retain(|r| r.life > 0.0);

        for t in &mut self.texts {
            t.y -= 35.0 * dt;
            t.life -= dt;
        }
        self.texts.retain(|t| t.life > 0.0);
    }

    pub fn draw(&self) {
        for b in &self.beams {
            let mut c = b.color;
            c.a = (b.life / 0.10).clamp(0.0, 1.0);
            draw_line(b.x1, b.y1, b.x2, b.y2, 3.5, c);
        }
        for r in &self.rings {
            let t = 1.0 - (r.life / r.max_life).clamp(0.0, 1.0);
            let rad = r.max_radius * t;
            let mut c = r.color;
            c.a = (1.0 - t) * 0.85;
            draw_circle_lines(r.x, r.y, rad, 3.5, c);
        }
        for p in &self.particles {
            let mut c = p.color;
            c.a = (p.life / p.max_life).clamp(0.0, 1.0);
            draw_circle(p.x, p.y, p.radius, c);
        }
        for ft in &self.texts {
            let mut c = ft.color;
            c.a = ft.life.clamp(0.0, 1.0);
            draw_text(&ft.text, ft.x + 1.0, ft.y + 1.0, 20.0, Color::new(0.0, 0.0, 0.0, c.a));
            draw_text(&ft.text, ft.x, ft.y, 20.0, c);
        }
    }
}
