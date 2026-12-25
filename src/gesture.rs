//! The moods she can act out: face, head, hands and fingers.
//!
//! Hand positions are written for the model facing +Z, relative to the shoulder and measured in
//! arm lengths, so they fit any model. `x` points away from the body on either side.

use glam::Vec3;

#[derive(Clone, Copy)]
pub struct Arm {
    /// Where the wrist goes.
    pub hand: Vec3,
    /// Which way the elbow bends.
    pub elbow: Vec3,
    /// Direction the fingers point.
    pub fingers: Vec3,
    /// Direction the palm faces.
    pub palm: Vec3,
    /// 0 = open hand, 1 = fist.
    pub curl: f32,
    /// Curl of the index finger, for pointing.
    pub index: f32,
}

impl Arm {
    pub fn mix(self, to: Arm, t: f32) -> Arm {
        Arm {
            hand: self.hand.lerp(to.hand, t),
            elbow: self.elbow.lerp(to.elbow, t),
            fingers: self.fingers.lerp(to.fingers, t),
            palm: self.palm.lerp(to.palm, t),
            curl: self.curl + (to.curl - self.curl) * t,
            index: self.index + (to.index - self.index) * t,
        }
    }
}

#[derive(Clone, Copy)]
pub struct Pose {
    pub left: Arm,
    pub right: Arm,
    /// Pitch (positive looks down), yaw, roll (radians).
    pub head: Vec3,
    /// Forward lean of the upper body.
    pub lean: f32,
    pub blush: f32,
}

/// (expression name, weight)
pub type Face = &'static [(&'static str, f32)];

pub const GESTURES: [&str; 11] = [
    "neutral", "happy", "shy", "pleading", "wave", "thinking", "excited", "surprised", "sad", "angry", "relaxed",
];

/// How long she holds a gesture before returning to rest.
pub const HOLD_SECONDS: f32 = 6.0;

const fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

const fn arm(hand: Vec3, elbow: Vec3, fingers: Vec3, palm: Vec3, curl: f32) -> Arm {
    Arm { hand, elbow, fingers, palm, curl, index: curl }
}

const REST: Arm = arm(v(0.27, -0.95, 0.04), v(0.5, 0.0, -1.0), v(0.12, -1.0, 0.05), v(-1.0, 0.0, 0.0), 0.18);

/// Hands folded on the thighs.
pub const LAP: Arm = arm(v(-0.2, -0.82, 0.42), v(0.8, 0.0, -0.6), v(-0.35, -0.6, 0.7), v(0.0, -0.8, -0.6), 0.2);

pub fn face(name: &str) -> Face {
    match name {
        "happy" => &[("happy", 0.9)],
        "shy" => &[("relaxed", 0.6), ("blink", 0.3)],
        "pleading" => &[("sad", 0.55), ("surprised", 0.25)],
        "wave" => &[("happy", 0.8)],
        "thinking" => &[("relaxed", 0.3), ("ou", 0.25)],
        "excited" => &[("happy", 1.0), ("aa", 0.25)],
        "surprised" => &[("surprised", 0.9), ("oh", 0.3)],
        "sad" => &[("sad", 0.85)],
        "angry" => &[("angry", 0.85)],
        "relaxed" => &[("relaxed", 0.8)],
        _ => &[],
    }
}

/// The body pose for a mood. `time` animates the moving ones.
pub fn pose(name: &str, time: f32) -> Pose {
    let mut p = Pose { left: REST, right: REST, head: Vec3::ZERO, lean: 0.0, blush: 0.0 };
    let both = |p: &mut Pose, a: Arm| {
        p.left = a;
        p.right = a;
    };
    match name {
        "happy" => {
            both(&mut p, arm(v(0.42, -0.82, 0.12), v(0.6, 0.0, -1.0), v(0.7, -0.7, 0.1), v(0.0, -1.0, 0.0), 0.0));
            p.head = v(-0.03, 0.0, 0.1 + (time * 2.4).sin() * 0.03);
        }
        "shy" => {
            // Both hands drawn up beside the chin, head tipped down and aside.
            both(&mut p, arm(v(-0.12, 0.02, 0.46), v(0.3, -1.0, 0.0), v(-0.15, 1.0, 0.1), v(-0.2, 0.0, -1.0), 0.6));
            p.head = v(0.2, -0.14, 0.13);
            p.lean = 0.04;
            p.blush = 1.0;
        }
        "pleading" => {
            // Palms pressed together under the chin.
            both(&mut p, arm(v(-0.2, -0.19, 0.55), v(0.8, -0.8, 0.0), v(-0.05, 1.0, 0.2), v(-1.0, 0.0, 0.0), 0.0));
            p.head = v(0.1, 0.0, 0.16 + (time * 3.0).sin() * 0.025);
            p.lean = 0.09;
            p.blush = 0.35;
        }
        "wave" => {
            let swing = (time * 7.0).sin();
            p.right = arm(
                v(0.42 + swing * 0.1, 0.26, 0.3),
                v(0.4, -1.0, 0.0),
                v(swing * 0.35, 1.0, 0.0),
                v(0.0, 0.0, 1.0),
                0.0,
            );
            p.head = v(0.0, 0.0, -0.08);
        }
        "thinking" => {
            p.right = arm(v(-0.24, 0.02, 0.44), v(0.3, -1.0, 0.1), v(-0.4, 1.0, -0.1), v(-0.3, 0.0, -1.0), 0.85);
            p.right.index = 0.05;
            p.left = arm(v(-0.42, -0.55, 0.42), v(1.0, -0.4, -0.3), v(-1.0, 0.1, 0.1), v(0.0, 0.0, -1.0), 0.2);
            p.head = v(-0.08, 0.16, 0.12);
        }
        "excited" => {
            let bounce = (time * 9.0).sin() * 0.05;
            both(&mut p, arm(v(0.2, 0.08 + bounce, 0.4), v(0.7, -1.0, 0.0), v(0.0, 1.0, 0.1), v(-0.6, 0.0, -0.8), 1.0));
            p.head = v(-0.08, 0.0, (time * 4.5).sin() * 0.07);
        }
        "surprised" => {
            both(&mut p, arm(v(0.14, -0.12, 0.52), v(0.8, -0.8, 0.0), v(0.0, 1.0, 0.1), v(0.0, 0.0, 1.0), 0.0));
            p.head = v(-0.12, 0.0, 0.0);
            p.lean = -0.05;
        }
        "sad" => {
            both(&mut p, arm(v(-0.14, -0.88, 0.3), v(0.6, 0.0, -1.0), v(-0.5, -0.9, 0.1), v(0.0, 0.0, -1.0), 0.45));
            p.head = v(0.28, 0.0, 0.05);
            p.lean = 0.07;
        }
        "angry" => {
            // Fists on hips.
            both(&mut p, arm(v(0.1, -0.66, 0.08), v(1.0, 0.1, -0.5), v(-0.7, -0.5, 0.2), v(-1.0, 0.0, 0.0), 1.0));
            p.head = v(0.1, 0.0, -0.04);
        }
        "relaxed" => {
            p.head = v(0.0, 0.0, 0.11);
        }
        _ => {}
    }
    p
}

/// Whole-body poses. Unlike moods these last until she changes them.
pub const POSTURES: [&str; 7] = ["stand", "kneel", "bow", "jump", "spin", "dance", "cute"];

/// Legs and torso. Leg directions are written like hand directions: `x` points away from the body.
#[derive(Clone, Copy)]
pub struct Body {
    pub thigh: [Vec3; 2],
    pub shin: [Vec3; 2],
    /// Toe-down angle of each foot (radians).
    pub foot: [f32; 2],
    pub lean: f32,
    /// Height off the ground, in model heights.
    pub lift: f32,
    /// Sideways hip movement, in model heights.
    pub sway: f32,
    /// How much she is resting on her knees, 0..1.
    pub kneeling: f32,
}

impl Body {
    pub fn mix(self, to: Body, t: f32) -> Body {
        let ease = |a: f32, b: f32| a + (b - a) * t;
        let pair = |a: [Vec3; 2], b: [Vec3; 2]| [a[0].lerp(b[0], t), a[1].lerp(b[1], t)];
        Body {
            thigh: pair(self.thigh, to.thigh),
            shin: pair(self.shin, to.shin),
            foot: [ease(self.foot[0], to.foot[0]), ease(self.foot[1], to.foot[1])],
            lean: ease(self.lean, to.lean),
            lift: ease(self.lift, to.lift),
            sway: ease(self.sway, to.sway),
            kneeling: ease(self.kneeling, to.kneeling),
        }
    }
}

/// `time` animates the moving ones.
pub fn posture(name: &str, time: f32) -> Body {
    let down = v(0.0, -1.0, 0.0);
    let mut b = Body {
        thigh: [down; 2],
        shin: [down; 2],
        foot: [0.0; 2],
        lean: 0.0,
        lift: 0.0,
        sway: 0.0,
        kneeling: 0.0,
    };
    match name {
        "kneel" => {
            b.thigh = [v(0.02, -1.0, 0.06); 2];
            b.shin = [v(0.04, -0.06, -1.0); 2];
            b.foot = [2.8; 2];
            b.kneeling = 1.0;
        }
        "bow" => b.lean = 0.75,
        "jump" => {
            let hop = (time * 6.0).sin().abs();
            b.lift = hop * 0.085;
            b.shin = [v(0.0, -1.0, -0.5 * hop); 2];
            b.foot = [0.6 * hop; 2];
        }
        "dance" => {
            let beat = (time * 3.6).sin();
            b.sway = beat * 0.035;
            b.lift = (time * 7.2).sin().abs() * 0.012;
            // One knee pops at a time.
            b.shin = [v(0.0, -1.0, -0.45 * beat.max(0.0)), v(0.0, -1.0, -0.45 * (-beat).max(0.0))];
        }
        "cute" => {
            // One foot kicked up behind.
            b.shin[0] = v(0.05, 0.1, -1.0);
            b.foot[0] = 0.9;
            b.sway = -0.012;
            b.lean = 0.08;
        }
        _ => {}
    }
    b
}
