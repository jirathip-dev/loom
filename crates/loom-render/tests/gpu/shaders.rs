use loom_render::SceneUniform;
use loom_render::recipe::{
    COAT, EFFECTS, LIT_EFFECTS, LIT_PLAIN, MEASURE, PLACE, SCREEN, SHEER, STYLE, TENT,
};
use std::path::Path;
use wgpu::naga;

const GRID: &str = "const GRID: f32 = 32.0;";

#[test]
fn every_shader_validates_without_a_gpu() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/shaders");
    let mut checked = Vec::new();
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|ext| ext != "wgsl") {
            continue;
        }
        let own = std::fs::read_to_string(&path).unwrap();
        let shared: &[&str] = match path.file_stem().and_then(|stem| stem.to_str()) {
            Some("lit") => &[LIT_PLAIN],
            Some("exposure") => &[GRID, MEASURE],
            Some("exposure_seen") => &[GRID, EFFECTS, MEASURE],
            Some("bloom_up" | "bloom_glow") => &[TENT],
            Some("prepass_cut") => &[EFFECTS],
            Some("particles" | "translucent") => &[EFFECTS, SHEER],
            Some(
                "add" | "ao_blur" | "bounce" | "bounce_spread" | "contact" | "focus" | "focus_join"
                | "settle" | "shafts" | "shafts_add",
            ) => &[EFFECTS, SCREEN],
            _ => &[],
        };
        let source = [&[PLACE, STYLE], shared, &[&own]].concat().join("\n");
        let module = naga::front::wgsl::parse_str(&source)
            .unwrap_or_else(|e| panic!("{}: {}", path.display(), e.emit_to_string(&source)));
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::default(),
        )
        .validate(&module)
        .unwrap_or_else(|e| panic!("{}: {}", path.display(), e.emit_to_string(&source)));
        checked.push(path);
    }
    assert_eq!(
        checked.len(),
        29,
        "add, ao's two, bloom's four, bounce's two, contact, decals, edges, enlarge, exposure's three, focus's two, lit, particles, prepass's two, settle, shadow, shafts' two, sky, tone and translucent: {checked:?}"
    );
}

#[test]
fn scene_uniform_layout_matches_every_shader_frame_prefix() {
    assert_eq!(size_of::<SceneUniform>(), 944);
    let expected = [
        "view_proj: mat4x4<f32>,",
        "eye: vec4<f32>,",
        "towards: vec4<f32>,",
        "light: vec4<f32>,",
        "ambient: vec4<f32>,",
        "sky: vec4<f32>,",
        "inverse: mat4x4<f32>,",
        "cascades: array<mat4x4<f32>, 3>,",
        "horizon: vec4<f32>,",
        "fog: vec4<f32>,",
        "point_pos: array<vec4<f32>, 16>,",
        "point_col: array<vec4<f32>, 16>,",
    ];
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/shaders");
    let mut frame_shaders = 0;
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|ext| ext != "wgsl") {
            continue;
        }
        let source = std::fs::read_to_string(&path).unwrap();
        let Some(after) = source.split("struct Frame {").nth(1) else {
            continue;
        };
        let body = after.split('}').next().unwrap();
        let fields: Vec<&str> = body
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .collect();
        assert!(
            !fields.is_empty() && fields.len() <= expected.len(),
            "{} Frame field count out of bounds: {fields:?}",
            path.display()
        );
        assert_eq!(
            fields.as_slice(),
            &expected[..fields.len()],
            "{} Frame fields drifted from SceneUniform",
            path.display()
        );
        frame_shaders += 1;
    }
    assert_eq!(
        frame_shaders, 9,
        "lit, sky, ao, prepass's two, exposure_seen, decals, particles and translucent declare Frame"
    );
}

#[test]
fn every_figure_shader_validates_with_the_parts_it_runs_with() {
    let read = |name: &str| {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/shaders");
        std::fs::read_to_string(dir.join(name)).unwrap()
    };
    let own = |name: &str| read(&format!("figures/{name}.wgsl"));
    let lit = [read("lit.wgsl"), own("lit_figures")].join("\n");
    let effects = [EFFECTS, LIT_EFFECTS].join("\n");
    let sources = [
        vec![own("figure"), own("skin")],
        vec![own("figure"), PLACE.into(), own("comb")],
        vec![own("depth_whole"), COAT.into(), own("depth")],
        vec![EFFECTS.into(), own("depth_cut"), COAT.into(), own("depth")],
        vec![
            PLACE.into(),
            STYLE.into(),
            LIT_PLAIN.into(),
            COAT.into(),
            lit.clone(),
        ],
        vec![PLACE.into(), STYLE.into(), effects, COAT.into(), lit],
    ];
    for source in sources.map(|parts| parts.join("\n")) {
        let module = naga::front::wgsl::parse_str(&source)
            .unwrap_or_else(|e| panic!("{}", e.emit_to_string(&source)));
        let flags = naga::valid::ValidationFlags::all();
        let packs = naga::valid::Capabilities::SHADER_FLOAT16_IN_FLOAT32;
        naga::valid::Validator::new(flags, naga::valid::Capabilities::default() | packs)
            .validate(&module)
            .unwrap_or_else(|e| panic!("{}", e.emit_to_string(&source)));
    }
}
