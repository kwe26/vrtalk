//! The only clothes she has: complete outfits, each its own model, built into the program. The simple
//! one is there only if its file was present when the program was built.

use crate::vrm::Model;
use image::{Rgba, RgbaImage};
use std::sync::OnceLock;

// `SIMPLE`: ume_simple_outfit.vrm, or None without that file.
include!(concat!(env!("OUT_DIR"), "/simple_outfit.rs"));

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Outfit {
    Coat,
    Tracksuit,
    Skirt,
    Simple,
}

impl Outfit {
    /// The outfits in this build.
    pub fn all() -> impl Iterator<Item = Outfit> {
        [Outfit::Coat, Outfit::Tracksuit, Outfit::Skirt, Outfit::Simple]
            .into_iter()
            .filter(|&o| o != Outfit::Simple || SIMPLE.is_some())
    }

    /// The tag the chat model uses to change into it.
    pub fn tag(self) -> &'static str {
        match self {
            Outfit::Coat => "coat",
            Outfit::Tracksuit => "tracksuit",
            Outfit::Skirt => "skirt",
            Outfit::Simple => "simple",
        }
    }

    pub fn from_tag(tag: &str) -> Option<Outfit> {
        Outfit::all().find(|o| o.tag() == tag)
    }

    /// How the chat model is told about it.
    pub fn about(self) -> &'static str {
        match self {
            Outfit::Coat => "trench coat",
            Outfit::Tracksuit => "sporty tracksuit",
            Outfit::Skirt => "white top and pleated skirt",
            Outfit::Simple => "simple white sleeveless dress",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Outfit::Coat => "Trench coat",
            Outfit::Tracksuit => "Tracksuit",
            Outfit::Skirt => "Top and skirt",
            Outfit::Simple => "Simple outfit",
        }
    }

    /// The outfit whose skin colour all of them get.
    fn with_her_skin() -> Outfit {
        if SIMPLE.is_some() { Outfit::Simple } else { Outfit::Coat }
    }

    fn bytes(self) -> &'static [u8] {
        match self {
            Outfit::Coat => include_bytes!("../ume.vrm"),
            Outfit::Tracksuit => include_bytes!("../ume_cloth2.vrm"),
            Outfit::Skirt => include_bytes!("../ume_cloth3.vrm"),
            Outfit::Simple => SIMPLE.unwrap_or_default(),
        }
    }

    pub fn load(self) -> anyhow::Result<Model> {
        let mut model = Model::parse(self.bytes())?;
        let whose = Outfit::with_her_skin();
        if self == whose {
            SKIN.get_or_init(|| Skin::of(&model));
        } else {
            if SKIN.get().is_none() {
                let other = Model::parse(whose.bytes())?;
                SKIN.get_or_init(|| Skin::of(&other));
            }
            if let Some(skin) = SKIN.get() {
                skin.give_to(&mut model);
            }
        }
        // The coat can part when she sits, so under it they reach well down the thigh.
        let length = if self == Outfit::Coat { 0.62 } else { 0.34 };
        paint_shorts(&mut model, length);
        Ok(model)
    }
}

/// Her skin as one of the models has it, for all of them: each came with a colour of its own.
struct Skin {
    /// Face and body: the shadow colour and the texture.
    parts: [Option<([f32; 3], RgbaImage)>; 2],
}

static SKIN: OnceLock<Skin> = OnceLock::new();

/// Which part of her skin a material is, if any.
fn skin_part(name: &str) -> Option<usize> {
    let name = name.to_lowercase();
    if !name.contains("skin") {
        return None;
    }
    if name.contains("body") { Some(1) } else { name.contains("face").then_some(0) }
}

impl Skin {
    fn of(model: &Model) -> Skin {
        Skin {
            parts: [0, 1].map(|part| {
                let material = model.materials.iter().find(|m| skin_part(&m.name) == Some(part))?;
                Some((material.shade, model.images.get(material.texture?)?.clone()?))
            }),
        }
    }

    /// Colours the skin of another model, whose textures are laid out the same. Only the colour is
    /// taken: each model has its own see-through parts, where its clothes hide the skin. Socks and
    /// the like are painted on the body texture too; they stay.
    fn give_to(&self, model: &mut Model) {
        for material in &mut model.materials {
            let Some(part) = skin_part(&material.name) else { continue };
            let Some((shade, skin)) = &self.parts[part] else { continue };
            let Some(Some(texture)) = material.texture.and_then(|t| model.images.get_mut(t)) else { continue };
            if texture.dimensions() != skin.dimensions() {
                continue;
            }
            material.shade = *shade;
            // The flat colour that some of the models have for skin. The others are painted in full,
            // underwear included, exactly like each other.
            const FLAT: [f32; 3] = [250.0, 235.0, 223.0];
            let flat = texture.pixels().filter(|p| (0..3).all(|i| (p[i] as f32 - FLAT[i]).abs() < 2.0)).count();
            let whole = part == 0 || flat * 3 < texture.pixels().len();
            for (to, from) in texture.pixels_mut().zip(skin.pixels()) {
                let away = (0..3).map(|i| (to[i] as f32 - FLAT[i]).abs()).fold(0.0, f32::max);
                let share = if whole { 1.0 } else { (1.0 - (away - 4.0) / 8.0).clamp(0.0, 1.0) };
                // Where the other has underwear there is no skin to take.
                if whole || from[0] > 200 {
                    (0..3).for_each(|i| to[i] = (to[i] as f32 + (from[i] as f32 - to[i] as f32) * share).round() as u8);
                }
            }
        }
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
        for outfit in Outfit::all() {
            let model = outfit.load().unwrap();
            assert!(model.springs.len() > 5, "{outfit:?} has swinging bones");
            for face in ["aa", "blink", "happy", "sad", "angry", "surprised", "Fcl_EYE_Close_L"] {
                assert!(model.expressions.contains_key(face), "{outfit:?} lacks {face}");
            }
            let painted = model.images.iter().flatten().any(|i| i.pixels().any(|p| *p == SHORTS));
            assert!(painted, "{outfit:?} has shorts");
        }
    }

    #[test]
    fn her_skin_is_the_same_in_every_outfit() {
        let skin = |outfit: Outfit| {
            let model = outfit.load().unwrap();
            [0, 1].map(|part| {
                let material = model.materials.iter().find(|m| skin_part(&m.name) == Some(part)).unwrap();
                (material.shade, model.images[material.texture.unwrap()].clone().unwrap())
            })
        };
        let hers = skin(Outfit::with_her_skin());
        for outfit in Outfit::all() {
            let other = skin(outfit);
            assert!(other[0] == hers[0], "{outfit:?} has her face");
            assert_eq!(other[1].0, hers[1].0, "{outfit:?} shades the body the same");
            // Her arms must not vanish with another model's hidden parts.
            let raw = Model::parse(outfit.bytes()).unwrap();
            let body = raw.materials.iter().find(|m| skin_part(&m.name) == Some(1)).unwrap();
            let raw = raw.images[body.texture.unwrap()].as_ref().unwrap();
            let same = raw.pixels().zip(other[1].1.pixels()).all(|(a, b)| a[3] == b[3] || *b == SHORTS);
            assert!(same, "{outfit:?} shows and hides the same skin as before");
            // The front of the thighs and the arms, below and beside any clothes.
            for (x, y) in [(200, 500), (1800, 500), (200, 1300), (1800, 1300)] {
                let color = |i: &RgbaImage| i.get_pixel(x, y).0[..3].to_vec();
                assert_eq!(color(&other[1].1), color(&hers[1].1), "{outfit:?} at {x},{y}");
            }
        }
    }
}
