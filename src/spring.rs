//! Swinging hair, coat and sleeves (the VRM "spring bone" scheme).
//!
//! Each bone's tip keeps its momentum, is pulled back towards its styled direction, is held at
//! the bone's length and is pushed out of the body's colliders.

use crate::vrm::{Model, Spring};
use glam::{Mat4, Quat, Vec3};

const STEP: f32 = 1.0 / 60.0;
/// Some chains are authored with no damping at all, which would never settle.
const MIN_DRAG: f32 = 0.12;

#[derive(Clone, Copy)]
struct Tip {
    now: Vec3,
    before: Vec3,
}

/// The wind at the height of a gust, as VRoid Studio's sliders have it: X -0.158, Y -0.392, Z -0.5.
/// X is the other way round here. It comes mostly from the front, so her hair streams back.
const WIND: Vec3 = Vec3::new(0.158, -0.392, -0.5);

/// Air moving past her.
#[derive(Clone, Copy, Default)]
pub struct Wind {
    /// 0 is still air, 1 the height of a gust.
    pub strength: f32,
    pub time: f32,
}

impl Wind {
    /// The push at a place. It runs over her in waves, so that strands move one after another.
    fn at(&self, place: Vec3, size: f32) -> Vec3 {
        if self.strength <= 0.0 {
            return Vec3::ZERO;
        }
        let place = place / size;
        let wave = self.time * 3.6 - place.x * 5.0 - place.y * 3.0;
        let flutter = 0.85 + 0.2 * wave.sin() + 0.1 * (wave * 2.3 + place.z * 7.0).sin();
        let across = Vec3::X * 0.08 * (self.time * 1.9 + place.y * 5.0).sin();
        (WIND + across) * flutter * self.strength
    }
}

#[derive(Default)]
pub struct Springs {
    /// One entry per joint of every chain, in model order. Empty until the first frame.
    tips: Vec<Tip>,
    spare: f32,
}

/// A rounded segment to stay out of (a sphere when both ends are the same).
pub struct Capsule {
    pub from: Vec3,
    pub to: Vec3,
    pub radius: f32,
}

impl Capsule {
    fn push(&self, point: Vec3, radius: f32) -> Vec3 {
        let axis = self.to - self.from;
        let t = if axis.length_squared() > 1e-10 {
            ((point - self.from).dot(axis) / axis.length_squared()).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let nearest = self.from + axis * t;
        let gap = point - nearest;
        let reach = self.radius + radius;
        if gap.length_squared() >= reach * reach {
            return point;
        }
        nearest + gap.normalize_or(Vec3::Z) * reach
    }
}

impl Springs {
    /// Advances the simulation by `dt` and rewrites the world matrices of the spring bones and
    /// everything below them. `parent_of` gives the matrix a node hangs from.
    pub fn apply(
        &mut self,
        model: &Model,
        order: &[usize],
        world: &mut [Mat4],
        legs: &[Capsule],
        wind: Wind,
        size: f32,
        dt: f32,
        // A bone's own rest rotation, normally the model's; posing may drape some differently.
        rest_of: impl Fn(usize) -> Quat,
        parent_of: impl Fn(usize, &[Mat4]) -> Mat4,
    ) {
        self.spare = (self.spare + dt).min(STEP * 8.0);
        let mut steps = 0;
        while self.spare >= STEP {
            self.spare -= STEP;
            steps += 1;
        }

        let body: Vec<Capsule> = model
            .colliders
            .iter()
            .map(|c| {
                let m = world[c.node];
                let from = m.transform_point3(c.offset);
                Capsule { from, to: c.tail.map_or(from, |t| m.transform_point3(t)), radius: c.radius }
            })
            .collect();

        let first = self.tips.is_empty();
        let mut turned: Vec<Option<Quat>> = vec![None; model.nodes.len()];
        let mut slot = 0;
        for spring in &model.springs {
            for pair in spring.joints.windows(2) {
                let (joint, next) = (&pair[0], &pair[1]);
                let node = &model.nodes[joint.node];
                let parent = parent_of(joint.node, world);
                let parent_rotation = parent.to_scale_rotation_translation().1;
                let head = parent.transform_point3(node.translation);
                let styled = parent_rotation * rest_of(joint.node);
                let offset = model.nodes[next.node].translation * node.scale;
                let length = offset.length();
                let axis = offset.normalize_or(Vec3::NEG_Y);
                let rest_tip = head + styled * axis * length;

                if first {
                    self.tips.push(Tip { now: rest_tip, before: rest_tip });
                }
                let mut tip = self.tips[slot];
                let mut air = wind.at(rest_tip, size) * STEP;
                if spring.near_legs {
                    // Pressed back any harder, the front of a skirt would sink into her legs.
                    air.z *= 0.25;
                }
                for _ in 0..steps {
                    let inertia = (tip.now - tip.before) * (1.0 - joint.drag.max(MIN_DRAG));
                    let pull = styled * axis * joint.stiffness * STEP;
                    let weight = joint.gravity * STEP;
                    let mut moved = tip.now + inertia + pull + weight + air;
                    moved = keep_length(head, moved, length, rest_tip);
                    for capsule in colliders(spring, &body, legs) {
                        moved = capsule.push(moved, joint.radius);
                    }
                    moved.y = moved.y.max(joint.radius);
                    moved = keep_length(head, moved, length, rest_tip);
                    tip = Tip { now: moved, before: tip.now };
                }
                // A broken value must not stick around.
                if !tip.now.is_finite() || !tip.before.is_finite() {
                    tip = Tip { now: rest_tip, before: rest_tip };
                }
                self.tips[slot] = tip;
                slot += 1;

                let swung = Quat::from_rotation_arc(
                    (styled * axis).normalize_or(Vec3::NEG_Y),
                    (tip.now - head).normalize_or(Vec3::NEG_Y),
                ) * styled;
                let local = (parent_rotation.inverse() * swung).normalize();
                turned[joint.node] = Some(local);
                world[joint.node] = parent * Mat4::from_scale_rotation_translation(node.scale, local, node.translation);
            }
        }

        // Carry the new rotations down to the bone tips and any attached nodes.
        for &i in order {
            if model.nodes[i].parent.is_some() {
                let node = &model.nodes[i];
                let rotation = turned[i];
                if rotation.is_none() && !model.below_spring[i] {
                    continue;
                }
                world[i] = parent_of(i, world)
                    * Mat4::from_scale_rotation_translation(node.scale, rotation.unwrap_or(node.rotation), node.translation);
            }
        }
    }

    #[cfg(test)]
    pub fn tip_positions(&self) -> Vec<Vec3> {
        self.tips.iter().map(|t| t.now).collect()
    }
}

fn colliders<'a>(spring: &'a Spring, body: &'a [Capsule], legs: &'a [Capsule]) -> impl Iterator<Item = &'a Capsule> {
    let legs = if spring.near_legs { legs } else { &[] };
    spring.colliders.iter().filter_map(|&c| body.get(c)).chain(legs)
}

fn keep_length(head: Vec3, tip: Vec3, length: f32, fallback: Vec3) -> Vec3 {
    head + (tip - head).normalize_or((fallback - head).normalize_or(Vec3::NEG_Y)) * length
}
