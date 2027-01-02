use loom_render::SceneUniform;
use loom_render::recipe::{
    CEL, COAT, EFFECTS, HEAVENS, LIT_CONTACT, LIT_EFFECTS, LIT_PLAIN, LIT_TRACED, LIVING, MEASURE,
    MOTION, PLACE, SCREEN, SHEER, STYLE, TENT, WEATHER, WEATHER_NONE,
};
use std::path::Path;
use wgpu::naga;

const GRID: &str = "const GRID: f32 = 32.0;";

const DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/src/shaders");

fn read(name: &str) -> String {
    std::fs::read_to_string(Path::new(DIR).join(name)).unwrap()
}

fn shaders() -> Vec<(String, String)> {
    let names = std::fs::read_dir(DIR).unwrap();
    let names = names.map(|entry| entry.unwrap().file_name().into_string().unwrap());
    names
        .filter_map(|name| Some((name.strip_suffix(".wgsl")?.to_owned(), read(&name))))
        .collect()
}

fn validate(what: &str, source: &str, more: naga::valid::Capabilities) {
    let module = naga::front::wgsl::parse_str(source)
        .unwrap_or_else(|e| panic!("{what}: {}", e.emit_to_string(source)));
    let flags = naga::valid::ValidationFlags::all();
    naga::valid::Validator::new(flags, naga::valid::Capabilities::default() | more)
        .validate(&module)
        .unwrap_or_else(|e| panic!("{what}: {}", e.emit_to_string(source)));
}

#[test]
fn every_shader_validates_without_a_gpu() {
    let shaders = shaders();
    for (name, own) in &shaders {
        let shared: &[&str] = match name.as_str() {
            "lit" => &[LIT_PLAIN, WEATHER_NONE, LIVING, CEL],
            "exposure" => &[GRID, MEASURE],
            "exposure_seen" => &[GRID, EFFECTS, MEASURE],
            "bloom_up" | "bloom_glow" => &[TENT],
            "prepass_cut" | "falling" => &[EFFECTS],
            "around" | "sky" => &[HEAVENS],
            "motion" => &[EFFECTS, MOTION],
            "particles" | "translucent" => &[EFFECTS, SHEER],
            "add" | "ao_blur" | "bounce" | "bounce_spread" | "contact" | "focus" | "focus_join"
            | "falling_open" | "settle" | "shafts" | "shafts_add" => &[EFFECTS, SCREEN],
            _ => &[],
        };
        let source = [&[PLACE, STYLE], shared, &[own]].concat().join("\n");
        validate(name, &source, naga::valid::Capabilities::empty());
    }
    let checked: Vec<_> = shaders.iter().map(|(name, _)| name).collect();
    assert_eq!(
        checked.len(),
        33,
        "add, ao's two, around, bloom's four, bounce's two, contact, decals, edges, enlarge, exposure's three, falling's two, focus's two, lit, motion, particles, prepass's two, settle, shadow, shafts' two, sky, tone and translucent: {checked:?}"
    );
}

#[test]
fn scene_uniform_layout_matches_every_shader_frame_prefix() {
    assert_eq!(size_of::<SceneUniform>(), 960);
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
        "air: vec4<f32>,",
    ];
    let mut frame_shaders = 0;
    let heavens = [("heavens".to_owned(), HEAVENS.to_owned())];
    for (name, source) in shaders().into_iter().chain(heavens) {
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
            "{name} Frame field count out of bounds: {fields:?}"
        );
        assert_eq!(
            fields.as_slice(),
            &expected[..fields.len()],
            "{name} Frame fields drifted from SceneUniform"
        );
        frame_shaders += 1;
    }
    assert_eq!(
        frame_shaders, 10,
        "lit, the heavens, ao, prepass's two, exposure_seen, decals, falling, particles and translucent declare Frame"
    );
}

#[test]
fn every_figure_shader_validates_with_the_parts_it_runs_with() {
    let own = |name: &str| read(&format!("figures/{name}.wgsl"));
    let lit = [read("lit.wgsl"), own("lit_figures")].join("\n");
    let effects = [EFFECTS, LIT_EFFECTS, "const HOLDS: f32 = 1.0;", WEATHER].join("\n");
    let (figure, depth) = (own("figure"), own("depth"));
    let sources: [&[&str]; 8] = [
        &[&figure, &own("skin")],
        &[&figure, PLACE, &own("dress"), &own("comb")],
        &[EFFECTS, MOTION, COAT, &own("motion")],
        &[&own("depth_whole"), COAT, &depth],
        &[EFFECTS, &own("depth_cut"), COAT, &depth],
        &[
            PLACE,
            STYLE,
            LIT_PLAIN,
            WEATHER_NONE,
            LIVING,
            CEL,
            COAT,
            &lit,
        ],
        &[PLACE, STYLE, &effects, LIT_CONTACT, LIVING, CEL, COAT, &lit],
        &[PLACE, STYLE, &effects, LIT_TRACED, LIVING, CEL, COAT, &lit],
    ];
    for source in sources {
        let packs = naga::valid::Capabilities::SHADER_FLOAT16_IN_FLOAT32;
        validate("a figure's shader", &source.join("\n"), packs);
    }
}
