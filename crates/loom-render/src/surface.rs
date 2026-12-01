use crate::GpuError;

pub type Window = (wgpu::Surface<'static>, wgpu::SurfaceConfiguration);

pub fn configure(
    surface: &wgpu::Surface<'_>,
    adapter: &wgpu::Adapter,
    device: &wgpu::Device,
    size: (u32, u32),
) -> Result<wgpu::SurfaceConfiguration, GpuError> {
    let formats = surface.get_capabilities(adapter).formats;
    let format = formats
        .iter()
        .copied()
        .find(wgpu::TextureFormat::is_srgb)
        .or(formats.first().copied())
        .ok_or_else(|| GpuError::NoSurface("the adapter cannot present to it".into()))?;
    let config = wgpu::SurfaceConfiguration {
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        format,
        color_space: wgpu::SurfaceColorSpace::Auto,
        width: size.0.max(1),
        height: size.1.max(1),
        desired_maximum_frame_latency: 2,
        present_mode: wgpu::PresentMode::Fifo,
        alpha_mode: wgpu::CompositeAlphaMode::Auto,
        view_formats: vec![],
    };
    surface.configure(device, &config);
    Ok(config)
}

pub fn acquire(
    window: Option<&Window>,
    device: &wgpu::Device,
) -> Result<Option<wgpu::SurfaceTexture>, GpuError> {
    let Some((surface, config)) = window else {
        return Ok(None);
    };
    match surface.get_current_texture() {
        wgpu::CurrentSurfaceTexture::Success(frame) => Ok(Some(frame)),
        wgpu::CurrentSurfaceTexture::Suboptimal(_)
        | wgpu::CurrentSurfaceTexture::Outdated
        | wgpu::CurrentSurfaceTexture::Lost => {
            surface.configure(device, config);
            Ok(None)
        }
        wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => Ok(None),
        wgpu::CurrentSurfaceTexture::Validation => {
            Err(GpuError::NoSurface("acquiring a frame failed".into()))
        }
    }
}
