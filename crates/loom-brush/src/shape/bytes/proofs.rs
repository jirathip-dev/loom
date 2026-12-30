use super::{mesh_from_bytes, mesh_to_bytes};

const WHOLE: usize = 8 + 36 + 12;

fn knows_its_corners(count: u8) {
    let mut bytes: [u8; WHOLE] = kani::any();
    bytes[..4].copy_from_slice(&u32::from(count).to_le_bytes());
    let corners = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
    let read = mesh_from_bytes(&bytes);
    assert!(count > 0 || read.is_none());
    let known = bytes[44..] == [0; 12] && corners == 3;
    assert!(count == 0 || read.is_some() == known);
}

#[kani::proof]
#[kani::unwind(58)]
fn no_mesh_read_from_bytes_names_a_vertex_it_has_not() {
    if kani::any() {
        knows_its_corners(0);
    } else {
        knows_its_corners(1);
    }
}

#[kani::proof]
#[kani::unwind(58)]
fn a_mesh_read_from_bytes_is_those_very_bytes() {
    let mut bytes: [u8; WHOLE] = kani::any();
    bytes[..8].copy_from_slice(&[1, 0, 0, 0, 3, 0, 0, 0]);
    bytes[44..].fill(0);
    let mesh = mesh_from_bytes(&bytes);
    assert!(mesh.is_some_and(|mesh| mesh_to_bytes(&mesh) == bytes));
}
