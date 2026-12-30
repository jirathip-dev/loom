use super::*;

mod mutants;

const HEIGHTS: [fn(f32, f32) -> f32; 9] = [
    stone, planks, furrows, soil, weave, ribs, squares, hammered, leaf,
];

#[test]
fn baked_details_tile_without_seams_and_differ_between_surfaces() {
    for (n, height) in HEIGHTS.into_iter().enumerate() {
        for step in 0..64_u8 {
            let t = f32::from(step) / 64.;
            assert!((height(0., t) - height(1., t)).abs() < 1e-3, "{n} at {t}");
            assert!((height(t, 0.) - height(t, 1.)).abs() < 1e-3, "{n} at {t}");
        }
    }
    let maps = HEIGHTS.map(|height| height_normal_map(32, 0.06, 0.5, height).rgba);
    for (n, map) in maps.iter().enumerate() {
        assert!(!maps.iter().skip(n + 1).any(|other| other == map));
    }
}

#[test]
fn every_surface_has_a_material_of_its_own() -> Result<(), String> {
    let mut gpu = Gpu::recording((8, 8)).map_err(|why| why.to_string())?;
    let brushes = crate::Brushes::new(&mut gpu);
    let all = [
        Surface::Soil,
        Surface::Stone,
        Surface::Wood,
        Surface::Bark,
        Surface::Leaf,
        Surface::Cloth,
        Surface::Corduroy,
        Surface::Check,
        Surface::Fur,
        Surface::Metal,
        Surface::Glow,
        Surface::Mark,
        Surface::Water,
    ];
    let materials: Vec<_> = all.iter().filter_map(|of| brushes.material(*of)).collect();
    assert_eq!(materials.len(), all.len());
    for (n, one) in materials.iter().enumerate() {
        assert!(
            !materials.iter().skip(n + 1).any(|other| other == one),
            "{n}"
        );
    }
    assert_eq!(crate::Brushes::dry().material(Surface::Soil), None);
    Ok(())
}

type Height = fn(f32, f32) -> f32;

proptest::proptest! {
    #[test]
    fn prop_a_texture_goes_on_without_a_seam_and_stays_in_range(
        (u, v) in (0.0..=1.0_f32, 0.0..=1.0_f32),
    ) {
        let all: [(&str, Height); 9] = [
            ("stone", stone),
            ("planks", planks),
            ("furrows", furrows),
            ("soil", soil),
            ("weave", weave),
            ("ribs", ribs),
            ("squares", squares),
            ("hammered", hammered),
            ("leaf", leaf),
        ];
        for (name, height) in all {
            let own = height(u, v);
            proptest::prop_assert!((-0.1..=1.1).contains(&own), "{name}: {own}");
            for [one, other] in [[(0., v), (1., v)], [(u, 0.), (u, 1.)]] {
                let [one, other] = [one, other].map(|(u, v)| height(u, v));
                proptest::prop_assert!((one - other).abs() < 0.01, "{name}: {one} by {other}");
            }
        }
    }
}
