#[cfg(kani)]
mod proofs;

use crate::shape::Mesh;
use crate::units;
use loom_procgen::MeshData;
use loom_render::Vertex;

const WORDS: usize = 9;

/// A mesh the ground or a bake gives, as the renderer takes it.
#[must_use]
pub fn mesh(data: MeshData) -> Mesh {
    let MeshData {
        at,
        normal,
        uv,
        colour,
        index,
    } = data;
    let rows = at.iter().zip(&normal).zip(&uv).zip(&colour);
    let vertices = rows.map(|(((at, normal), uv), colour)| Vertex {
        at: at.to_array(),
        normal: normal.to_array(),
        uv: uv.to_array(),
        colour: *colour,
    });
    (vertices.collect(), index)
}

/// All of a mesh as bytes, for a caller that keeps what took long to make.
#[must_use]
pub fn mesh_to_bytes((vertices, index): &Mesh) -> Vec<u8> {
    let counts = [vertices.len(), index.len()];
    let mut bytes = counts
        .map(|count| units::vertex_index(count).to_le_bytes())
        .concat();
    for Vertex {
        at,
        normal,
        uv,
        colour,
    } in vertices
    {
        let sizes = at.iter().chain(normal).chain(uv);
        bytes.extend(sizes.flat_map(|size| size.to_le_bytes()));
        bytes.extend(colour);
    }
    bytes.extend(index.iter().flat_map(|corner| corner.to_le_bytes()));
    bytes
}

/// The mesh that [`mesh_to_bytes`] wrote, or `None` for bytes that hold no whole one.
#[must_use]
pub fn mesh_from_bytes(bytes: &[u8]) -> Option<Mesh> {
    let (count, rest) = bytes.split_first_chunk::<4>()?;
    let count = usize::try_from(u32::from_le_bytes(*count)).ok()?;
    let (corners, rest) = rest.split_first_chunk::<4>()?;
    let corners = usize::try_from(u32::from_le_bytes(*corners)).ok()?;
    let (vertices, index) = rest.split_at_checked(count.checked_mul(WORDS * 4)?)?;
    let (vertices, _) = vertices.as_chunks::<4>();
    let vertex = |[x, y, z, i, j, k, u, v, colour]: &[[u8; 4]; WORDS]| Vertex {
        at: [x, y, z].map(|size| f32::from_le_bytes(*size)),
        normal: [i, j, k].map(|size| f32::from_le_bytes(*size)),
        uv: [u, v].map(|size| f32::from_le_bytes(*size)),
        colour: *colour,
    };
    let vertices = vertices.as_chunks::<WORDS>().0.iter().map(vertex).collect();
    let (index, odd) = index.as_chunks::<4>();
    let index: Vec<_> = index.iter().map(|one| u32::from_le_bytes(*one)).collect();
    let known = |corner: &u32| usize::try_from(*corner).is_ok_and(|corner| corner < count);
    let all = odd.is_empty() && index.len() == corners && corners.is_multiple_of(3);
    (all && index.iter().all(known)).then_some((vertices, index))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shape::{basic::block, wild::grass};

    #[test]
    fn a_mesh_comes_back_from_its_bytes_as_it_was() {
        for whole in [block(), grass(), Mesh::default()] {
            assert_eq!(mesh_from_bytes(&mesh_to_bytes(&whole)), Some(whole));
        }
    }

    #[test]
    fn bytes_that_were_cut_short_or_name_no_vertex_are_no_mesh() {
        let (vertices, index) = block();
        let whole = mesh_to_bytes(&(vertices.clone(), index.clone()));
        for long in 0..whole.len() {
            let cut = whole.get(..long);
            assert_eq!(cut.and_then(mesh_from_bytes), None, "{long}");
        }
        let longer = [whole, vec![0; 12]].concat();
        assert_eq!(mesh_from_bytes(&longer), None);
        let past = units::vertex_index(vertices.len());
        for wrong in [vec![0, 1], vec![0, 1, 2, 3], vec![0, 1, past]] {
            let bytes = mesh_to_bytes(&(vertices.clone(), wrong));
            assert_eq!(mesh_from_bytes(&bytes), None);
        }
        assert_eq!(mesh_from_bytes(&[255; 40]), None);
    }

    #[test]
    fn a_made_mesh_keeps_every_vertex_and_corner() {
        let data = MeshData {
            at: vec![glam::Vec3::X, glam::Vec3::Y, glam::Vec3::Z],
            normal: vec![glam::Vec3::Y; 3],
            uv: vec![glam::Vec2::new(0.25, 0.5); 3],
            colour: vec![[1, 2, 3, 4]; 3],
            index: vec![0, 1, 2],
        };
        let (vertices, index) = mesh(data);
        let at: Vec<_> = vertices.iter().map(|one| one.at).collect();
        assert_eq!(at, [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]]);
        assert_eq!(index, [0, 1, 2]);
        let first = vertices.first().map(|one| (one.normal, one.uv, one.colour));
        assert_eq!(first, Some(([0., 1., 0.], [0.25, 0.5], [1, 2, 3, 4])));
    }
}
