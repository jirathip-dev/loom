use crate::bends::{Bend, Bends, Key, Shape, Source, afford};
use crate::lost::{Lost, Search, Sought};
use crate::shadows::Cast;
use crate::shapes::{Bakery, Faces, Probes, build, bytes, empty, takes};
use crate::stages::Stages;
use crate::ticket::Ticket;
use loom_render::recipe::filled;
use loom_render::wgpu::{
    self, AccelerationStructureFlags, AccelerationStructureUpdateMode, Blas, Buffer, BufferUsages,
    CommandEncoder, Tlas, TlasInstance,
};
use loom_render::{Caster, CasterCoat, Instance, Mat4, MeshId};
use std::collections::HashMap;

/// The part of an instance's number that counts it; the bit above says that it is a body that bends.
pub const NUMBER: &str = "const NUMBER: u32 = 0x7fffffu;\nconst BENDS: u32 = 0x800000u;";
const BENDS: u32 = 0x0080_0000;
const MOST_NUMBERS_AT_ONCE: u32 = 12_000_000;
const BODY: u8 = 1;
const FIBRES: u8 = 2;
const LONGEST_WAY: f32 = 8.0;

struct Solid {
    blas: Blas,
    probe: u32,
    built: Ticket,
}

/// A frame's shadow casters, as `Frame` lends them.
pub struct Casters {
    pub bodies: Vec<Caster>,
    pub coats: Vec<CasterCoat>,
}

/// What the rays of a frame meet: each shape is built by one frame and traced from the next on, once the GPU has finished it.
pub struct World {
    bakery: Bakery,
    probes: Probes,
    solids: HashMap<MeshId, Solid>,
    bends: Bends,
    tree: Option<(Tlas, u32)>,
    sought: Vec<Sought>,
    coats: Option<(Buffer, [u32; 2])>,
    whole: bool,
    search: Search,
    doubt: bool,
    /// The last shapes found lost, and how many were in all.
    pub lost: (Vec<Lost>, u64),
}

/// The scene of one frame as the rays of each effect meet it.
pub struct Stood<'a> {
    pub tree: &'a Tlas,
    /// For each shell how much light a metre of it stops and the longest way through it that is believed: an `f32` each.
    pub coats: &'a Buffer,
    /// The number of the first shell among the instances, and how many there are: nothing comes after them.
    pub shells: [u32; 2],
    /// Whether every caster is in it.
    pub whole: bool,
}

struct Placed<'a> {
    blas: &'a Blas,
    place: Mat4,
    mask: u8,
    bends: u32,
    sought: Sought,
    coat: Option<[f32; 2]>,
}

fn at_once(numbers: u32, more: u32) -> bool {
    numbers == 0 || more <= MOST_NUMBERS_AT_ONCE
}

fn stiff(one: &Instance) -> bool {
    one.sway == 0.0 && one.blink == 0.0 && upright(&one.place)
}

fn upright(place: &Mat4) -> bool {
    place.inverse().is_finite()
}

fn larger(place: &Mat4) -> f32 {
    place.determinant().abs().cbrt()
}

fn rows(place: &Mat4) -> [f32; 12] {
    let across = place.transpose().to_cols_array();
    std::array::from_fn(|at| across.get(at).copied().unwrap_or_default())
}

enum Stand<'a> {
    Solid(&'a Caster, Mat4),
    Bent(Bend<'a>, Mat4),
}

#[derive(Default)]
struct Turns(HashMap<(MeshId, bool), u32>);

impl Turns {
    fn key(&mut self, mesh: MeshId, fibres: bool) -> Key {
        let next = self.0.entry((mesh, fibres)).or_default();
        *next += 1;
        Key {
            mesh,
            nth: *next - 1,
            fibres,
        }
    }
}

fn stands(casters: &Casters, with_fibres: bool) -> Vec<Stand<'_>> {
    let mut turns = Turns::default();
    let mut all = Vec::new();
    for caster in casters.bodies.iter().filter(|own| own.count >= 3) {
        for one in caster.places.iter().filter(|one| one.place.is_finite()) {
            if stiff(one) && !caster.skinned {
                all.push(Stand::Solid(caster, one.place));
                continue;
            }
            let (baked, placed) = if upright(&one.place) {
                (Mat4::IDENTITY, one.place)
            } else {
                (one.place, Mat4::IDENTITY)
            };
            let bend = Bend {
                key: turns.key(caster.mesh, false),
                source: Source::Body(caster, *one),
                place: baked,
            };
            all.push(Stand::Bent(bend, placed));
        }
    }
    let coats = casters.coats.iter().filter(|_| with_fibres);
    for coat in coats.filter(|coat| coat.body.count >= 3) {
        for one in coat.body.places.iter().filter(|one| upright(&one.place)) {
            let bend = Bend {
                key: turns.key(coat.body.mesh, true),
                source: Source::Shell(coat, *one),
                place: Mat4::IDENTITY,
            };
            all.push(Stand::Bent(bend, one.place));
        }
    }
    all
}

impl World {
    pub fn new(gpu: &wgpu::Device) -> Self {
        Self {
            bakery: Bakery::new(gpu),
            probes: Probes::new(gpu),
            solids: HashMap::new(),
            bends: Bends::default(),
            tree: None,
            sought: Vec::new(),
            coats: None,
            whole: false,
            search: Search::new(gpu),
            doubt: false,
            lost: (Vec::new(), 0),
        }
    }

    /// How many frames' shapes have been looked for and answered for.
    pub fn searched(&self) -> u64 {
        self.search.frames
    }

    /// A triangle of each shape, which the search reads.
    pub fn probes(&self) -> &Buffer {
        &self.probes.buffer
    }

    /// The meshes it keeps a shape of.
    pub fn meshes(&self) -> impl Iterator<Item = MeshId> {
        self.solids.keys().copied()
    }

    /// Lets go of every shape and scene; what the GPU still reads lives on until it is done.
    pub fn clear(&mut self) {
        for (_, solid) in self.solids.drain() {
            self.probes.give(solid.probe);
        }
        self.bends.clear(&mut self.probes);
        (self.tree, self.coats) = (None, None);
        self.sought.clear();
    }

    fn listen(&mut self) {
        let answers = self.search.answers();
        self.hear(answers);
    }

    fn hear(&mut self, answers: Option<Vec<Key>>) {
        let Some(lost) = answers else {
            return;
        };
        self.doubt = !lost.is_empty();
        if lost.is_empty() {
            return;
        }
        for key in lost.iter().filter(|key| !key.fibres) {
            if let Some(solid) = self.solids.remove(&key.mesh) {
                self.probes.give(solid.probe);
            }
        }
        let name = |key: &Key| Lost {
            mesh: key.mesh,
            fibres: key.fibres,
        };
        self.lost.1 += u64::try_from(lost.len()).unwrap_or(u64::MAX);
        self.lost.0 = lost.iter().map(name).collect();
    }

    /// Records the building of this frame's scene, and says whether there is one.
    pub fn stand(
        &mut self,
        (gpu, encoder): (&wgpu::Device, &mut CommandEncoder),
        casters: &Casters,
        cast: Cast,
        ticket: &Ticket,
    ) -> bool {
        self.listen();
        let stands = stands(casters, cast.fibres);
        let (mut placed, all) = placed(&self.solids, self.bends.use_by(ticket), &stands);
        let most = gpu.limits().max_tlas_instance_count.min(BENDS);
        let most = usize::try_from(most).unwrap_or(usize::MAX);
        self.whole = all && !self.doubt && placed.len() <= most;
        placed.truncate(most);
        let coats: Vec<_> = placed.iter().filter_map(|one| one.coat).collect();
        let [first, many] = [placed.len() - coats.len(), coats.len()]
            .map(|count| u32::try_from(count).unwrap_or(0));
        let rows = coats.into_iter().chain([[0.0; 2]]).flatten();
        let rows = bytes(rows.map(f32::to_bits));
        let rows = filled(gpu, "coats", &rows, BufferUsages::STORAGE);
        self.coats = Some((rows, [first, many]));
        self.sought = placed.iter().map(|one| one.sought).collect();
        let Some(tree) = tree(&mut self.tree, gpu, &placed) else {
            return false;
        };
        encoder.build_acceleration_structures([], [tree]);
        true
    }

    /// Records the search for each shape of the scene that `stand` built.
    pub fn search(&mut self, on: (&wgpu::Device, &mut CommandEncoder), stages: &mut Stages) {
        if let Some((tree, _)) = &self.tree {
            (self.search).ask(on, tree, &self.probes.buffer, &self.sought, stages);
        }
    }

    /// The scene that `stand` built last.
    pub fn stood(&self) -> Option<Stood<'_>> {
        let (tree, _) = self.tree.as_ref()?;
        let (coats, shells) = self.coats.as_ref()?;
        Some(Stood {
            tree,
            coats,
            shells: *shells,
            whole: self.whole,
        })
    }

    /// Records the building of the shapes that the next frames trace: each mesh's once, and of what bends this frame's.
    pub fn build(
        &mut self,
        (gpu, encoder): (&wgpu::Device, &mut CommandEncoder),
        casters: &Casters,
        cast: Cast,
        (ticket, stages): (&Ticket, &mut Stages),
        freed: &[MeshId],
    ) {
        let probes = &mut self.probes;
        self.solids.retain(|mesh, solid| {
            let kept = !freed.contains(mesh) && !solid.built.dropped();
            if !kept {
                probes.give(solid.probe);
            }
            kept
        });
        let stands = stands(casters, cast.fibres);
        let limits = gpu.limits();
        let mut made = Vec::new();
        let mut numbers = 0_u32;
        for stand in &stands {
            let Stand::Solid(caster, _) = stand else {
                continue;
            };
            let faces = Faces::of(caster);
            let room = faces.room();
            let more = numbers.saturating_add(faces.count);
            let known = self.solids.contains_key(&caster.mesh);
            if known || !at_once(numbers, more) || !caster.whole || !takes(&limits, room) {
                continue;
            }
            numbers = more;
            let flags = AccelerationStructureFlags::PREFER_FAST_TRACE;
            let solid = Solid {
                blas: empty(gpu, room, flags),
                probe: self.probes.take(),
                built: ticket.clone(),
            };
            made.push((*caster, solid.blas.clone(), solid.probe));
            self.solids.insert(caster.mesh, solid);
        }
        self.probes.fit(gpu, encoder);
        let looks: Vec<_> = made
            .iter()
            .map(|(caster, _, probe)| self.probes.job(*probe, &Faces::of(caster)))
            .collect();
        self.bakery.run((gpu, encoder), &looks, stages);
        let shapes: Vec<_> = made
            .iter()
            .map(|(caster, blas, _)| (blas, Faces::of(caster)))
            .collect();
        build(encoder, &shapes);
        let bends = bent(stands, cast.most);
        if bends.is_empty() {
            self.bends.clear(&mut self.probes);
        } else {
            let on = (gpu, encoder);
            self.bends.build(
                on,
                (&self.bakery, &mut self.probes),
                &bends,
                (ticket, stages),
            );
        }
    }
}

fn bent(stands: Vec<Stand<'_>>, most: u32) -> Vec<Bend<'_>> {
    let mut bends: Vec<_> = stands
        .into_iter()
        .filter_map(|stand| match stand {
            Stand::Bent(bend, _) => Some(bend),
            Stand::Solid(..) => None,
        })
        .filter(|bend| bend.caster().whole)
        .collect();
    afford(&mut bends, most);
    bends
}

fn coat_of(bend: &Bend<'_>, larger: f32) -> Option<[f32; 2]> {
    match bend.source {
        Source::Shell(coat, _) => Some([coat.thick / larger, coat.tall * larger * LONGEST_WAY]),
        Source::Body(..) => None,
    }
}

fn placed<'a>(
    solids: &'a HashMap<MeshId, Solid>,
    done: Option<&'a HashMap<Key, Shape>>,
    stands: &[Stand<'_>],
) -> (Vec<Placed<'a>>, bool) {
    let mut whole = true;
    let mut placed = Vec::with_capacity(stands.len());
    for stand in stands {
        let (key, place, found, mask, bends) = match stand {
            Stand::Solid(caster, place) => {
                let solid = solids.get(&caster.mesh);
                let solid = solid.filter(|solid| solid.built.done());
                let key = Key {
                    mesh: caster.mesh,
                    nth: 0,
                    fibres: false,
                };
                (key, place, solid.map(|own| (&own.blas, own.probe)), BODY, 0)
            }
            Stand::Bent(bend, place) => {
                let own = done.and_then(|done| done.get(&bend.key));
                let found = own.map(|own| (&own.blas, own.probe));
                let (mask, bends) = if bend.key.fibres {
                    (FIBRES, 0)
                } else {
                    (BODY, BENDS)
                };
                (bend.key, place, found, mask, bends)
            }
        };
        let Some((blas, probe)) = found else {
            whole &= key.fibres;
            continue;
        };
        let coat = match stand {
            Stand::Bent(bend, place) => coat_of(bend, larger(place)),
            Stand::Solid(..) => None,
        };
        placed.push(Placed {
            coat,
            blas,
            place: *place,
            mask,
            bends,
            sought: Sought {
                key,
                place: *place,
                probe,
            },
        });
    }
    (placed, whole)
}

fn tree<'a>(
    kept: &'a mut Option<(Tlas, u32)>,
    gpu: &wgpu::Device,
    placed: &[Placed<'_>],
) -> Option<&'a Tlas> {
    let many = u32::try_from(placed.len()).ok()?.max(1);
    let fits = kept.take().filter(|(_, room)| *room >= many);
    let (tree, room) = kept.insert(fits.unwrap_or_else(|| {
        let room = many.next_power_of_two();
        let made = gpu.create_tlas(&wgpu::CreateTlasDescriptor {
            label: Some("scene"),
            max_instances: room,
            flags: AccelerationStructureFlags::PREFER_FAST_TRACE,
            update_mode: AccelerationStructureUpdateMode::Build,
        });
        (made, room)
    }));
    let slots = tree.get_mut_slice(0..usize::try_from(*room).ok()?)?;
    let mut placed = (0_u32..).zip(placed);
    for slot in slots {
        *slot = placed.next().map(|(own, one)| {
            TlasInstance::new(one.blas, rows(&one.place), own + one.bends, one.mask)
        });
    }
    Some(tree)
}

#[cfg(test)]
mod tests;
