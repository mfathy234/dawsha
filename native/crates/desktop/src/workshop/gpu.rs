//! Draws the blocks on the graphics card: into a picture of their own first, which the page then shows. While nothing
//! changed the same picture is shown again, so the rest of the window can redraw without paying for it.

use super::blocks::{Blocks, NUMBERS};
use super::gpu_figures::{self, Figures};
use iced::wgpu;
use iced::widget::shader::{Pipeline, Primitive, Viewport};
use iced::Rectangle;
use std::sync::Arc;

const COLOR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const CORNERS: wgpu::TextureFormat = wgpu::TextureFormat::R8Unorm;
const SMOOTH: u32 = 4;
const SHADE: u32 = 2048;
/// Lamps the shader has room for.
pub const LAMPS: usize = 24;
/// Numbers in the shader's `Scene`.
pub const SCENE: usize = 16 * 2 + 4 * 4 + LAMPS * 8 + ROUND;
/// Of those, the numbers at the end for the sky and the fading of far things.
pub const ROUND: usize = 7 * 4;
const CUBE: u32 = 36;
/// Frames of the window without the workshop before its pictures are given back.
const UNUSED: u32 = 3;

/// Everything one picture is made of.
#[derive(Debug, Default)]
pub struct Frame {
    /// Differs from the frame before whenever anything does.
    pub stamp: u64,
    /// The blocks that stand still, and a number that changes when they do.
    pub still: Arc<Blocks>,
    pub still_stamp: u64,
    pub moving: Blocks,
    pub clear: Blocks,
    /// The points of the people, and the order in which they make triangles. Empty in a look without people.
    pub people: Vec<f32>,
    pub people_order: Vec<u32>,
    pub scene: Vec<f32>,
    pub sky: [f32; 4],
    /// The lens in plain numbers, as [`super::camera::Sight`] has it.
    pub glass: [f32; 4],
    /// The radius of the picture's corners.
    pub round: f32,
}

/// A frame on its way to the graphics card.
#[derive(Debug, Clone)]
pub struct Picture(pub Arc<Frame>);

fn bytes(numbers: &[f32]) -> Vec<u8> {
    numbers.iter().flat_map(|n| n.to_ne_bytes()).collect()
}

struct Store {
    buffer: wgpu::Buffer,
    room: usize,
    count: u32,
}

impl Store {
    fn new(device: &wgpu::Device, blocks: usize) -> Self {
        let room = blocks.max(64);
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("workshop blocks"),
            size: (room * NUMBERS * 4) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            buffer,
            room,
            count: 0,
        }
    }

    fn fill(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, blocks: &Blocks) {
        let count = blocks.count();
        if count > self.room {
            *self = Self::new(device, count * 3 / 2);
        }
        self.count = u32::try_from(count).unwrap_or(0);
        if count > 0 {
            queue.write_buffer(&self.buffer, 0, &bytes(&blocks.0));
        }
    }

    fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        if self.count > 0 {
            pass.set_vertex_buffer(0, self.buffer.slice(..));
            pass.draw(0..CUBE, 0..self.count);
        }
    }
}

/// The pictures of one size.
struct Canvas {
    size: (u32, u32),
    smooth: wgpu::TextureView,
    depth: wgpu::TextureView,
    done: wgpu::TextureView,
    corners: wgpu::TextureView,
    corner_group: wgpu::BindGroup,
    shade: wgpu::TextureView,
    shade_group: wgpu::BindGroup,
    show_group: wgpu::BindGroup,
}

pub struct Painter {
    blocks: wgpu::RenderPipeline,
    clear: wgpu::RenderPipeline,
    shading: wgpu::RenderPipeline,
    people: wgpu::RenderPipeline,
    people_shading: wgpu::RenderPipeline,
    show: wgpu::RenderPipeline,
    corners: wgpu::RenderPipeline,
    corner_layout: wgpu::BindGroupLayout,
    shade_layout: wgpu::BindGroupLayout,
    show_layout: wgpu::BindGroupLayout,
    shade_sampler: wgpu::Sampler,
    show_sampler: wgpu::Sampler,
    scene: wgpu::Buffer,
    scene_group: wgpu::BindGroup,
    page: wgpu::Buffer,
    plain: bool,
    still: Store,
    moving: Store,
    glass: Store,
    figures: Figures,
    still_stamp: Option<u64>,
    canvas: Option<Canvas>,
    stamp: Option<u64>,
    unused: u32,
}

fn uniform(device: &wgpu::Device, numbers: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("workshop numbers"),
        size: (numbers * 4) as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn layout(device: &wgpu::Device, kinds: &[wgpu::BindingType]) -> wgpu::BindGroupLayout {
    let entries: Vec<_> = (0..)
        .zip(kinds)
        .map(|(binding, ty)| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: *ty,
            count: None,
        })
        .collect();
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("workshop"),
        entries: &entries,
    })
}

fn group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    held: Vec<wgpu::BindingResource<'_>>,
) -> wgpu::BindGroup {
    let entries: Vec<_> = (0..)
        .zip(held)
        .map(|(binding, resource)| wgpu::BindGroupEntry { binding, resource })
        .collect();
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("workshop"),
        layout,
        entries: &entries,
    })
}

const NUMBERS_KIND: wgpu::BindingType = wgpu::BindingType::Buffer {
    ty: wgpu::BufferBindingType::Uniform,
    has_dynamic_offset: false,
    min_binding_size: None,
};

const fn picture_kind(sample_type: wgpu::TextureSampleType) -> wgpu::BindingType {
    many_kind(sample_type, false)
}

const fn many_kind(sample_type: wgpu::TextureSampleType, multisampled: bool) -> wgpu::BindingType {
    wgpu::BindingType::Texture {
        sample_type,
        view_dimension: wgpu::TextureViewDimension::D2,
        multisampled,
    }
}

/// What one of the pipelines does differently.
struct Way<'a> {
    module: &'a wgpu::ShaderModule,
    vertex: &'a str,
    fragment: Option<&'a str>,
    layouts: &'a [&'a wgpu::BindGroupLayout],
    format: wgpu::TextureFormat,
    blend: Option<wgpu::BlendState>,
    blocks: bool,
    /// Whether it draws the points of people, not blocks.
    points: bool,
    writes_depth: bool,
    samples: u32,
}

fn pipeline(device: &wgpu::Device, way: &Way<'_>) -> wgpu::RenderPipeline {
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("workshop"),
        bind_group_layouts: way.layouts,
        push_constant_ranges: &[],
    });
    let block = wgpu::VertexBufferLayout {
        array_stride: (NUMBERS * 4) as u64,
        step_mode: wgpu::VertexStepMode::Instance,
        attributes: &wgpu::vertex_attr_array![
            0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32x4, 4 => Float32x4
        ],
    };
    let point = gpu_figures::layout();
    let targets = [Some(wgpu::ColorTargetState {
        format: way.format,
        blend: way.blend,
        write_mask: wgpu::ColorWrites::ALL,
    })];
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("workshop"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: way.module,
            entry_point: Some(way.vertex),
            compilation_options: Default::default(),
            buffers: if way.points {
                std::slice::from_ref(&point)
            } else if way.blocks {
                std::slice::from_ref(&block)
            } else {
                &[]
            },
        },
        primitive: wgpu::PrimitiveState {
            cull_mode: way.blocks.then_some(wgpu::Face::Back),
            ..Default::default()
        },
        depth_stencil: way.blocks.then(|| wgpu::DepthStencilState {
            format: DEPTH,
            depth_write_enabled: way.writes_depth,
            depth_compare: wgpu::CompareFunction::Less,
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: wgpu::MultisampleState {
            count: way.samples,
            ..Default::default()
        },
        fragment: way.fragment.map(|entry| wgpu::FragmentState {
            module: way.module,
            entry_point: Some(entry),
            compilation_options: Default::default(),
            targets: &targets,
        }),
        multiview: None,
        cache: None,
    })
}

fn picture(
    device: &wgpu::Device,
    (width, height): (u32, u32),
    samples: u32,
    format: wgpu::TextureFormat,
    read: bool,
) -> wgpu::TextureView {
    let mut usage = wgpu::TextureUsages::RENDER_ATTACHMENT;
    if read {
        usage |= wgpu::TextureUsages::TEXTURE_BINDING;
    }
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("workshop picture"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: samples,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    });
    texture.create_view(&Default::default())
}

impl Pipeline for Painter {
    fn new(device: &wgpu::Device, _queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let module = device.create_shader_module(wgpu::include_wgsl!("scene.wgsl"));
        let show_module = device.create_shader_module(wgpu::include_wgsl!("show.wgsl"));
        let filtered = wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering);
        let compared = wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison);
        let scene_layout = layout(device, &[NUMBERS_KIND]);
        let depth_kind = picture_kind(wgpu::TextureSampleType::Depth);
        let shade_layout = layout(device, &[depth_kind, compared]);
        let color_kind = picture_kind(wgpu::TextureSampleType::Float { filterable: true });
        let show_layout = layout(device, &[color_kind, filtered, NUMBERS_KIND, color_kind]);
        let deep_kind = many_kind(wgpu::TextureSampleType::Depth, true);
        let corner_layout = layout(device, &[deep_kind, NUMBERS_KIND]);
        let corner_module = device.create_shader_module(wgpu::include_wgsl!("corners.wgsl"));
        let blocks = Way {
            module: &module,
            vertex: "block_vertex",
            fragment: Some("block_color"),
            layouts: &[&scene_layout, &shade_layout],
            format: COLOR,
            blend: None,
            blocks: true,
            points: false,
            writes_depth: true,
            samples: SMOOTH,
        };
        let scene = uniform(device, SCENE);
        let linear = wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        };
        Self {
            clear: pipeline(
                device,
                &Way {
                    fragment: Some("clear_color"),
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    writes_depth: false,
                    ..blocks
                },
            ),
            shading: pipeline(
                device,
                &Way {
                    vertex: "shade_vertex",
                    fragment: None,
                    layouts: &[&scene_layout],
                    samples: 1,
                    ..blocks
                },
            ),
            people: pipeline(
                device,
                &Way {
                    vertex: "person_vertex",
                    fragment: Some("person_color"),
                    points: true,
                    ..blocks
                },
            ),
            people_shading: pipeline(
                device,
                &Way {
                    vertex: "person_shade_vertex",
                    fragment: None,
                    layouts: &[&scene_layout],
                    points: true,
                    samples: 1,
                    ..blocks
                },
            ),
            show: pipeline(
                device,
                &Way {
                    module: &show_module,
                    vertex: "page_vertex",
                    fragment: Some("page_color"),
                    layouts: &[&show_layout],
                    format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    blocks: false,
                    points: false,
                    writes_depth: false,
                    samples: 1,
                },
            ),
            corners: pipeline(
                device,
                &Way {
                    module: &corner_module,
                    vertex: "corner_vertex",
                    fragment: Some("corner_color"),
                    layouts: &[&corner_layout],
                    format: CORNERS,
                    blend: None,
                    blocks: false,
                    points: false,
                    writes_depth: false,
                    samples: 1,
                },
            ),
            blocks: pipeline(device, &blocks),
            scene_group: group(device, &scene_layout, vec![scene.as_entire_binding()]),
            shade_sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                compare: Some(wgpu::CompareFunction::LessEqual),
                ..linear.clone()
            }),
            show_sampler: device.create_sampler(&linear),
            page: uniform(device, 8),
            plain: !format.is_srgb(),
            still: Store::new(device, 0),
            moving: Store::new(device, 0),
            glass: Store::new(device, 0),
            figures: Figures::default(),
            scene,
            shade_layout,
            show_layout,
            corner_layout,
            still_stamp: None,
            canvas: None,
            stamp: None,
            unused: 0,
        }
    }

    /// Called after each frame of a window. The pictures take some 50 MB, so they go once the page is closed.
    fn trim(&mut self) {
        self.unused = self.unused.saturating_add(1);
        if self.unused > UNUSED {
            self.canvas = None;
            self.figures.free();
        }
    }
}

impl Painter {
    fn canvas(&self, device: &wgpu::Device, size: (u32, u32)) -> Canvas {
        use wgpu::BindingResource::{Sampler, TextureView};
        let done = picture(device, size, 1, COLOR, true);
        let shade = picture(device, (SHADE, SHADE), 1, DEPTH, true);
        let depth = picture(device, size, SMOOTH, DEPTH, true);
        let half = (size.0.div_ceil(2), size.1.div_ceil(2));
        let corners = picture(device, half, 1, CORNERS, true);
        Canvas {
            size,
            corner_group: group(
                device,
                &self.corner_layout,
                vec![TextureView(&depth), self.page.as_entire_binding()],
            ),
            smooth: picture(device, size, SMOOTH, COLOR, false),
            shade_group: group(
                device,
                &self.shade_layout,
                vec![TextureView(&shade), Sampler(&self.shade_sampler)],
            ),
            show_group: group(
                device,
                &self.show_layout,
                vec![
                    TextureView(&done),
                    Sampler(&self.show_sampler),
                    self.page.as_entire_binding(),
                    TextureView(&corners),
                ],
            ),
            depth,
            corners,
            done,
            shade,
        }
    }

    fn fill(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, frame: &Frame) {
        queue.write_buffer(&self.scene, 0, &bytes(&frame.scene));
        if self.still_stamp != Some(frame.still_stamp) {
            self.still.fill(device, queue, &frame.still);
            self.still_stamp = Some(frame.still_stamp);
        }
        self.moving.fill(device, queue, &frame.moving);
        self.glass.fill(device, queue, &frame.clear);
        self.figures
            .fill(device, queue, &frame.people, &frame.people_order);
    }

    fn paint(&self, encoder: &mut wgpu::CommandEncoder, canvas: &Canvas, sky: [f32; 4]) {
        let deep = |view| {
            Some(wgpu::RenderPassDepthStencilAttachment {
                view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            })
        };
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("workshop shade"),
                depth_stencil_attachment: deep(&canvas.shade),
                ..Default::default()
            });
            pass.set_pipeline(&self.shading);
            pass.set_bind_group(0, &self.scene_group, &[]);
            self.still.draw(&mut pass);
            self.moving.draw(&mut pass);
            if self.figures.any() {
                pass.set_pipeline(&self.people_shading);
                self.figures.draw(&mut pass);
            }
        }
        let [r, g, b, a] = sky.map(f64::from);
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("workshop"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &canvas.smooth,
                depth_slice: None,
                resolve_target: Some(&canvas.done),
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color { r, g, b, a }),
                    store: wgpu::StoreOp::Discard,
                },
            })],
            depth_stencil_attachment: deep(&canvas.depth),
            ..Default::default()
        });
        pass.set_bind_group(0, &self.scene_group, &[]);
        pass.set_bind_group(1, &canvas.shade_group, &[]);
        pass.set_pipeline(&self.blocks);
        self.still.draw(&mut pass);
        self.moving.draw(&mut pass);
        if self.figures.any() {
            pass.set_pipeline(&self.people);
            self.figures.draw(&mut pass);
        }
        pass.set_pipeline(&self.clear);
        self.glass.draw(&mut pass);
        drop(pass);
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("workshop corners"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &canvas.corners,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::WHITE),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&self.corners);
        pass.set_bind_group(0, &canvas.corner_group, &[]);
        pass.draw(0..3, 0..1);
    }
}

impl Primitive for Picture {
    type Pipeline = Painter;

    fn prepare(
        &self,
        painter: &mut Painter,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        bounds: &Rectangle,
        viewport: &Viewport,
    ) {
        painter.unused = 0;
        let frame = &self.0;
        let scale = viewport.scale_factor();
        let most = device.limits().max_texture_dimension_2d;
        let pixels = |length: f32| ((length * scale).round() as u32).clamp(1, most);
        let size = (pixels(bounds.width), pixels(bounds.height));
        let fits = painter.canvas.as_ref().is_some_and(|c| c.size == size);
        if fits && painter.stamp == Some(frame.stamp) {
            return;
        }
        let canvas = match painter.canvas.take().filter(|_| fits) {
            Some(canvas) => canvas,
            None => painter.canvas(device, size),
        };
        let plain = f32::from(u8::from(painter.plain));
        let mut page = vec![size.0 as f32, size.1 as f32, frame.round * scale, plain];
        page.extend(frame.glass);
        queue.write_buffer(&painter.page, 0, &bytes(&page));
        painter.fill(device, queue, frame);
        let mut encoder = device.create_command_encoder(&Default::default());
        painter.paint(&mut encoder, &canvas, frame.sky);
        queue.submit([encoder.finish()]);
        painter.canvas = Some(canvas);
        painter.stamp = Some(frame.stamp);
    }

    fn draw(&self, painter: &Painter, pass: &mut wgpu::RenderPass<'_>) -> bool {
        if let Some(canvas) = &painter.canvas {
            pass.set_pipeline(&painter.show);
            pass.set_bind_group(0, &canvas.show_group, &[]);
            pass.draw(0..3, 0..1);
        }
        true
    }
}
