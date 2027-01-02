use super::{
    Bend, Bends, Key, MOST_BODIES, Set, Source, WIDEST, afford, lay, pieces, ribbons, roomy,
};
use crate::shapes::{CORNER_BYTES, Faces, Kind, Probes, takes};
use crate::tests::stage;
use crate::ticket::Ticket;
use loom_render::wgpu::{self, Buffer, BufferUsages, Limits};
use loom_render::{Caster, CasterCoat, Device, Instance, Mat4, MeshId};
use proptest::prelude::*;

struct Things {
    bodies: Vec<Caster>,
    coats: Vec<CasterCoat>,
}

fn nothing() -> (MeshId, Buffer) {
    let mut device = Device::recording((8, 8)).unwrap();
    let buffer = device.wgpu().create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: 16,
        usage: BufferUsages::STORAGE,
        mapped_at_creation: false,
    });
    (device.mesh(&[], &[]), buffer)
}

fn things(bodies: &[u32], coats: &[(u32, u32)]) -> Things {
    let (mesh, buffer) = nothing();
    let still = Instance::new(Mat4::IDENTITY, [1.0; 4]);
    let body = |triangles: &u32| Caster {
        mesh,
        corners: buffer.clone(),
        rows: 7..7 + triangles * 2,
        indices: buffer.clone(),
        count: triangles * 3,
        whole: true,
        skinned: true,
        places: vec![still],
    };
    let coat = |(fibres, segments): &(u32, u32)| CasterCoat {
        mesh,
        place: still,
        strands: buffer.clone(),
        fibres: 5..5 + fibres,
        segments: *segments,
    };
    Things {
        bodies: bodies.iter().map(body).collect(),
        coats: coats.iter().map(coat).collect(),
    }
}

impl Things {
    fn bends(&self) -> Vec<Bend<'_>> {
        let key = |mesh, nth: usize, fibres| Key {
            mesh,
            nth: u32::try_from(nth).unwrap(),
            fibres,
        };
        let bodies = self.bodies.iter().enumerate().map(|(nth, own)| Bend {
            key: key(own.mesh, nth, false),
            source: Source::Body(own, own.places[0]),
            place: Mat4::IDENTITY,
        });
        let coats = self.coats.iter().enumerate().map(|(nth, own)| Bend {
            key: key(own.mesh, nth, true),
            source: Source::Fibres {
                coat: own,
                many: own.fibres.end - own.fibres.start,
                wider: 1.0,
            },
            place: Mat4::IDENTITY,
        });
        bodies.chain(coats).collect()
    }
}

fn fibres(bend: &Bend<'_>) -> Option<(u32, f32)> {
    match bend.source {
        Source::Fibres { many, wider, .. } => Some((many, wider)),
        Source::Body(..) => None,
    }
}

type Afforded = (u32, u32, Option<(u32, f32)>);

fn afforded(things: &Things, most: u32) -> Vec<Afforded> {
    let mut bends = things.bends();
    afford(&mut bends, most);
    let told = |bend: &Bend<'_>| (bend.key.nth, bend.triangles(), fibres(bend));
    bends.iter().map(told).collect()
}

#[test]
fn what_a_frame_can_build_is_left_as_it_is() {
    let all = things(&[100, 40], &[(30, 4), (10, 9)]);
    let whole = vec![
        (0, 100, None),
        (1, 40, None),
        (0, 120, Some((30, 1.0))),
        (1, 100, Some((10, 1.0))),
    ];
    assert_eq!(afforded(&all, 360), whole);
    assert_eq!(afforded(&all, u32::MAX), whole);
}

#[test]
fn bodies_come_before_coats_and_a_body_that_does_not_fit_makes_way() {
    let all = things(&[100, 50, 20], &[(40, 2)]);
    let got = afforded(&all, 140);
    assert_eq!(got[..2], [(0, 100, None), (2, 20, None)]);
    assert_eq!(got[2].1, 20, "the coat has what the bodies left");
    assert_eq!(
        afforded(&all, 120).len(),
        2,
        "no coat where nothing is left"
    );
    assert_eq!(afforded(&all, 0), []);
}

#[test]
fn coats_lose_the_same_part_of_their_fibres_and_the_rest_grow_wider() {
    let all = things(&[], &[(4000, 2), (400, 2)]);
    let got = afforded(&all, 2200);
    assert_eq!(
        got,
        [(0, 2000, Some((1000, 2.0))), (1, 200, Some((100, 2.0)))]
    );
    let few = afforded(&all, 22);
    assert_eq!(few[0], (0, 20, Some((10, WIDEST))));
}

#[test]
fn a_frame_builds_no_more_bodies_than_it_may() {
    let most = usize::try_from(MOST_BODIES).unwrap();
    let all = things(&vec![1; most + 5], &[(3, 2)]);
    let got = afforded(&all, u32::MAX);
    assert_eq!(got.len(), most + 1);
    assert_eq!(got[most].2, Some((3, 1.0)));
}

#[test]
fn a_ribbons_shape_has_half_the_pieces_that_are_drawn_and_never_none() {
    let all = things(&[], &[(1, 1), (1, 4), (1, 9)]);
    let halves: Vec<_> = all.coats.iter().map(pieces).collect();
    assert_eq!(halves, [1, 2, 5]);
    assert_eq!(ribbons(10, 2), [60, 120]);
}

#[test]
fn what_the_gpu_has_no_room_for_is_left_out_and_the_rest_are_laid() {
    let all = things(&[10, 2000, 20], &[(4096, 2), (3, 2)]);
    let bends = all.bends();
    let limits = Limits {
        max_storage_buffer_binding_size: 30_000,
        ..Limits::unlimited()
    };
    let laid = |limits: &Limits| {
        let (laid, end) = lay(limits, &bends);
        let laid: Vec<_> = laid
            .iter()
            .map(|(bend, rows)| (bend.key.nth, bend.key.fibres, rows.clone()))
            .collect();
        (laid, end)
    };
    assert_eq!(
        laid(&limits),
        (vec![(0, false, 0..20), (2, false, 20..60)], 60)
    );
    let few = Limits {
        max_blas_primitive_count: 50,
        ..Limits::unlimited()
    };
    let rows = vec![(0, false, 0..20), (2, false, 20..60), (1, true, 60..72)];
    assert_eq!(laid(&few), (rows, 72));
}

#[test]
fn a_shape_reads_and_writes_its_own_rows_alone() {
    let all = things(&[10], &[(30, 4)]);
    let (_, to) = nothing();
    let bends = all.bends();
    let [body, coat] = [0, 1].map(|n: usize| bends[n].job(&to, &(40..60)));
    assert_eq!((body.kind, body.span), (Kind::Body, [7, 20, 40, 0]));
    assert_eq!((coat.kind, coat.span), (Kind::Ribbons, [5, 30, 40, 2]));
    let faces = Faces::of(&all.bodies[0]);
    assert_eq!((faces.first, faces.many, faces.count), (7, 20, 30));
}

#[test]
fn a_shape_is_made_with_room_to_spare_and_kept_while_it_fits() {
    assert_eq!([1, 4096, 8000].map(roomy), [4096, 8192, 12_288]);
    let live = stage::recorded(stage::SMALL);
    let (gpu, mut probes, mut set) = (live.wgpu(), Probes::new(live.wgpu()), Set::default());
    let mut made = Vec::new();
    for fibres in [5000, 8192, 8193, 3000, 2500] {
        let all = things(&[], &[(fibres, 2)]);
        let bends = all.bends();
        let (laid, _) = lay(&gpu.limits(), &bends);
        set.fit(gpu, &mut probes, &laid);
        let shape = set.shapes.values().next().unwrap();
        assert_eq!((set.shapes.len(), shape.probe), (1, 0));
        made.push(shape.blas.clone());
    }
    let kept: Vec<_> = made.windows(2).map(|two| two[0] == two[1]).collect();
    assert_eq!(kept, [true, false, false, true]);
    set.fit(gpu, &mut probes, &[]);
    assert_eq!((set.shapes.len(), probes.take()), (0, 0));
    let corners = [90_000, 80_000, 200_000].map(|many| set.corners(gpu, many));
    assert!(corners[0] == corners[1] && corners[1] != corners[2]);
}

#[test]
fn the_order_of_ribbons_is_written_once_and_again_when_it_has_to_grow() {
    let live = stage::recorded(stage::SMALL);
    let mut bends = Bends::default();
    let grown = [(2, 5), (2, 4096), (2, 4097), (3, 1), (2, 9)];
    let grown = grown.map(|(pieces, fibres)| bends.order(live.wgpu(), pieces, fibres));
    assert_eq!(grown, [true, false, true, true, false]);
    let size = |pieces: u32| bends.orders[&pieces].0.size();
    assert_eq!([size(2), size(3)], [8192 * 48, 4096 * 72]);
    let all = things(&[10], &[(8000, 4), (30, 8), (20_000, 2)]);
    let here = all.bends();
    let (laid, _) = lay(&live.wgpu().limits(), &here);
    let grown = bends.orders(live.wgpu(), &laid);
    assert_eq!(grown.into_iter().collect::<Vec<_>>(), [1, 4]);
}

#[test]
fn a_frame_writes_over_no_set_that_the_gpu_reads_or_that_the_next_will() {
    let mut bends = Bends::default();
    let mut tell = Vec::new();
    for number in 1..=3 {
        let (built, done) = Ticket::new();
        tell.push(done);
        bends.sets.push(Set {
            built: Some(built),
            number,
            ..Set::default()
        });
    }
    assert_eq!((bends.newest(), bends.free()), (None, 3), "all wait");
    bends.sets.pop();
    tell.drain(..2).for_each(|done| done());
    assert_eq!((bends.newest(), bends.free()), (Some(1), 0));
    let (reads, read) = Ticket::new();
    assert!(bends.use_by(&reads).is_some());
    bends.sets[0].used = Some(reads);
    assert_eq!(bends.free(), 3, "a frame still traces the first");
    read();
    assert_eq!(bends.free(), 0);
}

fn sizes() -> impl Strategy<Value = (Vec<u32>, Vec<(u32, u32)>)> {
    let bodies = proptest::collection::vec(1_u32..30_000, 0..8);
    let coats = proptest::collection::vec((0_u32..600_000, 1_u32..10), 0..8);
    (bodies, coats)
}

proptest! {
    #[test]
    fn prop_a_frame_builds_no_more_than_it_may((bodies, coats) in sizes(), most in 0_u32..3_000_000) {
        let all = things(&bodies, &coats);
        let got = afforded(&all, most);
        let sum: u64 = got.iter().map(|one| u64::from(one.1)).sum();
        prop_assert!(sum <= u64::from(most), "{sum} of {most}");
        for (nth, triangles, fibres) in got {
            let at = usize::try_from(nth).unwrap();
            match fibres {
                None => prop_assert_eq!(triangles, bodies[at]),
                Some((many, wider)) => {
                    prop_assert!(many > 0 && many <= coats[at].0);
                    prop_assert!((1.0..=WIDEST).contains(&wider));
                    prop_assert!(wider > 1.0 || many * 2 > coats[at].0);
                }
            }
        }
    }

    #[test]
    fn prop_no_two_shapes_share_a_corner_and_all_fit_the_gpu(
        (bodies, coats) in sizes(),
        bytes in 1_u64..100_000_000,
        most in 1_u32..5_000_000,
    ) {
        let limits = Limits {
            max_storage_buffer_binding_size: bytes,
            max_blas_primitive_count: most,
            ..Limits::unlimited()
        };
        let all = things(&bodies, &coats);
        let bends = all.bends();
        let (laid, end) = lay(&limits, &bends);
        let mut next = 0;
        for (bend, rows) in &laid {
            prop_assert_eq!(rows.start, next);
            prop_assert_eq!([rows.end - rows.start, bend.triangles() * 3], bend.room());
            prop_assert!(takes(&limits, bend.room()));
            next = rows.end;
        }
        prop_assert_eq!(next, end);
        prop_assert!(u64::from(end) * u64::from(CORNER_BYTES) <= bytes);
    }

    #[test]
    fn prop_a_shape_is_made_with_room_for_what_it_holds(fibres in 1_u32..600_000, segments in 1_u32..10) {
        let all = things(&[], &[(fibres, segments)]);
        let bends = all.bends();
        let [needed, room] = [bends[0].room(), bends[0].roomy()];
        prop_assert!(room[0] >= needed[0] && room[1] >= needed[1]);
    }
}
