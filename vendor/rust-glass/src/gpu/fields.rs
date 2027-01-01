//! Cached procedural images. They enter the existing image batches *before*
//! backdrop capture, so ordinary glass sees them without another compositing layer.
use super::Timing;
use crate::paint::ProceduralImage;
use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, TryRecvError};

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const VERTEX: &str = r#"
struct Uniforms {
    canvas: vec4f,
    light: vec4f,
    shade: vec4f,
    motion: vec4f,
};
@group(0) @binding(0) var<uniform> U: Uniforms;

@vertex fn procedural_vertex(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    let v = vec2f(f32(i << 1u & 2u), f32(i & 2u));
    return vec4f(v * 2.0 - 1.0, 0.0, 1.0);
}
@fragment fn procedural_fragment(@builtin(position) position: vec4f) -> @location(0) vec4f {
    return vec4f(paint(position.xy / U.canvas.xy), 1.0);
}
"#;

type Compiled = Result<wgpu::RenderPipeline, String>;
enum Program {
    Pending(Receiver<Compiled>),
    Ready(wgpu::RenderPipeline),
    Invalid,
}

fn compile(device: &wgpu::Device, source: &'static str) -> Compiled {
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("procedural image"),
        source: wgpu::ShaderSource::Wgsl(format!("{VERTEX}\n{source}").into()),
    });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("procedural image"),
        layout: None,
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("procedural_vertex"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("procedural_fragment"),
            compilation_options: Default::default(),
            targets: &[Some(FORMAT.into())],
        }),
        multiview_mask: None,
        cache: None,
    });
    match pollster::block_on(scope.pop()) {
        Some(error) => Err(error.to_string()),
        None => Ok(pipeline),
    }
}

struct Surface {
    source: usize,
    size: [u32; 2],
    last: Option<[[f32; 4]; 4]>,
    buffer: wgpu::Buffer,
    params: wgpu::BindGroup,
    image: wgpu::BindGroup,
    view: wgpu::TextureView,
    used: u64,
}

impl Surface {
    fn new(
        device: &wgpu::Device,
        pipeline: &wgpu::RenderPipeline,
        layout: &wgpu::BindGroupLayout,
        field: &ProceduralImage,
    ) -> Self {
        let [width, height] = field.size;
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("procedural surface"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        let image = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("procedural image"),
            layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            }],
        });
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("procedural uniforms"),
            size: 64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let params = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("procedural parameters"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() }],
        });
        Self {
            source: field.source.as_ptr() as usize,
            size: field.size,
            last: None,
            buffer,
            params,
            image,
            view,
            used: 0,
        }
    }
}

#[derive(Default)]
pub(super) struct Fields {
    programs: HashMap<usize, Program>,
    textures: HashMap<u32, Surface>,
    frame: u64,
    pub waker: Option<crate::Waker>,
    pub error: Option<String>,
}

impl Fields {
    fn accept(&mut self, key: usize, result: Compiled) {
        let state = match result {
            Ok(pipeline) => Program::Ready(pipeline),
            Err(error) => {
                self.error = Some(error);
                Program::Invalid
            }
        };
        self.programs.insert(key, state);
    }

    /// Compiling a new shader on a desktop window never blocks input.
    /// Headless runs synchronously, for deterministic captures.
    pub fn prepare(
        &mut self,
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        fields: &[ProceduralImage],
    ) -> bool {
        self.frame += 1;
        let mut changed = false;
        for field in fields {
            let source = field.source;
            let key = source.as_ptr() as usize;
            match self.programs.get(&key) {
                Some(Program::Pending(rx)) => match rx.try_recv() {
                    Ok(result) => self.accept(key, result),
                    Err(TryRecvError::Empty) => continue,
                    Err(TryRecvError::Disconnected) => self.accept(key, Err("Shader worker stopped".into())),
                },
                None => {
                    if let Some(waker) = self.waker.clone() {
                        let (tx, rx) = mpsc::sync_channel(1);
                        let gpu = device.clone();
                        let worker =
                            std::thread::Builder::new().name("glass-field".into()).spawn(move || {
                                let _ = tx.send(compile(&gpu, source));
                                waker.wake();
                            });
                        if worker.is_ok() {
                            self.programs.insert(key, Program::Pending(rx));
                            continue;
                        }
                    }
                    self.accept(key, compile(device, source));
                }
                _ => {}
            }
            let Some(Program::Ready(pipe)) = self.programs.get(&key) else { continue };
            let id = field.id().0;
            if self.textures.get(&id).is_none_or(|t| t.source != key || t.size != field.size) {
                self.textures.insert(id, Surface::new(device, pipe, layout, field));
                changed = true;
            }
            self.textures.get_mut(&id).unwrap().used = self.frame;
        }
        // Keep small previews for quick category changes. Drop inactive
        // full-size textures as soon as the crossfade has finished.
        let frame = self.frame;
        self.textures.retain(|_, t| t.used == frame || (t.size[0] <= 384 && frame - t.used < 90));
        changed
    }

    pub fn encode(
        &mut self,
        queue: &wgpu::Queue,
        enc: &mut wgpu::CommandEncoder,
        fields: &[ProceduralImage],
        timing: Option<&Timing>,
    ) -> u32 {
        let mut draws = 0;
        for field in fields {
            let Some(t) = self.textures.get_mut(&field.id().0) else { continue };
            let uniforms = field.uniforms();
            if t.used != self.frame || t.last == Some(uniforms) {
                continue;
            }
            let Some(Program::Ready(pipe)) = self.programs.get(&t.source) else { continue };
            queue.write_buffer(&t.buffer, 0, bytemuck::bytes_of(&uniforms));
            let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("procedural background"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &t.view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                timestamp_writes: timing.filter(|_| draws == 0).map(|tm| wgpu::RenderPassTimestampWrites {
                    query_set: &tm.set,
                    beginning_of_pass_write_index: Some(0),
                    end_of_pass_write_index: None,
                }),
                ..Default::default()
            });
            rp.set_pipeline(pipe);
            rp.set_bind_group(0, &t.params, &[]);
            rp.draw(0..3, 0..1);
            t.last = Some(uniforms);
            draws += 1;
        }
        draws
    }

    pub fn image(&self, id: u32) -> Option<&wgpu::BindGroup> {
        self.textures.get(&id).filter(|s| s.used == self.frame).map(|s| &s.image)
    }

    pub fn allocated(&self) -> (u32, u64) {
        (
            self.textures.len() as u32,
            self.textures.values().map(|t| t.size[0] as u64 * t.size[1] as u64 * 4).sum(),
        )
    }
}
