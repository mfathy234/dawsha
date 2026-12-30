//! The people on the graphics card: their points, already where they stand, and the triangles between them.

use iced::wgpu;

/// Numbers for one point: where it is, which way it looks and its colour.
pub const NUMBERS: usize = 9;

const POINT: [wgpu::VertexAttribute; 3] =
    wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x3];

/// How the graphics card reads one point.
pub fn layout() -> wgpu::VertexBufferLayout<'static> {
    wgpu::VertexBufferLayout {
        array_stride: (NUMBERS * 4) as u64,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &POINT,
    }
}

struct Held {
    points: wgpu::Buffer,
    order: wgpu::Buffer,
    /// How many numbers and how many corners there is room for.
    room: (usize, usize),
}

/// Everybody of one picture. Nothing is held while nobody is there.
#[derive(Default)]
pub struct Figures {
    held: Option<Held>,
    count: u32,
}

fn buffer(device: &wgpu::Device, bytes: usize, usage: wgpu::BufferUsages) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("workshop people"),
        size: bytes as u64,
        usage: usage | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

impl Figures {
    pub fn fill(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        points: &[f32],
        order: &[u32],
    ) {
        self.count = u32::try_from(order.len()).unwrap_or(0);
        if points.is_empty() || self.count == 0 {
            self.free();
            return;
        }
        let fits = |held: &Held| held.room.0 >= points.len() && held.room.1 >= order.len();
        if !self.held.as_ref().is_some_and(fits) {
            let room = (points.len() * 5 / 4, order.len() * 5 / 4);
            self.held = Some(Held {
                points: buffer(device, room.0 * 4, wgpu::BufferUsages::VERTEX),
                order: buffer(device, room.1 * 4, wgpu::BufferUsages::INDEX),
                room,
            });
        }
        if let Some(held) = &self.held {
            let numbers: Vec<u8> = points.iter().flat_map(|n| n.to_ne_bytes()).collect();
            let corners: Vec<u8> = order.iter().flat_map(|n| n.to_ne_bytes()).collect();
            queue.write_buffer(&held.points, 0, &numbers);
            queue.write_buffer(&held.order, 0, &corners);
        }
    }

    /// Gives the memory back.
    pub fn free(&mut self) {
        self.held = None;
        self.count = 0;
    }

    pub fn any(&self) -> bool {
        self.held.is_some() && self.count > 0
    }

    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        if let Some(held) = self.held.as_ref().filter(|_| self.count > 0) {
            pass.set_vertex_buffer(0, held.points.slice(..));
            pass.set_index_buffer(held.order.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..self.count, 0, 0..1);
        }
    }
}
