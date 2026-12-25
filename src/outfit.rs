//! The only clothes she has: three complete outfits, each its own model, built into the program.

use crate::vrm::Model;
use image::Rgba;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Outfit {
    Coat,
    Tracksuit,
    Skirt,
}

impl Outfit {
    pub const ALL: [Outfit; 3] = [Outfit::Coat, Outfit::Tracksuit, Outfit::Skirt];

    /// The tag the chat model uses to change into it.
    pub fn tag(self) -> &'static str {
        match self {
            Outfit::Coat => "coat",
            Outfit::Tracksuit => "tracksuit",
            Outfit::Skirt => "skirt",
        }
    }

    pub fn from_tag(tag: &str) -> Option<Outfit> {
        Outfit::ALL.into_iter().find(|o| o.tag() == tag)
    }

    pub fn label(self) -> &'static str {
        match self {
            Outfit::Coat => "Trench coat",
            Outfit::Tracksuit => "Tracksuit",
            Outfit::Skirt => "Top and skirt",
        }
    }

    fn bytes(self) -> &'static [u8] {
        match self {
            Outfit::Coat => include_bytes!("../ume.vrm"),
            Outfit::Tracksuit => include_bytes!("../ume_cloth2.vrm"),
            Outfit::Skirt => include_bytes!("../ume_cloth3.vrm"),
        }
    }

    pub fn load(self) -> anyhow::Result<Model> {
        let mut model = Model::parse(self.bytes())?;
        // The coat can part when she sits, so under it they reach well down the thigh.
        let length = if self == Outfit::Coat { 0.62 } else { 0.34 };
        paint_shorts(&mut model, length);
        Ok(model)
    }
}

const SHORTS: Rgba<u8> = Rgba([34, 40, 66, 255]);

/// Paints plain shorts onto the body texture, over the underwear it was authored with, so that
/// no pose, camera angle or swinging hem can show it.
/// `length` is how far down the thigh they reach, as a share of it.
fn paint_shorts(model: &mut Model, length: f32) {
    let bone = |name: &str| model.bones.get(name).map(|&n| model.rest_position(n).y);
    let (Some(hip), Some(knee)) = (bone("leftUpperLeg"), bone("leftLowerLeg")) else { return };
    let thigh = hip - knee;
    let (low, high) = (hip - length * thigh, hip + 0.22 * thigh);

    for p in &model.primitives {
        let material = &model.materials[p.material];
        let name = material.name.to_lowercase();
        if !(name.contains("body") && name.contains("skin")) {
            continue;
        }
        let Some(Some(texture)) = material.texture.and_then(|t| model.images.get_mut(t)) else { continue };
        let (w, h) = (texture.width() as f32, texture.height() as f32);
        for t in p.indices.chunks_exact(3) {
            let v = [t[0] as usize, t[1] as usize, t[2] as usize];
            let y = v.map(|i| p.positions[i].y);
            if y.iter().all(|&y| y < low) || y.iter().all(|&y| y > high) {
                continue;
            }
            let uv = v.map(|i| (p.uvs[i].x * w, p.uvs[i].y * h));
            let edge = |a: (f32, f32), b: (f32, f32), c: (f32, f32)| (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0);
            let area = edge(uv[0], uv[1], uv[2]);
            if area.abs() < 1e-6 {
                continue;
            }
            // A two-pixel margin keeps seams and mipmaps covered.
            let span = |f: fn(f32, f32) -> f32, get: fn((f32, f32)) -> f32| f(f(get(uv[0]), get(uv[1])), get(uv[2]));
            let x0 = (span(f32::min, |c| c.0) - 2.0).max(0.0) as u32;
            let x1 = (span(f32::max, |c| c.0) + 2.0).min(w - 1.0) as u32;
            let y0 = (span(f32::min, |c| c.1) - 2.0).max(0.0) as u32;
            let y1 = (span(f32::max, |c| c.1) + 2.0).min(h - 1.0) as u32;
            for py in y0..=y1 {
                for px in x0..=x1 {
                    let at = (px as f32 + 0.5, py as f32 + 0.5);
                    let b = [edge(uv[1], uv[2], at) / area, edge(uv[2], uv[0], at) / area];
                    let b = [b[0], b[1], 1.0 - b[0] - b[1]];
                    // Distance outside the triangle, in pixels, from the barycentric weights.
                    let outside = (0..3).any(|k| {
                        let (a, c) = (uv[(k + 1) % 3], uv[(k + 2) % 3]);
                        let side = ((c.0 - a.0).powi(2) + (c.1 - a.1).powi(2)).sqrt();
                        b[k] * area.abs() / side.max(1e-3) < -2.0
                    });
                    let height = b[0] * y[0] + b[1] * y[1] + b[2] * y[2];
                    if !outside && (low..=high).contains(&height) {
                        texture.put_pixel(px, py, SHORTS);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_outfit_loads_with_springs_faces_and_shorts() {
        for outfit in Outfit::ALL {
            let model = outfit.load().unwrap();
            assert!(model.springs.len() > 5, "{outfit:?} has swinging bones");
            for face in ["aa", "blink", "happy", "sad", "angry", "surprised", "Fcl_EYE_Close_L"] {
                assert!(model.expressions.contains_key(face), "{outfit:?} lacks {face}");
            }
            let painted = model.images.iter().flatten().any(|i| i.pixels().any(|p| *p == SHORTS));
            assert!(painted, "{outfit:?} has shorts");
        }
    }
}
