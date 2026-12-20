use crate::Screen;
use loom_render::wgpu;
use loom_render::{Device, Frame, Module};
use std::collections::VecDeque;
use std::sync::Arc;

pub use egui;

/// The last frames' times, for the overlay's graph: at most `FrameTimes::KEPT` of them, the newest last.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FrameTimes {
    ms: VecDeque<f32>,
}

impl FrameTimes {
    /// Four seconds at 60 frames a second, two at 120.
    pub const KEPT: usize = 240;

    /// Adds one frame's time in milliseconds; a time that is not a finite positive number is dropped.
    pub fn push(&mut self, ms: f32) {
        if !(ms.is_finite() && ms > 0.0) {
            return;
        }
        if self.ms.len() == Self::KEPT {
            self.ms.pop_front();
        }
        self.ms.push_back(ms);
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.ms.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.ms.is_empty()
    }

    /// The mean of the kept times, in milliseconds.
    #[must_use]
    pub fn mean(&self) -> f32 {
        let n = u16::try_from(self.ms.len()).map_or(1.0, f32::from).max(1.0);
        self.ms.iter().sum::<f32>() / n
    }

    /// Frames a second at the mean time.
    #[must_use]
    pub fn fps(&self) -> f32 {
        let mean = self.mean();
        if mean > 0.0 { 1000.0 / mean } else { 0.0 }
    }

    /// The slowest kept frame, in milliseconds.
    #[must_use]
    pub fn worst(&self) -> f32 {
        self.ms.iter().copied().fold(0.0, f32::max)
    }

    /// A small window: fps, mean and worst, and a graph of each frame's time against 60 and 120 fps lines.
    pub fn window(&self, ctx: &egui::Context) {
        egui::Window::new("frame")
            .default_width(260.0)
            .show(ctx, |ui| {
                ui.label(format!(
                    "{:.0} fps   mean {:.2} ms   worst {:.2} ms",
                    self.fps(),
                    self.mean(),
                    self.worst()
                ));
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(240.0, 60.0), egui::Sense::hover());
                let painter = ui.painter_at(rect);
                painter.rect_filled(rect, 2.0, egui::Color32::from_black_alpha(120));
                let top = 2.0 * 1000.0 / 60.0;
                let y = |ms: f32| rect.bottom() - (ms / top).min(1.0) * rect.height();
                for (fps, colour) in [(60.0, egui::Color32::YELLOW), (120.0, egui::Color32::GREEN)]
                {
                    let at = y(1000.0 / fps);
                    let line = [egui::pos2(rect.left(), at), egui::pos2(rect.right(), at)];
                    painter.line_segment(line, egui::Stroke::new(1.0, colour.gamma_multiply(0.5)));
                }
                let step = rect.width() / f32::from(u16::try_from(Self::KEPT).unwrap_or(u16::MAX));
                let points = self
                    .ms
                    .iter()
                    .zip(0_u16..)
                    .map(|(ms, i)| egui::pos2(rect.left() + f32::from(i) * step, y(*ms)));
                let stroke = egui::Stroke::new(1.5, egui::Color32::WHITE);
                painter.add(egui::Shape::line(points.collect(), stroke));
            });
    }
}

/// The developer's overlay, egui over the HUD; hidden, it runs and records nothing. A game binds F3 to `toggle`.
pub struct Dev {
    pub ctx: egui::Context,
    pub times: FrameTimes,
    renderer: egui_wgpu::Renderer,
    gpu: wgpu::Device,
    queue: wgpu::Queue,
    shown: bool,
    jobs: Vec<egui::ClippedPrimitive>,
    screen: egui_wgpu::ScreenDescriptor,
    free: Vec<egui::TextureId>,
}

impl Dev {
    /// The overlay on `device`, hidden, its text in `font`'s bytes; with none, its text draws nothing.
    #[must_use]
    pub fn new(device: &Device, font: Option<Vec<u8>>) -> Self {
        let ctx = egui::Context::default();
        let mut fonts = egui::FontDefinitions::empty();
        if let Some(font) = font {
            let name = "dev".to_owned();
            fonts
                .font_data
                .insert(name.clone(), Arc::new(egui::FontData::from_owned(font)));
            for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
                fonts.families.insert(family, vec![name.clone()]);
            }
        }
        ctx.set_fonts(fonts);
        let format = device.format(device.output());
        Self {
            ctx,
            times: FrameTimes::default(),
            renderer: egui_wgpu::Renderer::new(
                device.wgpu(),
                format,
                egui_wgpu::RendererOptions::default(),
            ),
            gpu: device.wgpu().clone(),
            queue: device.queue().clone(),
            shown: false,
            jobs: Vec::new(),
            screen: egui_wgpu::ScreenDescriptor {
                size_in_pixels: [1, 1],
                pixels_per_point: 1.0,
            },
            free: Vec::new(),
        }
    }

    #[must_use]
    pub fn shown(&self) -> bool {
        self.shown
    }

    pub fn show(&mut self, shown: bool) {
        self.shown = shown;
        if !shown {
            self.jobs.clear();
        }
    }

    pub fn toggle(&mut self) {
        self.show(!self.shown);
    }

    /// Whether the overlay is shown and the pointer is over it: the game and the HUD should not take it.
    #[must_use]
    pub fn wants_pointer(&self) -> bool {
        self.shown && self.ctx.egui_wants_pointer_input()
    }

    /// Runs one frame of the overlay when shown: the frame-time window, then the caller's `panels`.
    pub fn run(
        &mut self,
        mut input: egui::RawInput,
        screen: Screen,
        mut panels: impl FnMut(&egui::Context),
    ) {
        if !self.shown {
            return;
        }
        let scale = screen.scale();
        let [w, h] = screen.logical();
        input.screen_rect = Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(w, h),
        ));
        self.ctx.set_pixels_per_point(scale);
        let ctx = self.ctx.clone();
        let times = &self.times;
        let mut out = ctx.run_pass(input, |ctx| {
            times.window(ctx);
            panels(ctx);
        });
        for (id, deltas) in &out.textures_delta.set {
            for delta in deltas {
                self.renderer
                    .update_texture(&self.gpu, &self.queue, *id, delta);
            }
        }
        self.free.extend(out.textures_delta.free.iter().copied());
        out.textures_delta.clear();
        self.jobs = ctx.tessellate(out.shapes, out.pixels_per_point);
        self.screen = egui_wgpu::ScreenDescriptor {
            size_in_pixels: [screen.size.0.max(1), screen.size.1.max(1)],
            pixels_per_point: scale,
        };
    }
}

impl Module for Dev {
    fn record(&mut self, frame: &mut Frame<'_>) {
        if !self.shown || self.jobs.is_empty() {
            return;
        }
        let out = frame.output();
        let commands = self.renderer.update_buffers(
            &self.gpu,
            &self.queue,
            out.encoder,
            &self.jobs,
            &self.screen,
        );
        let mut pass = out
            .encoder
            .begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("dev"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: out.view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            })
            .forget_lifetime();
        self.renderer.render(&mut pass, &self.jobs, &self.screen);
        drop(pass);
        if !commands.is_empty() {
            frame.queue().submit(commands);
        }
        for id in self.free.drain(..) {
            self.renderer.free_texture(&id);
        }
    }
}
