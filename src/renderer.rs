use std::cell::{Cell, RefCell};
use std::rc::Rc;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::JsCast;
use web_sys::{
    CanvasRenderingContext2d, HtmlCanvasElement, HtmlImageElement, WebGl2RenderingContext as GL,
    WebGlBuffer, WebGlFramebuffer, WebGlProgram, WebGlShader, WebGlTexture, WebGlUniformLocation,
    WebGlVertexArrayObject,
};

use crate::catalog::{DEVELOPER_TEAM, EXHIBITION_WORKS};
use crate::math::{Mat4, Vec3};
use crate::shaders::{
    BG_FRAG, CARD_FRAG, CARD_VERT, FLOOR_SHADOW_FRAG, FULLSCREEN_VERT, SCREEN_FRAG, SHADOW_FRAG,
};

struct BgUniforms {
    resolution: Option<WebGlUniformLocation>,
    pointer: Option<WebGlUniformLocation>,
    ambient_tint: Option<WebGlUniformLocation>,
    secondary_tint: Option<WebGlUniformLocation>,
    index_mix: Option<WebGlUniformLocation>,
    expand: Option<WebGlUniformLocation>,
    cam_z: Option<WebGlUniformLocation>,
    tan_half_fov: Option<WebGlUniformLocation>,
    aspect: Option<WebGlUniformLocation>,
    floor_y: Option<WebGlUniformLocation>,
}

struct ScreenUniforms {
    tex: Option<WebGlUniformLocation>,
}

struct ShadowUniforms {
    mvp: Option<WebGlUniformLocation>,
    curve: Option<WebGlUniformLocation>,
    opacity: Option<WebGlUniformLocation>,
    card_aspect: Option<WebGlUniformLocation>,
    tint: Option<WebGlUniformLocation>,
}

struct FloorShadowUniforms {
    mvp: Option<WebGlUniformLocation>,
    curve: Option<WebGlUniformLocation>,
    opacity: Option<WebGlUniformLocation>,
    card_aspect: Option<WebGlUniformLocation>,
    elevation: Option<WebGlUniformLocation>,
    hover: Option<WebGlUniformLocation>,
    tint: Option<WebGlUniformLocation>,
}

struct CardUniforms {
    mvp: Option<WebGlUniformLocation>,
    model: Option<WebGlUniformLocation>,
    curve: Option<WebGlUniformLocation>,
    bg_tex: Option<WebGlUniformLocation>,
    art_tex: Option<WebGlUniformLocation>,
    art_aspect: Option<WebGlUniformLocation>,
    card_aspect: Option<WebGlUniformLocation>,
    opacity: Option<WebGlUniformLocation>,
    hover: Option<WebGlUniformLocation>,
    expand: Option<WebGlUniformLocation>,
    index_mix: Option<WebGlUniformLocation>,
    art_zoom: Option<WebGlUniformLocation>,
    use_bg: Option<WebGlUniformLocation>,
    pointer: Option<WebGlUniformLocation>,
    tint: Option<WebGlUniformLocation>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlateKind {
    Exhibition(usize),
    Developer(usize),
}

pub struct PlateDrawParams {
    pub kind: PlateKind,
    pub model: Mat4,
    pub shadow_model: Mat4,
    pub floor_shadow_model: Mat4,
    pub floor_elevation: f32,
    pub floor_shadow_aspect: f32,
    pub floor_shadow_opacity: f32,
    pub depth_key: f32,
    pub opacity: f32,
    pub hover: f32,
    pub expand: f32,
    pub art_zoom: f32,
    pub card_aspect: f32,
    pub curve: f32,
}

pub struct LiquidGlassRenderer {
    gl: GL,
    bg_prog: WebGlProgram,
    bg_u: BgUniforms,
    screen_prog: WebGlProgram,
    screen_u: ScreenUniforms,
    shadow_prog: WebGlProgram,
    shadow_u: ShadowUniforms,
    floor_shadow_prog: WebGlProgram,
    floor_shadow_u: FloorShadowUniforms,
    card_prog: WebGlProgram,
    card_u: CardUniforms,

    quad_vao: WebGlVertexArrayObject,
    _quad_vbo: WebGlBuffer,
    ribbon_vao: WebGlVertexArrayObject,
    _ribbon_vbo: WebGlBuffer,
    ribbon_vertex_count: i32,

    fbo_accum: WebGlFramebuffer,
    tex_accum: WebGlTexture,
    fbo_snapshot: WebGlFramebuffer,
    tex_snapshot: WebGlTexture,
    fbo_w: i32,
    fbo_h: i32,
    snap_w: i32,
    snap_h: i32,
    fbo_supported: bool,

    plate_textures: Vec<WebGlTexture>,
    plate_palettes: Rc<RefCell<Vec<([f32; 3], [f32; 3])>>>,
    dev_textures: Vec<WebGlTexture>,
    dev_palettes: Rc<RefCell<Vec<([f32; 3], [f32; 3])>>>,
    pub dirty_images: Rc<Cell<bool>>,
    _image_closures: Vec<Closure<dyn FnMut()>>,
}

impl LiquidGlassRenderer {
    pub fn new(gl: GL) -> Result<Self, String> {
        let bg_prog = link_program(&gl, FULLSCREEN_VERT, BG_FRAG)?;
        let screen_prog = link_program(&gl, FULLSCREEN_VERT, SCREEN_FRAG)?;
        let shadow_prog = link_program(&gl, CARD_VERT, SHADOW_FRAG)?;
        let floor_shadow_prog = link_program(&gl, CARD_VERT, FLOOR_SHADOW_FRAG)?;
        let card_prog = link_program(&gl, CARD_VERT, CARD_FRAG)?;

        let bg_u = BgUniforms {
            resolution: gl.get_uniform_location(&bg_prog, "u_resolution"),
            pointer: gl.get_uniform_location(&bg_prog, "u_pointer"),
            ambient_tint: gl.get_uniform_location(&bg_prog, "u_ambient_tint"),
            secondary_tint: gl.get_uniform_location(&bg_prog, "u_secondary_tint"),
            index_mix: gl.get_uniform_location(&bg_prog, "u_index_mix"),
            expand: gl.get_uniform_location(&bg_prog, "u_expand"),
            cam_z: gl.get_uniform_location(&bg_prog, "u_cam_z"),
            tan_half_fov: gl.get_uniform_location(&bg_prog, "u_tan_half_fov"),
            aspect: gl.get_uniform_location(&bg_prog, "u_aspect"),
            floor_y: gl.get_uniform_location(&bg_prog, "u_floor_y"),
        };

        let screen_u = ScreenUniforms {
            tex: gl.get_uniform_location(&screen_prog, "u_tex"),
        };

        let shadow_u = ShadowUniforms {
            mvp: gl.get_uniform_location(&shadow_prog, "u_mvp"),
            curve: gl.get_uniform_location(&shadow_prog, "u_curve"),
            opacity: gl.get_uniform_location(&shadow_prog, "u_opacity"),
            card_aspect: gl.get_uniform_location(&shadow_prog, "u_card_aspect"),
            tint: gl.get_uniform_location(&shadow_prog, "u_tint"),
        };

        let floor_shadow_u = FloorShadowUniforms {
            mvp: gl.get_uniform_location(&floor_shadow_prog, "u_mvp"),
            curve: gl.get_uniform_location(&floor_shadow_prog, "u_curve"),
            opacity: gl.get_uniform_location(&floor_shadow_prog, "u_opacity"),
            card_aspect: gl.get_uniform_location(&floor_shadow_prog, "u_card_aspect"),
            elevation: gl.get_uniform_location(&floor_shadow_prog, "u_elevation"),
            hover: gl.get_uniform_location(&floor_shadow_prog, "u_hover"),
            tint: gl.get_uniform_location(&floor_shadow_prog, "u_tint"),
        };

        let card_u = CardUniforms {
            mvp: gl.get_uniform_location(&card_prog, "u_mvp"),
            model: gl.get_uniform_location(&card_prog, "u_model"),
            curve: gl.get_uniform_location(&card_prog, "u_curve"),
            bg_tex: gl.get_uniform_location(&card_prog, "u_bg_tex"),
            art_tex: gl.get_uniform_location(&card_prog, "u_art_tex"),
            art_aspect: gl.get_uniform_location(&card_prog, "u_art_aspect"),
            card_aspect: gl.get_uniform_location(&card_prog, "u_card_aspect"),
            opacity: gl.get_uniform_location(&card_prog, "u_opacity"),
            hover: gl.get_uniform_location(&card_prog, "u_hover"),
            expand: gl.get_uniform_location(&card_prog, "u_expand"),
            index_mix: gl.get_uniform_location(&card_prog, "u_index_mix"),
            art_zoom: gl.get_uniform_location(&card_prog, "u_art_zoom"),
            use_bg: gl.get_uniform_location(&card_prog, "u_use_bg"),
            pointer: gl.get_uniform_location(&card_prog, "u_pointer"),
            tint: gl.get_uniform_location(&card_prog, "u_tint"),
        };

        let (quad_vao, quad_vbo) = build_unit_quad_vao(&gl)?;
        let (ribbon_vao, ribbon_vbo, ribbon_vertex_count) = build_ribbon_vao(&gl)?;

        let fbo_accum = gl.create_framebuffer().ok_or("FBO accum creation failed")?;
        let tex_accum = create_color_texture(&gl, 64, 64)?;
        let ok_a = attach_color_texture(&gl, &fbo_accum, &tex_accum);

        let fbo_snapshot = gl.create_framebuffer().ok_or("FBO snapshot creation failed")?;
        let tex_snapshot = create_color_texture(&gl, 32, 32)?;
        let ok_b = attach_color_texture(&gl, &fbo_snapshot, &tex_snapshot);
        let fbo_supported = ok_a && ok_b;

        let mut plate_textures = Vec::with_capacity(EXHIBITION_WORKS.len());
        let plate_palettes = Rc::new(RefCell::new(
            EXHIBITION_WORKS
                .iter()
                .map(|w| (w.tint_rgb, w.secondary_tint_rgb))
                .collect::<Vec<_>>(),
        ));
        let mut dev_textures = Vec::with_capacity(DEVELOPER_TEAM.len());
        let dev_palettes = Rc::new(RefCell::new(
            DEVELOPER_TEAM
                .iter()
                .map(|d| (d.tint_rgb, d.secondary_tint_rgb))
                .collect::<Vec<_>>(),
        ));
        let dirty_images = Rc::new(Cell::new(true));
        let mut image_closures =
            Vec::with_capacity(EXHIBITION_WORKS.len() + DEVELOPER_TEAM.len());

        for (plate_idx, work) in EXHIBITION_WORKS.iter().enumerate() {
            let (tex, cb) = spawn_plate_image_loader(
                &gl,
                work.tint_rgb,
                work.image_url,
                plate_idx,
                &plate_palettes,
                &dirty_images,
            )?;
            plate_textures.push(tex);
            image_closures.push(cb);
        }

        for (dev_idx, dev) in DEVELOPER_TEAM.iter().enumerate() {
            let (tex, cb) = spawn_plate_image_loader(
                &gl,
                dev.tint_rgb,
                dev.image_url,
                dev_idx,
                &dev_palettes,
                &dirty_images,
            )?;
            dev_textures.push(tex);
            image_closures.push(cb);
        }

        gl.enable(GL::BLEND);
        gl.blend_func(GL::ONE, GL::ONE_MINUS_SRC_ALPHA);
        gl.disable(GL::DEPTH_TEST);

        Ok(Self {
            gl,
            bg_prog,
            bg_u,
            screen_prog,
            screen_u,
            shadow_prog,
            shadow_u,
            floor_shadow_prog,
            floor_shadow_u,
            card_prog,
            card_u,
            quad_vao,
            _quad_vbo: quad_vbo,
            ribbon_vao,
            _ribbon_vbo: ribbon_vbo,
            ribbon_vertex_count,
            fbo_accum,
            tex_accum,
            fbo_snapshot,
            tex_snapshot,
            fbo_w: 64,
            fbo_h: 64,
            snap_w: 32,
            snap_h: 32,
            fbo_supported,
            plate_textures,
            plate_palettes,
            dev_textures,
            dev_palettes,
            dirty_images,
            _image_closures: image_closures,
        })
    }

    pub fn dev_palette(&self, index: usize) -> ([f32; 3], [f32; 3]) {
        if let Ok(list) = self.dev_palettes.try_borrow() {
            if let Some(&pair) = list.get(index) {
                return pair;
            }
        }
        let d = &DEVELOPER_TEAM[index];
        (d.tint_rgb, d.secondary_tint_rgb)
    }

    pub fn plate_palette(&self, index: usize) -> ([f32; 3], [f32; 3]) {
        if let Ok(list) = self.plate_palettes.try_borrow() {
            if let Some(&pair) = list.get(index) {
                return pair;
            }
        }
        let w = &EXHIBITION_WORKS[index];
        (w.tint_rgb, w.secondary_tint_rgb)
    }

    pub fn ensure_size(&mut self, width: i32, height: i32) {
        let w = width.max(1);
        let h = height.max(1);
        if w == self.fbo_w && h == self.fbo_h {
            return;
        }
        self.fbo_w = w;
        self.fbo_h = h;
        // Full 1:1 optical refraction buffer up to 4K across all devices
        if w > 3840 || h > 2400 {
            self.snap_w = ((w * 3) / 4).max(1);
            self.snap_h = ((h * 3) / 4).max(1);
        } else {
            self.snap_w = w.max(1);
            self.snap_h = h.max(1);
        }

        if self.fbo_supported {
            resize_color_texture(&self.gl, &self.tex_accum, w, h);
            resize_color_texture(&self.gl, &self.tex_snapshot, self.snap_w, self.snap_h);
            let ok_a = attach_color_texture(&self.gl, &self.fbo_accum, &self.tex_accum);
            let ok_b = attach_color_texture(&self.gl, &self.fbo_snapshot, &self.tex_snapshot);
            if !ok_a || !ok_b {
                self.fbo_supported = false;
            }
        }
    }

    pub fn render_frame(
        &mut self,
        view_proj: Mat4,
        pointer_ndc: [f32; 2],
        ambient_tint: Vec3,
        secondary_tint: Vec3,
        index_mix: f32,
        expand_mix: f32,
        cam_z: f32,
        tan_half_fov: f32,
        aspect: f32,
        floor_y: f32,
        mut plates: Vec<PlateDrawParams>,
    ) {
        let gl = &self.gl;
        if gl.is_context_lost() {
            return;
        }
        let w = self.fbo_w;
        let h = self.fbo_h;
        let sw = self.snap_w;
        let sh = self.snap_h;

        let target_fbo = if self.fbo_supported {
            Some(&self.fbo_accum)
        } else {
            None
        };

        // 1. Render multi-tone luminous gallery cyclorama + perspective architectural floor using quad VBO
        gl.bind_framebuffer(GL::FRAMEBUFFER, target_fbo);
        gl.viewport(0, 0, w, h);
        gl.disable(GL::BLEND);
        gl.use_program(Some(&self.bg_prog));
        gl.uniform2f(self.bg_u.resolution.as_ref(), w as f32, h as f32);
        gl.uniform2f(self.bg_u.pointer.as_ref(), pointer_ndc[0], pointer_ndc[1]);
        gl.uniform3f(
            self.bg_u.ambient_tint.as_ref(),
            ambient_tint.x,
            ambient_tint.y,
            ambient_tint.z,
        );
        gl.uniform3f(
            self.bg_u.secondary_tint.as_ref(),
            secondary_tint.x,
            secondary_tint.y,
            secondary_tint.z,
        );
        gl.uniform1f(self.bg_u.index_mix.as_ref(), index_mix);
        gl.uniform1f(self.bg_u.expand.as_ref(), expand_mix);
        gl.uniform1f(self.bg_u.cam_z.as_ref(), cam_z);
        gl.uniform1f(self.bg_u.tan_half_fov.as_ref(), tan_half_fov);
        gl.uniform1f(self.bg_u.aspect.as_ref(), aspect);
        gl.uniform1f(self.bg_u.floor_y.as_ref(), floor_y);
        gl.bind_vertex_array(Some(&self.quad_vao));
        gl.draw_arrays(GL::TRIANGLE_STRIP, 0, 4);

        // 2. Painter sort back-to-front
        plates.sort_by(|a, b| {
            a.depth_key
                .partial_cmp(&b.depth_key)
                .unwrap_or(std::cmp::Ordering::Equal)
        });

        gl.enable(GL::BLEND);
        gl.blend_func(GL::ONE, GL::ONE_MINUS_SRC_ALPHA);

        // 2a. Render realistic perspective cast ground shadows lying flat onto unified floor (`y = floor_y`)
        // before drawing any glass plates so glass objects float above and refract their floor shadows!
        // `quad_vao` is already bound and ground shadows always have `u_curve == 0.0`.
        gl.use_program(Some(&self.floor_shadow_prog));
        gl.uniform1f(self.floor_shadow_u.curve.as_ref(), 0.0);
        for plate in &plates {
            if plate.opacity <= 0.005 || plate.floor_shadow_opacity <= 0.004 {
                continue;
            }
            let (_, tint_rgb) = match plate.kind {
                PlateKind::Exhibition(idx) => {
                    let w = &EXHIBITION_WORKS[idx];
                    (w.aspect, w.tint_rgb)
                }
                PlateKind::Developer(idx) => {
                    let d = &DEVELOPER_TEAM[idx];
                    (d.aspect, d.tint_rgb)
                }
            };
            let floor_mvp = view_proj.mul(plate.floor_shadow_model);
            gl.uniform_matrix4fv_with_f32_array(
                self.floor_shadow_u.mvp.as_ref(),
                false,
                &floor_mvp.m,
            );
            gl.uniform1f(
                self.floor_shadow_u.opacity.as_ref(),
                plate.floor_shadow_opacity * plate.opacity,
            );
            gl.uniform1f(
                self.floor_shadow_u.card_aspect.as_ref(),
                plate.floor_shadow_aspect,
            );
            gl.uniform1f(self.floor_shadow_u.elevation.as_ref(), plate.floor_elevation);
            gl.uniform1f(self.floor_shadow_u.hover.as_ref(), plate.hover);
            gl.uniform3f(
                self.floor_shadow_u.tint.as_ref(),
                tint_rgb[0],
                tint_rgb[1],
                tint_rgb[2],
            );
            gl.draw_arrays(GL::TRIANGLE_STRIP, 0, 4);
        }

        let need_per_card_blit = self.fbo_supported && index_mix < 0.96 && expand_mix < 0.96;
        if self.fbo_supported {
            gl.bind_framebuffer(GL::READ_FRAMEBUFFER, Some(&self.fbo_accum));
            gl.bind_framebuffer(GL::DRAW_FRAMEBUFFER, Some(&self.fbo_snapshot));
            gl.blit_framebuffer(0, 0, w, h, 0, 0, sw, sh, GL::COLOR_BUFFER_BIT, GL::LINEAR);
        }

        let visible_plates: Vec<&PlateDrawParams> = plates
            .iter()
            .filter(|p| p.opacity > 0.01)
            .collect();
        let total_vis = visible_plates.len();
        let mut bound_ribbon = false;

        for (vis_idx, plate) in visible_plates.into_iter().enumerate() {
            let (art_tex, art_aspect, tint_rgb) = match plate.kind {
                PlateKind::Exhibition(idx) => {
                    let w = &EXHIBITION_WORKS[idx];
                    (&self.plate_textures[idx], w.aspect, w.tint_rgb)
                }
                PlateKind::Developer(idx) => {
                    let d = &DEVELOPER_TEAM[idx];
                    (&self.dev_textures[idx], d.aspect, d.tint_rgb)
                }
            };
            let use_ribbon = plate.curve.abs() > 0.002;
            if use_ribbon != bound_ribbon {
                bound_ribbon = use_ribbon;
                gl.bind_vertex_array(Some(if use_ribbon {
                    &self.ribbon_vao
                } else {
                    &self.quad_vao
                }));
            }

            // Subtle inter-card proximity / Index grid wall shadow
            let behind_alpha = (0.045 + index_mix * 0.145) * (1.0 - plate.expand * 0.72);
            if behind_alpha > 0.004 {
                gl.bind_framebuffer(GL::FRAMEBUFFER, target_fbo);
                gl.use_program(Some(&self.shadow_prog));
                let shadow_mvp = view_proj.mul(plate.shadow_model);
                gl.uniform_matrix4fv_with_f32_array(
                    self.shadow_u.mvp.as_ref(),
                    false,
                    &shadow_mvp.m,
                );
                gl.uniform1f(self.shadow_u.curve.as_ref(), plate.curve);
                gl.uniform1f(
                    self.shadow_u.opacity.as_ref(),
                    plate.opacity * behind_alpha,
                );
                gl.uniform1f(self.shadow_u.card_aspect.as_ref(), plate.card_aspect);
                gl.uniform3f(
                    self.shadow_u.tint.as_ref(),
                    tint_rgb[0],
                    tint_rgb[1],
                    tint_rgb[2],
                );
                if use_ribbon {
                    gl.draw_arrays(GL::TRIANGLES, 0, self.ribbon_vertex_count);
                } else {
                    gl.draw_arrays(GL::TRIANGLE_STRIP, 0, 4);
                }
            }

            // Re-blit FBO across front overlapping cascade plates so stacked glass plates refract crisply
            let blit_depth = if w >= 1200 { 6 } else { 5 };
            if need_per_card_blit && vis_idx + blit_depth >= total_vis && vis_idx > 0 {
                gl.bind_framebuffer(GL::READ_FRAMEBUFFER, Some(&self.fbo_accum));
                gl.bind_framebuffer(GL::DRAW_FRAMEBUFFER, Some(&self.fbo_snapshot));
                gl.blit_framebuffer(0, 0, w, h, 0, 0, sw, sh, GL::COLOR_BUFFER_BIT, GL::LINEAR);
                gl.bind_framebuffer(GL::FRAMEBUFFER, Some(&self.fbo_accum));
            } else if target_fbo.is_some() {
                gl.bind_framebuffer(GL::FRAMEBUFFER, target_fbo);
            }
            gl.use_program(Some(&self.card_prog));

            let mvp = view_proj.mul(plate.model);
            gl.uniform_matrix4fv_with_f32_array(self.card_u.mvp.as_ref(), false, &mvp.m);
            gl.uniform_matrix4fv_with_f32_array(self.card_u.model.as_ref(), false, &plate.model.m);
            gl.uniform1f(self.card_u.curve.as_ref(), plate.curve);

            gl.active_texture(GL::TEXTURE0);
            gl.bind_texture(GL::TEXTURE_2D, Some(art_tex));
            gl.uniform1i(self.card_u.art_tex.as_ref(), 0);

            if self.fbo_supported {
                gl.active_texture(GL::TEXTURE1);
                gl.bind_texture(GL::TEXTURE_2D, Some(&self.tex_snapshot));
                gl.uniform1i(self.card_u.bg_tex.as_ref(), 1);
                gl.uniform1f(self.card_u.use_bg.as_ref(), 1.0);
            } else {
                gl.uniform1f(self.card_u.use_bg.as_ref(), 0.0);
            }

            gl.uniform1f(self.card_u.art_aspect.as_ref(), art_aspect);
            gl.uniform1f(self.card_u.card_aspect.as_ref(), plate.card_aspect);
            gl.uniform1f(self.card_u.opacity.as_ref(), plate.opacity);
            gl.uniform1f(self.card_u.hover.as_ref(), plate.hover);
            gl.uniform1f(self.card_u.expand.as_ref(), plate.expand);
            gl.uniform1f(self.card_u.index_mix.as_ref(), index_mix);
            gl.uniform1f(self.card_u.art_zoom.as_ref(), plate.art_zoom);
            gl.uniform2f(self.card_u.pointer.as_ref(), pointer_ndc[0], pointer_ndc[1]);
            gl.uniform3f(
                self.card_u.tint.as_ref(),
                tint_rgb[0],
                tint_rgb[1],
                tint_rgb[2],
            );

            if use_ribbon {
                gl.draw_arrays(GL::TRIANGLES, 0, self.ribbon_vertex_count);
            } else {
                gl.draw_arrays(GL::TRIANGLE_STRIP, 0, 4);
            }
        }

        // 3. Present final accumulated FBO onto canvas default framebuffer
        if self.fbo_supported {
            gl.bind_framebuffer(GL::FRAMEBUFFER, None);
            gl.viewport(0, 0, w, h);
            gl.disable(GL::BLEND);
            if bound_ribbon {
                gl.bind_vertex_array(Some(&self.quad_vao));
            }
            gl.use_program(Some(&self.screen_prog));
            gl.active_texture(GL::TEXTURE0);
            gl.bind_texture(GL::TEXTURE_2D, Some(&self.tex_accum));
            gl.uniform1i(self.screen_u.tex.as_ref(), 0);
            gl.draw_arrays(GL::TRIANGLE_STRIP, 0, 4);
        }
    }

    pub fn consume_dirty(&self) -> bool {
        self.dirty_images.replace(false)
    }
}

fn compile_shader(gl: &GL, shader_type: u32, source: &str) -> Result<WebGlShader, String> {
    let shader = gl
        .create_shader(shader_type)
        .ok_or("Unable to create shader")?;
    gl.shader_source(&shader, source);
    gl.compile_shader(&shader);
    if gl
        .get_shader_parameter(&shader, GL::COMPILE_STATUS)
        .as_bool()
        .unwrap_or(false)
    {
        Ok(shader)
    } else {
        Err(gl
            .get_shader_info_log(&shader)
            .unwrap_or_else(|| "Unknown GLSL compile error".to_string()))
    }
}

fn link_program(gl: &GL, vert_src: &str, frag_src: &str) -> Result<WebGlProgram, String> {
    let vert = compile_shader(gl, GL::VERTEX_SHADER, vert_src)?;
    let frag = compile_shader(gl, GL::FRAGMENT_SHADER, frag_src)?;
    let prog = gl.create_program().ok_or("Unable to create WebGLProgram")?;
    gl.attach_shader(&prog, &vert);
    gl.attach_shader(&prog, &frag);
    gl.link_program(&prog);
    gl.delete_shader(Some(&vert));
    gl.delete_shader(Some(&frag));

    if gl
        .get_program_parameter(&prog, GL::LINK_STATUS)
        .as_bool()
        .unwrap_or(false)
    {
        Ok(prog)
    } else {
        Err(gl
            .get_program_info_log(&prog)
            .unwrap_or_else(|| "Unknown GLSL link error".to_string()))
    }
}

fn build_unit_quad_vao(gl: &GL) -> Result<(WebGlVertexArrayObject, WebGlBuffer), String> {
    let vao = gl.create_vertex_array().ok_or("Quad VAO failed")?;
    let vbo = gl.create_buffer().ok_or("Quad VBO failed")?;
    gl.bind_vertex_array(Some(&vao));
    gl.bind_buffer(GL::ARRAY_BUFFER, Some(&vbo));

    let verts: [f32; 16] = [
        -0.5, -0.5, 0.0, 0.0,
         0.5, -0.5, 1.0, 0.0,
        -0.5,  0.5, 0.0, 1.0,
         0.5,  0.5, 1.0, 1.0,
    ];
    unsafe {
        let view = js_sys::Float32Array::view(&verts);
        gl.buffer_data_with_array_buffer_view(GL::ARRAY_BUFFER, &view, GL::STATIC_DRAW);
    }

    gl.enable_vertex_attrib_array(0);
    gl.vertex_attrib_pointer_with_i32(0, 2, GL::FLOAT, false, 16, 0);
    gl.enable_vertex_attrib_array(1);
    gl.vertex_attrib_pointer_with_i32(1, 2, GL::FLOAT, false, 16, 8);
    gl.bind_vertex_array(None);

    Ok((vao, vbo))
}

fn build_ribbon_vao(gl: &GL) -> Result<(WebGlVertexArrayObject, WebGlBuffer, i32), String> {
    let vao = gl.create_vertex_array().ok_or("Ribbon VAO failed")?;
    let vbo = gl.create_buffer().ok_or("Ribbon VBO failed")?;
    gl.bind_vertex_array(Some(&vao));
    gl.bind_buffer(GL::ARRAY_BUFFER, Some(&vbo));

    const COLS: usize = 14;
    const ROWS: usize = 1;
    let mut verts = Vec::with_capacity(COLS * ROWS * 6 * 4);
    for r in 0..ROWS {
        let v0 = r as f32 / ROWS as f32;
        let v1 = (r + 1) as f32 / ROWS as f32;
        let y0 = -0.5 + v0;
        let y1 = -0.5 + v1;
        for c in 0..COLS {
            let u0 = c as f32 / COLS as f32;
            let u1 = (c + 1) as f32 / COLS as f32;
            let x0 = -0.5 + u0;
            let x1 = -0.5 + u1;

            verts.extend_from_slice(&[x0, y0, u0, v0]);
            verts.extend_from_slice(&[x1, y0, u1, v0]);
            verts.extend_from_slice(&[x1, y1, u1, v1]);

            verts.extend_from_slice(&[x0, y0, u0, v0]);
            verts.extend_from_slice(&[x1, y1, u1, v1]);
            verts.extend_from_slice(&[x0, y1, u0, v1]);
        }
    }

    let vert_count = (verts.len() / 4) as i32;
    unsafe {
        let view = js_sys::Float32Array::view(&verts);
        gl.buffer_data_with_array_buffer_view(GL::ARRAY_BUFFER, &view, GL::STATIC_DRAW);
    }

    gl.enable_vertex_attrib_array(0);
    gl.vertex_attrib_pointer_with_i32(0, 2, GL::FLOAT, false, 16, 0);
    gl.enable_vertex_attrib_array(1);
    gl.vertex_attrib_pointer_with_i32(1, 2, GL::FLOAT, false, 16, 8);
    gl.bind_vertex_array(None);

    Ok((vao, vbo, vert_count))
}

fn create_color_texture(gl: &GL, w: i32, h: i32) -> Result<WebGlTexture, String> {
    let tex = gl.create_texture().ok_or("Unable to allocate FBO texture")?;
    gl.bind_texture(GL::TEXTURE_2D, Some(&tex));
    gl.tex_parameteri(GL::TEXTURE_2D, GL::TEXTURE_MIN_FILTER, GL::LINEAR as i32);
    gl.tex_parameteri(GL::TEXTURE_2D, GL::TEXTURE_MAG_FILTER, GL::LINEAR as i32);
    gl.tex_parameteri(GL::TEXTURE_2D, GL::TEXTURE_WRAP_S, GL::CLAMP_TO_EDGE as i32);
    gl.tex_parameteri(GL::TEXTURE_2D, GL::TEXTURE_WRAP_T, GL::CLAMP_TO_EDGE as i32);
    let _ = gl.tex_image_2d_with_i32_and_i32_and_i32_and_format_and_type_and_opt_u8_array(
        GL::TEXTURE_2D,
        0,
        GL::RGBA8 as i32,
        w,
        h,
        0,
        GL::RGBA,
        GL::UNSIGNED_BYTE,
        None,
    );
    Ok(tex)
}

fn resize_color_texture(gl: &GL, tex: &WebGlTexture, w: i32, h: i32) {
    gl.bind_texture(GL::TEXTURE_2D, Some(tex));
    let _ = gl.tex_image_2d_with_i32_and_i32_and_i32_and_format_and_type_and_opt_u8_array(
        GL::TEXTURE_2D,
        0,
        GL::RGBA8 as i32,
        w,
        h,
        0,
        GL::RGBA,
        GL::UNSIGNED_BYTE,
        None,
    );
}

fn attach_color_texture(gl: &GL, fbo: &WebGlFramebuffer, tex: &WebGlTexture) -> bool {
    gl.bind_framebuffer(GL::FRAMEBUFFER, Some(fbo));
    gl.framebuffer_texture_2d(
        GL::FRAMEBUFFER,
        GL::COLOR_ATTACHMENT0,
        GL::TEXTURE_2D,
        Some(tex),
        0,
    );
    let status = gl.check_framebuffer_status(GL::FRAMEBUFFER);
    gl.bind_framebuffer(GL::FRAMEBUFFER, None);
    status == GL::FRAMEBUFFER_COMPLETE
}

fn create_placeholder_texture(gl: &GL, tint: [f32; 3]) -> Result<WebGlTexture, String> {
    let tex = gl.create_texture().ok_or("Placeholder texture failed")?;
    gl.bind_texture(GL::TEXTURE_2D, Some(&tex));
    gl.tex_parameteri(GL::TEXTURE_2D, GL::TEXTURE_MIN_FILTER, GL::LINEAR as i32);
    gl.tex_parameteri(GL::TEXTURE_2D, GL::TEXTURE_MAG_FILTER, GL::LINEAR as i32);
    gl.tex_parameteri(GL::TEXTURE_2D, GL::TEXTURE_WRAP_S, GL::CLAMP_TO_EDGE as i32);
    gl.tex_parameteri(GL::TEXTURE_2D, GL::TEXTURE_WRAP_T, GL::CLAMP_TO_EDGE as i32);
    let px: [u8; 4] = [
        (tint[0] * 210.0) as u8,
        (tint[1] * 210.0) as u8,
        (tint[2] * 210.0) as u8,
        255,
    ];
    let _ = gl.tex_image_2d_with_i32_and_i32_and_i32_and_format_and_type_and_opt_u8_array(
        GL::TEXTURE_2D,
        0,
        GL::RGBA as i32,
        1,
        1,
        0,
        GL::RGBA,
        GL::UNSIGNED_BYTE,
        Some(&px),
    );
    Ok(tex)
}

fn amplify_vibrant_chroma(rgb: [f32; 3], target_sat: f32) -> [f32; 3] {
    let mx = rgb[0].max(rgb[1]).max(rgb[2]);
    let mn = rgb[0].min(rgb[1]).min(rgb[2]);
    let cur_sat = (mx - mn) / mx.max(0.01);
    let gain = (target_sat / cur_sat.max(0.08)).clamp(1.0, 3.6);
    let lum = 0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2];
    let mut c = [
        (lum + (rgb[0] - lum) * gain).clamp(0.04, 1.0),
        (lum + (rgb[1] - lum) * gain).clamp(0.04, 1.0),
        (lum + (rgb[2] - lum) * gain).clamp(0.04, 1.0),
    ];
    let cmx = c[0].max(c[1]).max(c[2]).max(0.01);
    let boost = (0.94 / cmx).clamp(0.85, 2.2);
    c = [
        (c[0] * boost).clamp(0.06, 0.98),
        (c[1] * boost).clamp(0.06, 0.98),
        (c[2] * boost).clamp(0.06, 0.98),
    ];
    c
}

/// Samples a loaded photograph onto an offscreen 16x16 canvas and extracts TWO vivid,
/// harmonious color-grading poles (key + secondary) from the top chromatic clusters.
/// Keeps true black obsidian/B&W silk & mezzotint strictly free of blue artifacts while
/// boosting rich muted bronze, cyan glass, ochre rock, and emerald caustics into lush gradients.
fn extract_image_palette(img: &HtmlImageElement) -> Option<([f32; 3], [f32; 3])> {
    let win = web_sys::window()?;
    let doc = win.document()?;
    let canvas = doc.create_element("canvas").ok()?.dyn_into::<HtmlCanvasElement>().ok()?;
    canvas.set_width(16);
    canvas.set_height(16);
    let ctx = canvas
        .get_context("2d")
        .ok()??
        .dyn_into::<CanvasRenderingContext2d>()
        .ok()?;
    ctx.draw_image_with_html_image_element_and_dw_and_dh(img, 0.0, 0.0, 16.0, 16.0).ok()?;
    let data = ctx.get_image_data(0.0, 0.0, 16.0, 16.0).ok()?.data();
    if data.len() < 16 * 16 * 4 {
        return None;
    }

    let mut samples: Vec<[f32; 5]> = Vec::with_capacity(256); // r, g, b, lum, chroma
    let mut avg_acc = [0.0_f32; 3];

    for chunk in data.chunks_exact(4).take(256) {
        let r = (chunk[0] as f32) / 255.0;
        let g = (chunk[1] as f32) / 255.0;
        let b = (chunk[2] as f32) / 255.0;
        let lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        let mx = r.max(g).max(b);
        let mn = r.min(g).min(b);
        let chroma = mx - mn;

        avg_acc[0] += r;
        avg_acc[1] += g;
        avg_acc[2] += b;
        samples.push([r, g, b, lum, chroma]);
    }

    let n = samples.len() as f32;
    let avg = [avg_acc[0] / n, avg_acc[1] / n, avg_acc[2] / n];
    let avg_lum = 0.2126 * avg[0] + 0.7152 * avg[1] + 0.0722 * avg[2];

    // Inspect top 18 most colorful lit pixels (lum > 0.11 so dark shadows do not vote)
    let mut vivid_pool: Vec<[f32; 5]> = samples
        .iter()
        .copied()
        .filter(|s| s[3] > 0.11)
        .collect();
    vivid_pool.sort_by(|a, b| b[4].partial_cmp(&a[4]).unwrap_or(std::cmp::Ordering::Equal));
    vivid_pool.truncate(18);

    let (p95_chroma, vivid_avg) = if vivid_pool.is_empty() {
        (0.0_f32, avg)
    } else {
        let mut vr = 0.0;
        let mut vg = 0.0;
        let mut vb = 0.0;
        let mut vc = 0.0;
        for s in &vivid_pool {
            vr += s[0];
            vg += s[1];
            vb += s[2];
            vc += s[4];
        }
        let k = vivid_pool.len() as f32;
        (vc / k, [vr / k, vg / k, vb / k])
    };

    // Guard pure B&W (Mezzotint Horizon, p95_chroma ~ 0.000) & dark black obsidian silk (Suspended Silk,
    // p95_chroma ~ 0.084, avg_lum ~ 0.14, cool bias) so neither turns washed-out fake blue
    let is_warm_subtle = vivid_avg[0] > vivid_avg[2] + 0.025;
    let is_monochrome_black =
        p95_chroma < 0.025 || (p95_chroma < 0.095 && avg_lum < 0.18 && !is_warm_subtle);

    if is_monochrome_black {
        // Soft slate-graphite top-left shadow gliding cleanly into luminous warm champagne pearl bottom-right (zero blue)
        let key = [0.34, 0.35, 0.37];
        let sec = [0.92, 0.90, 0.87];
        return Some((key, sec));
    }

    // Lift chromatic richness into lush vibrant silk tones
    let key = amplify_vibrant_chroma(vivid_avg, 0.76);

    // Search contrasting chromatic pixels that actually point in a different hue direction from `vivid_avg`
    let chroma_vec = |c: [f32; 3]| -> [f32; 3] {
        let l = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
        let v = [c[0] - l, c[1] - l, c[2] - l];
        let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(0.001);
        [v[0] / len, v[1] / len, v[2] / len]
    };
    let k_dir = chroma_vec(vivid_avg);

    let mut best_sec = [0.0_f32; 3];
    let mut best_w = 0.0001_f32;
    let mut sec_chroma_acc = 0.0_f32;
    for s in &samples {
        if s[3] <= 0.12 || s[4] < 0.08 {
            continue;
        }
        let s_dir = chroma_vec([s[0], s[1], s[2]]);
        let hue_dot = k_dir[0] * s_dir[0] + k_dir[1] * s_dir[1] + k_dir[2] * s_dir[2];
        if hue_dot > 0.55 {
            continue; // skip same-hue highlights (e.g., brighter gold inside amber prism)
        }
        let hue_sep = (1.0 - hue_dot).max(0.1);
        let w = hue_sep * s[4] * (0.4 + s[3]);
        best_sec[0] += s[0] * w;
        best_sec[1] += s[1] * w;
        best_sec[2] += s[2] * w;
        best_w += w;
        sec_chroma_acc += s[4] * w;
    }

    let sec_raw = [best_sec[0] / best_w, best_sec[1] / best_w, best_sec[2] / best_w];
    let sec_ce = sec_chroma_acc / best_w;

    // Pair primary hue cleanly with vibrant complementary studio counterpoint (always multi-hue!)
    let sec = if sec_ce > 0.18 && best_w > 0.02 {
        amplify_vibrant_chroma(sec_raw, 0.70)
    } else if key[2] > key[0] + 0.12 {
        // Cool azure/cyan optics (e.g., Crystalline Flora, Fluted Glass) paired with luminous iris-violet
        [0.58, 0.44, 0.96]
    } else if key[1] > key[0] && key[1] > key[2] {
        // Dichroic Emerald paired with warm golden champagne sunlight
        [0.96, 0.74, 0.36]
    } else {
        // Warm amber/copper/bronze (e.g., Amber Prism, Burnished Vessel, Oculus) paired with crisp mineral cerulean
        [0.30, 0.58, 0.95]
    };

    Some((key, sec))
}

fn spawn_plate_image_loader(
    gl: &GL,
    fallback_tint: [f32; 3],
    image_url: &str,
    slot_idx: usize,
    palettes: &Rc<RefCell<Vec<([f32; 3], [f32; 3])>>>,
    dirty_images: &Rc<Cell<bool>>,
) -> Result<(WebGlTexture, Closure<dyn FnMut()>), String> {
    let tex = create_placeholder_texture(gl, fallback_tint)?;
    let img = HtmlImageElement::new().map_err(|_| "HtmlImageElement failed")?;
    img.set_cross_origin(Some("anonymous"));

    let gl_clone = gl.clone();
    let img_clone = img.clone();
    let tex_clone = tex.clone();
    let dirty_clone = dirty_images.clone();
    let palettes_clone = palettes.clone();

    let cb = Closure::wrap(Box::new(move || {
        gl_clone.bind_texture(GL::TEXTURE_2D, Some(&tex_clone));
        gl_clone.tex_parameteri(
            GL::TEXTURE_2D,
            GL::TEXTURE_MIN_FILTER,
            GL::LINEAR_MIPMAP_LINEAR as i32,
        );
        gl_clone.tex_parameteri(GL::TEXTURE_2D, GL::TEXTURE_MAG_FILTER, GL::LINEAR as i32);
        gl_clone.tex_parameteri(GL::TEXTURE_2D, GL::TEXTURE_WRAP_S, GL::CLAMP_TO_EDGE as i32);
        gl_clone.tex_parameteri(GL::TEXTURE_2D, GL::TEXTURE_WRAP_T, GL::CLAMP_TO_EDGE as i32);
        if let Ok(Some(ext)) = gl_clone.get_extension("EXT_texture_filter_anisotropic") {
            let max_aniso = gl_clone
                .get_parameter(0x84FF) // MAX_TEXTURE_MAX_ANISOTROPY_EXT
                .ok()
                .and_then(|v| v.as_f64())
                .unwrap_or(1.0)
                .clamp(1.0, 16.0);
            if max_aniso > 1.0 && !ext.is_null() {
                gl_clone.tex_parameterf(GL::TEXTURE_2D, 0x84FE, max_aniso as f32);
            }
        }
        let _ = gl_clone.tex_image_2d_with_u32_and_u32_and_html_image_element(
            GL::TEXTURE_2D,
            0,
            GL::RGBA as i32,
            GL::RGBA,
            GL::UNSIGNED_BYTE,
            &img_clone,
        );
        gl_clone.generate_mipmap(GL::TEXTURE_2D);

        if let Some(pair) = extract_image_palette(&img_clone) {
            if let Ok(mut list) = palettes_clone.try_borrow_mut() {
                if let Some(slot) = list.get_mut(slot_idx) {
                    *slot = pair;
                }
            }
        }
        dirty_clone.set(true);
    }) as Box<dyn FnMut()>);

    img.set_onload(Some(cb.as_ref().unchecked_ref()));
    img.set_src(image_url);
    Ok((tex, cb))
}
