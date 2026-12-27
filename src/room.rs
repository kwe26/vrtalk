//! Her study, in real 3D: bookshelves, a window, a lamp, a clock and a bed. Only she changes it.
//!
//! Everything is built from coloured shapes each frame, in metres for a 1.6 m avatar standing at
//! the origin and facing +Z.

use crate::chess::{self, Kind};
use crate::render::{self, Lighting};
use eframe::glow::{self, HasContext};
use glam::{Mat4, Vec3};

/// Where she sits: on the front edge of the bed.
pub const SIT_SPOT: Vec3 = Vec3::new(0.3, 0.0, -0.66);
const WALL: f32 = -1.5;
/// The glow of the floor lamp.
pub const LAMP: Vec3 = Vec3::new(-0.27, 1.36, WALL + 0.34);
/// Where the light of the window comes from.
const WINDOW: Vec3 = Vec3::new(0.2, 1.57, -1.3);

/// What the room looks like right now.
#[derive(Clone)]
pub struct Set {
    pub squares: [Option<chess::Piece>; 64],
    pub selected: Option<usize>,
    /// Where a click would land.
    pub hover: Option<usize>,
    pub targets: Vec<usize>,
    /// Where the last move started and ended.
    pub last: [Option<usize>; 2],
    pub check: Option<usize>,
}

#[derive(Clone)]
pub struct State {
    /// How brightly the lamp is lit, 0..1.
    pub lamp: f32,
    /// Seconds, for clouds and the lamp's faint flicker.
    pub time: f32,
    /// 0 = curtains drawn, 1 = open.
    pub curtains: f32,
    /// Local time of day in hours, for the clock and the sky.
    pub hour: f32,
    /// Where she stands or sits, for her shadow on the floor.
    pub feet: Vec3,
    /// Height of the mattress.
    pub seat: f32,
    /// Where the book is while she reads.
    /// Its place and the way it is turned.
    pub book: Option<(Vec3, f32)>,
    /// Her chair, desk and laptop, while she works on the user's screen.
    pub desk: bool,
    /// The chess table, while a game is on.
    pub chess: Option<Set>,
}

impl State {
    /// How far the sun is up, 0..1, rising and setting gradually.
    fn sun(&self) -> f32 {
        let step = |from: f32, to: f32| {
            let t = ((self.hour - from) / (to - from)).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        step(5.5, 7.5) * (1.0 - step(17.0, 19.5))
    }

    /// Strongest while the sun is half up: the orange of dawn and dusk.
    fn dusk(&self) -> f32 {
        let sun = self.sun();
        4.0 * sun * (1.0 - sun)
    }

    /// Daylight reaching the room.
    fn daylight(&self) -> f32 {
        self.sun() * (0.25 + 0.75 * self.curtains)
    }

    fn lamp_glow(&self) -> f32 {
        // Sunlight outshines it.
        self.lamp * (1.0 - 0.6 * self.daylight()) * (1.0 + 0.015 * (self.time * 7.3).sin() + 0.015 * (self.time * 11.9).sin())
    }

    /// Colour and strength of the light from the window: sun, dusk or moon.
    fn window_light(&self) -> Vec3 {
        let color = Vec3::new(0.35, 0.45, 0.8)
            .lerp(Vec3::new(1.0, 0.96, 0.88), self.sun())
            .lerp(Vec3::new(1.0, 0.6, 0.38), self.dusk() * 0.8);
        color * (0.2 + 0.8 * self.sun().max(self.dusk() * 0.8)) * (0.25 + 0.75 * self.curtains) * render::clouds(self.time)
    }

    /// The even light of the room; it also falls on her, so that she belongs there.
    fn light(&self) -> Vec3 {
        // A lit lamp is warm; an unlit room at night turns dim and blue.
        let night = Vec3::new(0.5, 0.55, 0.74).lerp(Vec3::new(0.86, 0.79, 0.71), self.lamp);
        let day = Vec3::new(0.97, 0.92, 0.88).lerp(Vec3::new(0.92, 0.79, 0.71), self.dusk() * 0.6);
        night.lerp(day, self.daylight())
    }

    /// The same light on her, seen from `eye` looking at `target`; `s` is a metre of the room.
    pub fn lighting(&self, eye: Vec3, target: Vec3, s: f32) -> Lighting {
        Lighting {
            tint: self.light(),
            // From the viewer's side and a little above, so her face is never in its own shadow.
            key: ((eye - target).normalize_or(Vec3::Z) + Vec3::new(-0.3, 0.45, 0.0)).normalize(),
            eye,
            lamp: Vec3::new(1.0, 0.66, 0.34) * 0.75 * self.lamp_glow(),
            lamp_at: LAMP * s,
            window: self.window_light() * 0.6,
            window_at: WINDOW * s,
            scale: s,
        }
    }

    /// Towards the sun, which crosses the window from one side to the other during the day.
    fn sun_direction(&self) -> Vec3 {
        let noon = ((self.hour - 12.5) / 6.5).clamp(-1.0, 1.0);
        Vec3::new(-0.55 * noon, 1.45 - 0.55 * noon * noon, -1.0)
    }
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex {
    position: [f32; 3],
    normal: [f32; 3],
    color: [f32; 3],
    /// 1 for things that give off their own light.
    glow: f32,
}

#[derive(Default)]
struct Builder(Vec<Vertex>);

fn rgb(r: u8, g: u8, b: u8) -> Vec3 {
    Vec3::new(r as f32, g as f32, b as f32) / 255.0
}

fn noise(i: usize, salt: f32) -> f32 {
    ((i as f32 * 12.9898 + salt * 78.233).sin() * 43758.547).rem_euclid(1.0)
}

impl Builder {
    fn triangle(&mut self, p: [Vec3; 3], color: Vec3, glow: f32) {
        let normal = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or(Vec3::Y);
        for q in p {
            self.0.push(Vertex { position: q.into(), normal: normal.into(), color: color.into(), glow });
        }
    }

    /// Corners counter-clockwise as seen from the front.
    fn quad(&mut self, a: Vec3, b: Vec3, c: Vec3, d: Vec3, color: Vec3, glow: f32) {
        self.triangle([a, b, c], color, glow);
        self.triangle([a, c, d], color, glow);
    }

    /// A rectangle facing the camera at depth `z`.
    fn panel(&mut self, x: [f32; 2], y: [f32; 2], z: f32, color: Vec3, glow: f32) {
        let p = |x, y| Vec3::new(x, y, z);
        self.quad(p(x[0], y[0]), p(x[1], y[0]), p(x[1], y[1]), p(x[0], y[1]), color, glow);
    }

    fn cuboid(&mut self, min: [f32; 3], max: [f32; 3], color: Vec3) {
        let p = |i: usize, j: usize, k: usize| Vec3::new([min, max][i][0], [min, max][j][1], [min, max][k][2]);
        self.quad(p(0, 0, 1), p(1, 0, 1), p(1, 1, 1), p(0, 1, 1), color, 0.0);
        self.quad(p(1, 0, 0), p(0, 0, 0), p(0, 1, 0), p(1, 1, 0), color, 0.0);
        self.quad(p(0, 0, 0), p(0, 0, 1), p(0, 1, 1), p(0, 1, 0), color, 0.0);
        self.quad(p(1, 0, 1), p(1, 0, 0), p(1, 1, 0), p(1, 1, 1), color, 0.0);
        self.quad(p(0, 1, 1), p(1, 1, 1), p(1, 1, 0), p(0, 1, 0), color, 0.0);
        self.quad(p(0, 0, 0), p(1, 0, 0), p(1, 0, 1), p(0, 0, 1), color, 0.0);
    }

    /// A band between two circles around the vertical axis: lamp shades, pots, rugs.
    fn cone(&mut self, centre: Vec3, bottom: f32, top: f32, height: f32, color: Vec3, glow: f32) {
        const SIDES: usize = 24;
        for i in 0..SIDES {
            let at = |k: usize, r: f32, y: f32| {
                let a = k as f32 / SIDES as f32 * std::f32::consts::TAU;
                centre + Vec3::new(a.sin() * r, y, a.cos() * r)
            };
            self.quad(at(i, bottom, 0.0), at(i + 1, bottom, 0.0), at(i + 1, top, height), at(i, top, height), color, glow);
        }
    }

    /// A disc facing the camera.
    fn disc(&mut self, centre: Vec3, radius: f32, color: Vec3, glow: f32) {
        const SIDES: usize = 32;
        for i in 0..SIDES {
            let at = |k: usize| {
                let a = k as f32 / SIDES as f32 * std::f32::consts::TAU;
                centre + Vec3::new(a.cos(), a.sin(), 0.0) * radius
            };
            self.triangle([centre, at(i), at(i + 1)], color, glow);
        }
    }

    /// A turned chess piece standing at `at`.
    fn piece(&mut self, piece: chess::Piece, at: Vec3) {
        let color = if piece.white { rgb(244, 236, 218) } else { rgb(66, 54, 74) };
        // Rings from the bottom up: (radius, height).
        let profile: &[(f32, f32)] = match piece.kind {
            Kind::Pawn => &[(0.021, 0.0), (0.021, 0.006), (0.009, 0.014), (0.007, 0.032), (0.012, 0.035), (0.007, 0.039), (0.0125, 0.048), (0.008, 0.056), (0.0, 0.058)],
            Kind::Rook => &[(0.023, 0.0), (0.023, 0.007), (0.015, 0.015), (0.0135, 0.044), (0.019, 0.047), (0.019, 0.064), (0.012, 0.064), (0.0, 0.058)],
            Kind::Knight => &[(0.023, 0.0), (0.023, 0.007), (0.015, 0.015), (0.012, 0.026), (0.0, 0.026)],
            Kind::Bishop => &[(0.023, 0.0), (0.023, 0.007), (0.012, 0.016), (0.008, 0.046), (0.013, 0.049), (0.007, 0.052), (0.0125, 0.064), (0.004, 0.077), (0.0045, 0.081), (0.0, 0.084)],
            Kind::Queen => &[(0.025, 0.0), (0.025, 0.008), (0.015, 0.018), (0.009, 0.062), (0.016, 0.066), (0.008, 0.07), (0.016, 0.087), (0.006, 0.089), (0.006, 0.094), (0.0, 0.098)],
            Kind::King => &[(0.025, 0.0), (0.025, 0.008), (0.016, 0.018), (0.01, 0.07), (0.017, 0.074), (0.009, 0.078), (0.014, 0.093), (0.0, 0.095)],
        };
        for ring in profile.windows(2) {
            let ((r0, y0), (r1, y1)) = (ring[0], ring[1]);
            self.cone(at + Vec3::Y * y0, r0, r1, y1 - y0, color, 0.0);
        }
        let mut block = |min: [f32; 3], max: [f32; 3]| {
            self.cuboid([at.x + min[0], at.y + min[1], at.z + min[2]], [at.x + max[0], at.y + max[1], at.z + max[2]], color);
        };
        match piece.kind {
            Kind::Knight => {
                // A horse's head, looking across the board at the other side.
                let ahead = if piece.white { -1.0 } else { 1.0 };
                let z = |a: f32, b: f32| (f32::min(a * ahead, b * ahead), f32::max(a * ahead, b * ahead));
                for (width, height, (z0, z1)) in [(0.009, [0.024, 0.056], z(-0.012, 0.006)), (0.009, [0.048, 0.07], z(-0.01, 0.022)), (0.0035, [0.07, 0.078], z(-0.006, 0.001))] {
                    block([-width, height[0], z0], [width, height[1], z1]);
                }
            }
            Kind::King => {
                block([-0.0028, 0.093, -0.0028], [0.0028, 0.112, 0.0028]);
                block([-0.009, 0.101, -0.0028], [0.009, 0.1065, 0.0028]);
            }
            _ => {}
        }
    }

    /// A small table with the board, pieces and markings on it.
    fn chess_table(&mut self, set: &Set) {
        let (c, q) = (chess::CENTRE, chess::SQUARE);
        let half = q * 4.0;
        let top = c.y - 0.012;
        let wood = rgb(120, 80, 56);
        self.cuboid([c.x - half - 0.07, top - 0.035, c.z - half - 0.05], [c.x + half + 0.07, top, c.z + half + 0.05], wood);
        for (x, z) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0f32)] {
            let (px, pz) = (c.x + x * (half + 0.03), c.z + z * (half + 0.01));
            self.cuboid([px - 0.018, 0.0, pz - 0.018], [px + 0.018, top - 0.035, pz + 0.018], wood);
        }
        self.cuboid([c.x - half - 0.018, top, c.z - half - 0.018], [c.x + half + 0.018, c.y - 0.001, c.z + half + 0.018], rgb(84, 56, 44));
        let flat = |b: &mut Builder, centre: Vec3, half: f32, lift: f32, color: Vec3| {
            let p = |x: f32, z: f32| centre + Vec3::new(x * half, lift, z * half);
            b.quad(p(-1.0, 1.0), p(1.0, 1.0), p(1.0, -1.0), p(-1.0, -1.0), color, 0.35);
        };
        for square in 0..64 {
            let centre = chess::square_centre(square);
            let mut color = if (square % 8 + square / 8) % 2 == 0 { rgb(150, 108, 82) } else { rgb(232, 214, 182) };
            if set.last.contains(&Some(square)) {
                color = color.lerp(rgb(104, 160, 226), 0.55);
            }
            if set.check == Some(square) {
                color = rgb(222, 82, 82);
            }
            if set.hover == Some(square) {
                color = color.lerp(rgb(255, 236, 140), 0.65);
            }
            if set.selected == Some(square) {
                color = rgb(250, 208, 72);
            }
            flat(self, centre, q / 2.0, 0.0, color);
            if set.targets.contains(&square) {
                if set.squares[square].is_some() {
                    // A frame round a piece that can be taken.
                    flat(self, centre, q * 0.47, 0.0006, rgb(84, 186, 120));
                    flat(self, centre, q * 0.38, 0.0012, color);
                } else {
                    flat(self, centre, q * 0.14, 0.0012, rgb(84, 186, 120));
                }
            }
            if let Some(piece) = set.squares[square] {
                let picked = if set.selected == Some(square) { 0.012 } else { 0.0 };
                self.piece(piece, centre + Vec3::Y * picked);
            }
        }
    }

    /// The chair she sits on, facing the viewer across a desk with an open laptop.
    fn computer_desk(&mut self, seat: f32) {
        let (wood, dark, metal) = (rgb(150, 104, 72), rgb(84, 56, 44), rgb(178, 184, 200));
        // Chair: seat, back and legs.
        self.cuboid([-0.2, seat - 0.06, -0.2], [0.2, seat - 0.015, 0.14], dark);
        self.cuboid([-0.2, seat, -0.23], [0.2, seat + 0.5, -0.18], dark);
        for (x, z) in [(-0.18, -0.21), (0.15, -0.21), (-0.18, 0.1), (0.15, 0.1)] {
            self.cuboid([x, 0.0, z], [x + 0.03, seat - 0.06, z + 0.03], dark);
        }
        // Desk.
        let top = seat + 0.22;
        self.cuboid([-0.56, top - 0.035, 0.2], [0.56, top, 0.66], wood);
        for (x, z) in [(-0.53, 0.23), (0.49, 0.23), (-0.53, 0.59), (0.49, 0.59)] {
            self.cuboid([x, 0.0, z], [x + 0.04, top - 0.035, z + 0.04], wood);
        }
        // Laptop: the keyboard faces her, the back of the screen faces us.
        self.cuboid([-0.17, top, 0.26], [0.17, top + 0.012, 0.46], metal);
        self.cuboid([-0.17, top + 0.012, 0.45], [0.17, top + 0.21, 0.462], metal);
        self.disc(Vec3::new(0.0, top + 0.12, 0.464), 0.022, rgb(150, 210, 255), 1.0);
        // A mug.
        self.cone(Vec3::new(0.34, top, 0.38), 0.032, 0.036, 0.075, rgb(232, 120, 140), 0.0);
    }

    /// A row of books standing on a shelf.
    fn books(&mut self, x: [f32; 2], y: f32, z: [f32; 2], tallest: f32, seed: usize) {
        let colors = [rgb(176, 72, 80), rgb(70, 110, 160), rgb(92, 140, 100), rgb(214, 170, 84), rgb(128, 92, 160), rgb(225, 214, 196), rgb(60, 70, 96)];
        let mut at = x[0];
        let mut i = seed;
        loop {
            let width = 0.022 + 0.026 * noise(i, 1.0);
            if at + width > x[1] {
                break;
            }
            // The odd gap keeps the shelf from looking like a wall.
            if noise(i, 4.0) > 0.08 {
                let height = tallest * (0.66 + 0.32 * noise(i, 2.0));
                let color = colors[(noise(i, 3.0) * colors.len() as f32) as usize % colors.len()];
                self.cuboid([at, y, z[0]], [at + width - 0.003, y + height, z[1] - 0.02 * noise(i, 5.0)], color);
                self.panel([at + 0.003, at + width - 0.006], [y + height * 0.72, y + height * 0.8], z[1] + 0.001 - 0.02 * noise(i, 5.0), rgb(236, 220, 170), 0.0);
            }
            at += width;
            i += 1;
        }
    }
}

fn build(state: &State) -> Vec<Vertex> {
    let mut b = Builder::default();
    let wood = rgb(150, 104, 72);
    let dark_wood = rgb(112, 76, 56);

    // Floor boards and walls.
    for i in 0..24 {
        let x = -2.4 + i as f32 * 0.2;
        let color = rgb(198, 158, 118) * (0.93 + 0.12 * noise(i, 7.0));
        b.quad(Vec3::new(x, 0.0, 4.0), Vec3::new(x + 0.196, 0.0, 4.0), Vec3::new(x + 0.196, 0.0, WALL), Vec3::new(x, 0.0, WALL), color, 0.0);
    }
    b.panel([-2.4, 2.4], [-0.01, 4.0], WALL - 0.01, rgb(226, 219, 238), 0.0);
    for x in [-1.75f32, 1.75] {
        let (near, far) = if x < 0.0 { (3.0, WALL) } else { (WALL, 3.0) };
        b.quad(Vec3::new(x, 0.0, near), Vec3::new(x, 0.0, far), Vec3::new(x, 4.0, far), Vec3::new(x, 4.0, near), rgb(214, 206, 230), 0.0);
    }
    b.cuboid([-1.75, 0.0, WALL], [1.75, 0.09, WALL + 0.02], rgb(248, 246, 250));

    // Round rug.
    b.cone(Vec3::new(0.0, 0.002, 0.0), 0.62, 0.0, 0.0, rgb(160, 148, 210), 0.0);
    b.cone(Vec3::new(0.0, 0.003, 0.0), 0.48, 0.0, 0.0, rgb(232, 226, 246), 0.0);

    // Tall bookshelf on the left.
    let (left, right, front) = (-1.12, -0.34, WALL + 0.28);
    b.cuboid([left, 0.0, WALL], [right, 2.1, WALL + 0.03], dark_wood);
    for x in [left, right - 0.04] {
        b.cuboid([x, 0.0, WALL], [x + 0.04, 2.1, front], wood);
    }
    for i in 0..6 {
        let y = 0.06 + i as f32 * 0.4;
        b.cuboid([left, y, WALL], [right, y + 0.035, front], wood);
        if i < 5 {
            b.books([left + 0.05, right - 0.05], y + 0.035, [WALL + 0.05, front - 0.04], 0.31, 31 * i + 3);
        }
    }

    // Window, with a sky that follows the clock.
    let (wx, wy) = ([-0.16, 0.56], [1.12, 2.02]);
    let night = state.sun() < 0.15;
    let sky = rgb(36, 44, 92).lerp(rgb(168, 214, 250), state.sun()).lerp(rgb(250, 176, 138), state.dusk() * 0.85);
    b.panel(wx, wy, WALL + 0.005, sky, 1.0);
    if night {
        for i in 0..14 {
            let p = Vec3::new(wx[0] + 0.05 + noise(i, 8.0) * 0.62, wy[0] + 0.3 + noise(i, 9.0) * 0.56, WALL + 0.008);
            b.disc(p, 0.006, rgb(255, 250, 220), 1.0);
        }
        b.disc(Vec3::new(0.42, 1.82, WALL + 0.009), 0.07, rgb(250, 244, 210), 1.0);
    } else {
        for (x, y, r) in [(0.02, 1.72, 0.07), (0.1, 1.75, 0.09), (0.18, 1.72, 0.06)] {
            b.disc(Vec3::new(x, y, WALL + 0.008), r, rgb(255, 255, 255), 1.0);
        }
    }
    let frame = rgb(250, 248, 244);
    for x in [wx[0] - 0.035, 0.185, wx[1]] {
        b.cuboid([x, wy[0], WALL], [x + 0.035, wy[1], WALL + 0.035], frame);
    }
    for y in [wy[0] - 0.035, 1.55, wy[1]] {
        b.cuboid([wx[0] - 0.035, y, WALL], [wx[1] + 0.035, y + 0.035, WALL + 0.035], frame);
    }
    b.cuboid([wx[0] - 0.08, wy[0] - 0.08, WALL], [wx[1] + 0.08, wy[0] - 0.035, WALL + 0.11], frame);
    let curtain = rgb(236, 150, 164);
    let width = 0.39 * (1.0 - 0.72 * state.curtains);
    for (from, step) in [(wx[0] - 0.08, 1.0), (wx[1] + 0.08, -1.0)] {
        for k in 0..6 {
            let a = from + step * width * k as f32 / 6.0;
            let c = from + step * width * (k + 1) as f32 / 6.0;
            let fold = curtain * if k % 2 == 0 { 1.0 } else { 0.86 };
            b.panel([a.min(c), a.max(c)], [0.98, 2.1], WALL + 0.06 + 0.012 * (k % 2) as f32, fold, 0.0);
        }
    }
    b.cuboid([wx[0] - 0.13, 2.1, WALL], [wx[1] + 0.13, 2.135, WALL + 0.09], dark_wood);

    // Wall shelf over the bed, with a few books and a plant.
    b.cuboid([0.7, 1.21, WALL], [1.3, 1.25, WALL + 0.2], wood);
    b.books([0.72, 0.99], 1.25, [WALL + 0.03, WALL + 0.17], 0.27, 401);
    b.cone(Vec3::new(1.12, 1.25, WALL + 0.11), 0.045, 0.065, 0.1, rgb(206, 120, 90), 0.0);
    for (dx, dy, r) in [(-0.05, 0.14, 0.055), (0.04, 0.16, 0.06), (0.0, 0.21, 0.05)] {
        b.disc(Vec3::new(1.12 + dx, 1.25 + dy, WALL + 0.12 + r * 0.2), r, rgb(92, 156, 104), 0.0);
    }

    // Clock, showing the real time.
    let face = Vec3::new(0.77, 1.68, WALL + 0.02);
    b.disc(face, 0.12, dark_wood, 0.0);
    b.disc(face + Vec3::Z * 0.004, 0.1, rgb(252, 250, 244), 0.0);
    for (turns, length, thick) in [(state.hour / 12.0, 0.052, 0.012), (state.hour.fract(), 0.085, 0.007)] {
        let angle = turns * std::f32::consts::TAU;
        let along = Vec3::new(angle.sin(), angle.cos(), 0.0);
        let side = Vec3::new(along.y, -along.x, 0.0) * thick * 0.5;
        let base = face + Vec3::Z * 0.01;
        b.quad(base + side, base + along * length + side, base + along * length - side, base - side, rgb(52, 46, 64), 0.0);
    }

    // Floor lamp between the shelf and the window.
    let lamp = Vec3::new(-0.27, 0.0, WALL + 0.34);
    b.cone(lamp + Vec3::Y * 0.005, 0.11, 0.02, 0.03, dark_wood, 0.0);
    b.cuboid([lamp.x - 0.012, 0.0, lamp.z - 0.012], [lamp.x + 0.012, 1.34, lamp.z + 0.012], dark_wood);
    let shade = rgb(168, 140, 130).lerp(rgb(255, 224, 160), state.lamp);
    b.cone(lamp + Vec3::Y * 1.26, 0.15, 0.09, 0.2, shade, state.lamp);

    // The bed: frame, mattress, blanket, pillow and headboard.
    let seat = state.seat;
    let (x0, x1, front) = (-0.02, 1.2, -0.56);
    b.cuboid([x0, 0.08, WALL + 0.02], [x1, seat - 0.13, front - 0.02], wood);
    for x in [x0 + 0.02, x1 - 0.08] {
        b.cuboid([x, 0.0, front - 0.1], [x + 0.06, 0.08, front - 0.04], dark_wood);
    }
    b.cuboid([x0, seat - 0.13, WALL + 0.02], [x1, seat - 0.02, front], rgb(246, 244, 250));
    b.cuboid([x0 - 0.005, seat - 0.02, WALL + 0.02], [x1 - 0.34, seat, front + 0.005], rgb(122, 150, 214));
    b.panel([x0 - 0.005, x1 - 0.34], [seat - 0.1, seat], front + 0.006, rgb(122, 150, 214), 0.0);
    b.panel([x0 - 0.005, x1 - 0.34], [seat - 0.075, seat - 0.055], front + 0.008, rgb(236, 236, 250), 0.0);
    b.cuboid([x1 - 0.3, seat - 0.02, WALL + 0.1], [x1 - 0.06, seat + 0.09, front - 0.12], rgb(255, 214, 222));
    b.cuboid([x1, 0.0, WALL], [x1 + 0.06, seat + 0.38, front + 0.02], dark_wood);

    if let Some(set) = &state.chess {
        b.chess_table(set);
    }

    // An open book in her hands.
    if state.desk {
        b.computer_desk(state.seat);
    }
    if let Some((p, yaw)) = state.book {
        let turn = glam::Quat::from_rotation_y(yaw);
        for side in [-1.0f32, 1.0] {
            let spine = [p + turn * Vec3::new(0.0, -0.075, 0.02), p + turn * Vec3::new(0.0, 0.075, -0.035)];
            let out = turn * Vec3::new(side * 0.12, 0.012, 0.012);
            let edge = [spine[0] + out, spine[1] + out];
            b.quad(spine[0], edge[0], edge[1], spine[1], rgb(128, 92, 160), 0.0);
        }
    }
    b.0
}

const VERTEX_SHADER: &str = r#"
uniform mat4 u_view_proj;
layout(location = 0) in vec3 a_position;
layout(location = 1) in vec3 a_normal;
layout(location = 2) in vec3 a_color;
layout(location = 3) in float a_glow;
out vec3 v_position;
out vec3 v_normal;
out vec3 v_color;
out float v_glow;
void main() {
    v_position = a_position;
    v_normal = a_normal;
    v_color = a_color;
    v_glow = a_glow;
    gl_Position = u_view_proj * vec4(a_position, 1.0);
}
"#;

const FRAGMENT_SHADER: &str = r#"
precision highp float;
uniform vec3 u_light;
uniform float u_lamp;
uniform vec3 u_lamp_at;
uniform vec3 u_sky;
uniform vec3 u_feet;
uniform vec3 u_sun;
uniform vec3 u_sun_from;
uniform float u_gap;
uniform float u_table;
in vec3 v_position;
in vec3 v_normal;
in vec3 v_color;
in float v_glow;
out vec4 o_color;
void main() {
    vec3 n = normalize(v_normal);
    if (!gl_FrontFacing) n = -n;
    // Soft light from above everywhere, weaker than the lamp and window so that they show.
    vec3 c = v_color * u_light * (0.64 + 0.14 * n.y + 0.08 * n.z);

    // The window, coloured by the time of day.
    vec3 to_window = vec3(0.2, 1.57, -1.3) - v_position;
    float far = dot(to_window, to_window);
    c += v_color * u_sky * max(dot(n, normalize(to_window)), 0.0) * 0.42 / (1.0 + 0.7 * far);

    // The lamp: a warm pool that fades with distance.
    vec3 to_lamp = u_lamp_at - v_position;
    float near = max(dot(n, normalize(to_lamp)), 0.0);
    c += v_color * vec3(1.0, 0.7, 0.36) * u_lamp * (0.2 + 0.8 * near) * 0.62 / (1.0 + 1.9 * dot(to_lamp, to_lamp));

    // Sunlight falling through the panes onto the floor and the bed.
    float away = v_position.z + 1.5;
    vec3 pane = v_position + u_sun_from * away;
    vec2 across = abs(pane.xy - vec2(0.2, 1.57)) - vec2(min(0.36, u_gap), 0.45);
    float inside = smoothstep(0.03, -0.03, max(across.x, across.y));
    float bars = smoothstep(0.012, 0.035, min(abs(pane.x - 0.2), abs(pane.y - 1.565)));
    c += v_color * u_sun * inside * bars * max(n.y, 0.0) * step(0.1, away);

    bool floor_here = n.y > 0.9 && v_position.y < 0.02;
    if (floor_here) {
        // Shade where the floor meets the wall, under her, and under the table.
        c *= 0.76 + 0.24 * smoothstep(0.0, 0.45, v_position.z + 1.5);
        c *= 1.0 - 0.34 * smoothstep(0.34, 0.04, distance(v_position.xz, u_feet.xz));
        vec2 under = abs(v_position.xz - vec2(0.0, 0.42)) - vec2(0.3, 0.28);
        c *= 1.0 - 0.3 * u_table * smoothstep(0.16, -0.08, max(under.x, under.y));
    } else if (abs(n.y) < 0.5) {
        c *= 0.82 + 0.18 * smoothstep(0.0, 0.5, v_position.y);
    }
    // The brightest parts level off instead of turning flat white.
    vec3 over = max(c - 0.8, 0.0);
    c = min(c, 0.8) + 0.2 * (1.0 - exp(-over / 0.2));
    o_color = vec4(mix(c, v_color, v_glow), 1.0);
}
"#;

pub struct Room {
    program: glow::Program,
    vao: glow::VertexArray,
    vbo: glow::Buffer,
}

impl Room {
    pub fn new(gl: &glow::Context) -> Result<Self, String> {
        unsafe {
            let program = crate::render::compile(gl, VERTEX_SHADER, FRAGMENT_SHADER)?;
            let vao = gl.create_vertex_array()?;
            let vbo = gl.create_buffer()?;
            gl.bind_vertex_array(Some(vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
            let stride = std::mem::size_of::<Vertex>() as i32;
            for (location, size, offset) in [(0, 3, 0), (1, 3, 12), (2, 3, 24), (3, 1, 36)] {
                gl.enable_vertex_attrib_array(location);
                gl.vertex_attrib_pointer_f32(location, size, glow::FLOAT, false, stride, offset);
            }
            gl.bind_vertex_array(None);
            Ok(Room { program, vao, vbo })
        }
    }

    pub fn draw(&self, gl: &glow::Context, view_proj: Mat4, state: &State) {
        let vertices = build(state);
        unsafe {
            gl.enable(glow::DEPTH_TEST);
            gl.depth_func(glow::LEQUAL);
            gl.depth_mask(true);
            gl.disable(glow::CULL_FACE);
            gl.disable(glow::BLEND);
            gl.use_program(Some(self.program));
            let loc = |name| gl.get_uniform_location(self.program, name);
            gl.uniform_matrix_4_f32_slice(loc("u_view_proj").as_ref(), false, &view_proj.to_cols_array());
            gl.uniform_3_f32_slice(loc("u_light").as_ref(), &state.light().to_array());
            gl.uniform_1_f32(loc("u_lamp").as_ref(), state.lamp_glow());
            gl.uniform_3_f32_slice(loc("u_lamp_at").as_ref(), &LAMP.to_array());
            gl.uniform_3_f32_slice(loc("u_sky").as_ref(), &state.window_light().to_array());
            let sunshine = Vec3::new(1.0, 0.93, 0.76).lerp(Vec3::new(1.0, 0.6, 0.36), state.dusk());
            let sunshine = sunshine * 0.34 * state.sun() * render::clouds(state.time);
            gl.uniform_3_f32_slice(loc("u_sun").as_ref(), &sunshine.to_array());
            gl.uniform_3_f32_slice(loc("u_sun_from").as_ref(), &state.sun_direction().to_array());
            // Half the width left open between the curtains.
            gl.uniform_1_f32(loc("u_gap").as_ref(), 0.05 + 0.31 * state.curtains);
            gl.uniform_3_f32_slice(loc("u_feet").as_ref(), &state.feet.to_array());
            gl.uniform_1_f32(loc("u_table").as_ref(), if state.chess.is_some() { 1.0 } else { 0.0 });
            gl.bind_vertex_array(Some(self.vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.vbo));
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytemuck::cast_slice(&vertices), glow::STREAM_DRAW);
            gl.draw_arrays(glow::TRIANGLES, 0, vertices.len() as i32);
            gl.bind_vertex_array(None);
            gl.enable(glow::BLEND);
            gl.disable(glow::DEPTH_TEST);
        }
    }
}
