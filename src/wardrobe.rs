//! Which clothes the model has and what she is currently doing with them.
//!
//! Only accessories and small extra layers can be taken off. The main garments always stay on
//! (they can still be recoloured), so no request can leave the avatar in her underwear.

use crate::vrm::Model;
use serde_json::{Value, json};

#[derive(Clone, Copy, Default)]
pub struct Look {
    pub hidden: bool,
    pub tint: Option<[f32; 3]>,
}

pub struct Garment {
    pub id: String,
    pub material: usize,
    pub removable: bool,
    pub area: String,
    pub worn: bool,
    pub color: Option<(String, [f32; 3])>,
}

#[derive(Default)]
pub struct Wardrobe {
    pub garments: Vec<Garment>,
    materials: usize,
}

pub const COLORS: [(&str, [u8; 3]); 14] = [
    ("red", [200, 40, 55]),
    ("pink", [255, 140, 180]),
    ("orange", [240, 130, 40]),
    ("yellow", [245, 210, 70]),
    ("green", [60, 150, 90]),
    ("teal", [40, 150, 150]),
    ("sky blue", [110, 185, 240]),
    ("blue", [50, 90, 190]),
    ("navy", [35, 45, 95]),
    ("purple", [125, 70, 170]),
    ("maroon", [125, 30, 50]),
    ("brown", [135, 90, 60]),
    ("black", [45, 45, 52]),
    ("white", [245, 245, 248]),
];

pub fn parse_color(s: &str) -> Option<[f32; 3]> {
    let s = s.trim().to_lowercase();
    let rgb = if let Some((_, rgb)) = COLORS.iter().find(|(n, _)| *n == s) {
        *rgb
    } else {
        let hex = s.strip_prefix('#')?;
        if hex.len() != 6 || !hex.is_ascii() {
            return None;
        }
        let part = |i| u8::from_str_radix(&hex[i..i + 2], 16).ok();
        [part(0)?, part(2)?, part(4)?]
    };
    Some(rgb.map(|c| c as f32 / 255.0))
}

const CLOTH_WORDS: [&str; 14] = [
    "cloth", "tops", "bottoms", "onepiece", "shirt", "skirt", "dress", "jacket", "coat", "pants", "shoes", "socks",
    "tie", "accessory",
];

fn is_cloth(material: &str) -> bool {
    material
        .to_lowercase()
        .split(|c: char| !c.is_ascii_alphabetic())
        .any(|w| CLOTH_WORDS.contains(&w))
}

/// "N00_001_02_Accessory_Tie_01_CLOTH (Instance)" -> "tie"
fn short_name(material: &str) -> String {
    let base = material.split(" (").next().unwrap_or(material);
    base.split('_')
        .filter(|w| w.len() > 2 && w.chars().all(|c| c.is_ascii_alphabetic()) && *w != "CLOTH")
        .next_back()
        .unwrap_or("garment")
        .to_lowercase()
}

fn region(height: f32) -> &'static str {
    match height {
        h if h > 0.84 => "head",
        h if h > 0.77 => "neck",
        h if h > 0.66 => "chest",
        h if h > 0.55 => "waist",
        h if h > 0.45 => "hips",
        h if h > 0.30 => "thighs",
        h if h > 0.15 => "knees",
        _ => "feet",
    }
}

impl Wardrobe {
    /// A locked coat and a removable tie.
    #[cfg(test)]
    pub fn test_fixture() -> Self {
        let garment = |id: &str, material, removable| Garment {
            id: id.into(),
            material,
            removable,
            area: "chest".into(),
            worn: true,
            color: None,
        };
        Wardrobe { garments: vec![garment("coat", 0, false), garment("tie", 1, true)], materials: 2 }
    }

    pub fn from_model(model: &Model) -> Self {
        let top = model
            .primitives
            .iter()
            .flat_map(|p| p.positions.iter().map(|v| v.y))
            .fold(f32::EPSILON, f32::max);

        // (material, triangles, lowest, highest)
        let mut found: Vec<(usize, usize, f32, f32)> = Vec::new();
        for p in &model.primitives {
            if !is_cloth(&model.materials[p.material].name) {
                continue;
            }
            let (mut lo, mut hi) = (f32::MAX, f32::MIN);
            for &i in &p.indices {
                let y = p.positions[i as usize].y;
                lo = lo.min(y);
                hi = hi.max(y);
            }
            match found.iter_mut().find(|f| f.0 == p.material) {
                Some(f) => {
                    f.1 += p.indices.len() / 3;
                    f.2 = f.2.min(lo);
                    f.3 = f.3.max(hi);
                }
                None => found.push((p.material, p.indices.len() / 3, lo, hi)),
            }
        }

        let biggest = found.iter().map(|f| f.1).max().unwrap_or(0);
        let mut garments: Vec<Garment> = Vec::new();
        for (material, triangles, lo, hi) in found {
            let name = &model.materials[material].name;
            let base = short_name(name);
            let mut id = base.clone();
            let mut n = 2;
            while garments.iter().any(|g| g.id == id) {
                id = format!("{base}{n}");
                n += 1;
            }
            let (upper, lower) = (region(hi / top), region(lo / top));
            let area = if upper == lower { upper.to_string() } else { format!("{upper} to {lower}") };
            let accessory = name.to_lowercase().contains("accessory");
            let removable = triangles < biggest && (accessory || triangles * 4 < biggest);
            garments.push(Garment { id, material, removable, area, worn: true, color: None });
        }
        Wardrobe { garments, materials: model.materials.len() }
    }

    /// Render settings, indexed by material.
    pub fn looks(&self) -> Vec<Look> {
        let mut looks = vec![Look::default(); self.materials];
        for g in &self.garments {
            looks[g.material] = Look { hidden: !g.worn, tint: g.color.as_ref().map(|c| c.1) };
        }
        looks
    }

    pub fn describe(&self) -> String {
        if self.garments.is_empty() {
            return "This model has no separately controllable clothes.".into();
        }
        self.garments
            .iter()
            .map(|g| {
                format!(
                    "- {} (covers {}): {}, colour {}, {}",
                    g.id,
                    g.area,
                    if g.worn { "worn" } else { "taken off" },
                    g.color.as_ref().map_or("original", |c| c.0.as_str()),
                    if g.removable { "can be taken off" } else { "always stays on" },
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// The function the chat model can call.
    pub fn tool(&self) -> Value {
        let mut ids: Vec<&str> = self.garments.iter().map(|g| g.id.as_str()).collect();
        ids.push("all");
        let colors: Vec<&str> = COLORS.iter().map(|c| c.0).collect();
        json!({
            "type": "function",
            "function": {
                "name": "change_outfit",
                "description": "Change your own clothes. Call it whenever you decide to, or are asked to, change your outfit.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "garment": { "type": "string", "enum": ids },
                        "action": { "type": "string", "enum": ["wear", "take_off", "recolor", "original_color"] },
                        "color": { "type": "string", "description": format!("For recolor: one of {} or #rrggbb", colors.join(", ")) }
                    },
                    "required": ["garment", "action"]
                }
            }
        })
    }

    /// Applies a tool call; the returned text goes back to the model as the tool result.
    pub fn apply(&mut self, arguments: &str) -> String {
        let args: Value = match serde_json::from_str(arguments) {
            Ok(v) => v,
            Err(_) => return "Error: arguments were not valid JSON.".into(),
        };
        let garment = args["garment"].as_str().unwrap_or("");
        let action = args["action"].as_str().unwrap_or("");
        let color_name = args["color"].as_str().unwrap_or("").to_string();
        let color = parse_color(&color_name);
        if action == "recolor" && color.is_none() {
            return format!("Error: unknown colour '{color_name}'.");
        }
        if !["wear", "take_off", "recolor", "original_color"].contains(&action) {
            return format!("Error: unknown action '{action}'.");
        }
        let all = garment == "all";
        let mut done = Vec::new();
        let mut refused = Vec::new();
        for g in self.garments.iter_mut().filter(|g| all || g.id == garment) {
            match action {
                "wear" => g.worn = true,
                "take_off" if !g.removable => {
                    refused.push(g.id.clone());
                    continue;
                }
                "take_off" => g.worn = false,
                "recolor" => g.color = color.map(|c| (color_name.clone(), c)),
                _ => g.color = None,
            }
            done.push(g.id.clone());
        }
        match (done.is_empty(), refused.is_empty()) {
            (true, true) => format!("Error: there is no garment called '{garment}'."),
            (true, false) => format!("Not done: {} always stays on.", refused.join(", ")),
            (false, true) => format!("Done: {action} {}.", done.join(", ")),
            (false, false) => format!("Done: {action} {}. {} always stays on.", done.join(", "), refused.join(", ")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn main_garment_cannot_be_removed() {
        let mut w = Wardrobe::test_fixture();
        w.apply(r#"{"garment":"all","action":"take_off"}"#);
        assert!(w.garments[0].worn);
        assert!(!w.garments[1].worn);
    }

    #[test]
    fn recolor_and_reset() {
        let mut w = Wardrobe::test_fixture();
        assert!(w.apply(r##"{"garment":"coat","action":"recolor","color":"#ff0000"}"##).starts_with("Done"));
        assert_eq!(w.looks()[0].tint, Some([1.0, 0.0, 0.0]));
        w.apply(r#"{"garment":"coat","action":"original_color"}"#);
        assert!(w.looks()[0].tint.is_none());
    }

    #[test]
    fn bad_input_is_reported() {
        let mut w = Wardrobe::test_fixture();
        assert!(w.apply("nope").starts_with("Error"));
        assert!(w.apply(r#"{"garment":"hat","action":"wear"}"#).starts_with("Error"));
        assert!(w.apply(r#"{"garment":"tie","action":"recolor","color":"plaid"}"#).starts_with("Error"));
        assert!(parse_color("#éééé").is_none());
    }

    #[test]
    fn material_names() {
        assert_eq!(short_name("N00_001_02_Accessory_Tie_01_CLOTH (Instance)"), "tie");
        assert_eq!(short_name("N00_007_03_Tops_01_CLOTH (Instance)"), "tops");
        assert!(is_cloth("N00_010_01_Onepiece_00_CLOTH (Instance)"));
        assert!(!is_cloth("N00_000_00_Body_00_SKIN (Instance)"));
    }
}
