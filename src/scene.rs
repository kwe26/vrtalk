//! Animated scenery painted behind her. Everything is drawn from shapes, and kept light.

use eframe::egui::{Color32, Mesh, Painter, Pos2, Rect, Shape, Stroke, pos2, vec2};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Scene {
    /// The 3D room; drawn by `room`, with only a backdrop here.
    Study,
    Sakura,
    Meadow,
    Beach,
    Plain,
}

impl Scene {
    pub const ALL: [Scene; 5] = [Scene::Study, Scene::Sakura, Scene::Meadow, Scene::Beach, Scene::Plain];

    /// The tag the chat model uses to switch to this scene.
    pub fn tag(self) -> &'static str {
        match self {
            Scene::Study => "study",
            Scene::Sakura => "sakura",
            Scene::Meadow => "meadow",
            Scene::Beach => "beach",
            Scene::Plain => "white",
        }
    }

    pub fn from_tag(tag: &str) -> Option<Scene> {
        Scene::ALL.into_iter().find(|s| s.tag() == tag)
    }
}

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

/// A repeatable pseudo-random number in 0..1.
fn noise(i: usize, salt: f32) -> f32 {
    ((i as f32 * 12.9898 + salt * 78.233).sin() * 43758.547).rem_euclid(1.0)
}

/// Vertical gradient between two heights.
fn gradient(p: &Painter, rect: Rect, top: f32, bottom: f32, from: Color32, to: Color32) {
    let mut mesh = Mesh::default();
    for (y, c) in [(top, from), (bottom, to)] {
        mesh.colored_vertex(pos2(rect.left(), y), c);
        mesh.colored_vertex(pos2(rect.right(), y), c);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(2, 1, 3);
    p.add(Shape::mesh(mesh));
}

/// Fills everything below a wavy line.
fn land(p: &Painter, rect: Rect, color: Color32, height: impl Fn(f32) -> f32) {
    const STEPS: u32 = 48;
    let mut mesh = Mesh::default();
    for i in 0..=STEPS {
        let t = i as f32 / STEPS as f32;
        let x = rect.left() + rect.width() * t;
        mesh.colored_vertex(pos2(x, height(t).min(rect.bottom())), color);
        mesh.colored_vertex(pos2(x, rect.bottom()), color);
        if i > 0 {
            let a = (i - 1) * 2;
            mesh.add_triangle(a, a + 1, a + 2);
            mesh.add_triangle(a + 2, a + 1, a + 3);
        }
    }
    p.add(Shape::mesh(mesh));
}

fn clouds(p: &Painter, rect: Rect, time: f32, color: Color32) {
    for i in 0..4 {
        let span = rect.width() + 160.0;
        let x = rect.left() - 80.0 + (noise(i, 1.0) * span + time * (5.0 + 3.0 * noise(i, 2.0))).rem_euclid(span);
        let y = rect.top() + rect.height() * (0.07 + 0.09 * i as f32);
        let s = 14.0 + 10.0 * noise(i, 3.0);
        for (dx, dy, r) in [(-1.2, 0.25, 0.75), (0.0, -0.15, 1.15), (1.25, 0.2, 0.85), (0.1, 0.35, 0.9)] {
            p.circle_filled(pos2(x + dx * s, y + dy * s), r * s, color);
        }
    }
}

/// Small ovals that drift down and tumble.
fn petals(p: &Painter, rect: Rect, time: f32, blown: f32, count: usize, color: Color32) {
    for i in 0..count {
        let speed = 18.0 + 22.0 * noise(i, 4.0);
        let fall = (noise(i, 5.0) * rect.height() + time * speed).rem_euclid(rect.height() + 20.0) - 10.0;
        let drift = (time * (0.6 + noise(i, 6.0)) + i as f32).sin() * 22.0;
        let x = rect.left() + (noise(i, 7.0) * rect.width() + drift + time * 8.0 + blown * (0.7 + 0.6 * noise(i, 9.0))).rem_euclid(rect.width());
        let centre = pos2(x, rect.top() + fall);
        let angle = time * (1.0 + noise(i, 8.0) * 2.0) + i as f32;
        let (sin, cos) = angle.sin_cos();
        let size = 3.0 + 2.5 * noise(i, 9.0);
        let points = (0..8)
            .map(|k| {
                let (s, c) = (k as f32 / 8.0 * std::f32::consts::TAU).sin_cos();
                let (dx, dy) = (c * size, s * size * 0.55);
                centre + vec2(dx * cos - dy * sin, dx * sin + dy * cos)
            })
            .collect();
        p.add(Shape::convex_polygon(points, color, Stroke::NONE));
    }
}

/// `feet` is the screen height of the floor she stands on.
/// `blown` is how far gusts have carried the petals.
pub fn paint(p: &Painter, rect: Rect, feet: f32, time: f32, blown: f32, scene: Scene) {
    let h = rect.height();
    let horizon = (feet - h * 0.2).clamp(rect.top() + h * 0.3, rect.bottom());
    let wave = |t: f32, waves: f32, shift: f32| (t * waves * std::f32::consts::TAU + shift).sin();
    match scene {
        Scene::Plain => {
            p.rect_filled(rect, 0.0, Color32::WHITE);
            return;
        }
        Scene::Study => {
            p.rect_filled(rect, 0.0, rgb(214, 206, 230));
        }
        Scene::Sakura => {
            gradient(p, rect, rect.top(), horizon, rgb(255, 222, 234), rgb(255, 246, 240));
            clouds(p, rect, time, rgb(255, 252, 253));
            land(p, rect, rgb(226, 210, 236), |t| horizon - 28.0 - 14.0 * wave(t, 1.3, 0.6));
            land(p, rect, rgb(214, 234, 196), |t| horizon - 4.0 - 8.0 * wave(t, 0.8, 2.0));
            land(p, rect, rgb(232, 242, 214), |t| horizon + h * 0.09 - 6.0 * wave(t, 1.1, 0.0));
            // Blossoming branches in the upper corners, swaying gently.
            for i in 0..46 {
                let left = i % 3 != 0;
                let spread = noise(i, 10.0);
                let x = if left {
                    rect.left() + spread * spread * rect.width() * 0.5
                } else {
                    rect.right() - spread * spread * rect.width() * 0.28
                };
                let y = rect.top() + noise(i, 11.0) * h * 0.13 * (1.0 - spread * 0.7);
                let sway = (time * 0.8 + noise(i, 12.0) * 6.0).sin() * 2.0;
                let pink = [rgb(255, 184, 206), rgb(255, 202, 219), rgb(248, 166, 195)][i % 3];
                p.circle_filled(pos2(x + sway, y), 11.0 + 12.0 * noise(i, 13.0), pink);
            }
            petals(p, rect, time, blown, 26, rgb(255, 160, 192));
        }
        Scene::Meadow => {
            gradient(p, rect, rect.top(), horizon, rgb(184, 225, 255), rgb(238, 249, 255));
            let sun = pos2(rect.left() + rect.width() * 0.16, rect.top() + h * 0.09);
            let glow = 34.0 + (time * 1.5).sin() * 3.0;
            p.circle_filled(sun, glow, Color32::from_rgba_unmultiplied(255, 232, 140, 90));
            p.circle_filled(sun, 22.0, rgb(255, 224, 110));
            clouds(p, rect, time, Color32::WHITE);
            land(p, rect, rgb(176, 220, 166), |t| horizon - 30.0 - 18.0 * wave(t, 0.9, 1.0));
            land(p, rect, rgb(160, 212, 138), |t| horizon - 2.0 - 10.0 * wave(t, 1.4, 3.6));
            land(p, rect, rgb(184, 226, 150), |t| horizon + h * 0.1 - 5.0 * wave(t, 1.0, 0.4));
            for i in 0..34 {
                let x = rect.left() + noise(i, 14.0) * rect.width();
                let y = horizon + 16.0 + noise(i, 15.0) * (rect.bottom() - horizon - 16.0);
                let sway = (time * 1.6 + i as f32).sin() * 2.5;
                let head = pos2(x + sway, y - 9.0);
                p.line_segment([pos2(x, y), head], Stroke::new(1.5, rgb(120, 176, 96)));
                let petal = [Color32::WHITE, rgb(255, 176, 196), rgb(255, 222, 92)][i % 3];
                p.circle_filled(head, 3.6, petal);
                p.circle_filled(head, 1.4, rgb(240, 160, 50));
            }
            // Two butterflies.
            for i in 0..2 {
                let t = time * 0.35 + i as f32 * 2.7;
                let at = pos2(
                    rect.center().x + (t * 1.3).sin() * rect.width() * 0.4,
                    horizon - 60.0 + (t * 2.1).cos() * 55.0,
                );
                let flap = 2.0 + (time * 14.0 + i as f32).sin().abs() * 5.0;
                let wing = [rgb(255, 150, 90), rgb(150, 130, 240)][i];
                for side in [-1.0, 1.0] {
                    p.add(Shape::convex_polygon(
                        vec![at, at + vec2(side * flap, -6.0), at + vec2(side * flap, 4.0)],
                        wing,
                        Stroke::NONE,
                    ));
                }
            }
        }
        Scene::Beach => {
            gradient(p, rect, rect.top(), horizon, rgb(170, 220, 255), rgb(255, 244, 222));
            let sun = pos2(rect.right() - rect.width() * 0.2, horizon - h * 0.17);
            p.circle_filled(sun, 30.0, rgb(255, 214, 130));
            clouds(p, rect, time, Color32::WHITE);
            gradient(p, rect, horizon - 24.0, rect.bottom(), rgb(96, 190, 222), rgb(160, 226, 232));
            // Rolling wave crests.
            for row in 0..4 {
                let y = horizon - 14.0 + row as f32 * 13.0;
                let points: Vec<Pos2> = (0..=40)
                    .map(|i| {
                        let t = i as f32 / 40.0;
                        let phase = time * (1.2 + row as f32 * 0.25) + row as f32;
                        pos2(rect.left() + t * rect.width(), y + wave(t, 3.0, phase) * 2.5)
                    })
                    .collect();
                p.add(Shape::line(points, Stroke::new(1.6, rgb(222, 248, 250))));
            }
            let shore = horizon + 40.0;
            let tide = (time * 0.9).sin() * 7.0;
            land(p, rect, Color32::WHITE, |t| shore + tide - 6.0 + wave(t, 1.6, time) * 4.0);
            land(p, rect, rgb(250, 230, 190), |t| shore + tide + wave(t, 1.6, time) * 4.0);
        }
    }
    // Her shadow keeps her on the ground.
    if feet < rect.bottom() {
        let centre = pos2(rect.center().x, feet);
        let points = (0..28)
            .map(|k| {
                let (s, c) = (k as f32 / 28.0 * std::f32::consts::TAU).sin_cos();
                centre + vec2(c * h * 0.11, s * h * 0.014)
            })
            .collect();
        p.add(Shape::convex_polygon(points, Color32::from_black_alpha(30), Stroke::NONE));
    }
}
