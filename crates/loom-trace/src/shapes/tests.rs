use super::{mesh_fits, room_for, tubes_fit, whole};
use crate::PaintError;
use crate::take::Strands;

#[test]
fn fibres_of_a_broken_or_an_endless_number_of_steps_are_refused() {
    let coat = |steps: u32, points: usize, fibres: usize| Strands {
        steps,
        points: vec![[0.0; 4]; points],
        colours: vec![[0.0; 3]; fibres],
        ..Strands::default()
    };
    let limits = wgpu::Limits {
        max_blas_primitive_count: 1 << 28,
        ..wgpu::Limits::default()
    };
    let asked = |own: &Strands| whole(&limits, 0, own);
    for own in [coat(1, 0, 0), coat(3, 8, 2), coat(1 << 20, 0, 0)] {
        assert_eq!(asked(&own), Ok(()), "{} steps", own.steps);
    }
    for own in [
        coat(u32::MAX, 0, 0),
        coat(0, 0, 0),
        coat(0, 2, 2),
        coat(3, 7, 2),
    ] {
        let why = asked(&own);
        assert!(matches!(why, Err(PaintError::Broken(_))), "{why:?}");
    }
    let long = coat(1 << 21, (1 << 21) + 1, 1);
    let why = asked(&long);
    assert!(matches!(why, Err(PaintError::TooBig(_))), "{why:?}");
}

#[test]
fn fibres_with_a_normal_for_some_of_them_are_refused() {
    let coat = |normals: usize| Strands {
        steps: 1,
        points: vec![[0.0; 4]; 6],
        colours: vec![[0.0; 3]; 3],
        normals: vec![[0.0, 1.0, 0.0]; normals],
        ..Strands::default()
    };
    let asked = |normals| whole(&like_an_m6(), 0, &coat(normals));
    for normals in [0, 3] {
        assert_eq!(asked(normals), Ok(()), "{normals} normals");
    }
    for normals in [1, 2, 4] {
        let why = asked(normals);
        assert!(matches!(why, Err(PaintError::Broken(_))), "{why:?}");
    }
}

fn like_an_m6() -> wgpu::Limits {
    wgpu::Limits {
        max_buffer_size: 20 << 30,
        max_storage_buffer_binding_size: 20 << 30,
        max_blas_primitive_count: 1 << 28,
        ..wgpu::Limits::default()
    }
}

#[test]
fn the_fibres_of_one_shape_are_held_to_each_limit_of_the_gpu() {
    let gpu = like_an_m6();
    let endless = wgpu::Limits {
        max_blas_primitive_count: u32::MAX,
        ..gpu.clone()
    };
    let small_buffer = wgpu::Limits {
        max_buffer_size: 7200,
        ..gpu.clone()
    };
    let small_binding = wgpu::Limits {
        max_storage_buffer_binding_size: 7200,
        ..gpu.clone()
    };
    for (limits, steps, most, what) in [
        (&gpu, 1000, (1 << 28) / 6000, "triangles"),
        (
            &endless,
            1,
            0xFFFF_FFFF / 72,
            "bytes of corners and indices",
        ),
        (&endless, 1000, 0xFFFF_FFFF / 72_000, "bytes of indices"),
        (&small_buffer, 1, 100, "a small buffer"),
        (&small_binding, 1, 100, "a small binding"),
    ] {
        assert!(tubes_fit(limits, most, steps), "{what}: {most} fit");
        assert!(!tubes_fit(limits, most + 1, steps), "{what}: one more");
    }
    assert!(!tubes_fit(&gpu, u32::MAX, u32::MAX));
}

#[test]
fn the_fibres_of_a_moment_have_to_fit_beside_the_worlds() {
    let gpu = like_an_m6();
    let small = wgpu::Limits {
        max_storage_buffer_binding_size: 1600,
        ..gpu.clone()
    };
    let shader = 0xFFFF_FFFF_u32 / 16;
    for (limits, most) in [(&gpu, shader), (&small, 100)] {
        let all = usize::try_from(most).unwrap();
        for (before, more, fits) in [
            ([0, 0], [all, 1], true),
            ([0, 0], [all + 1, 1], false),
            ([40, 1], [all - 40, 1], true),
            ([41, 1], [all - 40, 1], false),
            ([most, 1], [1, 1], false),
            ([1, most - 1], [1, 1], true),
            ([1, most], [1, 1], false),
            ([1, 1], [usize::MAX, 1], false),
        ] {
            let why = room_for(limits, before, more);
            assert_eq!(why.is_ok(), fits, "{before:?} and {more:?} of {most}");
            assert!(fits || matches!(why, Err(PaintError::TooBig(_))));
        }
    }
}

#[test]
fn a_mesh_is_held_to_the_limits_of_one_shape_and_of_the_buffers_of_them_all() {
    let gpu = like_an_m6();
    let small = wgpu::Limits {
        max_blas_primitive_count: 100,
        ..gpu.clone()
    };
    let corners = 0xFFFF_FFFF / 36;
    for (limits, before, end, fits) in [
        (&small, [500, 900], [600, 1200], true),
        (&small, [500, 900], [601, 1200], false),
        (&small, [500, 900], [600, 1203], false),
        (&gpu, [corners - 3, 0], [corners, 3], true),
        (&gpu, [corners - 2, 0], [corners + 1, 3], false),
        (&gpu, [0, 0x3FFF_FFFC], [3, 0x3FFF_FFFF], true),
        (&gpu, [0, 0x3FFF_FFFD], [3, 0x4000_0000], false),
    ] {
        let got = mesh_fits(limits, before, end);
        assert_eq!(got, fits, "from {before:?} to {end:?}");
    }
}
