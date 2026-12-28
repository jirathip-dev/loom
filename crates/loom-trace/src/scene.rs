use crate::gpu::{
    blank, bound, dispatch, failed, filled, held, most_bytes, read, run, takes_shape,
};
use crate::shapes::{Coats, Faces, Meshes, Wool, built, widest};
use crate::take::{Body, Copied, Kind, Laid, Mesh, Strands, Surface, Thing, World};
use crate::words::{count, dot, floats, four, ints};
use crate::{PaintError, Tracer, take};
use wgpu::BufferUsages;

const STILL: [f32; 12] = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0];
const SEEN_MESH: u8 = 1;
const CASTS_MESH: u8 = 2;
const SEEN_FIBRE: u8 = 4;
const CASTS_FIBRE: u8 = 8;
const SEEN_SHEER: u8 = 16;
const MESH: u32 = 1;
const FIBRE: u32 = 2;
const NONE: u32 = u32::MAX;
const MOST_COPIES: u32 = 1 << 24;
const POSED_BYTES: u64 = 24;

pub(crate) struct Held {
    pub meshes: Meshes,
    pub coats: Coats,
    pub surfaces: wgpu::Buffer,
    pub pictures: wgpu::Buffer,
    pub texels: wgpu::Buffer,
    looks: Vec<take::StrandLook>,
    steps: Vec<u32>,
    sheer: Vec<bool>,
}

fn is_sheer(own: &Surface) -> bool {
    matches!(
        own.kind,
        Kind::Sheer { .. } | Kind::Puff { .. } | Kind::Falling { .. }
    )
}

pub(crate) fn picture(world: &World, which: Option<usize>) -> Result<u32, PaintError> {
    match which {
        None => Ok(NONE),
        Some(which) if which < world.pictures.len() => count(which),
        Some(which) => Err(no("picture", which)),
    }
}

fn surface(world: &World, own: &Surface) -> Result<[[f32; 4]; 7], PaintError> {
    let (kind, deep, foam) = match own.kind {
        Kind::Solid => (0, [0.0; 4], [0.0; 4]),
        Kind::Sheer { opacity, edge } => (1, [opacity, edge, 0.0, 0.0], [0.0; 4]),
        Kind::Puff { adds, lit, soft } => (2, [adds, lit, soft.max(1e-4), 0.0], [0.0; 4]),
        Kind::Water {
            deep,
            foam,
            waves,
            speed,
            ..
        } => (3, four(deep, waves), four(foam, speed)),
        Kind::Falling { flake } => {
            let flake = if flake { 1.0 } else { 0.0 };
            (4, [flake, 0.0, 0.0, 0.0], [0.0; 4])
        }
    };
    let (laid, tiles) = match own.laid {
        Laid::Uv => (0, 1.0),
        Laid::Own(tiles) => (1, tiles),
        Laid::World(tiles) => (2, tiles),
    };
    let clarity = match own.kind {
        Kind::Water { clarity, .. } => clarity,
        _ => 0.0,
    };
    let which = picture(world, own.picture)?;
    Ok([
        four(own.colour, own.roughness),
        four(own.glow, own.metallic),
        four(own.sheen, own.fuzz),
        [own.gloss, own.bump, tiles, clarity],
        deep,
        foam,
        [kind, which, laid, 0].map(f32::from_bits),
    ])
}

impl Held {
    pub(crate) fn new(tracer: &Tracer, world: &World) -> Result<Self, PaintError> {
        let mut rows = Vec::new();
        for own in &world.surfaces {
            rows.extend(surface(world, own)?);
        }
        let (mut starts, mut texels) = (Vec::new(), Vec::new());
        for own in &world.pictures {
            let [width, height] = own.size;
            let cells = u64::from(width) * u64::from(height);
            if cells == 0 || cells != u64::from(count(own.texels.len())?) {
                let why = "a picture is not as large as it says".to_owned();
                return Err(PaintError::Broken(why));
            }
            starts.extend([count(texels.len() / 4)?, width, height, 0]);
            texels.extend(own.texels.as_flattened());
        }
        Ok(Self {
            meshes: Meshes::new(tracer, &world.meshes)?,
            coats: Coats::new(tracer, &world.strands)?,
            surfaces: held(tracer, &floats(&rows), BufferUsages::STORAGE),
            pictures: held(tracer, &ints(&starts), BufferUsages::STORAGE),
            texels: held(tracer, &texels, BufferUsages::STORAGE),
            sheer: world.surfaces.iter().map(is_sheer).collect(),
            looks: world.strands.iter().map(|coat| coat.look).collect(),
            steps: world.strands.iter().map(|coat| coat.steps).collect(),
        })
    }
}

struct Record {
    place: [[f32; 4]; 3],
    tint: [f32; 4],
    numbers: [u32; 8],
    look: [f32; 4],
    tip: [f32; 4],
}

impl Record {
    fn bytes(&self) -> Vec<u8> {
        let rows = [floats(&self.place), floats(&[self.tint])].concat();
        [rows, ints(&self.numbers), floats(&[self.look, self.tip])].concat()
    }
}

#[derive(Clone)]
struct Placed {
    shape: wgpu::Blas,
    place: [f32; 12],
    first: u32,
    tried: u32,
    mask: u8,
}

struct Bent {
    mesh: usize,
    from: u32,
    copies: u32,
    first: u32,
    tried: u32,
    mask: u8,
}

pub(crate) struct Scene {
    pub world: wgpu::Tlas,
    pub records: wgpu::Buffer,
    pub posed: wgpu::Buffer,
    grown: Option<Coats>,
    placed: Vec<Placed>,
}

fn no(what: &str, which: usize) -> PaintError {
    PaintError::Broken(format!("the world has no {what} {which}"))
}

fn flat(place: &[[f32; 4]; 3]) -> [f32; 12] {
    let mut numbers = place.as_flattened().iter();
    std::array::from_fn(|_| numbers.next().copied().unwrap_or_default())
}

fn volume([x, y, z]: &[[f32; 4]; 3]) -> f32 {
    let across = [
        y[1] * z[2] - y[2] * z[1],
        y[2] * z[0] - y[0] * z[2],
        y[0] * z[1] - y[1] * z[0],
    ];
    dot([x[0], x[1], x[2]], across)
}

fn stands(copy: &Copied) -> Result<(), PaintError> {
    let whole = copy.place.as_flattened().iter().all(|n| n.is_finite());
    if whole && volume(&copy.place).abs() > 0.0 {
        return Ok(());
    }
    Err(PaintError::Broken(
        "a copy stands nowhere, or is flat: give its corners as `Body::Posed`".to_owned(),
    ))
}

#[derive(Default)]
struct Gathered<'a> {
    grown: std::slice::Iter<'a, Vec<Wool>>,
    records: Vec<u8>,
    many: u32,
    placed: Vec<Placed>,
    posed: Vec<[f32; 6]>,
    bent: Vec<Bent>,
    limits: wgpu::Limits,
}

impl Gathered<'_> {
    fn fits(&self, mesh: &Mesh, copies: usize) -> Result<(), PaintError> {
        let whole = |each: usize| u64::try_from(each.checked_mul(copies)?).ok();
        let sizes = whole(mesh.corners.len()).zip(whole(mesh.indices.len()));
        let before = u64::try_from(self.posed.len()).ok();
        let room = most_bytes(&self.limits) / POSED_BYTES;
        let fits = before.zip(sizes).is_some_and(|(before, (corners, order))| {
            let all = before.checked_add(corners);
            takes_shape(&self.limits, corners, order) && all.is_some_and(|all| all <= room)
        });
        if fits {
            return Ok(());
        }
        let (corners, order) = (mesh.corners.len(), mesh.indices.len());
        let why =
            format!("{copies} posed copies of a mesh of {corners} corners and {order} indices");
        Err(PaintError::TooBig(why))
    }

    fn push(&mut self, record: &Record) -> Result<u32, PaintError> {
        self.records.extend(record.bytes());
        self.many += 1;
        if self.many > MOST_COPIES {
            let why = format!("more than {MOST_COPIES} copies in one moment");
            return Err(PaintError::TooBig(why));
        }
        Ok(self.many - 1)
    }

    fn add(&mut self, held: &Held, world: &World, thing: &Thing) -> Result<(), PaintError> {
        let mesh = SEEN_MESH + CASTS_MESH * u8::from(thing.casts);
        let fibre = SEEN_FIBRE + CASTS_FIBRE * u8::from(thing.casts);
        let sheer = held.sheer.get(thing.surface);
        let solid = !matches!(thing.body, Body::Strands(_) | Body::Grown(_));
        let mesh = match (solid, sheer) {
            (true, None) => return Err(no("surface", thing.surface)),
            (true, Some(true)) => SEEN_SHEER,
            _ => mesh,
        };
        match &thing.body {
            Body::Mesh(which) => self.mesh(held, thing, *which, mesh),
            Body::Posed(which, corners) => {
                let own = world.meshes.get(*which);
                let own = own.ok_or_else(|| no("mesh", *which))?;
                self.bent(held, thing, (*which, own, corners), mesh)
            }
            Body::Strands(which) => {
                let wools = held.coats.wools.get(*which);
                let wools = wools.ok_or_else(|| no("strands", *which))?;
                let look = held.looks.get(*which).copied().unwrap_or_default();
                let steps = held.steps.get(*which).copied().unwrap_or(1);
                self.strands(thing, wools, (look, steps), fibre)
            }
            Body::Grown(own) => {
                let wools = self.grown.next();
                let wools = wools.ok_or_else(|| failed("fibres were not grown"))?;
                self.strands(thing, wools, (own.look, own.steps), fibre)
            }
        }
    }

    fn mesh(
        &mut self,
        held: &Held,
        thing: &Thing,
        which: usize,
        mask: u8,
    ) -> Result<(), PaintError> {
        let solids = &held.meshes.solids;
        let solid = solids.get(which).ok_or_else(|| no("mesh", which))?;
        let Some(shape) = &solid.shape else {
            return Ok(());
        };
        let numbers = solid_numbers(thing, solid, NONE)?;
        for copy in &thing.copies {
            stands(copy)?;
            let first = self.push(&Record {
                place: copy.place,
                tint: copy.tint,
                numbers,
                look: [0.0; 4],
                tip: [0.0; 4],
            })?;
            self.placed.push(Placed {
                shape: shape.clone(),
                place: flat(&copy.place),
                first,
                tried: first,
                mask,
            });
        }
        Ok(())
    }

    fn bent(
        &mut self,
        held: &Held,
        thing: &Thing,
        (which, mesh, corners): (usize, &Mesh, &[[f32; 6]]),
        mask: u8,
    ) -> Result<(), PaintError> {
        let solids = &held.meshes.solids;
        let solid = solids.get(which).ok_or_else(|| no("mesh", which))?;
        let each = solid.corners.end - solid.corners.start;
        let copies = count(thing.copies.len())?;
        self.fits(mesh, thing.copies.len())?;
        if u64::from(each) * u64::from(copies) != u64::from(count(corners.len())?) {
            let why = format!("{copies} posed copies of mesh {which} are not {each} corners each");
            return Err(PaintError::Broken(why));
        }
        if copies == 0 {
            return Ok(());
        }
        let mut trials = Vec::with_capacity(thing.copies.len());
        for own in corners.chunks(mesh.corners.len().max(1)) {
            trials.push(widest(&mesh.indices, |index| {
                let [x, y, z, ..] = *own.get(usize::try_from(index).ok()?)?;
                Some([x, y, z])
            })?);
        }
        let wide = |trial: &Option<(f32, u32)>| trial.map_or(0.0, |(wide, _)| wide);
        let tried = (0..).zip(&trials).filter(|(_, trial)| trial.is_some());
        let tried = tried.max_by(|(_, a), (_, b)| wide(a).total_cmp(&wide(b)));
        let Some((tried, _)) = tried else {
            return Ok(());
        };
        let from = count(self.posed.len())?;
        let first = self.many;
        for (nth, (copy, trial)) in (0..).zip(thing.copies.iter().zip(&trials)) {
            let mut numbers = solid_numbers(thing, solid, from + nth * each)?;
            numbers[6] = trial.map_or(NONE, |(_, piece)| piece);
            self.push(&Record {
                place: copy.place,
                tint: copy.tint,
                numbers,
                look: [0.0; 4],
                tip: [0.0; 4],
            })?;
        }
        self.posed.extend(corners);
        self.bent.push(Bent {
            mesh: which,
            from,
            copies,
            first,
            tried: first + tried,
            mask,
        });
        Ok(())
    }

    fn strands(
        &mut self,
        thing: &Thing,
        wools: &[Wool],
        (look, steps): (take::StrandLook, u32),
        mask: u8,
    ) -> Result<(), PaintError> {
        for copy in &thing.copies {
            stands(copy)?;
            let size = volume(&copy.place).abs().cbrt();
            let [red, green, blue] = look.tip;
            for wool in wools {
                let first = self.push(&Record {
                    place: copy.place,
                    tint: [copy.tint[0], copy.tint[1], copy.tint[2], size],
                    numbers: [FIBRE, wool.paint, wool.first, 0, NONE, 0, wool.trial, steps],
                    look: [look.root, look.rise, look.along, look.around],
                    tip: [red, green, blue, look.lift],
                })?;
                self.placed.push(Placed {
                    shape: wool.shape.clone(),
                    place: flat(&copy.place),
                    first,
                    tried: first,
                    mask,
                });
            }
        }
        Ok(())
    }
}

fn solid_numbers(
    thing: &Thing,
    solid: &crate::shapes::Solid,
    posed: u32,
) -> Result<[u32; 8], PaintError> {
    let pieces = (solid.order.end - solid.order.start) / 3;
    Ok([
        MESH,
        count(thing.surface)?,
        solid.order.start,
        solid.corners.start,
        posed,
        pieces,
        solid.trial,
        0,
    ])
}

fn bent_shapes(
    tracer: &Tracer,
    held: &Held,
    world: &World,
    gathered: &Gathered<'_>,
    posed: &wgpu::Buffer,
) -> Result<Vec<Placed>, PaintError> {
    let mut placed = Vec::with_capacity(gathered.bent.len());
    for &Bent {
        mesh: which,
        from,
        copies,
        first,
        tried,
        mask,
    } in &gathered.bent
    {
        let mesh = world.meshes.get(which).ok_or_else(|| no("mesh", which))?;
        let solids = &held.meshes.solids;
        let solid = solids.get(which).ok_or_else(|| no("mesh", which))?;
        let each = solid.corners.end - solid.corners.start;
        let whole = mesh.indices.as_chunks::<3>().0.as_flattened();
        let faces = count(whole.len())? * copies;
        let own = |copy| ints(&whole.iter().map(|i| copy * each + i).collect::<Vec<_>>());
        let size = u64::from(faces) * 4;
        let order = filled(tracer, size, BufferUsages::BLAS_INPUT, (0..copies).map(own))?;
        let shape = Faces {
            corners: posed,
            stride: POSED_BYTES,
            vertices: from..from + copies * each,
            indices: &order,
            order: 0..faces,
        };
        let shape = built(tracer, &[shape], false)?.pop();
        placed.push(Placed {
            shape: shape.ok_or_else(|| failed("a shape was not built"))?,
            place: STILL,
            first,
            tried,
            mask,
        });
    }
    Ok(placed)
}

impl Scene {
    pub(crate) fn new(
        tracer: &Tracer,
        held: &Held,
        world: &World,
        things: &[Thing],
    ) -> Result<Self, PaintError> {
        let own = things.iter().filter_map(|thing| match &thing.body {
            Body::Grown(strands) => Some(strands),
            _ => None,
        });
        let own: Vec<&Strands> = own.collect();
        let grown = (!own.is_empty()).then(|| Coats::after(tracer, Some(&held.coats), &own));
        let grown = grown.transpose()?;
        let mut gathered = Gathered {
            grown: grown.as_ref().map_or(&[][..], |coats| &coats.wools).iter(),
            limits: tracer.device.limits(),
            ..Gathered::default()
        };
        for thing in things {
            gathered.add(held, world, thing)?;
        }
        let usage = BufferUsages::STORAGE | BufferUsages::BLAS_INPUT;
        let posed = crate::gpu::held(tracer, &floats(&gathered.posed), usage);
        let mut placed = bent_shapes(tracer, held, world, &gathered, &posed)?;
        placed.append(&mut gathered.placed);
        Ok(Self {
            world: tree(tracer, &placed)?,
            records: crate::gpu::held(tracer, &gathered.records, BufferUsages::STORAGE),
            posed,
            grown,
            placed,
        })
    }

    pub(crate) fn coats<'a>(&'a self, held: &'a Held) -> &'a Coats {
        self.grown.as_ref().unwrap_or(&held.coats)
    }

    pub(crate) fn lost(
        &self,
        tracer: &Tracer,
        roll: &wgpu::ComputePipeline,
        held: &Held,
    ) -> Result<Vec<u32>, PaintError> {
        if self.placed.is_empty() {
            return Ok(Vec::new());
        }
        let wanted: Vec<[u32; 2]> = self
            .placed
            .iter()
            .map(|one| [one.first, one.tried])
            .collect();
        let many = count(wanted.len())?;
        let asked = ints(wanted.as_flattened());
        let asked = crate::gpu::held(tracer, &asked, BufferUsages::STORAGE);
        let there = blank(
            tracer,
            u64::from(many) * 4,
            BufferUsages::STORAGE | BufferUsages::COPY_SRC,
        );
        let group = bound(
            tracer,
            roll,
            &[
                (0, self.world.as_binding()),
                (2, self.records.as_entire_binding()),
                (3, held.meshes.corners.as_entire_binding()),
                (4, held.meshes.indices.as_entire_binding()),
                (5, self.posed.as_entire_binding()),
                (7, self.coats(held).points.as_entire_binding()),
                (9, asked.as_entire_binding()),
                (10, there.as_entire_binding()),
            ],
        );
        let groups = many.div_ceil(64);
        dispatch(
            tracer,
            roll,
            &group,
            [groups.min(65_535), groups.div_ceil(65_535)],
        )?;
        let found = read(tracer, &there)?;
        let found = found.as_chunks::<4>().0.iter();
        let missing = found.zip(wanted).filter(|(met, _)| **met == [0; 4]);
        Ok(missing.map(|(_, [which, _])| which).collect())
    }
}

fn tree(tracer: &Tracer, placed: &[Placed]) -> Result<wgpu::Tlas, PaintError> {
    let mut scene = tracer.device.create_tlas(&wgpu::CreateTlasDescriptor {
        label: None,
        max_instances: count(placed.len())?.max(1),
        flags: wgpu::AccelerationStructureFlags::PREFER_FAST_TRACE,
        update_mode: wgpu::AccelerationStructureUpdateMode::Build,
    });
    let slots = scene.get_mut_slice(0..placed.len());
    for (slot, one) in slots.into_iter().flatten().zip(placed) {
        *slot = Some(wgpu::TlasInstance::new(
            &one.shape, one.place, one.first, one.mask,
        ));
    }
    run(tracer, |work| {
        work.build_acceleration_structures([], [&scene]);
    })?;
    Ok(scene)
}

#[cfg(test)]
mod tests;
