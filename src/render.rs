//! OpenGL drawing of the avatar inside an egui paint callback.

use crate::avatar::Vertex;
use crate::vrm::{AlphaMode, Model};
use crate::wardrobe::Look;
use eframe::glow::{self, HasContext};
use glam::Mat4;

const VERTEX_SHADER: &str = r#"
uniform mat4 u_view_proj;
layout(location = 0) in vec3 a_position;
layout(location = 1) in vec3 a_normal;
layout(location = 2) in vec2 a_uv;
out vec3 v_normal;
out vec2 v_uv;
out vec3 v_position;
void main() {
    v_position = a_position;
    v_normal = a_normal;
    v_uv = a_uv;
    gl_Position = u_view_proj * vec4(a_position, 1.0);
}
"#;

const FRAGMENT_SHADER: &str = r#"
precision highp float;
uniform sampler2D u_texture;
uniform vec4 u_color;
uniform vec3 u_shade;
uniform vec3 u_tint;
uniform float u_tinted;
uniform float u_cutoff;
uniform float u_blend;
in vec3 v_normal;
in vec2 v_uv;
in vec3 v_position;
uniform float u_blush;
uniform vec3 u_cheek_left;
uniform vec3 u_cheek_right;
out vec4 o_color;
void main() {
    vec4 c = texture(u_texture, v_uv) * u_color;
    if (c.a < u_cutoff) discard;
    if (u_tinted > 0.5) {
        float grey = dot(c.rgb, vec3(0.299, 0.587, 0.114));
        c.rgb = clamp(u_tint * grey * 1.18, 0.0, 1.0);
    }
    float light = dot(normalize(v_normal), normalize(vec3(0.3, 0.45, 0.85)));
    float lit = smoothstep(-0.15, 0.25, light);
    c.rgb *= mix(mix(u_shade, vec3(1.0), 0.45), vec3(1.0), lit);
    if (u_blush > 0.0) {
        float d = min(distance(v_position, u_cheek_left), distance(v_position, u_cheek_right));
        c.rgb = mix(c.rgb, vec3(1.0, 0.45, 0.5), u_blush * 0.55 * smoothstep(0.032, 0.004, d));
    }
    o_color = vec4(c.rgb, u_blend > 0.5 ? c.a : 1.0);
}
"#;

struct Mesh {
    vao: glow::VertexArray,
    vbo: glow::Buffer,
    ebo: glow::Buffer,
    count: i32,
    material: usize,
}

/// Pink cheeks: how strong, and where (world space).
#[derive(Clone, Copy, Default)]
pub struct Blush {
    pub amount: f32,
    pub cheeks: [[f32; 3]; 2],
}

struct Draw {
    face_skin: bool,
    color: [f32; 4],
    shade: [f32; 3],
    alpha: AlphaMode,
    cutoff: f32,
    double_sided: bool,
    texture: Option<usize>,
}

pub struct Renderer {
    program: glow::Program,
    meshes: Vec<Mesh>,
    materials: Vec<Draw>,
    textures: Vec<Option<glow::Texture>>,
    white: glow::Texture,
}

unsafe fn texture(gl: &glow::Context, w: u32, h: u32, data: &[u8]) -> Result<glow::Texture, String> {
    unsafe {
        let t = gl.create_texture()?;
        gl.bind_texture(glow::TEXTURE_2D, Some(t));
        gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
        gl.tex_image_2d(
            glow::TEXTURE_2D,
            0,
            glow::RGBA8 as i32,
            w as i32,
            h as i32,
            0,
            glow::RGBA,
            glow::UNSIGNED_BYTE,
            glow::PixelUnpackData::Slice(Some(data)),
        );
        gl.generate_mipmap(glow::TEXTURE_2D);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::LINEAR_MIPMAP_LINEAR as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::LINEAR as i32);
        Ok(t)
    }
}

unsafe fn compile(gl: &glow::Context) -> Result<glow::Program, String> {
    unsafe {
        let header = if gl.version().is_embedded { "#version 300 es\n" } else { "#version 330\n" };
        let program = gl.create_program()?;
        let mut shaders = Vec::new();
        for (kind, source) in [(glow::VERTEX_SHADER, VERTEX_SHADER), (glow::FRAGMENT_SHADER, FRAGMENT_SHADER)] {
            let shader = gl.create_shader(kind)?;
            gl.shader_source(shader, &format!("{header}{source}"));
            gl.compile_shader(shader);
            if !gl.get_shader_compile_status(shader) {
                return Err(gl.get_shader_info_log(shader));
            }
            gl.attach_shader(program, shader);
            shaders.push(shader);
        }
        gl.link_program(program);
        for s in shaders {
            gl.detach_shader(program, s);
            gl.delete_shader(s);
        }
        if !gl.get_program_link_status(program) {
            return Err(gl.get_program_info_log(program));
        }
        Ok(program)
    }
}

impl Renderer {
    pub fn new(gl: &glow::Context, model: &Model) -> Result<Self, String> {
        unsafe {
            let program = compile(gl)?;
            let white = texture(gl, 1, 1, &[255; 4])?;
            let limit = gl.get_parameter_i32(glow::MAX_TEXTURE_SIZE) as u32;
            let mut textures = Vec::new();
            for (i, img) in model.images.iter().enumerate() {
                let used = model.materials.iter().any(|m| m.texture == Some(i));
                textures.push(match img {
                    Some(img) if used && img.width() <= limit && img.height() <= limit => {
                        Some(texture(gl, img.width(), img.height(), img.as_raw())?)
                    }
                    _ => None,
                });
            }
            let mut meshes = Vec::new();
            for p in &model.primitives {
                let vao = gl.create_vertex_array()?;
                let vbo = gl.create_buffer()?;
                let ebo = gl.create_buffer()?;
                gl.bind_vertex_array(Some(vao));
                gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
                gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(ebo));
                gl.buffer_data_u8_slice(glow::ELEMENT_ARRAY_BUFFER, bytemuck::cast_slice(&p.indices), glow::STATIC_DRAW);
                let stride = std::mem::size_of::<Vertex>() as i32;
                for (location, size, offset) in [(0, 3, 0), (1, 3, 12), (2, 2, 24)] {
                    gl.enable_vertex_attrib_array(location);
                    gl.vertex_attrib_pointer_f32(location, size, glow::FLOAT, false, stride, offset);
                }
                gl.bind_vertex_array(None);
                meshes.push(Mesh { vao, vbo, ebo, count: p.indices.len() as i32, material: p.material });
            }
            let materials = model
                .materials
                .iter()
                .map(|m| Draw {
                    face_skin: {
                        let n = m.name.to_lowercase();
                        n.contains("face") && n.contains("skin")
                    },
                    color: m.color,
                    shade: m.shade,
                    alpha: m.alpha,
                    cutoff: m.cutoff,
                    double_sided: m.double_sided,
                    texture: m.texture,
                })
                .collect();
            Ok(Renderer { program, meshes, materials, textures, white })
        }
    }

    /// Draws into the current viewport. `looks` is indexed by material.
    pub fn draw(&self, gl: &glow::Context, view_proj: Mat4, vertices: &[Vec<Vertex>], looks: &[Look], blush: Blush) {
        unsafe {
            gl.enable(glow::DEPTH_TEST);
            gl.depth_func(glow::LEQUAL);
            gl.depth_mask(true);
            gl.clear_depth_f32(1.0);
            gl.clear(glow::DEPTH_BUFFER_BIT);
            gl.use_program(Some(self.program));
            let loc = |name| gl.get_uniform_location(self.program, name);
            gl.uniform_matrix_4_f32_slice(loc("u_view_proj").as_ref(), false, &view_proj.to_cols_array());
            gl.uniform_1_i32(loc("u_texture").as_ref(), 0);
            gl.active_texture(glow::TEXTURE0);
            gl.uniform_3_f32_slice(loc("u_cheek_left").as_ref(), &blush.cheeks[0]);
            gl.uniform_3_f32_slice(loc("u_cheek_right").as_ref(), &blush.cheeks[1]);

            // Solid surfaces first, then the see-through ones (eyes, brows) in file order.
            for blend_pass in [false, true] {
                if blend_pass {
                    gl.enable(glow::BLEND);
                    gl.blend_func_separate(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA, glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
                    gl.depth_mask(false);
                } else {
                    gl.disable(glow::BLEND);
                }
                for (mesh, verts) in self.meshes.iter().zip(vertices) {
                    let m = &self.materials[mesh.material];
                    let look = looks.get(mesh.material).copied().unwrap_or_default();
                    if (m.alpha == AlphaMode::Blend) != blend_pass || look.hidden {
                        continue;
                    }
                    if m.double_sided {
                        gl.disable(glow::CULL_FACE);
                    } else {
                        gl.enable(glow::CULL_FACE);
                        gl.cull_face(glow::BACK);
                        gl.front_face(glow::CCW);
                    }
                    let tex = m.texture.and_then(|t| self.textures.get(t).copied().flatten()).unwrap_or(self.white);
                    gl.bind_texture(glow::TEXTURE_2D, Some(tex));
                    gl.uniform_4_f32_slice(loc("u_color").as_ref(), &m.color);
                    gl.uniform_3_f32_slice(loc("u_shade").as_ref(), &m.shade);
                    let tint = look.tint.unwrap_or([1.0; 3]);
                    gl.uniform_3_f32_slice(loc("u_tint").as_ref(), &tint);
                    gl.uniform_1_f32(loc("u_tinted").as_ref(), if look.tint.is_some() { 1.0 } else { 0.0 });
                    let cutoff = match m.alpha {
                        AlphaMode::Mask => m.cutoff,
                        AlphaMode::Blend => 0.004,
                        AlphaMode::Opaque => 0.0,
                    };
                    gl.uniform_1_f32(loc("u_cutoff").as_ref(), cutoff);
                    gl.uniform_1_f32(loc("u_blend").as_ref(), if blend_pass { 1.0 } else { 0.0 });
                    gl.uniform_1_f32(loc("u_blush").as_ref(), if m.face_skin { blush.amount } else { 0.0 });
                    gl.bind_vertex_array(Some(mesh.vao));
                    gl.bind_buffer(glow::ARRAY_BUFFER, Some(mesh.vbo));
                    gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytemuck::cast_slice(verts), glow::STREAM_DRAW);
                    gl.draw_elements(glow::TRIANGLES, mesh.count, glow::UNSIGNED_INT, 0);
                }
            }

            // Hand the context back to egui in the state it expects.
            gl.bind_vertex_array(None);
            gl.disable(glow::DEPTH_TEST);
            gl.disable(glow::CULL_FACE);
            gl.depth_mask(true);
        }
    }

    pub fn destroy(&self, gl: &glow::Context) {
        unsafe {
            gl.delete_program(self.program);
            gl.delete_texture(self.white);
            for t in self.textures.iter().flatten() {
                gl.delete_texture(*t);
            }
            for m in &self.meshes {
                gl.delete_vertex_array(m.vao);
                gl.delete_buffer(m.vbo);
                gl.delete_buffer(m.ebo);
            }
        }
    }
}
