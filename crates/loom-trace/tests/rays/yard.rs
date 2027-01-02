use loom_film::{Camera, Film, Moment, Shot};
use loom_render::{
    Atmosphere, Coat, CoatId, Cutaway, Decal, Dressed, Emitter, EnvironmentLight, Eye, Fibres,
    Figure, Flesh, Gpu, Hair, Hemisphere, Instance, LampShadows, Light, Look, Mat4, Material,
    MaterialId, MeshId, PbrSurface, PointLight, Rim, Scene, Skin, Stylised, SunShafts, TextureId,
    Translucent, Triplanar, Vec2, Vec3, Vertex, Visibility, Water, WaterReflections, Weather, Wind,
    Worn,
};
use std::f32::consts::{PI, TAU};

pub const SIZE: (u32, u32) = (96, 64);
pub const GALE: f32 = 12.0;
const DAY: Light = light(Vec3::new(-0.4, 1.0, 0.5), [2.2, 2.1, 1.9]);
const DARK: Light = light(Vec3::Y, [0.0; 3]);

const fn light(towards: Vec3, colour: [f32; 3]) -> Light {
    Light { towards, colour }
}

const fn clear(colour: [f32; 4], glow: [f32; 3], edge: f32) -> Translucent {
    Translucent { colour, glow, edge }
}

pub struct Yard {
    ball: MeshId,
    skin: MeshId,
    coat: CoatId,
    fur: CoatId,
    floor: MeshId,
    blade: MeshId,
    plaster: MaterialId,
    red: MaterialId,
    gold: MaterialId,
    pond: MaterialId,
    glass: MaterialId,
    drawn: MaterialId,
    flesh: MaterialId,
    hair: MaterialId,
    ward: MaterialId,
    rim: MaterialId,
    lit: MaterialId,
    broken: MaterialId,
    striped: MaterialId,
    bumpy: MaterialId,
    veil: MaterialId,
    dim: MaterialId,
    last: Option<MeshId>,
}

pub type Set = fn(Scene, &Yard, Moment) -> Scene;

fn vertex(at: Vec3, normal: Vec3) -> Vertex {
    Vertex {
        at: at.to_array(),
        normal: normal.to_array(),
        uv: [0.0; 2],
        colour: [255; 4],
    }
}

fn ball() -> (Vec<Vertex>, Vec<u32>) {
    let (rings, spokes) = (16_u16, 24_u16);
    let (mut corners, mut order) = (Vec::new(), Vec::new());
    for ring in 0..=rings {
        for spoke in 0..=spokes {
            let down = f32::from(ring) / f32::from(rings) * PI;
            let round = f32::from(spoke) / f32::from(spokes) * TAU;
            let flat = Vec3::new(round.sin(), 0.0, round.cos()) * down.sin();
            let way = flat + Vec3::Y * down.cos();
            corners.push(vertex(way * 0.5, way));
            if ring < rings && spoke < spokes {
                let a = u32::from(ring * (spokes + 1) + spoke);
                let b = a + u32::from(spokes) + 1;
                order.extend([a, b, a + 1, a + 1, b, b + 1]);
            }
        }
    }
    (corners, order)
}

fn floor(gpu: &mut Gpu) -> MeshId {
    let sides = [(-0.5, -0.5), (-0.5, 0.5), (0.5, 0.5), (0.5, -0.5)];
    let corners = sides.map(|(x, z)| vertex(Vec3::new(x, 0.0, z), Vec3::Y));
    gpu.mesh(&corners, &[0, 1, 2, 0, 2, 3])
}

fn blade(gpu: &mut Gpu) -> MeshId {
    let sides = [(-0.2, 0.0), (0.2, 0.0), (0.0, 1.0)];
    let corners = sides.map(|(x, y)| vertex(Vec3::new(x, y, 0.0), Vec3::Z));
    gpu.mesh(&corners, &[0, 1, 2])
}

pub fn at(place: Vec3, size: Vec3) -> [Instance; 1] {
    let place = Mat4::from_translation(place) * Mat4::from_scale(size);
    [Instance::new(place, [1.0; 4])]
}

fn stylised(fibre: TextureId) -> Material {
    Material {
        colour: [0.5; 3],
        sheen: [0.0; 3],
        roughness: 0.9,
        fuzz: 0.5,
        fibre,
        stylised: Stylised {
            wrap: Some(0.3),
            hemisphere: Some(Hemisphere {
                warm: [1.0; 3],
                cool: [0.5; 3],
            }),
            rim: Some(Rim {
                colour: [1.0; 3],
                strength: 0.5,
            }),
            triplanar: None,
        },
    }
}

fn lit(texture: TextureId) -> PbrSurface {
    PbrSurface {
        colour: [0.0; 3],
        roughness: 1.0,
        metallic: 0.0,
        emissive: [4.0; 3],
        texture,
        world_tiles: 0.0,
        bump: 0.0,
        hemisphere: None,
    }
}

fn striped(gpu: &mut Gpu, bands: [[u8; 4]; 2]) -> MaterialId {
    let fibre = gpu.texture(bands.as_flattened(), (2, 1));
    let triplanar = Some(Triplanar { tiles: 1.0 });
    let stylised = Stylised {
        triplanar,
        ..Stylised::default()
    };
    gpu.material(&Material {
        colour: [0.8; 3],
        sheen: [0.0; 3],
        roughness: 1.0,
        fuzz: 0.5,
        fibre,
        stylised,
    })
}

fn dim(gpu: &mut Gpu) -> MaterialId {
    let texture = gpu.texture(&[128, 128, 255, 128].repeat(4), (2, 2));
    gpu.surface(&PbrSurface {
        colour: [0.8, 0.3, 0.2],
        emissive: [0.0; 3],
        ..lit(texture)
    })
}

fn broken_numbers(texture: TextureId) -> PbrSurface {
    PbrSurface {
        colour: [0.5, f32::NAN, -3.0],
        roughness: f32::NAN,
        metallic: -4.0,
        emissive: [-5.0, 0.2, f32::INFINITY],
        world_tiles: f32::NAN,
        bump: -1.0,
        ..lit(texture)
    }
}

fn wool() -> Coat {
    Coat {
        length: 0.06,
        width: 0.004,
        density: 30_000.0,
        wool: 0.05,
        ..Coat::default()
    }
}

fn fur() -> Fibres {
    Fibres {
        tip: [0.3, 1.9, 1.9],
        droop: 1.0,
        under: 0.3,
        mottle: 0.4,
        ..Fibres::from(Coat {
            wool: 0.0,
            ..wool()
        })
    }
}

impl Yard {
    pub fn new(gpu: &mut Gpu) -> Self {
        let flat = gpu.texture(&[128, 128, 255, 255], (1, 1));
        let paint = |gpu: &mut Gpu, colour, [roughness, metallic]: [f32; 2]| {
            gpu.surface(&PbrSurface {
                colour,
                roughness,
                metallic,
                emissive: [0.0; 3],
                texture: flat,
                world_tiles: 0.0,
                bump: 0.0,
                hemisphere: None,
            })
        };
        let (corners, order) = ball();
        let one = Skin {
            joints: [0; 4],
            weights: [1.0, 0.0, 0.0, 0.0],
        };
        let coat = wool();
        let roots = coat.roots(&corners, &order, &[]);
        Self {
            ball: gpu.mesh(&corners, &order),
            skin: gpu.skinned_mesh(&corners, &vec![one; corners.len()], &order),
            coat: gpu.coat(&coat, &roots),
            fur: gpu.fibres(&fur(), &roots),
            floor: floor(gpu),
            blade: blade(gpu),
            plaster: paint(gpu, [0.45, 0.42, 0.38], [0.95, 0.0]),
            red: paint(gpu, [0.6, 0.12, 0.08], [0.9, 0.0]),
            gold: paint(gpu, [0.9, 0.6, 0.2], [0.6, 1.0]),
            pond: gpu.water(&Water::default()),
            glass: gpu.translucent(&clear([0.2, 0.5, 0.9, 0.5], [0.0; 3], 0.3)),
            drawn: gpu.material(&stylised(flat)),
            flesh: gpu.flesh(&Flesh {
                colour: [0.5, 0.3, 0.2],
                scatter: [0.3, 0.1, 0.05],
                roughness: 0.5,
                oil: 0.2,
                pores: flat,
                tiles: 20.0,
                depth: 0.5,
            }),
            hair: gpu.hair(&Hair {
                colour: [0.1; 3],
                roughness: 0.3,
                shine: 0.5,
            }),
            ward: gpu.translucent(&clear([0.0; 4], [0.2, 0.5, 0.9], 0.0)),
            rim: gpu.translucent(&clear([0.0; 4], [1.0, 0.8, 0.6], 1.0)),
            lit: gpu.surface(&lit(flat)),
            broken: gpu.surface(&broken_numbers(flat)),
            striped: striped(gpu, [[128, 128, 255, 255], [128, 128, 255, 20]]),
            bumpy: striped(gpu, [[60, 128, 235, 255], [196, 128, 235, 255]]),
            veil: gpu.translucent(&clear([1.0, 1.0, 1.0, 0.25], [0.0; 3], 0.0)),
            dim: dim(gpu),
            last: None,
        }
    }
}

const MIDDLE: Vec3 = Vec3::new(0.0, 0.8, 0.0);

fn eye(now: Moment) -> Eye {
    Camera::new(Vec3::new(0.0, 2.0, 6.0), MIDDLE).eye(now.aspect)
}

pub fn film(set: Set) -> Film<Yard> {
    film_of(SIZE, set)
}

pub fn film_of(size: (u32, u32), set: Set) -> Film<Yard> {
    let shot = Shot::new("yard", 1.0, move |_, yard: &mut Yard, now| {
        let mut scene = Scene::new(eye(now), DAY, [0.35, 0.5, 0.75], [0.45, 0.48, 0.52]);
        scene = scene.with_time(now.clock());
        let wide = at(Vec3::ZERO, Vec3::new(60.0, 1.0, 60.0));
        scene.draw(yard.floor, yard.plaster, &wide);
        set(scene, yard, now)
    });
    Film::new(size, 24, vec![shot]).unwrap()
}

pub fn things(mut scene: Scene, yard: &Yard, now: Moment) -> Scene {
    let along = Vec3::new(-2.0 + 4.0 * now.at, 1.6, 0.0);
    scene.draw(yard.ball, yard.red, &at(along, Vec3::ONE));
    let gold = at(Vec3::new(-1.6, 0.5, 0.5), Vec3::ONE);
    scene.draw(yard.ball, yard.gold, &gold);
    let mut blades = Vec::new();
    for n in 0_u8..12 {
        let place = Vec3::new(f32::from(n) * 0.25 - 1.4, 0.0, -1.0);
        let [blade] = at(place, Vec3::ONE);
        blades.push(Instance { sway: 0.4, ..blade });
    }
    scene.draw(yard.blade, yard.red, &blades);
    scene.wind(Wind {
        speed: 5.0,
        ..Wind::default()
    });
    let glass = at(Vec3::new(1.6, 0.6, 1.0), Vec3::ONE);
    scene.translucent(yard.ball, yard.glass, &glass);
    scene.point_light(PointLight {
        position: Vec3::new(2.4, 1.2, -0.5),
        colour: [4.0, 2.0, 0.6],
        radius: 4.0,
    });
    let blue = [0.1, 0.2, 0.7, 1.0];
    scene.decal(Decal::ground(Vec3::Z * 2.5, Vec2::ONE, 0.5, 0.2, blue));
    scene.emitter(Emitter::smoke(2, Vec3::new(-2.6, 0.2, 0.0), now.at + 5.0));
    scene
}

pub fn woolly(scene: Scene, yard: &Yard, now: Moment) -> Scene {
    coated(scene, yard, (yard.red, now.at))
}

pub fn dim_wool(_: Scene, yard: &Yard, now: Moment) -> Scene {
    coated(close_to(now), yard, (yard.dim, 0.0))
}

fn close_to(now: Moment) -> Scene {
    let sun = light(Vec3::new(-0.4, 1.0, 0.5), [1.5; 3]);
    let middle = Vec3::Y * 1.1;
    let eye = Camera::new(middle + Vec3::Z * 2.2, middle).eye(now.aspect);
    Scene::new(eye, sun, [0.0; 3], [0.5; 3])
}

/// The woolly ball in materials whose texture, by its shade or its bends alone, glow, metal and waves its fibres lack.
pub fn odd_wools(yard: &Yard, now: Moment) -> [Scene; 5] {
    let odd = [yard.striped, yard.bumpy, yard.lit, yard.gold, yard.pond];
    odd.map(|material| coated(empty(now), yard, (material, now.at)))
}

/// The ball in skin and the ball in hair, neither of which has any strength of its own.
pub fn plainest(gpu: &mut Gpu, yard: &Yard, now: Moment) -> [Scene; 2] {
    let pores = gpu.texture(&[128, 128, 255, 255], (1, 1));
    let skin = gpu.flesh(&Flesh {
        colour: [0.5; 3],
        scatter: [0.0; 3],
        roughness: 0.5,
        oil: 0.0,
        pores,
        tiles: 0.0,
        depth: 0.0,
    });
    let hair = gpu.hair(&Hair {
        colour: [0.5; 3],
        roughness: 0.5,
        shine: 0.0,
    });
    [skin, hair].map(|own| {
        let mut scene = empty(now);
        scene.draw(yard.ball, own, &at(Vec3::Y, Vec3::ONE));
        scene
    })
}

/// The ball in fur, pressed and wet on the side of the eye.
pub fn furry(_: Scene, yard: &Yard, now: Moment) -> Scene {
    let worn = Worn {
        at: Vec3::Z * 0.5,
        radius: 0.4,
        pressed: 0.8,
        wet: 0.5,
    };
    let figure = Figure {
        coat: Some(yard.fur),
        ..woolly_ball(yard, yard.plaster, 0.0)
    };
    dressed(close_to(now), figure.worn([worn]))
}

const RED: [f32; 4] = [0.8, 0.02, 0.02, 1.0];

/// The ball in wool, seen close.
pub fn close_wool(_: Scene, yard: &Yard, now: Moment) -> Scene {
    coated(close_to(now), yard, (yard.plaster, 0.0))
}

fn mark_before_the_skin(mut scene: Scene) -> Scene {
    let deep = 0.4;
    let middle = Vec3::new(0.0, 1.1, 1.0 + deep / 2.0);
    let place = Mat4::from_translation(middle)
        * Mat4::from_rotation_x(PI / 2.0)
        * Mat4::from_scale(Vec3::new(1.4, deep, 1.4));
    scene.decal(Decal {
        place,
        colour: RED,
        soft: 0.0,
        texture: None,
    });
    scene
}

pub fn marked_wool(scene: Scene, yard: &Yard, now: Moment) -> Scene {
    mark_before_the_skin(close_wool(scene, yard, now))
}

/// The ball in fur as it grows, with that mark.
pub fn marked_fur(_: Scene, yard: &Yard, now: Moment) -> Scene {
    let figure = Figure {
        coat: Some(yard.fur),
        ..woolly_ball(yard, yard.plaster, 0.0)
    };
    mark_before_the_skin(dressed(close_to(now), figure))
}

/// The ball in wool with a red mark from above on all of it: its sides turn from the mark.
pub fn wool_marked_from_above(scene: Scene, yard: &Yard, now: Moment) -> Scene {
    let mut scene = close_wool(scene, yard, now);
    scene.decal(Decal::ground(Vec3::Y * 1.1, Vec2::ONE * 3.0, 3.0, 0.0, RED));
    scene
}

fn dressed(mut scene: Scene, figure: impl Into<Dressed>) -> Scene {
    scene.figure(figure);
    scene
}

fn woolly_ball(yard: &Yard, material: MaterialId, turned: f32) -> Figure {
    let [skin] = at(Vec3::new(turned, 1.1, 0.0), Vec3::ONE * 2.0);
    Figure {
        mesh: yard.skin,
        material,
        at: skin,
        palette: vec![Mat4::from_rotation_y(turned)],
        coat: Some(yard.coat),
    }
}

fn coated(scene: Scene, yard: &Yard, (material, turned): (MaterialId, f32)) -> Scene {
    dressed(scene, woolly_ball(yard, material, turned))
}

pub fn pond(mut scene: Scene, yard: &Yard, _: Moment) -> Scene {
    let pond = at(Vec3::new(0.0, 0.05, 2.0), Vec3::new(9.0, 1.0, 4.0));
    scene.draw(yard.floor, yard.pond, &pond);
    scene
}

/// The pond in a gale with a red mark on it.
pub fn marked_pond(mut scene: Scene, yard: &Yard, now: Moment) -> Scene {
    scene.wind(Wind {
        speed: GALE,
        ..Wind::default()
    });
    let red = [0.7, 0.05, 0.05, 1.0];
    let there = Vec3::new(0.0, 0.05, 2.0);
    scene.decal(Decal::ground(there, Vec2::new(4.0, 2.0), 0.5, 0.1, red));
    pond(scene, yard, now)
}

/// A skinned ball in bands, turned and pushed by its bone.
pub fn banded(mut scene: Scene, yard: &Yard, now: Moment) -> Scene {
    let bone = Mat4::from_translation(Vec3::new(now.at, 0.2, 0.0)) * Mat4::from_rotation_z(now.at);
    let [at] = at(Vec3::new(-0.5, 1.2, 0.0), Vec3::ONE * 2.4);
    scene.figure(Figure {
        mesh: yard.skin,
        material: yard.striped,
        at,
        palette: vec![bone],
        coat: None,
    });
    scene
}

fn parallel(now: Moment, tall: f32, aside: f32) -> Eye {
    let wide = tall * now.aspect;
    let (near, far) = (-2.0, 60.0);
    let deep = 1.0 / (near - far);
    let proj = Mat4::from_cols_array_2d(&[
        [1.0 / wide, 0.0, 0.0, 0.0],
        [0.0, 1.0 / tall, 0.0, 0.0],
        [0.0, 0.0, deep, 0.0],
        [aside, 0.0, near * deep, 1.0],
    ]);
    Eye { proj, ..eye(now) }
}

/// Two balls of one size, one far behind the other, seen by a parallel camera.
pub fn plan(_: Scene, yard: &Yard, now: Moment) -> Scene {
    let mut scene = Scene::new(
        parallel(now, 3.0, 0.0),
        DAY,
        [0.35, 0.5, 0.75],
        [0.45, 0.48, 0.52],
    );
    let wide = at(Vec3::ZERO, Vec3::new(16.0, 1.0, 16.0));
    scene.draw(yard.floor, yard.plaster, &wide);
    for place in [Vec3::new(-2.0, 0.9, 3.0), Vec3::new(2.0, 0.9, -6.0)] {
        scene.draw(yard.ball, yard.red, &at(place, Vec3::ONE * 1.8));
    }
    scene
}

/// A pane a metre before a parallel camera that shows at its edges alone.
pub fn rimmed(_: Scene, yard: &Yard, now: Moment) -> Scene {
    let eye = parallel(now, 3.0, 0.0);
    let turned = Mat4::from_translation(-Vec3::Z) * Mat4::from_rotation_x(PI / 2.0);
    let place = eye.view.inverse() * turned * Mat4::from_scale(Vec3::ONE * 20.0);
    let mut scene = Scene::new(eye, DARK, [0.0; 3], [0.0; 3]);
    scene.translucent(yard.floor, yard.rim, &[Instance::new(place, [1.0; 4])]);
    scene
}

/// A floor with a picture of one texel, the first things on their GPU.
pub fn painted(gpu: &mut Gpu, texel: [u8; 4]) -> (Scene, (MeshId, TextureId, MaterialId)) {
    let (floor, picture) = (floor(gpu), gpu.texture(&texel, (1, 1)));
    let paint = gpu.surface(&lit(picture));
    let mut scene = stretched();
    scene.draw(floor, paint, &at(Vec3::ZERO, Vec3::ONE));
    (scene, (floor, picture, paint))
}

pub fn skewed(now: Moment) -> [Scene; 2] {
    let sun = light(Vec3::Y, [1.0; 3]);
    let mut aslant = eye(now);
    aslant.proj.z_axis.x += 0.2;
    [aslant, parallel(now, 3.0, 0.2)].map(|eye| Scene::new(eye, sun, [0.0; 3], [0.0; 3]))
}

/// A film whose shot frees the ball it last drew and uploads another for each scene.
pub fn remeshed() -> Film<Yard> {
    let shot = Shot::new("remeshed", 1.0, move |gpu, yard: &mut Yard, now| {
        if let Some(last) = yard.last.take() {
            gpu.free(last);
        }
        let (mut corners, order) = ball();
        for corner in &mut corners {
            corner.at[0] += now.at;
        }
        let made = gpu.mesh(&corners, &order);
        yard.last = Some(made);
        let sun = light(Vec3::Y, [2.0; 3]);
        let mut scene = Scene::new(eye(now), sun, [0.3; 3], [0.4; 3]);
        scene.draw(made, yard.red, &at(MIDDLE, Vec3::ONE * 2.0));
        scene
    });
    Film::new(SIZE, 24, vec![shot]).unwrap()
}

pub fn misty(mut scene: Scene, yard: &Yard, _: Moment) -> Scene {
    let hazy = Atmosphere {
        fog_density: 0.03,
        ..Atmosphere::clear_day()
    };
    scene = scene.with_atmosphere(hazy);
    scene.draw(yard.ball, yard.red, &at(Vec3::Y, Vec3::ONE * 2.0));
    scene.look(Look {
        shafts: Some(SunShafts {
            density: 0.05,
            reach: 30.0,
        }),
        ..Look::default()
    });
    scene
}

fn roofed(mut scene: Scene, yard: &Yard, weather: Weather) -> Scene {
    let roof = at(Vec3::new(-2.0, 1.8, 0.0), Vec3::new(2.4, 1.0, 3.0));
    scene.draw(yard.floor, yard.red, &roof);
    let ball = at(Vec3::new(1.0, 0.7, 0.0), Vec3::ONE * 1.4);
    scene.draw(yard.ball, yard.red, &ball);
    scene.weather(weather);
    scene
}

pub fn wet(scene: Scene, yard: &Yard, _: Moment) -> Scene {
    let wet = Weather {
        wet: 1.0,
        ..Weather::default()
    };
    let mut scene = roofed(scene, yard, wet);
    scene.look(Look {
        reflections: Some(WaterReflections {
            strength: 1.0,
            ..WaterReflections::default()
        }),
        ..Look::default()
    });
    scene
}

pub fn white(scene: Scene, yard: &Yard, _: Moment) -> Scene {
    let white = Weather {
        lying: 1.0,
        ..Weather::default()
    };
    roofed(scene, yard, white)
}

pub fn snowing(scene: Scene, yard: &Yard, _: Moment) -> Scene {
    let falls = Weather {
        rain: 1.0,
        snow: 1.0,
        ..Weather::default()
    };
    roofed(scene, yard, falls)
}

pub fn lacking(scene: Scene, yard: &Yard, now: Moment) -> Scene {
    let mut scene = woolly(scene, yard, now);
    scene.weather(Weather {
        wet: 0.5,
        ..Weather::default()
    });
    for own in [yard.drawn, yard.flesh, yard.hair] {
        scene.draw(yard.ball, own, &at(Vec3::Y, Vec3::ONE));
    }
    scene.cutaway(Cutaway {
        points: vec![Vec3::ZERO],
        ..Cutaway::default()
    });
    let seen = Visibility::new(vec![255], (1, 1), Vec2::ONE * -40.0, Vec2::ONE * 80.0);
    scene.visibility(seen.unwrap());
    scene.look(Look {
        environment: Some(EnvironmentLight {
            specular: 0.25,
            ..EnvironmentLight::default()
        }),
        ..Look::default()
    });
    scene
}

fn empty(now: Moment) -> Scene {
    let sun = light(Vec3::Y, [3.0; 3]);
    Scene::new(eye(now), sun, [0.0; 3], [0.0; 3])
}

pub fn sparks(_: Scene, _: &Yard, now: Moment) -> Scene {
    let mut scene = empty(now);
    let sparks = Emitter::magic(2, MIDDLE, now.at + 5.0, [1.0, 0.7, 0.4]);
    scene.emitter(Emitter {
        size: [0.1, 0.2, 0.1],
        ..sparks
    });
    scene
}

pub fn ward(_: Scene, yard: &Yard, now: Moment) -> Scene {
    let mut scene = empty(now);
    scene.translucent(yard.ball, yard.ward, &at(MIDDLE, Vec3::ONE * 2.0));
    scene
}

/// A white pane, a quarter of it there, that fills the view before a black sky.
pub fn veiled(_: Scene, yard: &Yard, now: Moment) -> Scene {
    let mut scene = Scene::new(eye(now), DARK, [0.0; 3], [1.0; 3]);
    let turned = Mat4::from_translation(-Vec3::Z * 4.0) * Mat4::from_rotation_x(PI / 2.0);
    let place = eye(now).view.inverse() * turned * Mat4::from_scale(Vec3::ONE * 20.0);
    scene.translucent(yard.floor, yard.veil, &[Instance::new(place, [1.0; 4])]);
    scene
}

pub fn smoke(_: Scene, _: &Yard, now: Moment) -> Scene {
    let mut scene = Scene::new(eye(now), DARK, [0.0; 3], [1.0; 3]);
    let smoke = Emitter::smoke(2, MIDDLE - Vec3::Y, now.at + 5.0);
    scene.emitter(Emitter {
        size: [0.4, 0.8, 0.3],
        ..smoke
    });
    scene
}

/// Two balls, each before a lamp of its own: neither lamp throws a shadow, both do, or the nearer alone.
pub fn lamplit(lamps: Option<u32>) -> Film<Yard> {
    let shot = Shot::new("lamplit", 1.0, move |_, yard: &mut Yard, now| {
        let mut scene = Scene::new(eye(now), DARK, [0.0; 3], [0.15; 3]);
        let wide = at(Vec3::ZERO, Vec3::new(60.0, 1.0, 60.0));
        scene.draw(yard.floor, yard.plaster, &wide);
        for (x, z) in [(-1.8, 0.2), (1.8, 0.0)] {
            let ball = Vec3::new(x, 0.8, z);
            scene.draw(yard.ball, yard.red, &at(ball, Vec3::ONE));
            scene.point_light(PointLight {
                position: ball + Vec3::new(0.0, 1.4, -0.7),
                colour: [5.0, 4.5, 4.0],
                radius: 5.0,
            });
        }
        if let Some(count) = lamps {
            scene.lamp_shadows(LampShadows {
                count,
                ..LampShadows::default()
            });
        }
        scene
    });
    Film::new(SIZE, 24, vec![shot]).unwrap()
}

/// A ball ten kilometres off along each axis, and a glow 1007 m from the eye.
pub fn far_off() -> Film<Yard> {
    let shot = Shot::new("far-off", 1.0, move |_, yard: &mut Yard, now| {
        let middle = Vec3::splat(10_000.0);
        let eye = Camera::new(middle, middle + Vec3::new(-3.0, -2.0, -4.0)).eye(now.aspect);
        let sun = light(Vec3::new(0.4, 1.0, 0.5), [2.2, 2.1, 1.9]);
        let mut scene = Scene::new(eye, sun, [0.0; 3], [0.15; 3]);
        let ball = middle + Vec3::new(-3.0, -2.0, -4.0);
        scene.draw(yard.ball, yard.red, &at(ball, Vec3::ONE * 2.0));
        let stood = Mat4::from_translation(Vec3::new(0.0, -1000.0, -1007.0));
        let glow = eye.view.inverse() * stood * Mat4::from_scale(Vec3::ONE * 3000.0);
        scene.draw(yard.blade, yard.lit, &[Instance::new(glow, [1.0; 4])]);
        scene
    });
    Film::new(SIZE, 24, vec![shot]).unwrap()
}

pub fn shafts(_: Scene, _: &Yard, now: Moment) -> Scene {
    let mut scene = empty(now);
    scene.look(Look {
        shafts: Some(SunShafts {
            density: 0.1,
            reach: 30.0,
        }),
        ..Look::default()
    });
    scene
}

/// A glow on a pane 5 cm before the eye and on one 1200 m away: the camera sees from 10 cm to 1000 m.
pub fn too_near_and_too_far(_: Scene, yard: &Yard, now: Moment) -> Scene {
    let mut scene = empty(now);
    let back = eye(now).view.inverse();
    let pane = |far: f32, size: f32| {
        let stood = Mat4::from_translation(Vec3::new(0.0, -0.5 * size, -far));
        [Instance::new(
            back * stood * Mat4::from_scale(Vec3::ONE * size),
            [1.0; 4],
        )]
    };
    scene.draw(yard.blade, yard.lit, &pane(0.05, 1.0));
    scene.draw(yard.blade, yard.lit, &pane(1200.0, 3000.0));
    scene
}

pub fn broken(mut scene: Scene, yard: &Yard, _: Moment) -> Scene {
    scene.draw(yard.ball, yard.broken, &at(MIDDLE, Vec3::ONE * 2.0));
    scene
}

pub fn stretched() -> Scene {
    let camera = Camera::new(Vec3::Z, Vec3::ZERO);
    let sun = light(Vec3::Y, [1.0; 3]);
    Scene::new(camera.eye(3.0), sun, [0.0; 3], [0.0; 3])
}
