/// GLSL ES 3.00 shaders for the multi-pass FBO Apple Liquid Glass optical pipeline.
/// Features:
/// - Perspective 3D studio cyclorama & unified architectural gallery floor (`y = u_floor_y`)
/// - Calibrated ground-projected cast umbra/penumbra shadows + translucent optical caustics (`FLOOR_SHADOW_FRAG`)
/// - Calm, psychologically grounded museum skylight & spring-stabilized ambient tint (zero strobe/flicker)
/// - Pure optical Snell refraction, chromatic RGB rim dispersion & curved meniscus catchlights (`CARD_FRAG`)

pub const FULLSCREEN_VERT: &str = r#"#version 300 es
precision highp float;

layout(location = 0) in vec2 a_pos;
layout(location = 1) in vec2 a_uv;

out vec2 v_uv;

void main() {
  v_uv = a_uv;
  gl_Position = vec4(a_pos * 2.0, 0.0, 1.0);
}
"#;

pub const BG_FRAG: &str = r#"#version 300 es
precision highp float;

uniform vec2 u_resolution;
uniform vec2 u_pointer;
uniform vec3 u_ambient_tint;
uniform vec3 u_secondary_tint;
uniform float u_index_mix;
uniform float u_expand;
uniform float u_cam_z;
uniform float u_tan_half_fov;
uniform float u_aspect;
uniform float u_floor_y;

in vec2 v_uv;
out vec4 fragColor;

void main() {
  // Vibrant multi-stop silk aurora studio backdrop driven by primary + secondary
  // color grading extracted from the selected artwork (rich overlapping waves, never flat).
  vec3 tint_a = clamp(u_ambient_tint, vec3(0.06), vec3(0.99));
  vec3 tint_b = clamp(u_secondary_tint, vec3(0.06), vec3(0.99));

  // Crisp luminous highlights lifted safely just enough for dark optical glass text readability
  vec3 light_a = mix(tint_a, vec3(0.985), 0.14);
  vec3 light_b = mix(tint_b, vec3(0.985), 0.14);
  vec3 light_c = mix(tint_b, tint_a, 0.32);

  // Clean sunlit pearl studio canvas
  vec3 blend_mid = mix(light_a, light_b, 0.50);
  vec3 soft_light = mix(vec3(0.962, 0.968, 0.978), blend_mid, 0.16);
  vec3 cove_wall  = mix(vec3(0.935, 0.942, 0.955), blend_mid, 0.18);
  vec3 floor_near = mix(vec3(0.885, 0.896, 0.916), blend_mid, 0.24);
  vec3 floor_far  = mix(vec3(0.932, 0.940, 0.954), blend_mid, 0.18);

  vec3 wall_col = mix(cove_wall, soft_light, smoothstep(0.18, 0.96, v_uv.y));

  // Multi-pole soft radial gradients matching the rich multi-hue flow of Image 2:
  // 1) Top-Left bold key wave (e.g. molten amber, glacier cyan, emerald jade, or charcoal silk)
  vec2 tl_pos = vec2(0.15 + u_pointer.x * 0.04, 0.86 + u_pointer.y * 0.03);
  vec2 tl_d = (v_uv - tl_pos) * vec2(u_aspect * 0.68, 1.0);
  float wave_tl = exp(-dot(tl_d, tl_d) * 1.15);

  // 2) Bottom-Right bold contrasting counter-wave (iris violet, cerulean, warm bronze, or champagne)
  vec2 br_pos = vec2(0.85 - u_pointer.x * 0.04, 0.15 - u_pointer.y * 0.03);
  vec2 br_d = (v_uv - br_pos) * vec2(u_aspect * 0.66, 1.0);
  float wave_br = exp(-dot(br_d, br_d) * 1.10);

  // 3) Top-Right transitional harmonic mist so header spans full chromatic depth
  vec2 tr_d = (v_uv - vec2(0.88, 0.86)) * vec2(u_aspect * 0.78, 1.0);
  float wave_tr = exp(-dot(tr_d, tr_d) * 1.45);

  // 4) Bottom-Left warm/cool echo under dock & left foreground
  vec2 bl_d = (v_uv - vec2(0.14, 0.14)) * vec2(u_aspect * 0.78, 1.0);
  float wave_bl = exp(-dot(bl_d, bl_d) * 1.55);

  wall_col = mix(wall_col, light_a, wave_tl * 0.62);
  wall_col = mix(wall_col, light_b, wave_br * 0.60);
  wall_col = mix(wall_col, mix(light_c, vec3(0.97), 0.18), wave_tr * 0.38);
  wall_col = mix(wall_col, mix(light_a, light_b, 0.62), wave_bl * 0.42);

  // Real 3D perspective studio floor intersection at y = u_floor_y
  vec2 ndc = v_uv * 2.0 - 1.0;
  vec3 rd = normalize(vec3(ndc.x * u_aspect * u_tan_half_fov, ndc.y * u_tan_half_fov, -1.0));

  vec3 overview_col = wall_col;
  if (rd.y < -0.002) {
    float t_hit = -u_floor_y / (-rd.y);
    vec2 floor_xz = vec2(0.0, u_cam_z) + rd.xz * t_hit;

    // Seamless studio cyclorama curve
    float cove_blend = smoothstep(-0.015, -0.155, rd.y) * smoothstep(32.0, 5.5, t_hit);
    vec3 ground_base = mix(floor_far, floor_near, smoothstep(19.0, 5.5, t_hit));

    // Propagate directional light waves smoothly across physical floor
    float floor_dir = clamp(floor_xz.x * 0.12 + 0.5, 0.0, 1.0);
    vec3 floor_grad = mix(light_a, light_b, floor_dir);
    ground_base = mix(ground_base, floor_grad, smoothstep(22.0, 5.5, t_hit) * 0.42);

    // Perspective gallery floor seam grid (1.5m world modules locked to y = u_floor_y)
    float tile = 1.5;
    vec2 coord = floor_xz / tile;
    vec2 grid_d = abs(fract(coord - 0.5) - 0.5) / max(fwidth(coord), vec2(0.0005));
    float floor_line = 1.0 - min(min(grid_d.x, grid_d.y), 1.0);
    float line_fade = smoothstep(22.0, 6.5, t_hit) * 0.22 * (1.0 - u_expand * 0.72);
    vec3 line_tint = mix(vec3(0.58, 0.62, 0.70), blend_mid * 0.55, 0.28);
    ground_base = mix(ground_base, line_tint, floor_line * line_fade);

    // Subtle glowing floor pool directly beneath foreground exhibition cascade
    float floor_pool = exp(-dot(floor_xz * vec2(0.16, 0.12), floor_xz * vec2(0.16, 0.12)));
    ground_base += (light_a * 0.036 + vec3(0.010)) * floor_pool * (1.0 - u_expand * 0.45);

    overview_col = mix(wall_col, ground_base, cove_blend);
  }

  // Architectural wall with 180px hairline gallery grid over the multi-tone aurora waves
  vec2 px = v_uv * u_resolution;
  float wall_step = 180.0;
  float wx = abs(mod(px.x + 0.5, wall_step) - 0.5);
  float wy = abs(mod(px.y + 0.5, wall_step) - 0.5);
  float wall_grid = max(1.0 - smoothstep(0.0, 1.15, wx), 1.0 - smoothstep(0.0, 1.15, wy));
  vec3 index_col = mix(wall_col, mix(vec3(0.68, 0.72, 0.78), blend_mid * 0.62, 0.26), wall_grid * 0.22);

  vec3 col = mix(overview_col, index_col, u_index_mix);

  // Clean hairline architectural grid in Inspect view (without erasing gradient vibrancy)
  vec3 inspect_grid_col = mix(col, mix(vec3(0.68, 0.72, 0.78), blend_mid * 0.62, 0.24), wall_grid * 0.15);
  col = mix(col, inspect_grid_col, u_expand * 0.75);

  // Subtle luminous glow behind center artwork using active key+secondary blend (no grey wash)
  vec2 center_aspect = (v_uv - vec2(0.50, 0.50)) * vec2(u_aspect * 0.85, 1.0);
  float halo = exp(-dot(center_aspect, center_aspect) * 1.45);
  vec3 silk_glow = mix(vec3(0.975), mix(light_a, light_b, 0.42), 0.36);
  col = mix(col, silk_glow, halo * (0.22 + u_expand * 0.10 - u_index_mix * 0.08));

  // Calm overhead key light shimmer (zero flicker)
  vec2 skylight = vec2(0.46 + u_pointer.x * 0.06, 0.72 + u_pointer.y * 0.05);
  float sky_soft = exp(-distance(v_uv, skylight) * 1.65);
  col += (light_a * 0.020 + vec3(0.008)) * sky_soft * (1.0 - u_expand * 0.35);

  // Subtle 8-bit dither prevents gradient banding on silky backgrounds
  col += (fract(sin(dot(gl_FragCoord.xy, vec2(12.9898, 78.233))) * 43758.5453) - 0.5) / 255.0;
  fragColor = vec4(clamp(col, vec3(0.0), vec3(1.0)), 1.0);
}
"#;

pub const SCREEN_FRAG: &str = r#"#version 300 es
precision highp float;

uniform sampler2D u_tex;
in vec2 v_uv;
out vec4 fragColor;

void main() {
  fragColor = texture(u_tex, v_uv);
}
"#;

pub const CARD_VERT: &str = r#"#version 300 es
precision highp float;

layout(location = 0) in vec2 a_pos;
layout(location = 1) in vec2 a_uv;

uniform mat4 u_mvp;
uniform mat4 u_model;
uniform float u_curve;

out vec2 v_uv;
out vec2 v_screen_uv;
out vec3 v_world_pos;
out vec3 v_normal;

void main() {
  v_uv = a_uv;
  float bend = u_curve * (0.10 - a_pos.x * a_pos.x);
  vec4 local_pos = vec4(a_pos, bend, 1.0);
  vec4 world = u_model * local_pos;
  v_world_pos = world.xyz;
  vec3 local_n = normalize(vec3(2.0 * u_curve * a_pos.x, 0.0, 1.0));
  v_normal = normalize(mat3(u_model) * local_n);

  vec4 clip = u_mvp * local_pos;
  v_screen_uv = (clip.xy / max(clip.w, 0.0001)) * 0.5 + 0.5;
  gl_Position = clip;
}
"#;

/// Soft inter-card / wall elevation shadow (stronger in Index grid mode, gentle AO behind stacked cards).
pub const SHADOW_FRAG: &str = r#"#version 300 es
precision highp float;

uniform float u_opacity;
uniform float u_card_aspect;
uniform vec3 u_tint;

in vec2 v_uv;
out vec4 fragColor;

float sd_round_box(vec2 p, vec2 b, float r) {
  vec2 q = abs(p) - b + vec2(r);
  return min(max(q.x, q.y), 0.0) + length(max(q, 0.0)) - r;
}

void main() {
  if (u_opacity <= 0.005) discard;
  vec2 p = (v_uv - 0.5) * vec2(u_card_aspect, 1.0);
  float d = sd_round_box(p, vec2(u_card_aspect * 0.42, 0.42), 0.06);
  float falloff = exp(-max(0.0, d) * 11.5) * smoothstep(0.22, -0.06, d);
  vec3 col = mix(vec3(0.10, 0.12, 0.17), u_tint * 0.40, 0.20);
  float a = falloff * u_opacity;
  fragColor = vec4(col * a, a);
}
"#;

/// Physical perspective-projected ground shadow lying flat on the studio floor (`y = u_floor_y`),
/// featuring elevation-responsive umbra + penumbra softness plus subtle stained-glass caustic transmission.
pub const FLOOR_SHADOW_FRAG: &str = r#"#version 300 es
precision highp float;

uniform float u_opacity;
uniform float u_card_aspect;
uniform float u_elevation;
uniform float u_hover;
uniform vec3 u_tint;

in vec2 v_uv;
out vec4 fragColor;

float sd_round_box(vec2 p, vec2 b, float r) {
  vec2 q = abs(p) - b + vec2(r);
  return min(max(q.x, q.y), 0.0) + length(max(q, 0.0)) - r;
}

void main() {
  if (u_opacity <= 0.005) discard;

  // Center local footprint inside wide soft penumbra quad
  vec2 p = (v_uv - 0.5) * vec2(u_card_aspect, 1.0);
  float elev = clamp(u_elevation, 0.0, 3.2);

  // Higher objects (or hovered lifted plates) cast wider, softer penumbras
  float core_w = u_card_aspect * 0.27;
  float core_h = 0.22 + elev * 0.03;
  float radius = 0.10 + elev * 0.04;
  float d = sd_round_box(p, vec2(core_w, core_h), radius);

  // Tight contact umbra near floor + smooth architectural softbox penumbra
  float umbra_k = mix(15.0, 5.2, clamp(elev * 0.52, 0.0, 1.0));
  float umbra = exp(-max(0.0, d) * umbra_k) * smoothstep(0.18 + elev * 0.07, -0.04, d);
  float penumbra = exp(-max(0.0, d) * 4.2) * smoothstep(0.32 + elev * 0.08, -0.08, d);

  // Subtle colored caustic glow where light refracts through the translucent glass slab
  float caustic_band = smoothstep(0.10, -0.04, d) * (1.0 - smoothstep(-0.02, -0.14, d));
  vec3 neutral_shadow = vec3(0.075, 0.092, 0.135);
  vec3 caustic_tint = mix(neutral_shadow, u_tint * 0.52, 0.34);
  vec3 shadow_rgb = mix(neutral_shadow, caustic_tint, caustic_band * 0.55);

  float height_atten = 1.0 / (1.0 + elev * 0.42);
  float hover_soft = 1.0 - u_hover * 0.18;
  float a = (umbra * 0.25 * height_atten + penumbra * 0.11 * (1.0 - elev * 0.14))
          * hover_soft
          * u_opacity;

  a = clamp(a, 0.0, 0.40);
  if (a <= 0.002) discard;

  fragColor = vec4(shadow_rgb * a, a);
}
"#;

pub const CARD_FRAG: &str = r#"#version 300 es
precision highp float;

uniform sampler2D u_bg_tex;
uniform sampler2D u_art_tex;
uniform float u_art_aspect;
uniform float u_card_aspect;
uniform float u_opacity;
uniform float u_hover;
uniform float u_expand;
uniform float u_index_mix;
uniform float u_art_zoom;
uniform float u_use_bg;
uniform vec2 u_pointer;
uniform vec3 u_tint;

in vec2 v_uv;
in vec2 v_screen_uv;
in vec3 v_world_pos;
in vec3 v_normal;

out vec4 fragColor;

float sd_round_box(vec2 p, vec2 b, float r) {
  vec2 q = abs(p) - b + vec2(r);
  return min(max(q.x, q.y), 0.0) + length(max(q, 0.0)) - r;
}

vec2 sd_grad(vec2 p, vec2 b, float r) {
  const float e = 0.0018;
  float dx = sd_round_box(p + vec2(e, 0.0), b, r) - sd_round_box(p - vec2(e, 0.0), b, r);
  float dy = sd_round_box(p + vec2(0.0, e), b, r) - sd_round_box(p - vec2(0.0, e), b, r);
  return normalize(vec2(dx, dy) + vec2(1e-5));
}

void main() {
  if (u_opacity <= 0.005) discard;

  vec2 p = (v_uv - 0.5) * vec2(u_card_aspect, 1.0);
  // Inset the rounded SDF inside the raster quad so all 4 tilted borders receive full sub-pixel AA
  vec2 half_ext = vec2(u_card_aspect * 0.5, 0.5) - vec2(0.014);
  float corner_r = mix(0.036, 0.022, u_expand);

  float d = sd_round_box(p, half_ext, corner_r);
  float edge_aa = max(length(vec2(dFdx(d), dFdy(d))) * 1.05, 0.0005);
  float mask = 1.0 - smoothstep(-edge_aa, edge_aa, d);
  if (mask <= 0.002) discard;

  float inset = max(0.0, -d);
  float bezel_w = mix(0.038, 0.022, u_expand);
  float rim_t = 1.0 - clamp(inset / bezel_w, 0.0, 1.0);
  float lens_slope = smoothstep(0.0, 1.0, rim_t);
  vec2 grad = sd_grad(p, half_ext, corner_r);

  vec2 art_uv = v_uv;
  if (u_art_aspect > u_card_aspect) {
    float scale = u_card_aspect / max(u_art_aspect, 0.01);
    art_uv.x = (v_uv.x - 0.5) * scale + 0.5;
  } else {
    float scale = u_art_aspect / max(u_card_aspect, 0.01);
    art_uv.y = (v_uv.y - 0.5) * scale + 0.5;
  }
  art_uv.y = 1.0 - art_uv.y;
  art_uv = (art_uv - 0.5) / max(u_art_zoom, 1.0) + 0.5;

  vec2 internal_refract = grad * (lens_slope * lens_slope * 0.012);
  vec2 art_uv_refr = clamp(art_uv - vec2(internal_refract.x, -internal_refract.y), vec2(0.001), vec2(0.999));

  float disp = (lens_slope * 0.0030) * (1.0 + u_hover * 0.14) * (1.0 - u_expand * 0.65);
  float ar = texture(u_art_tex, clamp(art_uv_refr + vec2(grad.x, -grad.y) * disp, 0.001, 0.999), -0.65).r;
  float ag = texture(u_art_tex, art_uv_refr, -0.65).g;
  float ab = texture(u_art_tex, clamp(art_uv_refr - vec2(grad.x, -grad.y) * disp, 0.001, 0.999), -0.65).b;
  vec3 art_col = vec3(ar, ag, ab);

  vec3 bg_col = vec3(0.955, 0.960, 0.972);
  if (u_use_bg > 0.5) {
    vec2 bg_refract = grad * (lens_slope * 0.036 + 0.004) + v_normal.xy * 0.010;
    vec2 bg_uv = clamp(v_screen_uv - bg_refract, vec2(0.002), vec2(0.998));
    float br = texture(u_bg_tex, clamp(bg_uv + grad * (disp * 1.35), 0.002, 0.998)).r;
    float bg = texture(u_bg_tex, bg_uv).g;
    float bb = texture(u_bg_tex, clamp(bg_uv - grad * (disp * 1.35), 0.002, 0.998)).b;
    bg_col = vec3(br, bg, bb);
  }

  // Full lossless interior image fidelity with crystal optical edge refraction only on the glass bezel
  float base_clarity = mix(0.95, 0.99, u_index_mix);
  float glass_clarity = mix(base_clarity, 0.99, u_hover);
  glass_clarity = mix(glass_clarity, 1.0, u_expand);

  vec3 transmitted = mix(bg_col, bg_col * (art_col * 1.04), 0.62);
  vec3 surface_col = mix(transmitted, art_col, glass_clarity);

  float rim_mix = pow(rim_t, 2.4) * (1.0 - u_expand * 0.65);
  surface_col = mix(surface_col, bg_col * 1.02, rim_mix * 0.38);

  // Subtle top skylight shading: softly lit crown & delicately grounded bottom edge
  float top_sky = mix(0.955, 1.02, smoothstep(0.0, 0.72, v_uv.y));
  surface_col *= mix(top_sky, 1.0, u_expand * 0.75);

  vec3 glass_n = normalize(v_normal + vec3(grad * (lens_slope * 0.68), 0.0));
  vec3 view_dir = vec3(0.0, 0.0, 1.0);
  // Steady museum overhead-left key light gently modulated by smoothed cursor reflection
  vec3 light_dir = normalize(vec3(-0.28 + u_pointer.x * 0.24, 0.88 + u_pointer.y * 0.16, 1.18));
  vec3 half_vec = normalize(light_dir + view_dir);

  float spec = pow(max(dot(glass_n, half_vec), 0.0), 68.0);
  float rim_sheen = pow(1.0 - clamp(dot(glass_n, view_dir), 0.0, 1.0), 2.6);

  float bevel_catch = pow(clamp(dot(grad, normalize(light_dir.xy)), 0.0, 1.0), 2.0);
  float rim_px = max(edge_aa * 1.35, 0.0028);
  float edge_stroke = 1.0 - smoothstep(rim_px * 0.45, rim_px * 2.2 + 0.0055, inset);

  vec3 glass_specular = vec3(1.0, 0.996, 0.992) * (
    spec * (0.28 + u_hover * 0.10)
    + rim_sheen * (0.20 + 0.22 * bevel_catch)
    + edge_stroke * (0.52 + 0.32 * bevel_catch)
  );

  // Broad silk skylight reflection (smooth, non-flashing)
  float sheen_band = exp(-pow((v_uv.x - v_uv.y * 0.55 - 0.18 - u_pointer.x * 0.12) * 2.1, 2.0));
  surface_col += vec3(1.0) * (sheen_band * (0.022 + u_hover * 0.026) * (1.0 - u_expand * 0.75));
  surface_col += glass_specular;

  float shape_alpha = mask * u_opacity;
  fragColor = vec4(surface_col * shape_alpha, shape_alpha);
}
"#;
