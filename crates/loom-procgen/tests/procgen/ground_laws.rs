use std::collections::BTreeMap;
use std::f64::consts::TAU;

use glam::{DVec2, DVec3, Vec2, Vec3};
use loom_procgen::{
    Biome, BiomeId, ChunkKey, Climate, Felt, Field, Hem, Lod, Map, MeshData, RecipeError, Relief,
    River, Terrain, fibre_map, height_normal_map,
};
use loom_streams::Seed;

use crate::cases::Cases;
use crate::plain::{eased, fbm, lattice, stretched};

fn whole(cases: &mut Cases, low: i16, high: i16) -> f32 {
    let span = u16::try_from(high - low).unwrap() + 1;
    f32::from(low + i16::try_from(cases.below(span)).unwrap())
}

fn point(cases: &mut Cases, low: i16, high: i16) -> Vec2 {
    let mut any = || whole(cases, low * 16, high * 16) / 16.0;
    Vec2::new(any(), any())
}

#[test]
fn a_field_is_four_octaves_of_its_channels_lattice() {
    let mut cases = Cases::new(198);
    for case in 0..3_000 {
        let (seed, channel) = (cases.bits(), cases.bits() >> cases.below(64));
        let at = point(&mut cases, -90, 90);
        let wavelength = cases.pick(&[0.25, 1.0, 3.0, 17.0]);
        let got = Field::new(Seed(seed), channel).sample(at, wavelength);
        let want = fbm(seed, channel, at / wavelength, 4, None);
        assert!(
            (f64::from(got) - want).abs() < 2e-4,
            "case {case}: {got}, not {want}"
        );
    }
}

#[test]
fn a_field_refuses_only_what_overflows_its_last_octave_and_has_one_zero() {
    let (field, last) = (Field::new(Seed(4), 9), f32::MAX / 8.0);
    let zeros = [0.0, -0.0].map(|zero| field.sample(Vec2::splat(zero), 1.0));
    assert_eq!(zeros[0], zeros[1]);
    assert_ne!(field.sample(Vec2::new(last, 0.0), 1.0), 0.5);
    assert_eq!(field.sample(Vec2::new(last.next_up(), 0.0), 1.0), 0.5);
}

struct Ground {
    seed: u64,
    map: Map,
    biomes: BTreeMap<BiomeId, Biome>,
}

fn any_ground(cases: &mut Cases) -> Ground {
    let biomes: BTreeMap<_, _> = (0..=cases.below(4))
        .map(|id| {
            let mut any = || whole(cases, 0, 20) / 20.0;
            let at = Climate {
                height: any(),
                moisture: any(),
            };
            let colour = [any(), any(), any()];
            let felt = Felt {
                colour,
                ..Felt::default()
            };
            (BiomeId(id * 3), Biome { at, felt })
        })
        .collect();
    let mut listed: Vec<BiomeId> = biomes.keys().copied().collect();
    if cases.below(2) == 0 {
        listed.reverse();
    }
    let map = Map {
        size: (cases.pick(&[128, 200, 256]), cases.pick(&[128, 192, 300])),
        relief: Relief {
            height: cases.pick(&[0.0, 9.0, 40.0]),
            span: cases.pick(&[30.0, 64.0, 111.0]),
            octaves: cases.pick(&[1, 3, 6]),
        },
        river: River {
            width: cases.pick(&[0.0, 6.0, 14.0]),
            depth: cases.pick(&[0.0, 2.0, 5.0]),
            bend: cases.pick(&[0.0, 20.0, -35.0]),
        },
        hem: Hem {
            width: cases.pick(&[0.0, 10.0, 25.0]),
            rise: cases.pick(&[0.0, 12.0]),
        },
        moisture_span: cases.pick(&[40.0, 90.0]),
        biomes: listed,
    };
    let seed = cases.bits();
    Ground { seed, map, biomes }
}

impl Ground {
    fn terrain(&self) -> Terrain {
        Terrain::new(Seed(self.seed), &self.map, &self.biomes).unwrap()
    }

    fn size(&self) -> DVec2 {
        DVec2::new(self.map.size.0.into(), self.map.size.1.into())
    }

    fn inside(&self, at: Vec2) -> bool {
        let size = self.size();
        let within = |v: f32, most: f64| (0.0..=most).contains(&f64::from(v));
        within(at.x, size.x) && within(at.y, size.y)
    }

    fn lift(&self, at: Vec2) -> f64 {
        let Relief { span, octaves, .. } = self.map.relief;
        fbm(
            self.seed,
            1,
            at / span,
            u8::try_from(octaves).unwrap(),
            None,
        )
    }

    fn climate(&self, at: Vec2) -> DVec2 {
        let wet = fbm(self.seed, 2, at / self.map.moisture_span, 3, None);
        DVec2::new(self.lift(at), wet)
    }

    fn off_the_river(&self, at: DVec2) -> f64 {
        let size = self.size();
        let turn = 1.5 * TAU * at.y / size.y + TAU * lattice(self.seed, 3, 0.0, 0.0);
        let middle = size.x / 2.0 + f64::from(self.map.river.bend) * turn.sin();
        (at.x - middle).abs() / f64::from(self.map.river.width)
    }

    fn wet(&self, at: Vec2) -> bool {
        self.map.river.width > 0.0 && self.off_the_river(at.as_dvec2()) < 0.5
    }

    fn height(&self, at: Vec2) -> f64 {
        let Map {
            relief, hem, river, ..
        } = self.map;
        let (here, size) = (at.as_dvec2(), self.size());
        let mut land = f64::from(relief.height) * self.lift(at);
        if hem.width > 0.0 {
            let edge = here.min(size - here).min_element() / f64::from(hem.width);
            land += f64::from(hem.rise) * eased((1.0 - edge).clamp(0.0, 1.0));
        }
        if river.width <= 0.0 {
            return land;
        }
        let off = self.off_the_river(here);
        if off < 0.5 {
            f64::from(river.depth) * ((2.0 * off).powi(2) - 1.0)
        } else {
            land * eased((off - 0.5).min(1.0))
        }
    }
}

#[test]
fn a_terrain_is_its_hills_hem_and_river_added_up() {
    let mut cases = Cases::new(199);
    for case in 0..200 {
        let ground = any_ground(&mut cases);
        let terrain = ground.terrain();
        assert_eq!(terrain.size().as_dvec2(), ground.size());
        for _ in 0..60 {
            let at = point(&mut cases, -20, 320);
            let (got, want) = (f64::from(terrain.height(at)), ground.height(at));
            let name = format!(
                "case {case} at {at}: {got}, not {want}, in {:?}",
                ground.map
            );
            assert!((got - want).abs() < 5e-3, "{name}");
            let (inside, wet) = (ground.inside(at), ground.wet(at));
            assert_eq!(terrain.inside(at), inside, "{name}");
            assert_eq!(terrain.water(at), (inside && wet).then_some(0.0), "{name}");
            assert_eq!(terrain.dry(at), inside && !wet, "{name}");
        }
    }
}

#[test]
fn a_biome_mix_names_the_two_nearest_climates() {
    let mut cases = Cases::new(200);
    for case in 0..300 {
        let ground = any_ground(&mut cases);
        let terrain = ground.terrain();
        for _ in 0..30 {
            let at = point(&mut cases, 0, 128);
            let here = ground.climate(at);
            let mut near: Vec<(f64, BiomeId)> = ground
                .biomes
                .iter()
                .map(|(id, biome)| {
                    let climate = Vec2::new(biome.at.height, biome.at.moisture);
                    (climate.as_dvec2().distance(here), *id)
                })
                .collect();
            near.sort_by(|a, b| a.partial_cmp(b).unwrap());
            if near
                .windows(2)
                .any(|two| two[1].0 > two[0].0 && two[1].0 - two[0].0 < 1e-5)
            {
                continue;
            }
            let (main, other) = (near[0], *near.get(1).unwrap_or(&near[0]));
            let mix = terrain.biome(at);
            assert_eq!(
                (mix.main, mix.other),
                (main.1, other.1),
                "case {case} at {at}"
            );
            let blend = main.0 / (main.0 + other.0);
            let blend = if blend.is_nan() { 0.0 } else { blend };
            assert!(
                (f64::from(mix.blend) - blend).abs() < 1e-3,
                "case {case} at {at}"
            );
        }
    }
}

#[test]
fn a_climate_met_exactly_blends_nothing() {
    let seed = 7;
    let mut map = any_ground(&mut Cases::new(1)).map;
    map.relief = Relief {
        height: 1.0,
        span: 8.0,
        octaves: 1,
    };
    map.moisture_span = 8.0;
    map.biomes = vec![BiomeId(5)];
    let biomes = BTreeMap::from([(BiomeId(5), Biome::default())]);
    let terrain = Terrain::new(Seed(seed), &map, &biomes).unwrap();
    let dry_low = (0..128_u16)
        .flat_map(|x| (0..128_u16).map(move |z| Vec2::new(x.into(), z.into())))
        .find(|at| {
            stretched(seed, 1, *at / 8.0, 1, None) < -0.01
                && stretched(seed, 2, *at / 8.0, 3, None) < -0.01
        });
    let mix = terrain.biome(dry_low.expect("a point where both noises are at their floor"));
    assert_eq!(
        (mix.main, mix.other, mix.blend),
        (BiomeId(5), BiomeId(5), 0.0)
    );
}

#[test]
fn a_dry_line_is_dry_at_every_half_metre() {
    let mut cases = Cases::new(201);
    let mut seen = [0, 0];
    for case in 0..400 {
        let ground = any_ground(&mut cases);
        let terrain = ground.terrain();
        let from = point(&mut cases, 0, 128);
        let near = from + point(&mut cases, -3, 3) * cases.pick(&[0.0, 0.1, 1.0, 9.0]);
        let long = from.as_dvec2().distance(near.as_dvec2()).max(0.5);
        let mut dry = terrain.dry(near);
        let mut gone = 0.0;
        while gone < long {
            let share = narrow(gone / long);
            dry &= terrain.dry(from.lerp(near, share));
            gone += 0.5;
        }
        seen[usize::from(dry)] += 1;
        assert_eq!(
            terrain.dry_line(from, near),
            dry,
            "case {case}: {from} to {near}"
        );
    }
    assert!(seen.iter().all(|n| *n > 40), "{seen:?}");
}

fn narrow(share: f64) -> f32 {
    let (mut low, mut high) = (0.0_f32, 1.0_f32);
    for _ in 0..40 {
        let mid = f32::midpoint(low, high);
        if f64::from(mid) <= share {
            low = mid;
        } else {
            high = mid;
        }
    }
    low
}

fn index(n: u32) -> usize {
    usize::try_from(n).unwrap()
}

fn tint(terrain: &Terrain, ground: &Ground, at: Vec2) -> [u8; 4] {
    let mix = terrain.biome(at);
    let colour = |id| Vec3::from(ground.biomes[&id].felt.colour).as_dvec3();
    let mixed =
        colour(mix.main) * (1.0 - f64::from(mix.blend)) + colour(mix.other) * f64::from(mix.blend);
    let [r, g, b] = mixed.to_array().map(level);
    [r, g, b, 255]
}

fn level(unit: f64) -> u8 {
    (0..=255)
        .min_by(|a, b| {
            let off = |n: &u8| (f64::from(*n) - unit * 255.0).abs();
            off(a).total_cmp(&off(b))
        })
        .unwrap()
}

fn close_bytes(a: [u8; 4], b: [u8; 4]) -> bool {
    a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 1)
}

fn slope(terrain: &Terrain, at: Vec2, step: f32) -> DVec3 {
    let height = |at: Vec2| f64::from(terrain.height(at));
    let rise = |way: Vec2| (height(at + way) - height(at - way)) / (2.0 * f64::from(step));
    DVec3::new(
        -rise(Vec2::new(step, 0.0)),
        1.0,
        -rise(Vec2::new(0.0, step)),
    )
    .normalize()
}

#[test]
fn a_chunk_samples_its_terrain_closes_its_skirt_and_covers_its_water() {
    let mut cases = Cases::new(202);
    let mut wet = 0;
    for case in 0..24 {
        let ground = any_ground(&mut cases);
        let terrain = ground.terrain();
        let (lod, apart) = cases.pick(&[(Lod::Near, 1_u16), (Lod::Mid, 2), (Lod::Far, 4)]);
        let (x, z) = (cases.pick(&[-1_i16, 0, 1, 2]), cases.pick(&[-1_i16, 0, 1]));
        let chunk = terrain.chunk(ChunkKey { x, z, lod });
        let (step, cells) = (f32::from(apart), 64 / apart);
        let corner = Vec2::new(x.into(), z.into()) * 64.0;
        let place = |i: u16, j: u16| corner + Vec2::new(i.into(), j.into()) * step;
        let mesh = &chunk.ground;
        let row = u32::from(cells) + 1;
        let slot = |i: u16, j: u16| u32::from(j) * row + u32::from(i);
        for j in 0..=cells {
            for i in 0..=cells {
                let (at, n) = (place(i, j), index(slot(i, j)));
                assert_eq!(mesh.at[n], Vec3::new(at.x, terrain.height(at), at.y));
                let want = slope(&terrain, at, step);
                assert!(
                    mesh.normal[n].as_dvec3().distance(want) < 1e-3,
                    "case {case} at {at}"
                );
                assert_eq!(mesh.uv[n], at / 64.0);
                let colour = tint(&terrain, &ground, at);
                assert!(close_bytes(mesh.colour[n], colour), "case {case} at {at}");
            }
        }
        let mut quads = Vec::new();
        for (i, j) in (0..cells).flat_map(|j| (0..cells).map(move |i| (i, j))) {
            let (a, b) = (slot(i, j), slot(i + 1, j));
            quads.extend([a, a + row, b, b, a + row, b + row]);
        }
        let top = usize::from(cells) * usize::from(cells) * 6;
        assert_eq!(mesh.index[..top], quads[..], "case {case}");
        skirted(mesh, top, index(row * row), step);
        let pool = pooled(&terrain, corner, step, cells);
        wet += usize::from(!pool.at.is_empty());
        assert_eq!(
            chunk.water,
            (!pool.at.is_empty()).then_some(pool),
            "case {case}"
        );
    }
    assert!(wet > 4, "{wet} chunks have water");
}

fn pooled(terrain: &Terrain, corner: Vec2, step: f32, cells: u16) -> MeshData {
    let mut pool = MeshData::default();
    for (i, j) in (0..cells).flat_map(|j| (0..cells).map(move |i| (i, j))) {
        let ends = [(i, j), (i + 1, j), (i, j + 1), (i + 1, j + 1)]
            .map(|(i, j)| corner + Vec2::new(i.into(), j.into()) * step);
        if ends.iter().all(|at| terrain.water(*at).is_none()) {
            continue;
        }
        let a = u32::try_from(pool.at.len()).unwrap();
        pool.index.extend([a, a + 2, a + 1, a + 1, a + 2, a + 3]);
        for at in ends {
            pool.at.push(Vec3::new(at.x, 0.0, at.y));
            pool.normal.push(Vec3::Y);
            pool.uv.push(at / 64.0);
            pool.colour.push([70, 120, 170, 200]);
        }
    }
    pool
}

fn skirted(mesh: &MeshData, top: usize, first: usize, step: f32) {
    let middle = mesh.at[..first].iter().sum::<Vec3>() / f32::from(u16::try_from(first).unwrap());
    let mut edges = BTreeMap::new();
    for tri in mesh.index.as_chunks::<3>().0 {
        for (a, b) in [(tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])] {
            *edges.entry((a, b)).or_insert(0) += 1;
        }
    }
    let open: Vec<_> = edges
        .keys()
        .filter(|(a, b)| !edges.contains_key(&(*b, *a)))
        .collect();
    assert!(
        edges.values().all(|n| *n == 1),
        "an edge is used twice one way"
    );
    assert!(
        open.iter().all(|(a, b)| index(*a).min(index(*b)) >= first),
        "a crack at the border"
    );
    let hung = mesh.at.len() - first;
    assert_eq!((open.len(), mesh.index.len() - top), (hung, hung * 6));
    for tri in mesh.index[top..].as_chunks::<3>().0 {
        let [a, b, c] = tri.map(|i| mesh.at[index(i)]);
        let out = ((a + b + c) / 3.0 - middle).with_y(0.0);
        assert!((b - a).cross(c - a).dot(out) > 0.0, "a skirt faces in");
    }
    for low in first..mesh.at.len() {
        let above = mesh.at[low] + Vec3::Y * (4.0 * step);
        let over =
            (0..first).find(|n| mesh.at[*n].distance(above) < 1e-4 * above.length().max(1.0));
        let over = over.expect("a skirt hangs from the border");
        assert_eq!(
            (mesh.normal[low], mesh.colour[low]),
            (mesh.normal[over], mesh.colour[over])
        );
    }
}

type Knob = (&'static str, fn(&mut Map) -> &mut f32, f32);

fn tried(change: impl Fn(&mut Map)) -> Option<RecipeError> {
    let mut map = Map {
        size: (100, 60),
        relief: Relief {
            height: 0.0,
            span: f32::MIN_POSITIVE,
            octaves: 12,
        },
        river: River {
            width: 0.0,
            depth: 0.0,
            bend: 0.0,
        },
        hem: Hem {
            width: 0.0,
            rise: 0.0,
        },
        moisture_span: f32::MIN_POSITIVE,
        biomes: vec![BiomeId(0)],
    };
    change(&mut map);
    let biomes = BTreeMap::from([(BiomeId(0), Biome::default())]);
    Terrain::new(Seed(0), &map, &biomes).err()
}

#[test]
fn a_recipe_is_refused_by_the_name_of_its_first_field_out_of_range() {
    assert_eq!(tried(|_| {}), None);
    for size in [(0, 60), (60, 0), (65_536, 60), (60, 65_536)] {
        assert_eq!(tried(|map| map.size = size), Some(RecipeError::Bad("size")));
    }
    assert_eq!(tried(|map| map.size = (65_535, 1)), None);
    let fields: [Knob; 8] = [
        ("relief.height", |map| &mut map.relief.height, 0.0),
        ("relief.span", |map| &mut map.relief.span, f32::MIN_POSITIVE),
        ("river.width", |map| &mut map.river.width, 0.0),
        ("river.depth", |map| &mut map.river.depth, 0.0),
        ("river.bend", |map| &mut map.river.bend, -29.5),
        ("hem.width", |map| &mut map.hem.width, 0.0),
        ("hem.rise", |map| &mut map.hem.rise, 0.0),
        (
            "moisture_span",
            |map| &mut map.moisture_span,
            f32::MIN_POSITIVE,
        ),
    ];
    for (name, field, least) in fields {
        for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, least - 1.0] {
            assert_eq!(
                tried(|map| *field(map) = value),
                Some(RecipeError::Bad(name)),
                "{name} {value}"
            );
        }
        assert_eq!(tried(|map| *field(map) = least), None, "{name} {least}");
    }
}

#[test]
fn a_river_a_hem_and_the_octaves_have_their_most() {
    for octaves in [0, 13] {
        assert_eq!(
            tried(|map| map.relief.octaves = octaves),
            Some(RecipeError::Bad("relief.octaves"))
        );
    }
    assert_eq!(tried(|map| map.relief.octaves = 1), None);
    for (width, bend, ok) in [
        (10.0, 20.0, false),
        (10.0, 19.9, true),
        (10.0, -20.0, false),
    ] {
        let river = River {
            width,
            bend,
            depth: 1.0,
        };
        assert_eq!(
            tried(|map| map.river = river).is_none(),
            ok,
            "{width} {bend}"
        );
    }
    assert_eq!(
        tried(|map| map.hem.width = 30.0),
        Some(RecipeError::Bad("hem.width"))
    );
    assert_eq!(tried(|map| map.hem.width = 29.9), None);
    assert_eq!(tried(|map| map.biomes.clear()), Some(RecipeError::NoBiomes));
    let told = [
        (RecipeError::Bad("size"), "the map's size is out of range"),
        (RecipeError::NoBiomes, "the map lists no biome"),
        (
            RecipeError::UnknownBiome(BiomeId(9)),
            "the map lists biome 9, which is not given",
        ),
    ];
    for (error, text) in told {
        assert_eq!(error.to_string(), text);
    }
}

fn mapped(size: u16, relief: f64, floor: f64, heights: &[f64]) -> Vec<[u8; 4]> {
    let size = usize::from(size);
    let span = f64::from(u16::try_from(size).unwrap());
    let at = |x: usize, y: usize| heights[(y % size) * size + x % size];
    let mut out = Vec::new();
    for (x, y) in (0..size).flat_map(|y| (0..size).map(move |x| (x, y))) {
        let across = (at(x + 1, y) - at(x + size - 1, y)) * span / 2.0;
        let down = (at(x, y + 1) - at(x, y + size - 1)) * span / 2.0;
        let normal = DVec3::new(-across * relief, -down * relief, 1.0).normalize();
        let [r, g, b] = normal.to_array().map(|v| level(f64::midpoint(v, 1.0)));
        out.push([r, g, b, level(floor + (1.0 - floor) * at(x, y))]);
    }
    out
}

fn same_map(rgba: &[u8], want: &[[u8; 4]], name: &str) {
    assert_eq!(rgba.len(), want.len() * 4, "{name}");
    for (n, (got, want)) in rgba.as_chunks::<4>().0.iter().zip(want).enumerate() {
        assert!(
            close_bytes(*got, *want),
            "{name}, pixel {n}: {got:?}, not {want:?}"
        );
    }
}

#[test]
fn a_height_map_is_its_slopes_and_shades() {
    let mut cases = Cases::new(203);
    for case in 0..60 {
        let size = cases.pick(&[4_u16, 7, 16]);
        let grid: Vec<f32> = (0..usize::from(size) * usize::from(size))
            .map(|_| cases.pick(&[0.0, 0.2, 0.25, 0.6, 1.0, -3.0, 7.0, f32::NAN]))
            .collect();
        let slot = |share: f32| {
            usize::from(
                (0..size)
                    .find(|i| f32::from(*i) >= share * f32::from(size) - 0.01)
                    .unwrap(),
            )
        };
        let sample = |u: f32, v: f32| grid[slot(v) * usize::from(size) + slot(u)];
        let relief = cases.pick(&[0.0, 0.04, 0.5, -1.0, f32::NAN]);
        let floor = cases.pick(&[0.0, 0.5, 0.75, 1.5, -1.0, f32::INFINITY]);
        let map = height_normal_map(size.into(), relief, floor, sample);
        assert_eq!(map.size, (size.into(), size.into()));
        let clean = |v: &f32| {
            if v.is_nan() {
                0.5
            } else {
                f64::from(v.clamp(0.0, 1.0))
            }
        };
        let heights: Vec<f64> = grid.iter().map(clean).collect();
        let floor = if floor.is_finite() {
            floor.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let want = mapped(size, relief.max(0.0).into(), floor.into(), &heights);
        same_map(&map.rgba, &want, &format!("case {case}"));
    }
    let sizes = [2, u32::MAX].map(|size| height_normal_map(size, 0.0, 0.5, |_, _| 0.5).size);
    assert_eq!(sizes, [(4, 4), (2_048, 2_048)]);
}

#[test]
fn the_fibre_map_is_a_coarse_and_a_fine_noise_that_tile() {
    for (seed, size) in [(3_u64, 16_u16), (99, 40)] {
        let share = |n: u16| f32::from(n) / f32::from(size);
        let mut heights = Vec::new();
        for (x, y) in (0..size).flat_map(|y| (0..size).map(move |x| (x, y))) {
            let uv = Vec2::new(share(x), share(y));
            let coarse = fbm(seed, 0xF1B2, uv * 8.0, 4, Some(8.0));
            let fine = fbm(seed, 0xF1B3, uv * 32.0, 2, Some(32.0));
            heights.push(0.6 * coarse + 0.4 * fine);
        }
        let map = fibre_map(Seed(seed), size.into());
        same_map(
            &map.rgba,
            &mapped(size, 0.04, 0.75, &heights),
            &format!("seed {seed}"),
        );
    }
}

#[test]
fn a_straight_river_is_dry_from_its_very_edge() {
    let mut cases = Cases::new(205);
    let mut ground = any_ground(&mut cases);
    ground.map.size = (128, 128);
    ground.map.river = River {
        width: 6.0,
        depth: 2.0,
        bend: 0.0,
    };
    let terrain = ground.terrain();
    for (x, dry) in [(61.0_f32, true), (61.0_f32.next_up(), false), (67.0, true)] {
        assert_eq!(terrain.dry(Vec2::new(x, 40.0)), dry, "{x}");
    }
}
