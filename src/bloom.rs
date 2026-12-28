//! The soft glow round bright parts, as in VRoid Studio: whatever is brighter than the threshold is
//! blurred at several sizes and added back over the finished picture.

use crate::render::compile;
use eframe::glow::{self, HasContext};

/// As VRoid Studio's sliders have them.
const INTENSITY: f32 = 5.0;
const THRESHOLD: f32 = 0.5;
const COLOR: [f32; 3] = [1.0, 1.0, 1.0];
/// Each level is half the size of the one before, and so glows twice as wide.
const LEVELS: usize = 5;

const VERTEX: &str = r#"
out vec2 v_uv;
void main() {
    v_uv = vec2(float((gl_VertexID << 1) & 2), float(gl_VertexID & 2));
    gl_Position = vec4(v_uv * 2.0 - 1.0, 0.0, 1.0);
}
"#;

const FRAGMENT: &str = r#"
precision highp float;
uniform sampler2D u_source;
uniform sampler2D u_glow;
uniform vec2 u_texel;
uniform int u_step;
uniform float u_threshold;
uniform vec3 u_strength;
in vec2 v_uv;
out vec4 o_color;

vec3 linear(vec3 c) { return pow(max(c, 0.0), vec3(2.2)); }

vec3 around(float far) {
    vec2 d = u_texel * far;
    return texture(u_source, v_uv + vec2(-d.x, -d.y)).rgb + texture(u_source, v_uv + vec2(d.x, -d.y)).rgb
         + texture(u_source, v_uv + vec2(-d.x, d.y)).rgb + texture(u_source, v_uv + vec2(d.x, d.y)).rgb;
}

void main() {
    if (u_step == 0) {
        // Keep what is bright, easing in round the threshold.
        vec3 c = linear(around(0.5) * 0.25);
        float bright = max(c.r, max(c.g, c.b));
        float knee = u_threshold * 0.5;
        float soft = clamp(bright - u_threshold + knee, 0.0, 2.0 * knee);
        soft = soft * soft / (4.0 * knee + 1e-4);
        o_color = vec4(c * max(soft, bright - u_threshold) / max(bright, 1e-4), 1.0);
    } else if (u_step == 1) {
        o_color = vec4(around(1.0) * 0.125 + texture(u_source, v_uv).rgb * 0.5, 1.0);
    } else if (u_step == 2) {
        // Added to the next larger level.
        o_color = vec4(around(1.0) * 0.25, 1.0);
    } else {
        vec3 scene = linear(texture(u_source, v_uv).rgb);
        vec3 glow = texture(u_glow, v_uv).rgb * u_strength;
        // Light over light, never past white, so bright cloth keeps its folds.
        vec3 c = scene + glow * (1.0 - scene);
        o_color = vec4(pow(c, vec3(1.0 / 2.2)), 1.0);
    }
}
"#;

struct Target {
    texture: glow::Texture,
    buffer: glow::Framebuffer,
    size: [i32; 2],
}

struct Targets {
    scene: Target,
    levels: Vec<Target>,
}

#[derive(Default)]
pub struct Bloom {
    program: Option<glow::Program>,
    vao: Option<glow::VertexArray>,
    targets: Option<Targets>,
    /// This graphics driver cannot do it; everything else is drawn as usual.
    off: bool,
}

unsafe fn target(gl: &glow::Context, size: [i32; 2], format: u32, kind: u32) -> Result<Target, String> {
    unsafe {
        let texture = gl.create_texture()?;
        gl.bind_texture(glow::TEXTURE_2D, Some(texture));
        gl.tex_image_2d(glow::TEXTURE_2D, 0, format as i32, size[0], size[1], 0, glow::RGBA, kind, glow::PixelUnpackData::Slice(None));
        for (name, value) in [
            (glow::TEXTURE_MIN_FILTER, glow::LINEAR),
            (glow::TEXTURE_MAG_FILTER, glow::LINEAR),
            (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
            (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
        ] {
            gl.tex_parameter_i32(glow::TEXTURE_2D, name, value as i32);
        }
        let buffer = gl.create_framebuffer()?;
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(buffer));
        gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(texture), 0);
        if gl.check_framebuffer_status(glow::FRAMEBUFFER) != glow::FRAMEBUFFER_COMPLETE {
            return Err("no such picture buffer".into());
        }
        Ok(Target { texture, buffer, size })
    }
}

impl Bloom {
    /// Adds the glow to this part of the window: left, bottom, width and height in pixels.
    /// `strength` scales it for the scene.
    pub fn apply(&mut self, gl: &glow::Context, area: [i32; 4], strength: f32) {
        if self.off || area[2] < 64 || area[3] < 64 {
            return;
        }
        if let Err(e) = unsafe { self.draw(gl, area, strength) } {
            eprintln!("no bloom: {e}");
            self.off = true;
        }
        unsafe {
            // Back to the window, in the state egui expects.
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            gl.viewport(area[0], area[1], area[2], area[3]);
            gl.active_texture(glow::TEXTURE0);
            gl.bind_vertex_array(None);
            gl.enable(glow::SCISSOR_TEST);
            gl.enable(glow::BLEND);
        }
    }

    unsafe fn draw(&mut self, gl: &glow::Context, [x, y, w, h]: [i32; 4], strength: f32) -> Result<(), String> {
        unsafe {
            if self.program.is_none() {
                self.program = Some(compile(gl, VERTEX, FRAGMENT)?);
                self.vao = Some(gl.create_vertex_array()?);
            }
            let fresh = self.targets.as_ref().is_none_or(|t| t.scene.size != [w, h]);
            if fresh {
                self.free_targets(gl);
                let scene = target(gl, [w, h], glow::RGBA8, glow::UNSIGNED_BYTE)?;
                let mut levels = Vec::new();
                for i in 1..=LEVELS {
                    levels.push(target(gl, [(w >> i).max(1), (h >> i).max(1)], glow::RGBA16F, glow::HALF_FLOAT)?);
                }
                self.targets = Some(Targets { scene, levels });
                while gl.get_error() != glow::NO_ERROR {}
            }
            let (Some(program), Some(targets)) = (self.program, &self.targets) else { return Ok(()) };

            gl.disable(glow::SCISSOR_TEST);
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, None);
            gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(targets.scene.buffer));
            gl.blit_framebuffer(x, y, x + w, y + h, 0, 0, w, h, glow::COLOR_BUFFER_BIT, glow::NEAREST);
            if fresh && gl.get_error() != glow::NO_ERROR {
                return Err("the window's picture cannot be copied".into());
            }

            gl.use_program(Some(program));
            gl.bind_vertex_array(self.vao);
            gl.disable(glow::BLEND);
            gl.disable(glow::DEPTH_TEST);
            gl.disable(glow::CULL_FACE);
            let loc = |name| gl.get_uniform_location(program, name);
            gl.uniform_1_i32(loc("u_source").as_ref(), 0);
            gl.uniform_1_i32(loc("u_glow").as_ref(), 1);
            gl.uniform_1_f32(loc("u_threshold").as_ref(), THRESHOLD.powf(2.2));
            // The slider is exponential, and the levels add up.
            let gain = ((INTENSITY / 10.0).exp2() - 1.0) * strength / LEVELS as f32 * 2.0;
            gl.uniform_3_f32_slice(loc("u_strength").as_ref(), &COLOR.map(|c| c * gain));
            let pass = |step: i32, from: &Target, to: Option<&Target>| {
                gl.bind_framebuffer(glow::FRAMEBUFFER, to.map(|t| t.buffer));
                match to {
                    Some(t) => gl.viewport(0, 0, t.size[0], t.size[1]),
                    None => gl.viewport(x, y, w, h),
                }
                gl.active_texture(glow::TEXTURE0);
                gl.bind_texture(glow::TEXTURE_2D, Some(from.texture));
                gl.uniform_1_i32(loc("u_step").as_ref(), step);
                gl.uniform_2_f32(loc("u_texel").as_ref(), 1.0 / from.size[0] as f32, 1.0 / from.size[1] as f32);
                gl.draw_arrays(glow::TRIANGLES, 0, 3);
            };
            let levels = &targets.levels;
            pass(0, &targets.scene, Some(&levels[0]));
            for i in 1..LEVELS {
                pass(1, &levels[i - 1], Some(&levels[i]));
            }
            gl.enable(glow::BLEND);
            gl.blend_equation(glow::FUNC_ADD);
            gl.blend_func(glow::ONE, glow::ONE);
            for i in (1..LEVELS).rev() {
                pass(2, &levels[i], Some(&levels[i - 1]));
            }
            gl.disable(glow::BLEND);
            // egui clips to the visible part; so must the last step.
            gl.enable(glow::SCISSOR_TEST);
            gl.active_texture(glow::TEXTURE1);
            gl.bind_texture(glow::TEXTURE_2D, Some(levels[0].texture));
            pass(3, &targets.scene, None);
            Ok(())
        }
    }

    unsafe fn free_targets(&mut self, gl: &glow::Context) {
        for t in self.targets.take().into_iter().flat_map(|t| t.levels.into_iter().chain([t.scene])) {
            unsafe {
                gl.delete_framebuffer(t.buffer);
                gl.delete_texture(t.texture);
            }
        }
    }
}
