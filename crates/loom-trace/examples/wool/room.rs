use loom_trace::wgpu::Limits;

use crate::film::{LIGHT_BYTES, TILE};
use crate::wool::SEGMENTS;
use crate::{Ask, HOW};

const BYTES_A_SHADER_CAN_REACH: u64 = 0xFFFF_FFFF;
const INDEX_BYTES_A_SHAPE: u64 = 0xFFFF_FFFF;
const BALLS_A_BUFFER: u64 = 2;

fn bound(limits: &Limits) -> u64 {
    limits
        .max_buffer_size
        .min(limits.max_storage_buffer_binding_size)
        .min(BYTES_A_SHADER_CAN_REACH)
}

fn most_fibres(limits: &Limits) -> u64 {
    let segments = u64::from(SEGMENTS);
    let points = segments + 1;
    let (corners, triangles) = (points * 3, segments * 6);
    let indices = triangles * 3;
    let built = u64::from(limits.max_blas_primitive_count);
    let held = limits.max_buffer_size;
    (bound(limits) / (BALLS_A_BUFFER * points * 16))
        .min(built / corners)
        .min(built / triangles)
        .min(held / (corners * 12))
        .min(held.min(INDEX_BYTES_A_SHAPE) / (indices * 4))
}

pub(crate) fn fits(ask: &Ask, limits: &Limits) -> Result<(), String> {
    let [width, height] = ask.size;
    let groups = limits.max_compute_workgroups_per_dimension;
    if width.max(height).div_ceil(TILE) > groups {
        let most = u64::from(groups) * u64::from(TILE);
        return Err(format!(
            "{width}x{height} is too long a picture: this GPU takes {most} pixels a side at most; {HOW}"
        ));
    }
    let most = bound(limits) / LIGHT_BYTES;
    if u64::from(width) * u64::from(height) > most {
        return Err(format!(
            "{width}x{height} is too big a picture: this GPU takes {most} pixels at most; {HOW}"
        ));
    }
    let most = most_fibres(limits);
    if u64::try_from(ask.fibres).map_or(true, |fibres| fibres > most) {
        return Err(format!(
            "{} fibres a ball are too many: this GPU takes {most} at most; {HOW}",
            ask.fibres
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use loom_trace::wgpu::Limits;

    use super::fits;
    use crate::tests::words;
    use crate::woolly;

    fn like_an_m6() -> Limits {
        Limits {
            max_compute_workgroups_per_dimension: 65_535,
            max_buffer_size: 20 << 30,
            max_storage_buffer_binding_size: 20 << 30,
            max_blas_primitive_count: 1 << 28,
            ..Limits::default()
        }
    }

    fn refused(line: &str, limits: &Limits) -> Option<String> {
        fits(&words(line).unwrap(), limits).err()
    }

    #[test]
    fn a_picture_the_gpu_cannot_dispatch_is_refused_before_wool_grows() {
        let mut ask = words("width=524281 height=1 fibres=1 samples=1").unwrap();
        let why = woolly(&mut ask, &like_an_m6()).unwrap_err().to_string();
        assert!(why.contains("524280 pixels a side"), "{why}");
    }

    #[test]
    fn more_fibres_than_memory_can_count_are_refused_before_wool_grows() {
        let mut ask = words("fibres=18446744073709551615 samples=1").unwrap();
        let why = woolly(&mut ask, &like_an_m6()).unwrap_err().to_string();
        assert!(why.contains("3195660 at most"), "{why}");
    }

    #[test]
    fn each_limit_is_taken_up_to_its_last_pixel_and_fibre() {
        let gpu = like_an_m6();
        let small_binding = Limits {
            max_storage_buffer_binding_size: 128 << 20,
            ..gpu.clone()
        };
        let small_buffer = Limits {
            max_buffer_size: 256 << 20,
            ..gpu.clone()
        };
        let many_triangles = Limits {
            max_blas_primitive_count: u32::MAX,
            ..gpu.clone()
        };
        for (limits, last, over) in [
            (&gpu, "width=524280 height=1", "width=524281 height=1"),
            (&gpu, "width=1 height=524280", "width=1 height=524281"),
            (&gpu, "width=65535 height=4096", "width=65536 height=4096"),
            (&gpu, "", "fibres=3195661"),
            (&gpu, "fibres=3195660", "fibres=3195661"),
            (
                &small_binding,
                "width=4096 height=2048 fibres=1",
                "width=4097 height=2048 fibres=1",
            ),
            (&small_binding, "fibres=279620", "fibres=279621"),
            (&small_buffer, "fibres=266305", "fibres=266306"),
            (&many_triangles, "fibres=4260880", "fibres=4260881"),
        ] {
            assert_eq!(refused(last, limits), None, "{last}");
            assert!(refused(over, limits).is_some(), "{over} was taken");
        }
    }
}
