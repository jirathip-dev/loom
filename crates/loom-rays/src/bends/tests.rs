use super::{Bend, Bends, Key, MOST_THINGS, Set, Source, afford, lay};
use crate::shapes::{CORNER_BYTES, Kind, Probes, takes};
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

fn things(bodies: &[u32], coats: &[u32]) -> Things {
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
    let coat = |triangles: &u32| CasterCoat {
        body: body(triangles),
        grown: buffer.clone(),
        twins: buffer.clone(),
        tall: 0.25,
        thick: 9.0,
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
            key: key(own.body.mesh, nth, true),
            source: Source::Shell(own, own.body.places[0]),
            place: Mat4::IDENTITY,
        });
        bodies.chain(coats).collect()
    }
}

fn afforded(things: &Things, most: u32) -> Vec<(u32, bool, u32)> {
    let mut bends = things.bends();
    afford(&mut bends, most);
    let told = |bend: &Bend<'_>| (bend.key.nth, bend.key.fibres, bend.triangles());
    bends.iter().map(told).collect()
}

#[test]
fn what_a_frame_can_build_is_left_as_it_is() {
    let all = things(&[100, 40], &[100, 30]);
    let whole = [
        (0, false, 100),
        (1, false, 40),
        (0, true, 100),
        (1, true, 30),
    ];
    assert_eq!(afforded(&all, 270), whole);
    assert_eq!(afforded(&all, u32::MAX), whole);
    assert_eq!(afforded(&all, 269), whole[..3]);
}

#[test]
fn bodies_come_before_coats_and_what_does_not_fit_makes_way() {
    let all = things(&[100, 50, 20], &[40, 15]);
    let [first, last] = [(0, false, 100), (2, false, 20)];
    assert_eq!(afforded(&all, 140), [first, last, (1, true, 15)]);
    assert_eq!(afforded(&all, 120), [first, last]);
    assert_eq!(afforded(&all, 0), []);
    let bare = things(&[], &[0, 5]);
    assert_eq!(afforded(&bare, 9), [(1, true, 5)]);
}

#[test]
fn a_frame_builds_no_more_things_than_it_may() {
    let most = usize::try_from(MOST_THINGS).unwrap();
    let all = things(&vec![1; most + 5], &vec![2; most + 3]);
    let got = afforded(&all, u32::MAX);
    assert_eq!(got.len(), 2 * most);
    assert!(got[..most].iter().all(|(_, fibres, _)| !fibres));
}

#[test]
fn what_the_gpu_has_no_room_for_is_left_out_and_the_rest_are_laid() {
    let all = things(&[10, 2000, 20], &[1000, 6]);
    let bends = all.bends();
    let laid = |limits: &Limits| {
        let (laid, end) = lay(limits, &bends);
        let laid: Vec<_> = laid
            .iter()
            .map(|(bend, rows)| (bend.key.nth, bend.key.fibres, rows.clone()))
            .collect();
        (laid, end)
    };
    let bytes = Limits {
        max_storage_buffer_binding_size: 12 * 72,
        ..Limits::unlimited()
    };
    let few = Limits {
        max_blas_primitive_count: 50,
        ..Limits::unlimited()
    };
    let rows = vec![(0, false, 0..20), (2, false, 20..60), (1, true, 60..72)];
    assert_eq!(laid(&bytes), (rows.clone(), 72));
    assert_eq!(laid(&few), (rows, 72));
}

#[test]
fn a_shape_reads_and_writes_its_own_rows_alone_and_a_shell_stands_off_the_skin() {
    let all = things(&[10], &[15]);
    let (_, to) = nothing();
    let bends = all.bends();
    let [body, coat] = [0, 1].map(|n: usize| bends[n].job(&to, &(40..60)));
    assert_eq!((body.kind, body.span), (Kind::Body, [7, 20, 40, 0]));
    assert_eq!((coat.kind, coat.span), (Kind::Shell, [7, 20, 40, 0]));
    assert_eq!([body.life[3], coat.life[3]], [0.0, 0.25]);
    assert_eq!([body.binds.len(), coat.binds.len()], [2, 4]);
    let [body, coat] = [0, 1].map(|n: usize| bends[n].room());
    assert_eq!((body.corners, body.count, body.sheer), (20, 30, false));
    assert_eq!((coat.corners, coat.count, coat.sheer), (30, 45, true));
}

#[test]
fn a_shape_is_kept_while_the_thing_has_as_many_corners() {
    let live = stage::recorded(stage::SMALL);
    let (gpu, mut probes, mut set) = (live.wgpu(), Probes::new(live.wgpu()), Set::default());
    let mut made = Vec::new();
    for triangles in [50, 50, 51, 50] {
        let all = things(&[], &[triangles]);
        let bends = all.bends();
        let (laid, _) = lay(&gpu.limits(), &bends);
        set.fit(gpu, &mut probes, &laid);
        let shape = set.shapes.values().next().unwrap();
        assert_eq!((set.shapes.len(), shape.probe), (1, 0));
        made.push(shape.blas.clone());
    }
    let kept: Vec<_> = made.windows(2).map(|two| two[0] == two[1]).collect();
    assert_eq!(kept, [true, false, false]);
    set.fit(gpu, &mut probes, &[]);
    assert_eq!((set.shapes.len(), probes.take()), (0, 0));
    let corners = [90_000, 80_000, 200_000].map(|many| set.corners(gpu, many));
    assert!(corners[0] == corners[1] && corners[1] != corners[2]);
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

fn sizes() -> impl Strategy<Value = (Vec<u32>, Vec<u32>)> {
    let some = || proptest::collection::vec(0_u32..30_000, 0..8);
    (some(), some())
}

proptest! {
    #[test]
    fn prop_a_frame_builds_no_more_than_it_may_and_each_thing_whole((bodies, coats) in sizes(), most in 0_u32..300_000) {
        let all = things(&bodies, &coats);
        let got = afforded(&all, most);
        let sum: u64 = got.iter().map(|one| u64::from(one.2)).sum();
        prop_assert!(sum <= u64::from(most), "{sum} of {most}");
        for (nth, fibres, triangles) in &got {
            let from = if *fibres { &coats } else { &bodies };
            prop_assert_eq!(*triangles, from[usize::try_from(*nth).unwrap()]);
        }
        let least = u64::from(most) - sum;
        let left_out = |(nth, many): (usize, &u32), fibres| {
            let kept = got.iter().any(|one| (one.0, one.1) == (u32::try_from(nth).unwrap(), fibres));
            kept || *many == 0 || u64::from(*many) > least
        };
        prop_assert!(coats.iter().enumerate().all(|one| left_out(one, true)));
    }

    #[test]
    fn prop_no_two_shapes_share_a_corner_and_all_fit_the_gpu(
        (bodies, coats) in sizes(),
        bytes in 1_u64..3_000_000,
        most in 1_u32..30_000,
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
            prop_assert_eq!(rows.end - rows.start, bend.room().corners);
            prop_assert!(takes(&limits, bend.room()));
            next = rows.end;
        }
        prop_assert_eq!(next, end);
        prop_assert!(u64::from(end) * u64::from(CORNER_BYTES) <= bytes);
    }
}
