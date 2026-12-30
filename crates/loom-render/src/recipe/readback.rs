use super::buffer;
use crate::GpuError;
use std::fmt::Display;
use std::future::poll_fn;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};
use wgpu::{
    Buffer, BufferUsages, COPY_BYTES_PER_ROW_ALIGNMENT, Device, Extent3d, Queue,
    TexelCopyBufferInfo, TexelCopyBufferLayout, Texture, TextureFormat,
};

pub(crate) fn failed(why: impl Display) -> GpuError {
    GpuError::Readback(why.to_string())
}

pub(crate) const CAN_WAIT: bool = !cfg!(target_family = "wasm");

pub(crate) fn waited<T>(
    future: impl Future<Output = Result<T, GpuError>>,
    wait: impl Fn() -> Result<(), GpuError>,
) -> Result<T, GpuError> {
    let mut future = std::pin::pin!(future);
    let mut context = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(out) = future.as_mut().poll(&mut context) {
            return out;
        }
        wait()?;
    }
}

pub(crate) fn drained<T>(
    device: &Device,
    future: impl Future<Output = Result<T, GpuError>>,
) -> Result<T, GpuError> {
    waited(future, || {
        if !CAN_WAIT {
            return Err(failed("a page cannot wait for the GPU: call the async one"));
        }
        let waited = device.poll(wgpu::PollType::wait_indefinitely());
        waited.map(|_| ()).map_err(failed)
    })
}

/// Waits for the submitted work and reads a `MAP_READ` buffer back.
pub fn readback<T: bytemuck::AnyBitPattern>(
    device: &Device,
    buffer: &Buffer,
) -> Result<Vec<T>, GpuError> {
    drained(device, readback_async(device, buffer))
}

/// `readback` that never waits: a page awaits it.
pub async fn readback_async<T: bytemuck::AnyBitPattern>(
    device: &Device,
    buffer: &Buffer,
) -> Result<Vec<T>, GpuError> {
    let mapped = Arc::new(Mutex::new((None, Waker::noop().clone())));
    let told = Arc::clone(&mapped);
    buffer.map_async(wgpu::MapMode::Read, .., move |result| {
        if let Ok(mut told) = told.lock() {
            told.0 = Some(result);
            told.1.wake_by_ref();
        }
    });
    poll_fn(|context| {
        device.poll(wgpu::PollType::Poll).map_err(failed)?;
        let mut mapped = mapped.lock().map_err(failed)?;
        if let Some(result) = mapped.0.take() {
            return Poll::Ready(result.map_err(failed));
        }
        mapped.1.clone_from(context.waker());
        if CAN_WAIT {
            context.waker().wake_by_ref();
        }
        Poll::Pending
    })
    .await?;
    let view = buffer.get_mapped_range(..).map_err(failed)?;
    Ok(bytemuck::cast_slice::<u8, T>(&view).to_vec())
}

pub(crate) fn copied(
    device: &Device,
    size: Extent3d,
    format: TextureFormat,
) -> Result<(u32, u32, u64), GpuError> {
    let most = device.limits().max_buffer_size;
    let texel = format.block_copy_size(None).unwrap_or(0);
    let row = size.width.checked_mul(texel);
    let padded = row.and_then(|row| row.checked_next_multiple_of(COPY_BYTES_PER_ROW_ALIGNMENT));
    let Some((row, padded)) = row.zip(padded) else {
        return Err(failed(format!("a row of {} texels", size.width)));
    };
    let bytes = u64::from(padded) * u64::from(size.height);
    if bytes > most {
        let (width, height) = (size.width, size.height);
        return Err(failed(format!(
            "an image of {width}x{height} takes {bytes} bytes to read back, and a buffer of this GPU holds {most}"
        )));
    }
    Ok((row, padded, bytes))
}

pub(crate) const fn rows_in(buffer: &Buffer, padded: u32) -> TexelCopyBufferInfo<'_> {
    TexelCopyBufferInfo {
        buffer,
        layout: TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(padded),
            rows_per_image: None,
        },
    }
}

/// Reads a `COPY_SRC` colour texture back, row by row from the top left with no padding.
pub fn read_texture(
    device: &Device,
    queue: &Queue,
    texture: &Texture,
) -> Result<Vec<u8>, GpuError> {
    drained(device, read_texture_async(device, queue, texture))
}

/// `read_texture` that never waits: a page awaits it.
pub async fn read_texture_async(
    device: &Device,
    queue: &Queue,
    texture: &Texture,
) -> Result<Vec<u8>, GpuError> {
    let size = texture.size();
    let (row, padded, bytes) = copied(device, size, texture.format())?;
    let usage = BufferUsages::COPY_DST.union(BufferUsages::MAP_READ);
    let copy = buffer(device, "readback", bytes, usage);
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    encoder.copy_texture_to_buffer(texture.as_image_copy(), rows_in(&copy, padded), size);
    queue.submit([encoder.finish()]);
    let [row, padded] = [row, padded].map(|n| usize::try_from(n).unwrap_or(0));
    let lines = readback_async::<u8>(device, &copy).await?;
    let mut pixels = Vec::with_capacity(lines.len());
    for line in lines.chunks(padded) {
        pixels.extend_from_slice(line.get(..row).unwrap_or(line));
    }
    Ok(pixels)
}
