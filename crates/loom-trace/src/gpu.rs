use crate::{PaintError, Tracer, waited};
use wgpu::util::{BufferInitDescriptor, DeviceExt};
use wgpu::{BufferUsages, ErrorFilter};

const BYTES_A_SHADER_CAN_REACH: u64 = 0xFFFF_FFFF;

pub(crate) fn most_bytes(limits: &wgpu::Limits) -> u64 {
    limits
        .max_buffer_size
        .min(limits.max_storage_buffer_binding_size)
        .min(BYTES_A_SHADER_CAN_REACH)
}

pub(crate) fn takes_shape(limits: &wgpu::Limits, corners: u64, indices: u64) -> bool {
    let most = u64::from(limits.max_blas_primitive_count);
    let bytes = limits.max_buffer_size.min(BYTES_A_SHADER_CAN_REACH);
    corners <= most && indices / 3 <= most && indices <= bytes / 4
}

pub(crate) fn failed(why: impl std::fmt::Display) -> PaintError {
    PaintError::Gpu(why.to_string())
}

pub(crate) fn checked<T>(
    tracer: &Tracer,
    work: impl FnOnce() -> Result<T, PaintError>,
) -> Result<T, PaintError> {
    let memory = tracer.device.push_error_scope(ErrorFilter::OutOfMemory);
    let wrong = tracer.device.push_error_scope(ErrorFilter::Validation);
    let done = work();
    let refused = [waited(wrong.pop()), waited(memory.pop())];
    match refused.into_iter().flatten().next() {
        Some(why) => Err(failed(why)),
        None => done,
    }
}

pub(crate) fn run(
    tracer: &Tracer,
    work: impl FnOnce(&mut wgpu::CommandEncoder),
) -> Result<(), PaintError> {
    let mut encoder = tracer
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    work(&mut encoder);
    tracer.queue.submit([encoder.finish()]);
    idle(tracer)
}

pub(crate) fn idle(tracer: &Tracer) -> Result<(), PaintError> {
    let done = tracer.device.poll(wgpu::PollType::wait_indefinitely());
    done.map(drop).map_err(failed)
}

pub(crate) fn held(tracer: &Tracer, contents: &[u8], usage: BufferUsages) -> wgpu::Buffer {
    let contents = if contents.is_empty() {
        &[0; 128]
    } else {
        contents
    };
    tracer.device.create_buffer_init(&BufferInitDescriptor {
        label: None,
        contents,
        usage,
    })
}

pub(crate) fn filled(
    tracer: &Tracer,
    size: u64,
    usage: BufferUsages,
    parts: impl Iterator<Item = Vec<u8>>,
) -> Result<wgpu::Buffer, PaintError> {
    let made = tracer.device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size,
        usage,
        mapped_at_creation: true,
    });
    {
        let mut room = made.get_mapped_range_mut(..).map_err(failed)?;
        let mut from = 0;
        for part in parts {
            let to = from + part.len();
            room.slice(from..to).copy_from_slice(&part);
            from = to;
        }
    }
    made.unmap();
    Ok(made)
}

pub(crate) fn blank(tracer: &Tracer, size: u64, usage: BufferUsages) -> wgpu::Buffer {
    tracer.device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size,
        usage,
        mapped_at_creation: false,
    })
}

pub(crate) fn read(tracer: &Tracer, buffer: &wgpu::Buffer) -> Result<Vec<u8>, PaintError> {
    let copy = blank(
        tracer,
        buffer.size(),
        BufferUsages::MAP_READ.union(BufferUsages::COPY_DST),
    );
    let (tell, told) = std::sync::mpsc::channel();
    run(tracer, |work| {
        work.copy_buffer_to_buffer(buffer, 0, &copy, 0, buffer.size());
        work.map_buffer_on_submit(&copy, wgpu::MapMode::Read, .., move |ready| {
            drop(tell.send(ready));
        });
    })?;
    told.try_recv().map_err(failed)?.map_err(failed)?;
    Ok(copy.get_mapped_range(..).map_err(failed)?.to_vec())
}

pub(crate) fn pipeline(tracer: &Tracer, parts: &[&str]) -> wgpu::ComputePipeline {
    let shader = wgpu::ShaderModuleDescriptor {
        label: None,
        source: wgpu::ShaderSource::Wgsl(parts.join("\n").into()),
    };
    tracer
        .device
        .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: None,
            layout: None,
            module: &tracer.device.create_shader_module(shader),
            entry_point: None,
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        })
}

pub(crate) fn bound(
    tracer: &Tracer,
    pipeline: &wgpu::ComputePipeline,
    resources: &[(u32, wgpu::BindingResource<'_>)],
) -> wgpu::BindGroup {
    let entries: Vec<_> = resources
        .iter()
        .map(|(binding, resource)| wgpu::BindGroupEntry {
            binding: *binding,
            resource: resource.clone(),
        })
        .collect();
    tracer.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &entries,
    })
}

pub(crate) fn dispatch(
    tracer: &Tracer,
    pipeline: &wgpu::ComputePipeline,
    group: &wgpu::BindGroup,
    [x, y]: [u32; 2],
) -> Result<(), PaintError> {
    run(tracer, |work| {
        let mut pass = work.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, group, &[]);
        pass.dispatch_workgroups(x, y, 1);
    })
}
