use super::Device;
use crate::GpuError;
use crate::recipe::{self, CAN_WAIT};

pub fn waited(open: impl Future<Output = Result<Device, GpuError>>) -> Result<Device, GpuError> {
    recipe::waited(open, || {
        if !CAN_WAIT {
            return Err(GpuError::NoAdapter(
                "a page cannot wait for one: call the async one".into(),
            ));
        }
        std::thread::yield_now();
        Ok(())
    })
}

/// Tells a page with no WebGPU before its canvas is touched, so the page may still draw on it.
pub async fn supported(instance: &wgpu::InstanceDescriptor) -> Result<(), GpuError> {
    let web = instance.backends.contains(wgpu::Backends::BROWSER_WEBGPU);
    if CAN_WAIT || !web || wgpu::util::is_browser_webgpu_supported().await {
        return Ok(());
    }
    Err(GpuError::NoAdapter("this browser has no WebGPU".into()))
}

/// The adapter that can present to `surface`, with its device, which times its passes where it can, and its queue.
pub async fn found(
    instance: &wgpu::Instance,
    surface: Option<&wgpu::Surface<'_>>,
) -> Result<(wgpu::Adapter, wgpu::Device, wgpu::Queue), GpuError> {
    let wanted = wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::None,
        force_fallback_adapter: false,
        compatible_surface: surface,
        apply_limit_buckets: false,
    };
    let adapter = instance.request_adapter(&wanted).await;
    let adapter = adapter.map_err(|e| GpuError::NoAdapter(e.to_string()))?;
    let wanted = wgpu::DeviceDescriptor {
        required_features: adapter.features() & wgpu::Features::TIMESTAMP_QUERY,
        ..wgpu::DeviceDescriptor::default()
    };
    let (gpu, queue) = adapter
        .request_device(&wanted)
        .await
        .map_err(|e| GpuError::NoDevice(e.to_string()))?;
    Ok((adapter, gpu, queue))
}

/// The format a surface's image is drawn in: a canvas has no sRGB format of its own, only a view in one.
pub fn seen(format: wgpu::TextureFormat) -> wgpu::TextureFormat {
    if CAN_WAIT {
        format
    } else {
        format.add_srgb_suffix()
    }
}

impl Device {
    /// `offscreen` for a page, which cannot wait for the browser's GPU.
    pub async fn offscreen_async(size: (u32, u32)) -> Result<Self, GpuError> {
        let instance = wgpu::InstanceDescriptor::new_without_display_handle();
        Self::open(instance, None, size).await
    }

    /// `on_window` for a page, on a canvas (`wgpu::SurfaceTarget::Canvas`) or a window.
    pub async fn on_window_async(
        window: impl Into<wgpu::SurfaceTarget<'static>>,
        size: (u32, u32),
    ) -> Result<Self, GpuError> {
        let instance = wgpu::InstanceDescriptor::new_without_display_handle();
        Self::open(instance, Some(window.into()), size).await
    }
}

#[cfg(test)]
mod tests;
