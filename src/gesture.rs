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
    /// Curl of the middle finger, for a peace sign.
    pub middle: f32,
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
            middle: self.middle + (to.middle - self.middle) * t,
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
    /// Sideways lean of the upper body.
    pub tilt: f32,
    pub blush: f32,
}

/// (expression name, weight)
pub type Face = &'static [(&'static str, f32)];

pub const GESTURES: [&str; 24] = [
    "neutral", "happy", "shy", "pleading", "wave", "thinking", "excited", "surprised", "sad", "angry", "relaxed",
    "laughing", "crying", "wink", "love", "embarrassed", "pout", "sleepy", "proud", "confused", "scared",
    "determined", "curious", "whisper",
];

/// Only for the picture on the installer; she does not know of it in conversation.
pub const SETUP: &str = "setup";

/// How long she holds a gesture before returning to rest.
pub const HOLD_SECONDS: f32 = 6.0;

const fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

const fn arm(hand: Vec3, elbow: Vec3, fingers: Vec3, palm: Vec3, curl: f32) -> Arm {
    Arm { hand, elbow, fingers, palm, curl, index: curl, middle: curl }
}

const REST: Arm = arm(v(0.27, -0.95, 0.04), v(0.5, 0.0, -1.0), v(0.12, -1.0, 0.05), v(-1.0, 0.0, 0.0), 0.18);

/// Hands folded on the thighs.
pub const LAP: Arm = arm(v(-0.2, -0.82, 0.42), v(0.8, 0.0, -0.6), v(-0.35, -0.6, 0.7), v(0.0, -0.8, -0.6), 0.2);

/// Holding an open book.
pub const BOOK: Arm = arm(v(-0.2, -0.56, 0.62), v(0.8, -0.6, -0.2), v(-0.4, 0.25, 0.85), v(-0.2, 0.9, -0.4), 0.3);

/// Fingers on the keyboard of the laptop.
pub const TYPING: Arm = arm(v(-0.06, -0.5, 0.64), v(0.7, -0.6, -0.3), v(-0.15, -0.15, 1.0), v(0.0, -1.0, 0.0), 0.28);

/// A small explaining movement of the hand while she talks.
pub const TALKING: Arm = arm(v(0.14, -0.5, 0.5), v(0.6, -0.5, -0.6), v(0.1, 0.2, 1.0), v(-0.3, 1.0, 0.0), 0.15);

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
        "laughing" => &[("happy", 1.0), ("Fcl_EYE_Joy", 0.3), ("aa", 0.55)],
        "crying" => &[("sad", 1.0), ("blink", 0.75), ("oh", 0.25)],
        "wink" => &[("Fcl_EYE_Close_L", 1.0), ("Fcl_MTH_Joy", 0.6), ("Fcl_BRW_Fun", 0.6)],
        "love" => &[("relaxed", 0.9), ("Fcl_MTH_Fun", 0.4)],
        "embarrassed" => &[("Fcl_BRW_Sorrow", 0.8), ("Fcl_EYE_Spread", 0.5), ("Fcl_MTH_Small", 0.8), ("ih", 0.2)],
        "pout" => &[("Fcl_BRW_Angry", 0.55), ("ou", 0.55), ("Fcl_EYE_Angry", 0.3)],
        "sleepy" => &[("blink", 0.7), ("Fcl_BRW_Sorrow", 0.4), ("oh", 0.3)],
        "proud" => &[("Fcl_EYE_Joy", 1.0), ("Fcl_MTH_Fun", 0.8), ("Fcl_BRW_Fun", 0.7)],
        "confused" => &[("Fcl_BRW_Sorrow", 0.6), ("Fcl_EYE_Surprised", 0.3), ("Fcl_MTH_Small", 0.6)],
        "scared" => &[("Fcl_EYE_Surprised", 0.9), ("Fcl_BRW_Sorrow", 1.0), ("ih", 0.35)],
        "determined" => &[("Fcl_BRW_Angry", 0.7), ("Fcl_MTH_Up", 0.6)],
        "curious" => &[("Fcl_BRW_Surprised", 0.6), ("Fcl_EYE_Surprised", 0.25), ("Fcl_MTH_Fun", 0.35)],
        "whisper" => &[("blink", 0.3), ("Fcl_MTH_Fun", 0.8), ("Fcl_BRW_Fun", 0.5), ("aa", 0.12)],
        SETUP => &[("Fcl_EYE_Close_L", 1.0), ("Fcl_MTH_Joy", 0.55), ("Fcl_BRW_Fun", 0.8)],
        _ => &[],
    }
}

/// The body pose for a mood. `time` animates the moving ones.
pub fn pose(name: &str, time: f32) -> Pose {
    let mut p = Pose { left: REST, right: REST, head: Vec3::ZERO, lean: 0.0, tilt: 0.0, blush: 0.0 };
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
            // A crooked finger resting on the chin, below the lips.
            p.right = arm(v(-0.2, -0.03, 0.42), v(0.3, -1.0, 0.1), v(-0.35, 1.0, -0.1), v(-0.3, 0.0, -1.0), 0.85);
            p.right.index = 0.35;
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
        "laughing" => {
            // A hand to the mouth, the other on the tummy, shoulders shaking.
            let shake = (time * 14.0).sin() * 0.015;
            p.right = arm(v(-0.2, 0.0 + shake, 0.48), v(0.4, -1.0, 0.0), v(-0.8, 0.6, 0.0), v(0.0, 0.0, -1.0), 0.35);
            p.left = arm(v(-0.35, -0.6, 0.4), v(1.0, -0.3, -0.3), v(-1.0, 0.0, 0.1), v(0.0, 0.0, -1.0), 0.1);
            p.head = v(-0.1 + shake, 0.0, 0.08);
            p.blush = 0.3;
        }
        "crying" => {
            // Both fists wiping at the eyes.
            let rub = (time * 8.0).sin() * 0.03;
            both(&mut p, arm(v(-0.12 + rub, 0.15, 0.45), v(0.4, -1.0, 0.0), v(-0.2, 1.0, 0.0), v(0.0, 0.0, -1.0), 0.75));
            p.head = v(0.26, 0.0, 0.04);
            p.lean = 0.07;
        }
        SETUP => {
            // A peace sign beside her eye, the other hand on her hip, leaning in.
            p.right = arm(v(0.13, 0.2, 0.36), v(0.25, -1.0, 0.1), v(0.12, 1.0, 0.0), v(0.0, 0.1, 1.0), 1.0);
            (p.right.index, p.right.middle) = (0.0, 0.0);
            p.left = arm(v(0.1, -0.66, 0.08), v(1.0, 0.1, -0.5), v(-0.7, -0.5, 0.2), v(-1.0, 0.0, 0.0), 0.5);
            p.head = v(0.0, -0.1, 0.2);
            p.lean = 0.12;
            p.tilt = 0.09;
            p.blush = 0.5;
        }
        "wink" => {
            p.right = arm(v(0.12, 0.05, 0.42), v(0.6, -1.0, 0.0), v(0.1, 1.0, 0.0), v(0.0, 0.0, 1.0), 0.9);
            p.right.index = 0.0;
            p.head = v(0.0, -0.05, 0.17);
        }
        "love" => {
            // Hands held over the heart.
            both(&mut p, arm(v(-0.2, -0.3, 0.42), v(0.8, -0.7, 0.0), v(-0.8, 0.5, 0.0), v(0.0, 0.0, -1.0), 0.15));
            p.head = v(0.03, 0.0, 0.17 + (time * 2.0).sin() * 0.03);
            p.blush = 0.8;
        }
        "embarrassed" => {
            // One hand behind the head.
            p.right = arm(v(0.02, 0.38, -0.02), v(1.0, -0.1, 0.2), v(-0.9, 0.3, -0.2), v(0.0, 0.0, 1.0), 0.2);
            p.head = v(0.12, 0.16, -0.1);
            p.blush = 1.0;
        }
        "pout" => {
            // Arms crossed, looking away.
            p.left = arm(v(-0.5, -0.42, 0.42), v(1.0, -0.6, 0.0), v(-1.0, 0.1, 0.0), v(0.0, 0.0, -1.0), 0.3);
            p.right = arm(v(-0.46, -0.52, 0.46), v(1.0, -0.6, 0.0), v(-1.0, 0.1, 0.0), v(0.0, 0.0, -1.0), 0.3);
            p.head = v(-0.06, 0.34, -0.06);
            p.blush = 0.45;
        }
        "sleepy" => {
            // A yawn behind the hand.
            p.right = arm(v(-0.22, 0.0, 0.46), v(0.4, -1.0, 0.0), v(-1.0, 0.35, 0.0), v(0.0, 0.0, -1.0), 0.15);
            p.head = v(0.12, 0.0, 0.2 + (time * 1.2).sin() * 0.05);
        }
        "proud" => {
            p.right = arm(v(-0.18, -0.35, 0.4), v(0.9, -0.6, 0.0), v(-0.9, 0.2, 0.0), v(0.0, 0.0, -1.0), 1.0);
            p.left = arm(v(0.1, -0.66, 0.08), v(1.0, 0.1, -0.5), v(-0.7, -0.5, 0.2), v(-1.0, 0.0, 0.0), 1.0);
            p.head = v(-0.17, 0.0, 0.0);
            p.lean = -0.06;
        }
        "confused" => {
            let scratch = (time * 9.0).sin() * 0.025;
            p.right = arm(v(0.14, 0.34 + scratch, 0.16), v(1.0, -0.4, 0.0), v(-0.7, 0.7, 0.0), v(-0.3, -0.5, -0.8), 0.55);
            p.head = v(0.0, 0.0, 0.24);
        }
        "scared" => {
            let shiver = (time * 28.0).sin() * 0.008;
            both(&mut p, arm(v(-0.08 + shiver, -0.1, 0.4), v(0.4, -1.0, 0.0), v(0.0, 1.0, 0.2), v(-0.3, 0.0, 1.0), 0.45));
            p.head = v(0.1, shiver * 3.0, -0.05);
            p.lean = -0.08;
        }
        "determined" => {
            p.right = arm(v(0.12, -0.02, 0.45), v(0.7, -1.0, 0.0), v(0.0, 1.0, 0.0), v(-0.7, 0.0, -0.7), 1.0);
            p.head = v(0.05, 0.0, 0.0);
            p.lean = 0.04;
        }
        "curious" => {
            // Leaning in, hands clasped behind.
            both(&mut p, arm(v(-0.1, -0.85, -0.3), v(0.7, 0.0, -1.0), v(-0.5, -0.8, -0.2), v(0.0, 0.0, -1.0), 0.3));
            p.head = v(-0.14, 0.0, 0.18);
            p.lean = 0.2;
        }
        "whisper" => {
            // Bending in with a secret: one hand cupped beside the mouth, the other on her thigh.
            p.right = arm(v(-0.1, 0.16, 0.45), v(0.7, -1.0, 0.0), v(-0.15, 1.0, 0.05), v(-0.9, 0.0, 0.3), 0.15);
            p.left = arm(v(-0.16, -0.84, 0.34), v(0.8, 0.0, -0.6), v(-0.4, -0.9, 0.2), v(0.0, -0.2, -1.0), 0.2);
            p.head = v(-0.28, 0.08, -0.22 + (time * 1.6).sin() * 0.02);
            p.lean = 0.42;
            p.tilt = -0.18;
            p.blush = 0.4;
        }
        _ => {}
    }
    p
}

/// Whole-body poses. Unlike moods these last until she changes them.
pub const POSTURES: [&str; 9] = ["stand", "kneel", "bow", "jump", "spin", "dance", "cute", "sit", "read"];

/// Postures that need the bed.
pub fn seated(posture: &str) -> bool {
    posture == "sit" || posture == "read"
}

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
        // "desk" and "type" are on the chair at her computer.
        "sit" | "read" | "desk" | "type" => {
            // Knees together.
            b.thigh = [v(-0.07, -0.08, 1.0); 2];
            b.shin = [v(-0.01, -1.0, 0.04); 2];
            b.lean = 0.02;
        }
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
