//! Posing, idle animation, gestures, expressions and CPU skinning.

use crate::gesture::{self, Arm, Body, Pose};
use crate::spring::{Capsule, Springs, Wind};
use crate::vrm::Model;
use glam::{Mat3, Mat4, Quat, Vec3};
use std::collections::HashMap;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
}

pub struct Animator {
    /// World rotation of every node's parent in the rest pose.
    parent_rest: Vec<Quat>,
    order: Vec<usize>,
    height: f32,
    /// Position of every node in the rest pose.
    rest: Vec<Vec3>,
    weights: HashMap<&'static str, f32>,
    next_blink: f32,
    blink_started: f32,
    mouth: f32,
    current: Pose,
    body: Body,
    spin: f32,
    posture: &'static str,
    springs: Springs,
    wind: f32,
    /// Where she is, and where she is heading.
    pub place: Vec3,
    goal: Vec3,
    heading: f32,
    /// How much she is in the middle of saying something, 0..1.
    talk: f32,
}

/// Walking stops here, in front of the bed (metres along z, for a 1.6 m avatar).
const BED_EDGE: f32 = -0.3;
/// Which way she turns to sit: knees towards the window rather than towards the camera.
const SIDE_ON: f32 = -0.8;

const FINGERS: [&str; 4] = ["Index", "Middle", "Ring", "Little"];

/// Orthonormal frame from a main direction and a rough second one.
fn frame(main: Vec3, side: Vec3) -> Mat3 {
    let x = main.normalize_or(Vec3::Y);
    let z = x.cross(side).normalize_or(x.any_orthonormal_vector());
    Mat3::from_cols(x, z.cross(x), z)
}

/// Parents before children.
fn traversal(model: &Model) -> Vec<usize> {
    let mut stack: Vec<usize> = (0..model.nodes.len()).filter(|&i| model.nodes[i].parent.is_none()).collect();
    let mut order = Vec::with_capacity(model.nodes.len());
    let mut seen = vec![false; model.nodes.len()];
    while let Some(n) = stack.pop() {
        if std::mem::replace(&mut seen[n], true) {
            continue;
        }
        order.push(n);
        stack.extend(&model.nodes[n].children);
    }
    order
}

impl Animator {
    pub fn new(model: &Model) -> Self {
        let order = traversal(model);
        let mut world = vec![Quat::IDENTITY; model.nodes.len()];
        let mut parent_rest = world.clone();
        let mut matrices = vec![Mat4::IDENTITY; model.nodes.len()];
        for &i in &order {
            let node = &model.nodes[i];
            let parent = node.parent.map_or(Quat::IDENTITY, |p| world[p]);
            parent_rest[i] = parent;
            world[i] = parent * node.rotation;
            let local = Mat4::from_scale_rotation_translation(node.scale, node.rotation, node.translation);
            matrices[i] = node.parent.map_or(Mat4::IDENTITY, |p| matrices[p]) * local;
        }
        let rest = matrices.iter().map(|m| m.w_axis.truncate()).collect();
        let height = model.primitives.iter().flat_map(|p| p.positions.iter().map(|v| v.y)).fold(0.5, f32::max);
        Animator {
            parent_rest,
            rest,
            height,
            order,
            weights: HashMap::new(),
            next_blink: 2.0,
            blink_started: -1.0,
            mouth: 0.0,
            current: gesture::pose("neutral", 0.0),
            body: gesture::posture("stand", 0.0),
            spin: 0.0,
            posture: "stand",
            springs: Springs::default(),
            wind: 0.0,
            place: Vec3::ZERO,
            goal: Vec3::ZERO,
            heading: 0.0,
            talk: 0.0,
        }
    }

    /// How hard the wind blows: 0 is still air, 1 the height of a gust.
    pub fn set_wind(&mut self, strength: f32) {
        self.wind = strength;
    }

    /// The way her body is turned.
    pub fn heading(&self) -> f32 {
        self.heading
    }

    /// Sends her walking to a spot on the floor.
    pub fn go_to(&mut self, spot: Vec3) {
        self.goal = spot;
    }

    /// Puts her there at once.
    pub fn place_at(&mut self, spot: Vec3) {
        (self.place, self.goal) = (spot, spot);
    }

    /// Advances face and body towards the given mood. `voice` is the loudness of speech, 0..1.
    pub fn update(&mut self, time: f32, dt: f32, mood: &str, posture: &'static str, voice: f32, curious: bool) {
        if time >= self.next_blink {
            self.blink_started = time;
            // Irregular but deterministic: between 2 and 6 seconds.
            self.next_blink = time + 2.0 + 4.0 * (time * 12.9898).sin().abs();
        }
        let since = time - self.blink_started;
        let blink = if self.blink_started >= 0.0 && since < 0.18 { 1.0 - (since / 0.09 - 1.0).abs() } else { 0.0 };

        let target = (voice * 4.0).min(1.0);
        self.mouth += (target - self.mouth) * (dt * 18.0).min(1.0);

        let face = gesture::face(mood);
        // While she speaks or listens, curious brows and eyes lie over whatever she feels.
        let extra: gesture::Face = if curious { gesture::face("curious") } else { &[] };
        let wanted = |name: &str| {
            let of = |f: gesture::Face| f.iter().find(|f| f.0 == name).map_or(0.0, |f| f.1);
            // The mouth is left to the words.
            of(face).max(if name.contains("MTH") { 0.0 } else { of(extra) })
        };
        // Every shape any mood uses, so that each one can also fade out again.
        for name in gesture::GESTURES.iter().flat_map(|g| gesture::face(g)).map(|f| f.0).chain(["aa"]) {
            if name == "blink" {
                continue;
            }
            let w = self.weights.entry(name).or_insert(0.0);
            *w += (wanted(name) - *w) * (dt * 6.0).min(1.0);
        }
        let mouth = self.weights["aa"].max(self.mouth * 0.9);
        self.weights.insert("lips", mouth);
        // Eyes already shut by the mood must not be shut twice.
        let shut = ["Fcl_EYE_Close_L", "Fcl_EYE_Joy", "happy"].iter().any(|n| wanted(n) > 0.5);
        self.weights.insert("blink", if shut { 0.0 } else { blink.max(wanted("blink")) });

        if posture == "spin" && self.posture != "spin" {
            self.spin = 1.0;
        }
        self.posture = posture;
        self.spin = (self.spin - dt / 1.4).max(0.0);
        // Walk there first; sit down (or do anything else) on arrival.
        // The bed is only entered and left straight from its front, never walked through.
        let on_bed = |p: Vec3| p.z < BED_EDGE - 0.005;
        let front_of = |p: Vec3| Vec3::new(p.x, p.y, BED_EDGE);
        let sliding = (on_bed(self.place) && self.goal.distance(self.place) > 0.015 && !on_bed(self.goal))
            || (on_bed(self.goal) && (on_bed(self.place) || self.place.distance(front_of(self.goal)) < 0.02));
        let next = match (on_bed(self.place), on_bed(self.goal)) {
            (true, false) => front_of(self.place),
            (false, true) if !sliding => front_of(self.goal),
            _ => self.goal,
        };
        let away = next - self.place;
        let distance = away.length();
        let walking = !sliding && distance > 0.015;
        let mut body = gesture::posture(if walking { "stand" } else { posture }, time);
        let mut facing = if gesture::seated(posture) { SIDE_ON } else { 0.0 };
        if sliding {
            self.place += away.normalize_or_zero() * (dt * 0.45).min(distance);
        }
        if walking {
            self.place += away / distance * (dt * 0.6).min(distance);
            facing = away.x.atan2(away.z).clamp(-1.1, 1.1);
            for (side, phase) in [(0, 0.0), (1, std::f32::consts::PI)] {
                let step = (time * 6.5 + phase).sin();
                body.thigh[side] = Vec3::new(0.0, -1.0, 0.3 * step);
                body.shin[side] = Vec3::new(0.0, -1.0, 0.3 * step - 0.35 * (time * 6.5 + phase).cos().max(0.0));
            }
        }
        self.heading += (facing - self.heading) * (dt * 5.0).min(1.0);
        self.body = self.body.mix(body, (dt * if walking { 14.0 } else { 5.0 }).min(1.0));
        // Rises quickly with the voice and fades slowly, so pauses between words do not count.
        let speaking = if voice > 0.02 { 1.0 } else { 0.0 };
        self.talk += (speaking - self.talk) * (dt * if speaking > self.talk { 4.0 } else { 1.2 }).min(1.0);

        let mut goal = gesture::pose(mood, time);
        // With nothing else to express, her hands rest in her lap or hold the book.
        let quiet_hands = matches!(mood, "neutral" | "relaxed" | "thinking" | "curious");
        if !walking && posture == "read" && quiet_hands {
            (goal.left, goal.right) = (gesture::BOOK, gesture::BOOK);
            goal.head.x += 0.24;
        } else if !walking && matches!(posture, "kneel" | "sit") && mood == "neutral" {
            (goal.left, goal.right) = (gesture::LAP, gesture::LAP);
        }
        if posture == "type" && quiet_hands {
            (goal.left, goal.right) = (gesture::TYPING, gesture::TYPING);
            // The hands tap in turn.
            goal.left.hand.y += (time * 13.0).sin().max(0.0) * 0.035;
            goal.right.hand.y += (time * 13.0 + 2.1).sin().max(0.0) * 0.035;
            goal.head.x += 0.16;
        } else if posture == "desk" && mood == "neutral" {
            (goal.left, goal.right) = (gesture::TYPING, gesture::TYPING);
        }
        if mood == "neutral" && !matches!(posture, "read" | "type") {
            // One hand, then the other, moves as she explains.
            let beat = (time * 0.9).sin();
            goal.right = goal.right.mix(gesture::TALKING, self.talk * beat.max(0.0));
            goal.left = goal.left.mix(gesture::TALKING, self.talk * (-beat).max(0.0));
        }
        // Sitting side-on, she still looks at you.
        if !walking && gesture::seated(posture) {
            goal.head.y -= SIDE_ON * 0.7;
        }
        if curious && mood == "neutral" {
            goal.head.z += 0.11;
        }
        goal.head += Vec3::new((time * 4.3).sin() * 0.045, (time * 1.7).sin() * 0.07, (time * 2.3).sin() * 0.03) * self.talk;
        let t = (dt * 7.0).min(1.0);
        let ease = |a: f32, b: f32| a + (b - a) * t;
        self.current = Pose {
            left: self.current.left.mix(goal.left, t),
            right: self.current.right.mix(goal.right, t),
            head: self.current.head.lerp(goal.head, t),
            lean: ease(self.current.lean, goal.lean),
            tilt: ease(self.current.tilt, goal.tilt),
            blush: ease(self.current.blush, goal.blush),
        };
    }

    pub fn blush(&self) -> f32 {
        self.current.blush
    }

    /// Rotations (in the rest frame) that put one arm and hand into `arm`.
    /// `side` is "left" or "right"; `front` turns a +Z-facing direction into model space.
    fn solve_arm(&self, model: &Model, side: &str, arm: Arm, front: Quat, delta: &mut HashMap<usize, Quat>) {
        let bone = |name: &str| model.bones.get(&format!("{side}{name}")).copied();
        let (Some(upper), Some(lower), Some(hand)) = (bone("UpperArm"), bone("LowerArm"), bone("Hand")) else {
            return;
        };
        let at = |n: usize| self.rest[n];
        let (shoulder, elbow, wrist) = (at(upper), at(lower), at(hand));
        let (a, b) = ((elbow - shoulder).length(), (wrist - elbow).length());
        if a < 1e-4 || b < 1e-4 {
            return;
        }
        // +1 or -1: which way this arm points in the +Z-facing frame.
        let out = (front.inverse() * (elbow - shoulder)).x.signum();
        let mirrored = |v: Vec3| front * Vec3::new(v.x * out, v.y, v.z);

        // Two-bone IK: reach for the target with the elbow bent towards the pole.
        let target = mirrored(arm.hand) * (a + b);
        let dir = target.normalize_or(Vec3::NEG_Y);
        let reach = target.length().clamp((a - b).abs() + 1e-3, a + b - 1e-3);
        let along = (a * a + reach * reach - b * b) / (2.0 * a * reach);
        let pole = mirrored(arm.elbow);
        let bend = (pole - dir * pole.dot(dir)).normalize_or(dir.any_orthonormal_vector());
        let elbow_at = dir * a * along + bend * a * (1.0 - along * along).max(0.0).sqrt();
        let forearm = (dir * reach - elbow_at).normalize_or(dir);

        let upper_q = Quat::from_rotation_arc((elbow - shoulder).normalize(), elbow_at.normalize());
        let lower_q = Quat::from_rotation_arc((wrist - elbow).normalize(), upper_q.inverse() * forearm);
        delta.insert(upper, upper_q);
        delta.insert(lower, lower_q);

        // In the T-pose the palm faces down and the fingers continue along the arm.
        let rest_frame = frame(wrist - elbow, Vec3::NEG_Y);
        let want_frame = frame(mirrored(arm.fingers), mirrored(arm.palm));
        let world = Quat::from_mat3(&(want_frame * rest_frame.transpose()));
        delta.insert(hand, (upper_q * lower_q).inverse() * world);

        // Curl rotates each finger joint from its pointing direction towards the palm.
        let along_arm = (wrist - elbow).normalize();
        let hinge = along_arm.cross(Vec3::NEG_Y).normalize_or(Vec3::Z);
        for finger in FINGERS {
            let curl = match finger {
                "Index" => arm.index,
                "Middle" => arm.middle,
                _ => arm.curl,
            };
            for joint in ["Proximal", "Intermediate", "Distal"] {
                if let Some(n) = bone(&format!("{finger}{joint}")) {
                    let mut turn = Quat::from_axis_angle(hinge, curl * 1.35);
                    // Two raised fingers beside a closed hand spread into a V.
                    if joint == "Proximal" && arm.curl - arm.index.max(arm.middle) > 0.8 {
                        let spread = match finger {
                            "Index" => 0.26,
                            "Middle" => -0.22,
                            _ => 0.0,
                        };
                        turn = Quat::from_axis_angle(Vec3::Y, spread * along_arm.cross(front * Vec3::Z).y.signum()) * turn;
                    }
                    delta.insert(n, turn);
                }
            }
        }
        for joint in ["ThumbProximal", "ThumbDistal"] {
            if let Some(n) = bone(joint) {
                delta.insert(n, Quat::from_axis_angle(hinge, arm.curl * 0.45));
            }
        }
    }

    /// Points one leg along the posture's thigh, shin and foot directions.
    fn solve_leg(&self, model: &Model, side: usize, front: Quat, delta: &mut HashMap<usize, Quat>) {
        let prefix = ["left", "right"][side];
        let bone = |name: &str| model.bones.get(&format!("{prefix}{name}")).copied();
        let (Some(upper), Some(lower), Some(foot)) = (bone("UpperLeg"), bone("LowerLeg"), bone("Foot")) else {
            return;
        };
        let thigh = self.rest[lower] - self.rest[upper];
        let shin = self.rest[foot] - self.rest[lower];
        let out = if (front.inverse() * self.rest[upper]).x >= 0.0 { 1.0 } else { -1.0 };
        let aim = |v: Vec3| (front * Vec3::new(v.x * out, v.y, v.z)).normalize_or(Vec3::NEG_Y);
        // The standing pose must leave the model exactly as authored, so aim relative to straight down.
        let upper_q = Quat::from_rotation_arc(Vec3::NEG_Y, aim(self.body.thigh[side]));
        let lower_q = Quat::from_rotation_arc(Vec3::NEG_Y, upper_q.inverse() * aim(self.body.shin[side]));
        if thigh.length_squared() < 1e-8 || shin.length_squared() < 1e-8 {
            return;
        }
        delta.insert(upper, upper_q);
        delta.insert(lower, lower_q);
        let pitch = front * Quat::from_rotation_x(self.body.foot[side]) * front.inverse();
        delta.insert(foot, (upper_q * lower_q).inverse() * pitch);
    }

    /// How far to move the whole model so it rests on the floor.
    fn grounding(&self, model: &Model, world: &[Mat4]) -> f32 {
        let s = self.height / 1.6;
        let mut lowest = f32::MAX;
        for side in ["left", "right"] {
            let at = |name: &str| model.bones.get(&format!("{side}{name}")).copied();
            if let (Some(knee), Some(foot)) = (at("LowerLeg"), at("Foot")) {
                let k = self.body.kneeling;
                let sole = self.rest[foot].y * (1.0 - k) + 0.035 * s * k;
                lowest = lowest.min(world[foot].w_axis.y - sole).min(world[knee].w_axis.y - 0.055 * s);
            }
        }
        if lowest == f32::MAX { 0.0 } else { -lowest }
    }

    /// World matrices for every node in the current pose.
    pub fn pose(&mut self, model: &Model, time: f32, dt: f32) -> Vec<Mat4> {
        let mut delta: HashMap<usize, Quat> = HashMap::new();
        let front =
            if model.faces_back { Quat::from_rotation_y(std::f32::consts::PI) } else { Quat::IDENTITY };
        let p = &self.current;
        let breathe = Vec3::new(0.0, (time * 1.8).sin() * 0.006, 0.0);
        for (side, mut arm) in [("left", p.left), ("right", p.right)] {
            arm.hand += breathe;
            self.solve_arm(model, side, arm, front, &mut delta);
        }
        for side in [0, 1] {
            self.solve_leg(model, side, front, &mut delta);
        }
        // Body rotations, written for a +Z-facing model.
        let mut turn = |bone: &str, q: Quat| {
            if let Some(&n) = model.bones.get(bone) {
                delta.insert(n, front * q * front.inverse());
            }
        };
        turn("chest", Quat::from_rotation_x((time * 1.8).sin() * 0.012));
        turn("spine", Quat::from_rotation_x(p.lean + self.body.lean) * Quat::from_rotation_z(p.tilt + (time * 0.5).sin() * 0.01));
        let pitch = p.head.x;
        let yaw = p.head.y + (time * 0.37).sin() * 0.05;
        let roll = p.head.z + (time * 0.53).sin() * 0.02;
        turn("head", Quat::from_rotation_y(yaw) * Quat::from_rotation_x(pitch) * Quat::from_rotation_z(roll));

        let mut world = vec![Mat4::IDENTITY; model.nodes.len()];
        // One full turn, easing in and out.
        let done = 1.0 - self.spin;
        let turned = done * done * (3.0 - 2.0 * done) * std::f32::consts::TAU;
        let root = Mat4::from_quat(Quat::from_rotation_y(turned + self.heading) * front);
        let lower_legs: Vec<(usize, usize)> = ["left", "right"]
            .iter()
            .filter_map(|s| {
                Some((*model.bones.get(&format!("{s}LowerLeg"))?, *model.bones.get(&format!("{s}UpperLeg"))?))
            })
            .collect();
        // Skirt and coat bones hang from the shin in some models. They follow the thigh
        // instead, or bending a knee would fling the hem backwards.
        let parent_of = |i: usize, world: &[Mat4]| match model.nodes[i].parent {
            None => root,
            Some(p) => match lower_legs.iter().find(|l| l.0 == p) {
                Some(&(shin, thigh)) if !model.bones.values().any(|&b| b == i) => {
                    let n = &model.nodes[shin];
                    world[thigh] * Mat4::from_scale_rotation_translation(n.scale, n.rotation, n.translation)
                }
                _ => world[p],
            },
        };
        for &i in &self.order {
            let node = &model.nodes[i];
            let rotation = match delta.get(&i) {
                Some(&d) => self.parent_rest[i].inverse() * d * self.parent_rest[i] * node.rotation,
                None => node.rotation,
            };
            let local = Mat4::from_scale_rotation_translation(node.scale, rotation, node.translation);
            world[i] = parent_of(i, &world) * local;
        }
        let shift = self.place
            + Vec3::new(
                self.body.sway * self.height,
                self.grounding(model, &world) + self.body.lift * self.height,
                0.0,
            );
        let shift = Mat4::from_translation(shift);
        for m in &mut world {
            *m = shift * *m;
        }

        // Springs work on the final body position, so jumps and twirls set them swinging.
        let s = self.height / 1.6;
        let mut legs = Vec::new();
        for side in ["left", "right"] {
            let at = |name: &str| {
                model.bones.get(&format!("{side}{name}")).map(|&n| world[n].w_axis.truncate())
            };
            if let (Some(hip), Some(knee), Some(foot)) = (at("UpperLeg"), at("LowerLeg"), at("Foot")) {
                legs.push(Capsule { from: hip, to: knee, radius: 0.062 * s });
                legs.push(Capsule { from: knee, to: foot, radius: 0.045 * s });
            }
        }
        let moved_root = |i: usize, world: &[Mat4]| match model.nodes[i].parent {
            None => shift * root,
            Some(_) => parent_of(i, world),
        };
        // Seated, the front of a skirt or coat lies forward over her lap instead of hanging.
        let seat = ((self.body.thigh[0].z + self.body.thigh[1].z) * 0.5).clamp(0.0, 1.0);
        let mut drape: HashMap<usize, Quat> = HashMap::new();
        if seat > 0.01 {
            for spring in model.springs.iter().filter(|s| s.near_legs) {
                let root = spring.joints[0].node;
                let name = &model.nodes[root].name;
                let angle = if name.contains("front") { 1.45 } else if name.contains("side") { 0.8 } else { continue };
                let turn = front * Quat::from_rotation_x(-angle * seat) * front.inverse();
                let rest = self.parent_rest[root];
                drape.insert(root, rest.inverse() * turn * rest * model.nodes[root].rotation);
            }
        }
        let rest_of = |i: usize| drape.get(&i).copied().unwrap_or(model.nodes[i].rotation);
        self.springs.apply(model, &self.order, &mut world, &legs, Wind { strength: self.wind, time }, s, dt, rest_of, moved_root);
        world
    }

    /// Skins every primitive into `out` (one vertex list per primitive).
    pub fn skin(&self, model: &Model, world: &[Mat4], out: &mut Vec<Vec<Vertex>>) {
        let palettes: Vec<Vec<Mat4>> = model
            .skins
            .iter()
            .map(|s| s.joints.iter().zip(&s.inverse_bind).map(|(&n, ibm)| world[n] * *ibm).collect())
            .collect();

        let mut morph_weights: HashMap<(usize, usize), f32> = HashMap::new();
        for (name, &w) in &self.weights {
            if w < 0.001 {
                continue;
            }
            let expression = match *name {
                "aa" => continue,
                "lips" => "aa",
                other => other,
            };
            for bind in model.expressions.get(expression).into_iter().flatten() {
                *morph_weights.entry((bind.mesh, bind.target)).or_insert(0.0) += w * bind.weight;
            }
        }

        // A long coat or dress follows the hips and both thighs at once, which folds it into a disc
        // when she sits. Seated, its front follows the lap and its back stays with the hips.
        let seat = ((self.body.thigh[0].z + self.body.thigh[1].z) * 0.5).clamp(0.0, 1.0);
        let has = |part: &str| model.nodes.iter().any(|n| n.name.contains(part));
        let coat = has("coatskirt");
        // The skirt of a dress is one piece with its top; a separate skirt is short and sits well.
        let long = seat > 0.01 && (coat || has("skirt"));
        let lap = ["hips", "leftUpperLeg", "rightUpperLeg", "leftLowerLeg", "rightLowerLeg"].map(|b| model.bones.get(b).copied());

        out.resize_with(model.primitives.len(), Vec::new);
        for (prim, verts) in model.primitives.iter().zip(out.iter_mut()) {
            let mut positions = prim.positions.clone();
            for (t, morph) in prim.morphs.iter().enumerate() {
                if let Some(&w) = morph_weights.get(&(prim.mesh, t)) {
                    for &(i, d) in &morph.positions {
                        positions[i as usize] += d * w.min(1.0);
                    }
                }
            }
            // Hips, thighs and shins in this primitive's skin.
            let coat_bones = match (long && model.materials[prim.material].name.to_lowercase().contains("tops"), prim.skin) {
                (true, Some(s)) => {
                    let find = |node: Option<usize>| model.skins[s].joints.iter().position(|&j| Some(j) == node);
                    match lap.map(find) {
                        [Some(hips), Some(left), Some(right), Some(l), Some(r)] => Some((s, hips, left, right, [l, r])),
                        _ => None,
                    }
                }
                _ => None,
            };
            verts.clear();
            for (i, &p) in positions.iter().enumerate() {
                let matrix = match prim.skin {
                    Some(s) => {
                        let palette = &palettes[s];
                        let mut m = Mat4::ZERO;
                        for k in 0..4 {
                            let w = prim.weights[i][k];
                            if w > 0.0 {
                                if let Some(j) = palette.get(prim.joints[i][k] as usize) {
                                    m += *j * w;
                                }
                            }
                        }
                        if let (Some((s, hips, left, right, shins)), Some(hip_node)) = (coat_bones, lap[0]) {
                            let ramp = |x: f32| {
                                let t = x.clamp(0.0, 1.0);
                                t * t * (3.0 - 2.0 * t)
                            };
                            let hip = self.rest[hip_node];
                            let size = self.height / 1.6;
                            // Only what hangs below the waist, more the lower it is.
                            let below = ramp((hip.y + 0.04 * size - p.y) / (0.1 * size));
                            if below > 0.0 {
                                let ahead = if model.faces_back { hip.z - p.z } else { p.z - hip.z };
                                let front = ramp(ahead / (0.09 * size) + 0.5);
                                let leftness = ramp((p.x - hip.x) / (0.1 * size) * (self.rest[model.skins[s].joints[left]].x - hip.x).signum() + 0.5);
                                let mut thigh = palette[right] * (1.0 - leftness) + palette[left] * leftness;
                                if !coat {
                                    // A dress reaches past the knees, and falls down from there.
                                    let knee = self.rest[model.skins[s].joints[shins[0]]].y;
                                    let past = ramp((knee - p.y) / (0.14 * size) + 0.5);
                                    let shin = palette[shins[1]] * (1.0 - leftness) + palette[shins[0]] * leftness;
                                    thigh = thigh * (1.0 - past) + shin * past;
                                }
                                let target = palette[hips] * (1.0 - front) + thigh * front;
                                m = m * (1.0 - below * seat) + target * (below * seat);
                            }
                        }
                        m
                    }
                    None => world[prim.node],
                };
                let normal: Vec3 = (Mat3::from_mat4(matrix) * prim.normals[i]).normalize_or_zero();
                verts.push(Vertex {
                    // Cloth and hair rest on the floor instead of sinking through it.
                    position: matrix.transform_point3(p).max(Vec3::new(f32::MIN, 0.004, f32::MIN)).into(),
                    normal: normal.into(),
                    uv: prim.uvs[i].into(),
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(animator: &mut Animator, model: &Model, posture: &'static str, seconds: f32) -> Vec<Vec3> {
        let dt = 1.0 / 60.0;
        for frame in 0..(seconds * 60.0) as usize {
            let time = frame as f32 * dt;
            animator.update(time, dt, "neutral", posture, 0.0, false);
            let world = animator.pose(model, time, dt);
            assert!(world.iter().all(|m| m.is_finite()));
        }
        animator.springs.tip_positions()
    }

    fn largest_move(a: &[Vec3], b: &[Vec3]) -> f32 {
        a.iter().zip(b).map(|(a, b)| a.distance(*b)).fold(0.0, f32::max)
    }

    #[test]
    fn hair_and_coat_swing_then_settle() {
        let model = Model::parse(include_bytes!("../ume.vrm")).unwrap();
        assert!(model.springs.iter().any(|s| s.near_legs), "coat chains found");
        let mut animator = Animator::new(&model);
        let calm = run(&mut animator, &model, "stand", 4.0);
        assert!(!calm.is_empty());
        let still = run(&mut animator, &model, "stand", 0.1);
        let twirling = run(&mut animator, &model, "spin", 0.5);
        assert!(largest_move(&calm, &twirling) > 0.1, "a twirl moves the tips");
        let after = run(&mut animator, &model, "stand", 6.0);
        let later = run(&mut animator, &model, "stand", 0.1);
        // Once settled they move no more than the idle breathing makes them.
        assert!(largest_move(&after, &later) < largest_move(&calm, &still) + 0.02);
    }

    #[test]
    fn wind_blows_hair_and_cloth_and_dies_down() {
        for outfit in crate::outfit::Outfit::all() {
            let model = outfit.load().unwrap();
            let mut animator = Animator::new(&model);
            let calm = run(&mut animator, &model, "stand", 4.0);
            animator.set_wind(1.0);
            let blown = run(&mut animator, &model, "stand", 3.0);
            assert!(largest_move(&calm, &blown) > 0.02, "{outfit:?} is moved by the wind");
            let drift: f32 = calm.iter().zip(&blown).map(|(a, b)| b.z - a.z).sum();
            assert!(drift < 0.0, "{outfit:?} is blown back, away from her face");
            animator.set_wind(0.0);
            let after = run(&mut animator, &model, "stand", 6.0);
            assert!(largest_move(&calm, &after) < 0.04, "{outfit:?} settles again: {}", largest_move(&calm, &after));
        }
    }
}
