use crate::gpu::{bound, dispatch, failed, held, idle, most_bytes, pipeline, run, takes_shape};
use crate::take::{Mesh, Strands};
use crate::words::{count, dot, floats, four, ints, packed};
use crate::{PaintError, Tracer};
use std::ops::Range;
use std::sync::mpsc;
use wgpu::{AccelerationStructureFlags as Flags, BufferUsages};

const TUBE_AS_WIDE_AS_ITS_FIBRE: f32 = 1.209;
const FIBRES_A_SHAPE: u32 = 400_000;
const FACES_AT_ONCE: u32 = 8_000_000;
const TILE: u32 = 64;
const GROUPS: u32 = 65_535;
const ROW_BYTES: u64 = 16;
const SKIN_BYTES: u64 = 12;
const INDEX_BYTES: u64 = 4;
const CORNER_BYTES: u64 = 36;

#[derive(Clone)]
pub(crate) struct Faces<'a> {
    pub corners: &'a wgpu::Buffer,
    pub stride: u64,
    pub vertices: Range<u32>,
    pub indices: &'a wgpu::Buffer,
    pub order: Range<u32>,
}

impl Faces<'_> {
    fn size(&self) -> wgpu::BlasTriangleGeometrySizeDescriptor {
        wgpu::BlasTriangleGeometrySizeDescriptor {
            vertex_format: wgpu::VertexFormat::Float32x3,
            vertex_count: self.vertices.end - self.vertices.start,
            index_format: Some(wgpu::IndexFormat::Uint32),
            index_count: Some(self.order.end - self.order.start),
            flags: wgpu::AccelerationStructureGeometryFlags::OPAQUE,
        }
    }
}

pub(crate) fn built(
    tracer: &Tracer,
    shapes: &[Faces<'_>],
    small: bool,
) -> Result<Vec<wgpu::Blas>, PaintError> {
    let mut done = Vec::with_capacity(shapes.len());
    let mut rest = shapes;
    while !rest.is_empty() {
        let mut faces = 0;
        let next = rest.iter().take_while(|shape| {
            let first = faces == 0;
            faces += (shape.order.end - shape.order.start) / 3;
            first || faces <= FACES_AT_ONCE
        });
        let (now, later) = rest.split_at(next.count().max(1));
        done.extend(together(tracer, now, small)?);
        rest = later;
    }
    Ok(done)
}

fn together(
    tracer: &Tracer,
    shapes: &[Faces<'_>],
    small: bool,
) -> Result<Vec<wgpu::Blas>, PaintError> {
    let sizes: Vec<_> = shapes.iter().map(Faces::size).collect();
    let flags = if small {
        Flags::PREFER_FAST_TRACE | Flags::ALLOW_COMPACTION
    } else {
        Flags::PREFER_FAST_TRACE
    };
    let empty = |size: &wgpu::BlasTriangleGeometrySizeDescriptor| {
        tracer.device.create_blas(
            &wgpu::CreateBlasDescriptor {
                label: None,
                flags,
                update_mode: wgpu::AccelerationStructureUpdateMode::Build,
            },
            wgpu::BlasGeometrySizeDescriptors::Triangles {
                descriptors: vec![size.clone()],
            },
        )
    };
    let made: Vec<wgpu::Blas> = sizes.iter().map(empty).collect();
    let entries: Vec<_> = made
        .iter()
        .zip(shapes.iter().zip(&sizes))
        .map(|(blas, (shape, size))| wgpu::BlasBuildEntry {
            blas,
            geometry: wgpu::BlasGeometries::TriangleGeometries(vec![wgpu::BlasTriangleGeometry {
                size,
                vertex_buffer: shape.corners,
                first_vertex: shape.vertices.start,
                vertex_stride: shape.stride,
                index_buffer: Some(shape.indices),
                first_index: Some(shape.order.start),
                transform_buffer: None,
                transform_buffer_offset: None,
            }]),
        })
        .collect();
    run(tracer, |work| {
        work.build_acceleration_structures(&entries, []);
    })?;
    if small {
        smaller(tracer, &made)
    } else {
        Ok(made)
    }
}

fn smaller(tracer: &Tracer, shapes: &[wgpu::Blas]) -> Result<Vec<wgpu::Blas>, PaintError> {
    let (tell, told) = mpsc::channel();
    for shape in shapes {
        let tell = tell.clone();
        shape.prepare_compaction_async(move |ready| drop(tell.send(ready)));
    }
    idle(tracer)?;
    for _ in shapes {
        told.try_recv().map_err(failed)?.map_err(failed)?;
    }
    let small = shapes.iter().map(|shape| tracer.queue.compact_blas(shape));
    let small = small.collect();
    tracer.queue.submit([]);
    idle(tracer)?;
    Ok(small)
}

pub(crate) struct Solid {
    pub shape: Option<wgpu::Blas>,
    pub order: Range<u32>,
    pub corners: Range<u32>,
    pub trial: u32,
}

pub(crate) struct Wool {
    pub shape: wgpu::Blas,
    pub first: u32,
    pub paint: u32,
    pub trial: u32,
}

pub(crate) fn widest(
    indices: &[u32],
    place: impl Fn(u32) -> Option<[f32; 3]>,
) -> Result<Option<(f32, u32)>, PaintError> {
    let mut best: Option<(f32, u32)> = None;
    for (piece, [a, b, c]) in (0..).zip(indices.as_chunks::<3>().0) {
        let (Some(a), Some(b), Some(c)) = (place(*a), place(*b), place(*c)) else {
            return Err(PaintError::Broken(
                "a mesh names a corner it does not have".to_owned(),
            ));
        };
        let [[ux, uy, uz], [vx, vy, vz]] = [b, c].map(|p| [p[0] - a[0], p[1] - a[1], p[2] - a[2]]);
        let across = [uy * vz - uz * vy, uz * vx - ux * vz, ux * vy - uy * vx];
        let wide = dot(across, across);
        if wide.is_finite() && wide > best.map_or(0.0, |(wide, _)| wide) {
            best = Some((wide, piece));
        }
    }
    Ok(best)
}

pub(crate) struct Meshes {
    pub corners: wgpu::Buffer,
    pub indices: wgpu::Buffer,
    pub solids: Vec<Solid>,
}

impl Meshes {
    pub(crate) fn new(tracer: &Tracer, meshes: &[Mesh]) -> Result<Self, PaintError> {
        let (mut corners, mut indices) = (Vec::new(), Vec::new());
        let mut solids = Vec::with_capacity(meshes.len());
        let (mut corner, mut index) = (0_u32, 0_u32);
        let limits = tracer.device.limits();
        for mesh in meshes {
            let trial = widest(&mesh.indices, |index| {
                let index = usize::try_from(index).ok()?;
                Some(mesh.corners.get(index)?.at)
            })?;
            let whole = mesh.indices.as_chunks::<3>().0.as_flattened();
            let ends = [
                corner.checked_add(count(mesh.corners.len())?),
                index.checked_add(count(whole.len())?),
            ];
            let [Some(last_corner), Some(last_index)] = ends else {
                return Err(PaintError::TooBig("the meshes together".to_owned()));
            };
            if !mesh_fits(&limits, [corner, index], [last_corner, last_index]) {
                let why = format!("meshes of {last_corner} corners and {last_index} indices");
                return Err(PaintError::TooBig(why));
            }
            corners.extend(mesh.corners.iter().flat_map(|corner| {
                let numbers = corner.at.into_iter().chain(corner.normal).chain(corner.uv);
                let numbers = numbers.flat_map(f32::to_ne_bytes);
                numbers.chain(corner.colour).collect::<Vec<u8>>()
            }));
            indices.extend(ints(whole));
            solids.push(Solid {
                shape: None,
                order: index..last_index,
                corners: corner..last_corner,
                trial: trial.map_or(u32::MAX, |(_, piece)| piece),
            });
            (corner, index) = (last_corner, last_index);
        }
        let usage = BufferUsages::STORAGE | BufferUsages::BLAS_INPUT;
        let corners = held(tracer, &corners, usage);
        let indices = held(tracer, &indices, usage);
        let real: Vec<&mut Solid> = solids
            .iter_mut()
            .filter(|solid| solid.trial != u32::MAX)
            .collect();
        let faces: Vec<Faces<'_>> = real
            .iter()
            .map(|solid| Faces {
                corners: &corners,
                stride: CORNER_BYTES,
                vertices: solid.corners.clone(),
                indices: &indices,
                order: solid.order.clone(),
            })
            .collect();
        for (solid, shape) in real.into_iter().zip(built(tracer, &faces, true)?) {
            solid.shape = Some(shape);
        }
        Ok(Self {
            corners,
            indices,
            solids,
        })
    }
}

fn mesh_fits(limits: &wgpu::Limits, before: [u32; 2], end: [u32; 2]) -> bool {
    let [corner, index] = before.map(u64::from);
    let [last_corner, last_index] = end.map(u64::from);
    let most = most_bytes(limits);
    takes_shape(limits, last_corner - corner, last_index - index)
        && last_corner <= most / CORNER_BYTES
        && last_index <= most / INDEX_BYTES
}

pub(crate) struct Coats {
    pub points: wgpu::Buffer,
    pub colours: wgpu::Buffer,
    pub wools: Vec<Vec<Wool>>,
    grow: wgpu::ComputePipeline,
    ends: [u32; 2],
}

fn rows(
    tracer: &Tracer,
    before: Option<(&wgpu::Buffer, u32)>,
    more: &[u8],
) -> Result<wgpu::Buffer, PaintError> {
    let usage = BufferUsages::STORAGE | BufferUsages::COPY_SRC;
    let Some((old, rows)) = before.filter(|(_, rows)| *rows > 0) else {
        return Ok(held(tracer, more, usage));
    };
    let size = u64::from(rows) * ROW_BYTES;
    let whole = size + u64::try_from(more.len()).map_err(failed)?;
    let made = crate::gpu::blank(tracer, whole, usage | BufferUsages::COPY_DST);
    tracer.queue.write_buffer(&made, size, more);
    run(tracer, |work| {
        work.copy_buffer_to_buffer(old, 0, &made, 0, size);
    })?;
    Ok(made)
}

impl Coats {
    pub(crate) fn new(tracer: &Tracer, coats: &[Strands]) -> Result<Self, PaintError> {
        let coats: Vec<&Strands> = coats.iter().collect();
        Self::after(tracer, None, &coats)
    }

    pub(crate) fn after(
        tracer: &Tracer,
        before: Option<&Self>,
        coats: &[&Strands],
    ) -> Result<Self, PaintError> {
        let limits = tracer.device.limits();
        for (which, coat) in coats.iter().enumerate() {
            whole(&limits, which, coat)?;
        }
        let ends = before.map_or([0; 2], |before| before.ends);
        let points = coats.iter().map(|coat| coat.points.len()).sum();
        let fibres = coats.iter().map(|coat| coat.colours.len()).sum();
        room_for(&limits, ends, [points, fibres])?;
        let [mut point, mut fibre] = ends;
        let points: Vec<u8> = coats.iter().flat_map(|coat| floats(&coat.points)).collect();
        let points = rows(tracer, before.map(|old| (&old.points, point)), &points)?;
        let colours = coats.iter().flat_map(|coat| {
            let normals = coat.normals.iter().copied();
            let normals = normals.chain(std::iter::repeat([0.0; 3]));
            let both = coat.colours.iter().zip(normals);
            both.map(|(colour, normal)| four(*colour, packed(normal)))
        });
        let colours: Vec<_> = colours.collect();
        let colours = rows(
            tracer,
            before.map(|old| (&old.colours, fibre)),
            &floats(&colours),
        )?;
        let parts = [
            include_str!("shaders/grow.wgsl"),
            include_str!("shaders/frame.wgsl"),
        ];
        let grow = before.map(|before| before.grow.clone());
        let grow = grow.unwrap_or_else(|| pipeline(tracer, &parts));
        let mut wools = Vec::with_capacity(coats.len());
        for coat in coats {
            let rings = coat.steps + 1;
            let fibres = count(coat.colours.len())?;
            let mut parts = Vec::new();
            for from in (0..fibres).step_by(usize::try_from(FIBRES_A_SHAPE).unwrap_or(1)) {
                let many = (fibres - from).min(FIBRES_A_SHAPE);
                let first = point + from * rings;
                let Some(trial) = longest(coat, from, many) else {
                    continue;
                };
                let shape = grown(tracer, &grow, &points, [many, coat.steps, first])?;
                parts.push(Wool {
                    shape,
                    first,
                    paint: fibre + from,
                    trial,
                });
            }
            wools.push(parts);
            point += fibres * rings;
            fibre += fibres;
        }
        Ok(Self {
            points,
            colours,
            wools,
            grow,
            ends: [point, fibre],
        })
    }
}

fn whole(limits: &wgpu::Limits, which: usize, coat: &Strands) -> Result<(), PaintError> {
    let steps = coat.steps;
    let rings = steps.checked_add(1).filter(|_| steps > 0);
    let each = rings.and_then(|rings| usize::try_from(rings).ok());
    let points = each.and_then(|each| coat.colours.len().checked_mul(each));
    if points != Some(coat.points.len()) {
        let why = format!("fibres {which} do not have {steps} steps and a point more each");
        return Err(PaintError::Broken(why));
    }
    let normals = coat.normals.len();
    if normals != 0 && normals != coat.colours.len() {
        let fibres = coat.colours.len();
        let why = format!("fibres {which} are {fibres}, with {normals} ways that their skin faces");
        return Err(PaintError::Broken(why));
    }
    let fibres = count(coat.colours.len())?.min(FIBRES_A_SHAPE);
    if tubes_fit(limits, fibres, steps) {
        return Ok(());
    }
    let why = format!("{fibres} fibres of {steps} steps in one shape");
    Err(PaintError::TooBig(why))
}

fn tubes_fit(limits: &wgpu::Limits, fibres: u32, steps: u32) -> bool {
    let [fibres, steps] = [fibres, steps].map(u64::from);
    let corners = fibres.checked_mul((steps + 1) * 3);
    let order = fibres.checked_mul(steps * 18);
    corners.zip(order).is_some_and(|(corners, order)| {
        let most = most_bytes(limits);
        let fits = corners <= most / SKIN_BYTES && order <= most / INDEX_BYTES;
        fits && takes_shape(limits, corners, order)
    })
}

fn room_for(limits: &wgpu::Limits, before: [u32; 2], more: [usize; 2]) -> Result<(), PaintError> {
    let most = most_bytes(limits) / ROW_BYTES;
    let fits = |(before, more): (u32, usize)| {
        let all = u64::try_from(more).ok()?.checked_add(before.into())?;
        (all <= most).then_some(())
    };
    let [points, fibres] = more;
    if before.into_iter().zip(more).all(|own| fits(own).is_some()) {
        return Ok(());
    }
    let why = format!("{fibres} fibres of {points} points in all, beside {before:?} of the world");
    Err(PaintError::TooBig(why))
}

fn longest(coat: &Strands, from: u32, many: u32) -> Option<u32> {
    let place = |n: u32| usize::try_from(n).ok();
    let rings = place(coat.steps + 1)?;
    let skipped = place(from)? * rings;
    let fibres = coat.points.get(skipped..)?.chunks_exact(rings);
    let mut best = (0.0, None);
    for (fibre, points) in (0..many).zip(fibres) {
        for (step, pair) in (0..).zip(points.windows(2)) {
            let [[ax, ay, az, a], [bx, by, bz, b]] = pair else {
                continue;
            };
            let way = [bx - ax, by - ay, bz - az];
            let long = dot(way, way);
            if a + b > 0.0 && long.is_finite() && long > best.0 {
                best = (long, Some(fibre * coat.steps + step));
            }
        }
    }
    best.1
}

fn grown(
    tracer: &Tracer,
    grow: &wgpu::ComputePipeline,
    points: &wgpu::Buffer,
    [fibres, steps, first]: [u32; 3],
) -> Result<wgpu::Blas, PaintError> {
    let own = [fibres, steps, first, TUBE_AS_WIDE_AS_ITS_FIBRE.to_bits()];
    let own = held(tracer, &ints(&own), BufferUsages::UNIFORM);
    let usage = BufferUsages::STORAGE | BufferUsages::BLAS_INPUT;
    let [corners, order] = [(steps + 1) * 3, steps * 18].map(|each| fibres * each);
    let skin = crate::gpu::blank(tracer, u64::from(corners) * SKIN_BYTES, usage);
    let faces = crate::gpu::blank(tracer, u64::from(order) * INDEX_BYTES, usage);
    let group = bound(
        tracer,
        grow,
        &[
            (0, own.as_entire_binding()),
            (1, points.as_entire_binding()),
            (2, skin.as_entire_binding()),
            (3, faces.as_entire_binding()),
        ],
    );
    let groups = fibres.div_ceil(TILE);
    let size = [groups.min(GROUPS), groups.div_ceil(GROUPS)];
    dispatch(tracer, grow, &group, size)?;
    let shape = Faces {
        corners: &skin,
        stride: SKIN_BYTES,
        vertices: 0..corners,
        indices: &faces,
        order: 0..order,
    };
    let built = built(tracer, &[shape], true)?.pop();
    skin.destroy();
    faces.destroy();
    built.ok_or_else(|| failed("a shape was not built"))
}

#[cfg(test)]
mod tests;
