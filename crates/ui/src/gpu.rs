//! Draws the lists of a [`Painter`] with the graphics card, in a window or into a picture.

use crate::geometry::Color;
use crate::paint::{Image, Instance, Painter, TextureId, ATLAS, ATLAS_SIZE};
use std::collections::HashMap;

const SHADER: &str = r#"
struct Screen { size: vec2f, rest: vec2f }
@group(0) @binding(0) var<uniform> screen: Screen;
@group(1) @binding(0) var picture: texture_2d<f32>;
@group(1) @binding(1) var smooth_sampler: sampler;

struct Shape {
    @location(0) area: vec4f,
    @location(1) clip: vec4f,
    @location(2) uv: vec4f,
    @location(3) shape: vec4f,
    @location(4) more: vec4f,
    @location(5) a: vec4f,
    @location(6) b: vec4f,
    @location(7) line: vec4f,
}
struct Pixel {
    @builtin(position) at: vec4f,
    @location(0) @interpolate(flat) area: vec4f,
    @location(1) @interpolate(flat) clip: vec4f,
    @location(2) @interpolate(flat) uv: vec4f,
    @location(3) @interpolate(flat) shape: vec4f,
    @location(4) @interpolate(flat) more: vec4f,
    @location(5) @interpolate(flat) a: vec4f,
    @location(6) @interpolate(flat) b: vec4f,
    @location(7) @interpolate(flat) line: vec4f,
}

@vertex fn corner(@builtin(vertex_index) i: u32, s: Shape) -> Pixel {
    let side = vec2f(f32(i & 1u), f32(i >> 1u));
    let grow = s.shape.z + 1.0;
    var p = mix(s.area.xy - grow, s.area.xy + s.area.zw + grow, side);
    p = clamp(p, s.clip.xy, max(s.clip.xy, s.clip.zw));
    let ndc = vec2f(p.x / screen.size.x * 2.0 - 1.0, 1.0 - p.y / screen.size.y * 2.0);
    return Pixel(vec4f(ndc, 0.0, 1.0), s.area, s.clip, s.uv, s.shape, s.more, s.a, s.b, s.line);
}

@fragment fn color(p: Pixel) -> @location(0) vec4f {
    let half_size = p.area.zw * 0.5;
    let from_middle = p.at.xy - p.area.xy - half_size;
    let part = (p.at.xy - p.area.xy) / p.area.zw;
    let q = abs(from_middle) - half_size + p.shape.x;
    let d = length(max(q, vec2f(0.0))) + min(max(q.x, q.y), 0.0) - p.shape.x;
    let inside = clamp(0.5 - d, 0.0, 1.0);
    // Read before any branch, as it must be.
    let texel = textureSample(picture, smooth_sampler, mix(p.uv.xy, p.uv.zw, clamp(part, vec2f(0.0), vec2f(1.0))));
    let kind = p.shape.w;
    if (kind < 0.5) {
        let c = mix(p.a, p.b, clamp(dot(part, p.more.xy), 0.0, 1.0));
        // Steps between dark colors would be seen without a little noise.
        let noise = (fract(52.9829189 * fract(dot(p.at.xy, vec2f(0.06711056, 0.00583715)))) - 0.5) / 255.0;
        var same = 0.0;
        if (any(p.a != p.b)) { same = noise; }
        let fill = vec4f((c.rgb + same) * c.a, c.a);
        if (p.shape.y <= 0.0) { return fill * inside; }
        let core = clamp(0.5 - d - p.shape.y, 0.0, 1.0);
        let ring = inside - core;
        return fill * (inside - p.line.a * ring) + vec4f(p.line.rgb * p.line.a, p.line.a) * ring;
    }
    if (kind < 1.5) {
        return texel * vec4f(p.a.rgb * p.a.a, p.a.a) * inside;
    }
    if (kind < 2.5) {
        let soft = max(p.shape.z, 0.5);
        let v = 1.0 - smoothstep(-soft, soft, d);
        return vec4f(p.a.rgb * p.a.a, p.a.a) * v;
    }
    let width = p.shape.y;
    let away = length(from_middle);
    let ring = clamp(0.5 - (abs(away - half_size.x + width * 0.5) - width * 0.5), 0.0, 1.0);
    let turn = fract(atan2(from_middle.x, -from_middle.y) / 6.2831853 + 1.0 - p.more.z);
    let edge = 1.0 / max(away * 6.2831853, 1.0);
    var seen = clamp((p.more.w - turn) / edge + 0.5, 0.0, 1.0);
    if (p.more.w >= 1.0) { seen = 1.0; }
    return vec4f(p.a.rgb * p.a.a, p.a.a) * ring * seen;
}
"#;

struct Texture {
    texture: wgpu::Texture,
    group: wgpu::BindGroup,
}

pub struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::RenderPipeline,
    screen: wgpu::Buffer,
    screen_group: wgpu::BindGroup,
    picture_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    boxes: wgpu::Buffer,
    textures: HashMap<TextureId, Texture>,
    surface: Option<(wgpu::Surface<'static>, wgpu::SurfaceConfiguration)>,
    pub background: Color,
}

fn instance() -> wgpu::Instance {
    let mut options = wgpu::InstanceDescriptor::new_without_display_handle();
    options.backends = if cfg!(windows) { wgpu::Backends::DX12 } else { wgpu::Backends::PRIMARY };
    wgpu::Instance::new(options)
}

impl Gpu {
    /// For a window of this size in pixels.
    pub fn for_window(window: impl Into<wgpu::SurfaceTarget<'static>>, width: u32, height: u32) -> Result<Self, String> {
        let instance = instance();
        let surface = instance.create_surface(window).map_err(|e| e.to_string())?;
        let adapter = adapter(&instance, Some(&surface))?;
        let mut config = surface.get_default_config(&adapter, width.max(1), height.max(1)).ok_or("the window can't be drawn")?;
        let formats = surface.get_capabilities(&adapter).formats;
        let plain = [wgpu::TextureFormat::Bgra8Unorm, wgpu::TextureFormat::Rgba8Unorm];
        config.format = plain.into_iter().find(|f| formats.contains(f)).unwrap_or(config.format);
        config.present_mode = wgpu::PresentMode::AutoVsync;
        config.desired_maximum_frame_latency = 1;
        let mut gpu = Self::new(&adapter, config.format)?;
        surface.configure(&gpu.device, &config);
        gpu.surface = Some((surface, config));
        Ok(gpu)
    }

    /// For pictures without a window.
    pub fn for_pictures() -> Result<Self, String> {
        Self::new(&adapter(&instance(), None)?, wgpu::TextureFormat::Rgba8Unorm)
    }

    fn new(adapter: &wgpu::Adapter, format: wgpu::TextureFormat) -> Result<Self, String> {
        let wanted = wgpu::DeviceDescriptor {
            label: None,
            required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
            memory_hints: wgpu::MemoryHints::MemoryUsage,
            ..Default::default()
        };
        let (device, queue) = pollster::block_on(adapter.request_device(&wanted)).map_err(|e| e.to_string())?;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: None, source: wgpu::ShaderSource::Wgsl(SHADER.into()) });
        let entry = |binding, visibility, ty| wgpu::BindGroupLayoutEntry { binding, visibility, ty, count: None };
        let screen_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[entry(0, wgpu::ShaderStages::VERTEX, wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None })],
        });
        let texture_type = wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false };
        let picture_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                entry(0, wgpu::ShaderStages::FRAGMENT, texture_type),
                entry(1, wgpu::ShaderStages::FRAGMENT, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(&screen_layout), Some(&picture_layout)], immediate_size: 0 });
        let attributes = wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32x4, 4 => Float32x4, 5 => Unorm8x4, 6 => Unorm8x4, 7 => Unorm8x4];
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: None,
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("corner"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout { array_stride: size_of::<Instance>() as u64, step_mode: wgpu::VertexStepMode::Instance, attributes: &attributes })],
            },
            primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleStrip, ..Default::default() },
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("color"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format, blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING), write_mask: wgpu::ColorWrites::ALL })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let screen = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: 16, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let screen_group = device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &screen_layout, entries: &[wgpu::BindGroupEntry { binding: 0, resource: screen.as_entire_binding() }] });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor { mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default() });
        let boxes = box_buffer(&device, 1024);
        let mut gpu = Self { device, queue, pipeline, screen, screen_group, picture_layout, sampler, boxes, textures: HashMap::new(), surface: None, background: Color::BLACK };
        gpu.create(ATLAS, ATLAS_SIZE, ATLAS_SIZE);
        Ok(gpu)
    }

    fn create(&mut self, id: TextureId, width: u32, height: u32) {
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = texture.create_view(&Default::default());
        let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.picture_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
            ],
        });
        self.textures.insert(id, Texture { texture, group });
    }

    fn write(&self, id: TextureId, x: u32, y: u32, image: &Image) {
        let Some(t) = self.textures.get(&id) else { return };
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture: &t.texture, mip_level: 0, origin: wgpu::Origin3d { x, y, z: 0 }, aspect: wgpu::TextureAspect::All },
            &image.rgba,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(image.width * 4), rows_per_image: None },
            wgpu::Extent3d { width: image.width, height: image.height, depth_or_array_layers: 1 },
        );
    }

    /// Takes over new pictures and glyphs.
    fn receive(&mut self, painter: &mut Painter) {
        let most = self.device.limits().max_texture_dimension_2d;
        for (id, image) in painter.created.drain(..) {
            if image.width > 0 && image.height > 0 && image.width <= most && image.height <= most {
                let fits = self.textures.get(&id).is_some_and(|t| (t.texture.width(), t.texture.height()) == (image.width, image.height));
                if !fits {
                    self.create(id, image.width, image.height);
                }
                self.write(id, 0, 0, &image);
            }
        }
        for (x, y, image) in painter.pieces.drain(..) {
            self.write(ATLAS, x, y, &image);
        }
        for id in painter.dropped.drain(..) {
            self.textures.remove(&id);
        }
    }

    fn draw(&mut self, painter: &mut Painter, view: &wgpu::TextureView, width: u32, height: u32) -> wgpu::CommandEncoder {
        self.receive(painter);
        self.queue.write_buffer(&self.screen, 0, bytemuck::cast_slice(&[width as f32, height as f32, 0., 0.]));
        let count: usize = painter.lists.values().map(|l| l.boxes.len()).sum();
        if self.boxes.size() < (count * size_of::<Instance>()) as u64 {
            self.boxes = box_buffer(&self.device, count.next_power_of_two());
        }
        let mut offset = 0;
        for list in painter.lists.values().filter(|l| !l.boxes.is_empty()) {
            self.queue.write_buffer(&self.boxes, offset, bytemuck::cast_slice(&list.boxes));
            offset += (list.boxes.len() * size_of::<Instance>()) as u64;
        }
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let b = self.background;
        let clear = wgpu::Color { r: f64::from(b.r) / 255., g: f64::from(b.g) / 255., b: f64::from(b.b) / 255., a: 1. };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: None,
            color_attachments: &[Some(wgpu::RenderPassColorAttachment { view, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(clear), store: wgpu::StoreOp::Store } })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.screen_group, &[]);
        pass.set_vertex_buffer(0, self.boxes.slice(..));
        let mut first = 0;
        for list in painter.lists.values() {
            for (i, (id, from)) in list.batches.iter().enumerate() {
                let to = list.batches.get(i + 1).map_or(list.boxes.len(), |b| b.1);
                if let Some(texture) = self.textures.get(id).filter(|_| to > *from) {
                    pass.set_bind_group(1, &texture.group, &[]);
                    pass.draw(0..4, (first + from) as u32..(first + to) as u32);
                }
            }
            first += list.boxes.len();
        }
        drop(pass);
        encoder
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        if let Some((surface, config)) = &mut self.surface {
            if width > 0 && height > 0 && (config.width, config.height) != (width, height) {
                (config.width, config.height) = (width, height);
                surface.configure(&self.device, config);
            }
        }
    }

    /// Shows the frame. `false` when the window could not take it now.
    pub fn show(&mut self, painter: &mut Painter, before: impl FnOnce()) -> bool {
        let Some((surface, config)) = &self.surface else { return false };
        let (width, height) = (config.width, config.height);
        let target = match surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(t) | wgpu::CurrentSurfaceTexture::Suboptimal(t) => t,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                surface.configure(&self.device, config);
                self.receive(painter);
                return false;
            }
            _ => {
                self.receive(painter);
                return false;
            }
        };
        let view = target.texture.create_view(&Default::default());
        let encoder = self.draw(painter, &view, width, height);
        self.queue.submit([encoder.finish()]);
        before();
        self.queue.present(target);
        true
    }

    /// The frame as a picture.
    pub fn picture(&mut self, painter: &mut Painter, width: u32, height: u32) -> Option<Image> {
        let size = wgpu::Extent3d { width, height, depth_or_array_layers: 1 };
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let mut encoder = self.draw(painter, &texture.create_view(&Default::default()), width, height);
        let row = (width * 4).next_multiple_of(256);
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor { label: None, size: u64::from(row * height), usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
        let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None };
        encoder.copy_texture_to_buffer(texture.as_image_copy(), wgpu::TexelCopyBufferInfo { buffer: &buffer, layout }, size);
        self.queue.submit([encoder.finish()]);
        buffer.map_async(wgpu::MapMode::Read, .., |_| ());
        self.device.poll(wgpu::PollType::wait_indefinitely()).ok()?;
        let bytes = buffer.get_mapped_range(..).ok()?;
        let rgba = bytes.chunks_exact(row as usize).flat_map(|r| r[..width as usize * 4].iter().copied()).collect();
        Some(Image { width, height, rgba })
    }
}

fn adapter(instance: &wgpu::Instance, surface: Option<&wgpu::Surface>) -> Result<wgpu::Adapter, String> {
    let ask = |force_fallback_adapter| {
        let options = wgpu::RequestAdapterOptions { power_preference: wgpu::PowerPreference::LowPower, force_fallback_adapter, compatible_surface: surface, ..Default::default() };
        pollster::block_on(instance.request_adapter(&options))
    };
    ask(false).or_else(|_| ask(true)).map_err(|e| e.to_string())
}

fn box_buffer(device: &wgpu::Device, count: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor { label: None, size: (count * size_of::<Instance>()) as u64, usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false })
}
