//! Minimal VRM (0.x and 1.0) loader: just what is needed to draw and animate the avatar.

use anyhow::{Context, Result, bail};
use glam::{Mat4, Quat, Vec2, Vec3};
use serde_json::Value;
use std::collections::HashMap;

pub struct Node {
    pub parent: Option<usize>,
    pub children: Vec<usize>,
    pub translation: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
}

pub struct Morph {
    pub positions: Vec<(u32, Vec3)>,
}

pub struct Primitive {
    pub mesh: usize,
    pub material: usize,
    pub positions: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    pub uvs: Vec<Vec2>,
    pub joints: Vec<[u16; 4]>,
    pub weights: Vec<[f32; 4]>,
    pub indices: Vec<u32>,
    pub morphs: Vec<Morph>,
    pub skin: Option<usize>,
    pub node: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum AlphaMode {
    Opaque,
    Mask,
    Blend,
}

pub struct Material {
    pub name: String,
    pub texture: Option<usize>,
    pub color: [f32; 4],
    pub shade: [f32; 3],
    pub alpha: AlphaMode,
    pub cutoff: f32,
    pub double_sided: bool,
}

pub struct Skin {
    pub joints: Vec<usize>,
    pub inverse_bind: Vec<Mat4>,
}

/// One morph target driven by an expression.
pub struct Bind {
    pub mesh: usize,
    pub target: usize,
    pub weight: f32,
}

pub struct SpringJoint {
    pub node: usize,
    pub stiffness: f32,
    /// Direction times strength.
    pub gravity: Vec3,
    pub drag: f32,
    pub radius: f32,
}

/// A chain of bones that swings.
pub struct Spring {
    pub joints: Vec<SpringJoint>,
    pub colliders: Vec<usize>,
    /// Coat and skirt chains also have to stay outside the legs.
    pub near_legs: bool,
}

pub struct Collider {
    pub node: usize,
    pub offset: Vec3,
    /// Second end of a capsule; `None` for a sphere.
    pub tail: Option<Vec3>,
    pub radius: f32,
}

pub struct Model {
    pub springs: Vec<Spring>,
    pub colliders: Vec<Collider>,
    /// Nodes that move because a spring bone above them does.
    pub below_spring: Vec<bool>,
    pub name: String,
    pub nodes: Vec<Node>,
    pub skins: Vec<Skin>,
    pub primitives: Vec<Primitive>,
    pub materials: Vec<Material>,
    /// Decoded textures, indexed by glTF image.
    pub images: Vec<Option<image::RgbaImage>>,
    /// VRM humanoid bone name -> node.
    pub bones: HashMap<String, usize>,
    /// Expression name (VRM 1.0 naming) -> morph binds.
    pub expressions: HashMap<String, Vec<Bind>>,
    /// VRM 0.x models face -Z and need turning round.
    pub faces_back: bool,
}

struct Gltf<'a> {
    json: Value,
    bin: &'a [u8],
}

fn idx(v: &Value) -> Option<usize> {
    v.as_u64().map(|n| n as usize)
}

fn floats<const N: usize>(v: &Value, default: [f32; N]) -> [f32; N] {
    let mut out = default;
    if let Some(a) = v.as_array() {
        for (o, x) in out.iter_mut().zip(a) {
            *o = x.as_f64().unwrap_or(0.0) as f32;
        }
    }
    out
}

impl Gltf<'_> {
    fn view(&self, i: usize) -> Result<(&[u8], Option<usize>)> {
        let v = &self.json["bufferViews"][i];
        let off = idx(&v["byteOffset"]).unwrap_or(0);
        let len = idx(&v["byteLength"]).context("bufferView without length")?;
        let data = self.bin.get(off..off.saturating_add(len)).context("bufferView out of range")?;
        Ok((data, idx(&v["byteStride"])))
    }

    /// Reads any accessor as rows of f32 (integers are converted, normalised ones scaled).
    fn accessor(&self, i: usize) -> Result<Vec<[f32; 16]>> {
        let a = &self.json["accessors"][i];
        let count = idx(&a["count"]).context("accessor without count")?;
        let width = match a["type"].as_str() {
            Some("SCALAR") => 1,
            Some("VEC2") => 2,
            Some("VEC3") => 3,
            Some("VEC4") => 4,
            Some("MAT4") => 16,
            t => bail!("unsupported accessor type {t:?}"),
        };
        let kind = idx(&a["componentType"]).context("accessor without componentType")?;
        let size = match kind {
            5120 | 5121 => 1,
            5122 | 5123 => 2,
            5125 | 5126 => 4,
            k => bail!("unsupported component type {k}"),
        };
        let normalized = a["normalized"].as_bool().unwrap_or(false);
        let read = |b: &[u8]| -> f32 {
            match kind {
                5120 => {
                    let x = b[0] as i8 as f32;
                    if normalized { (x / 127.0).max(-1.0) } else { x }
                }
                5121 => {
                    let x = b[0] as f32;
                    if normalized { x / 255.0 } else { x }
                }
                5122 => {
                    let x = i16::from_le_bytes([b[0], b[1]]) as f32;
                    if normalized { (x / 32767.0).max(-1.0) } else { x }
                }
                5123 => {
                    let x = u16::from_le_bytes([b[0], b[1]]) as f32;
                    if normalized { x / 65535.0 } else { x }
                }
                5125 => u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f32,
                _ => f32::from_le_bytes([b[0], b[1], b[2], b[3]]),
            }
        };
        let mut out = vec![[0.0f32; 16]; count];
        let element = width * size;

        if let Some(view) = idx(&a["bufferView"]) {
            let (data, stride) = self.view(view)?;
            let stride = stride.unwrap_or(element);
            let base = idx(&a["byteOffset"]).unwrap_or(0);
            for (row, o) in out.iter_mut().enumerate() {
                let start = base + row * stride;
                let src = data.get(start..start + element).context("accessor out of range")?;
                for c in 0..width {
                    o[c] = read(&src[c * size..]);
                }
            }
        }

        // Sparse accessors are common for morph targets.
        if let Some(sparse) = a.get("sparse") {
            let n = idx(&sparse["count"]).context("sparse without count")?;
            let iv = idx(&sparse["indices"]["bufferView"]).context("sparse indices")?;
            let (idata, _) = self.view(iv)?;
            let ioff = idx(&sparse["indices"]["byteOffset"]).unwrap_or(0);
            let ikind = idx(&sparse["indices"]["componentType"]).context("sparse index type")?;
            let isize = match ikind {
                5121 => 1,
                5123 => 2,
                _ => 4,
            };
            let vv = idx(&sparse["values"]["bufferView"]).context("sparse values")?;
            let (vdata, _) = self.view(vv)?;
            let voff = idx(&sparse["values"]["byteOffset"]).unwrap_or(0);
            for s in 0..n {
                let at = ioff + s * isize;
                let b = idata.get(at..at + isize).context("sparse index out of range")?;
                let target = match isize {
                    1 => b[0] as usize,
                    2 => u16::from_le_bytes([b[0], b[1]]) as usize,
                    _ => u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize,
                };
                let at = voff + s * element;
                let src = vdata.get(at..at + element).context("sparse value out of range")?;
                let row = out.get_mut(target).context("sparse target out of range")?;
                for c in 0..width {
                    row[c] = read(&src[c * size..]);
                }
            }
        }
        Ok(out)
    }

    fn vec3s(&self, i: usize) -> Result<Vec<Vec3>> {
        Ok(self.accessor(i)?.iter().map(|r| Vec3::new(r[0], r[1], r[2])).collect())
    }
}

impl Model {
    pub fn parse(file: &[u8]) -> Result<Self> {
        if file.len() < 20 || &file[0..4] != b"glTF" {
            bail!("not a binary glTF / VRM file");
        }
        let word = |at: usize| u32::from_le_bytes(file[at..at + 4].try_into().unwrap()) as usize;
        let json_len = word(12);
        let json_end = 20usize.saturating_add(json_len);
        let json: Value = serde_json::from_slice(file.get(20..json_end).context("truncated JSON chunk")?)?;
        let bin = file.get(json_end + 8..).context("missing binary chunk")?;
        let g = Gltf { json, bin };
        let j = &g.json;
        let list = |key: &str| j[key].as_array().map(Vec::as_slice).unwrap_or(&[]);

        let mut nodes: Vec<Node> = list("nodes")
            .iter()
            .map(|n| {
                let (scale, rotation, translation) = match n.get("matrix") {
                    Some(m) => Mat4::from_cols_array(&floats::<16>(m, Mat4::IDENTITY.to_cols_array()))
                        .to_scale_rotation_translation(),
                    None => (
                        Vec3::from(floats(&n["scale"], [1.0; 3])),
                        Quat::from_array(floats(&n["rotation"], [0.0, 0.0, 0.0, 1.0])),
                        Vec3::from(floats(&n["translation"], [0.0; 3])),
                    ),
                };
                let children = n["children"].as_array().into_iter().flatten().filter_map(idx).collect();
                Node { parent: None, children, translation, rotation, scale }
            })
            .collect();
        for p in 0..nodes.len() {
            for c in nodes[p].children.clone() {
                nodes.get_mut(c).context("bad child index")?.parent = Some(p);
            }
        }

        let mut skins = Vec::new();
        for s in list("skins") {
            let joints: Vec<usize> = s["joints"].as_array().into_iter().flatten().filter_map(idx).collect();
            let inverse_bind = match idx(&s["inverseBindMatrices"]) {
                Some(a) => g.accessor(a)?.iter().map(Mat4::from_cols_array).collect(),
                None => vec![Mat4::IDENTITY; joints.len()],
            };
            if inverse_bind.len() < joints.len() || joints.iter().any(|&n| n >= nodes.len()) {
                bail!("malformed skin");
            }
            skins.push(Skin { joints, inverse_bind });
        }

        let mut materials = Vec::new();
        for m in list("materials") {
            let pbr = &m["pbrMetallicRoughness"];
            let texture = idx(&pbr["baseColorTexture"]["index"]).and_then(|t| idx(&j["textures"][t]["source"]));
            let color = floats(&pbr["baseColorFactor"], [1.0; 4]);
            let mtoon = &m["extensions"]["VRMC_materials_mtoon"];
            materials.push(Material {
                name: m["name"].as_str().unwrap_or("material").to_string(),
                texture,
                color,
                shade: floats(&mtoon["shadeColorFactor"], [0.82, 0.76, 0.78]),
                alpha: match m["alphaMode"].as_str() {
                    Some("MASK") => AlphaMode::Mask,
                    Some("BLEND") => AlphaMode::Blend,
                    _ => AlphaMode::Opaque,
                },
                cutoff: m["alphaCutoff"].as_f64().unwrap_or(0.5) as f32,
                double_sided: m["doubleSided"].as_bool().unwrap_or(false),
            });
        }
        // Fallback for primitives without a material.
        materials.push(Material {
            name: "default".into(),
            texture: None,
            color: [0.8, 0.8, 0.8, 1.0],
            shade: [0.8; 3],
            alpha: AlphaMode::Opaque,
            cutoff: 0.5,
            double_sided: true,
        });

        let images = list("images")
            .iter()
            .map(|im| {
                let (data, _) = g.view(idx(&im["bufferView"])?).ok()?;
                image::load_from_memory(data).ok().map(|i| i.to_rgba8())
            })
            .collect();

        let mut primitives = Vec::new();
        for (node_id, n) in list("nodes").iter().enumerate() {
            let Some(mesh_id) = idx(&n["mesh"]) else { continue };
            let skin = idx(&n["skin"]).filter(|&s| s < skins.len());
            for p in j["meshes"][mesh_id]["primitives"].as_array().into_iter().flatten() {
                if p["mode"].as_u64().unwrap_or(4) != 4 {
                    continue;
                }
                let at = &p["attributes"];
                let positions = g.vec3s(idx(&at["POSITION"]).context("primitive without positions")?)?;
                let count = positions.len();
                let normals = match idx(&at["NORMAL"]) {
                    Some(a) => g.vec3s(a)?,
                    None => vec![Vec3::Z; count],
                };
                let uvs = match idx(&at["TEXCOORD_0"]) {
                    Some(a) => g.accessor(a)?.iter().map(|r| Vec2::new(r[0], r[1])).collect(),
                    None => vec![Vec2::ZERO; count],
                };
                let joints = match idx(&at["JOINTS_0"]) {
                    Some(a) => g.accessor(a)?.iter().map(|r| [r[0] as u16, r[1] as u16, r[2] as u16, r[3] as u16]).collect(),
                    None => vec![[0; 4]; count],
                };
                let weights = match idx(&at["WEIGHTS_0"]) {
                    Some(a) => g.accessor(a)?.iter().map(|r| [r[0], r[1], r[2], r[3]]).collect(),
                    None => vec![[0.0; 4]; count],
                };
                let indices: Vec<u32> = match idx(&p["indices"]) {
                    Some(a) => g.accessor(a)?.iter().map(|r| r[0] as u32).collect(),
                    None => (0..count as u32).collect(),
                };
                if normals.len() != count
                    || uvs.len() != count
                    || joints.len() != count
                    || weights.len() != count
                    || indices.iter().any(|&i| i as usize >= count)
                {
                    bail!("inconsistent mesh data");
                }
                let mut morphs = Vec::new();
                for t in p["targets"].as_array().into_iter().flatten() {
                    let deltas = match idx(&t["POSITION"]) {
                        Some(a) => g.vec3s(a)?,
                        None => Vec::new(),
                    };
                    morphs.push(Morph {
                        positions: deltas
                            .into_iter()
                            .enumerate()
                            .take(count)
                            .filter(|(_, d)| d.length_squared() > 1e-12)
                            .map(|(i, d)| (i as u32, d))
                            .collect(),
                    });
                }
                let material = idx(&p["material"]).filter(|&m| m + 1 < materials.len()).unwrap_or(materials.len() - 1);
                primitives.push(Primitive {
                    mesh: mesh_id,
                    material,
                    positions,
                    normals,
                    uvs,
                    joints,
                    weights,
                    indices,
                    morphs,
                    skin,
                    node: node_id,
                });
            }
        }

        let v1 = &j["extensions"]["VRMC_vrm"];
        let v0 = &j["extensions"]["VRM"];
        let mut bones = HashMap::new();
        let mut expressions: HashMap<String, Vec<Bind>> = HashMap::new();
        let name;
        if v1.is_object() {
            name = v1["meta"]["name"].as_str().unwrap_or("").to_string();
            for (bone, v) in v1["humanoid"]["humanBones"].as_object().into_iter().flatten() {
                if let Some(n) = idx(&v["node"]) {
                    bones.insert(bone.clone(), n);
                }
            }
            for (expr, v) in v1["expressions"]["preset"].as_object().into_iter().flatten() {
                let binds = v["morphTargetBinds"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|b| {
                        let mesh = idx(&j["nodes"][idx(&b["node"])?]["mesh"])?;
                        Some(Bind { mesh, target: idx(&b["index"])?, weight: b["weight"].as_f64().unwrap_or(1.0) as f32 })
                    })
                    .collect();
                expressions.insert(expr.clone(), binds);
            }
        } else if v0.is_object() {
            name = v0["meta"]["title"].as_str().unwrap_or("").to_string();
            for b in v0["humanoid"]["humanBones"].as_array().into_iter().flatten() {
                if let (Some(bone), Some(n)) = (b["bone"].as_str(), idx(&b["node"])) {
                    bones.insert(bone.to_string(), n);
                }
            }
            for group in v0["blendShapeMaster"]["blendShapeGroups"].as_array().into_iter().flatten() {
                let preset = match group["presetName"].as_str().unwrap_or("") {
                    "a" => "aa",
                    "i" => "ih",
                    "u" => "ou",
                    "e" => "ee",
                    "o" => "oh",
                    "joy" => "happy",
                    "sorrow" => "sad",
                    "fun" => "relaxed",
                    other => other,
                };
                let binds = group["binds"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|b| {
                        Some(Bind {
                            mesh: idx(&b["mesh"])?,
                            target: idx(&b["index"])?,
                            weight: b["weight"].as_f64().unwrap_or(100.0) as f32 / 100.0,
                        })
                    })
                    .collect();
                expressions.insert(preset.to_string(), binds);
            }
        } else {
            bail!("this glTF file has no VRM extension");
        }
        bones.retain(|_, n| *n < nodes.len());

        let spring_bone = &j["extensions"]["VRMC_springBone"];
        let number = |v: &Value, or: f64| v.as_f64().unwrap_or(or) as f32;
        let colliders: Vec<Collider> = spring_bone["colliders"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|c| {
                let capsule = c["shape"].get("capsule");
                let shape = capsule.unwrap_or(&c["shape"]["sphere"]);
                Collider {
                    node: idx(&c["node"]).filter(|&n| n < nodes.len()).unwrap_or(0),
                    offset: Vec3::from(floats(&shape["offset"], [0.0; 3])),
                    tail: capsule.map(|s| Vec3::from(floats(&s["tail"], [0.0; 3]))),
                    radius: number(&shape["radius"], 0.0),
                }
            })
            .collect();
        let node_name = |n: usize| j["nodes"][n]["name"].as_str().unwrap_or("").to_lowercase();
        let mut springs = Vec::new();
        for s in spring_bone["springs"].as_array().into_iter().flatten() {
            let joints: Vec<SpringJoint> = s["joints"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|joint| {
                    let gravity = Vec3::from(floats(&joint["gravityDir"], [0.0, -1.0, 0.0]));
                    Some(SpringJoint {
                        node: idx(&joint["node"]).filter(|&n| n < nodes.len())?,
                        stiffness: number(&joint["stiffness"], 1.0),
                        gravity: gravity * number(&joint["gravityPower"], 0.0),
                        drag: number(&joint["dragForce"], 0.5),
                        radius: number(&joint["hitRadius"], 0.0),
                    })
                })
                .collect();
            // Only hair and clothing are simulated; chest chains stay still.
            if joints.len() < 2 || joints.iter().any(|x| node_name(x.node).contains("bust")) {
                continue;
            }
            let near_legs = joints.iter().any(|x| {
                let n = node_name(x.node);
                n.contains("skirt") || n.contains("coat")
            });
            let groups = s["colliderGroups"].as_array().into_iter().flatten().filter_map(idx);
            let used = groups
                .flat_map(|g| spring_bone["colliderGroups"][g]["colliders"].as_array().into_iter().flatten())
                .filter_map(idx)
                .collect();
            springs.push(Spring { joints, colliders: used, near_legs });
        }
        let mut below_spring = vec![false; nodes.len()];
        let mut pending: Vec<usize> = springs.iter().flat_map(|s| s.joints.iter().map(|x| x.node)).collect();
        while let Some(n) = pending.pop() {
            for &c in &nodes[n].children {
                if !std::mem::replace(&mut below_spring[c], true) {
                    pending.push(c);
                }
            }
        }

        if primitives.is_empty() {
            bail!("the model has no triangle meshes");
        }
        Ok(Model {
            springs,
            colliders,
            below_spring,
            name,
            nodes,
            skins,
            primitives,
            materials,
            images,
            bones,
            expressions,
            faces_back: !v1.is_object(),
        })
    }
}
