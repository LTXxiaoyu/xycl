//! wgpu world renderer (Metal on iOS, DX12 on Windows for headless tests).
use crate::atlas::{cell_pixels, Atlas, ATLAS_SIZE, CELL, GRID};
use crate::math::{mat_mul, spinning_screen_transform, Camera};
use crate::mesh::{ChunkMesh, Vertex, MIN_Y};
use std::collections::HashMap;
use std::sync::Arc;

const SHADER: &str = r#"
struct Camera { view_proj: mat4x4<f32>, light: vec4<f32>, eye: vec4<f32>, fog: vec4<f32>, fog_color: vec4<f32> };
@group(0) @binding(0) var<uniform> camera: Camera;
@group(0) @binding(1) var atlas_tex: texture_2d<f32>;
@group(0) @binding(2) var atlas_sampler: sampler;

struct VsIn {
    @location(0) pos: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec3<f32>,
    @location(3) light: vec2<f32>,
};
struct VsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec3<f32>,
    @location(2) light: vec2<f32>,
    @location(3) world: vec3<f32>,
};
@vertex fn vs(in: VsIn) -> VsOut {
    var out: VsOut;
    out.clip = camera.view_proj * vec4<f32>(in.pos, 1.0);
    out.uv = in.uv;
    out.color = in.color;
    out.light = in.light;
    out.world = in.pos;
    return out;
}
@fragment fn fs(in: VsOut) -> @location(0) vec4<f32> {
    let c = textureSample(atlas_tex, atlas_sampler, in.uv);
    if (c.a < 0.1) { discard; }
    let sky = in.light.x * camera.light.x;
    let l = max(sky, in.light.y);
    let b = 0.06 + 0.94 * pow(l, 1.2);
    let brightness = clamp(max(b, camera.light.y) - camera.light.z, 0.0, 1.0);
    let lit = c.rgb * in.color * brightness;
    let dist = distance(in.world, camera.eye.xyz);
    let fog = clamp((dist - camera.fog.x) / max(camera.fog.y - camera.fog.x, 0.001), 0.0, 1.0);
    return vec4<f32>(mix(lit, camera.fog_color.rgb, fog * fog), c.a);
}
"#;

const OUTLINE_SHADER: &str = r#"
struct Camera { view_proj: mat4x4<f32>, light: vec4<f32> };
@group(0) @binding(0) var<uniform> camera: Camera;
struct VsIn { @location(0) pos: vec3<f32> };
struct VsOut { @builtin(position) clip: vec4<f32> };
@vertex fn vs(in: VsIn) -> VsOut {
    var out: VsOut;
    out.clip = camera.view_proj * vec4<f32>(in.pos, 1.0);
    return out;
}
@fragment fn fs() -> @location(0) vec4<f32> {
    return vec4<f32>(0.04, 0.04, 0.04, 1.0);
}
"#;

const SKY_SHADER: &str = r#"
struct Camera { view_proj: mat4x4<f32>, light: vec4<f32>, eye: vec4<f32> };
@group(0) @binding(0) var<uniform> camera: Camera;
@group(0) @binding(1) var sky_tex: texture_2d<f32>;
@group(0) @binding(2) var sky_sampler: sampler;
struct VsIn { @location(0) pos: vec3<f32>, @location(1) uv: vec2<f32> };
struct VsOut { @builtin(position) clip: vec4<f32>, @location(0) uv: vec2<f32>, @location(1) alpha: f32 };
@vertex fn vs(in: VsIn) -> VsOut {
    var out: VsOut;
    out.clip = camera.view_proj * vec4<f32>(camera.eye.xyz + in.pos, 1.0);
    out.uv = in.uv;
    let day = clamp((camera.light.x - 0.2) / 0.8, 0.0, 1.0);
    out.alpha = 0.35 + 0.65 * day;
    return out;
}
@fragment fn fs(in: VsOut) -> @location(0) vec4<f32> {
    let c = textureSample(sky_tex, sky_sampler, in.uv);
    if (c.a < 0.05) { discard; }
    return vec4<f32>(c.rgb * in.alpha, c.a);
}
"#;

const ITEM_HAND_SHADER: &str = r#"
@group(0) @binding(1) var icon_tex: texture_2d<f32>;
@group(0) @binding(2) var icon_sampler: sampler;
struct VsIn { @location(0) pos: vec3<f32>, @location(1) uv: vec2<f32> };
struct VsOut { @builtin(position) clip: vec4<f32>, @location(0) uv: vec2<f32> };
@vertex fn vs(in: VsIn) -> VsOut {
    var out: VsOut;
    out.clip = vec4<f32>(in.pos.x, in.pos.y, 0.0, 1.0);
    out.uv = in.uv;
    return out;
}
@fragment fn fs(in: VsOut) -> @location(0) vec4<f32> {
    let c = textureSample(icon_tex, icon_sampler, in.uv);
    if (c.a < 0.1) { discard; }
    return vec4<f32>(c.rgb, 1.0);
}
"#;

const WEATHER_SHADER: &str = r#"
struct Camera { view_proj: mat4x4<f32> };
@group(0) @binding(0) var<uniform> camera: Camera;
struct VsIn { @location(0) pos: vec3<f32>, @location(2) color: vec3<f32> };
struct VsOut { @builtin(position) clip: vec4<f32>, @location(0) color: vec3<f32> };
@vertex fn vs(in: VsIn) -> VsOut {
    var out: VsOut;
    out.clip = camera.view_proj * vec4<f32>(in.pos, 1.0);
    out.color = in.color;
    return out;
}
@fragment fn fs(in: VsOut) -> @location(0) vec4<f32> {
    return vec4<f32>(in.color, 0.6);
}
"#;

const ITEM_WORLD_SHADER: &str = r#"
struct Camera { view_proj: mat4x4<f32>, light: vec4<f32>, eye: vec4<f32> };
@group(0) @binding(0) var<uniform> camera: Camera;
@group(0) @binding(1) var icon_tex: texture_2d<f32>;
@group(0) @binding(2) var icon_sampler: sampler;
struct VsIn {
    @location(0) pos: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec3<f32>,
};
struct VsOut { @builtin(position) clip: vec4<f32>, @location(0) uv: vec2<f32>, @location(1) color: vec3<f32> };
@vertex fn vs(in: VsIn) -> VsOut {
    var out: VsOut;
    out.clip = camera.view_proj * vec4<f32>(in.pos, 1.0);
    out.uv = in.uv;
    out.color = in.color;
    return out;
}
@fragment fn fs(in: VsOut) -> @location(0) vec4<f32> {
    let c = textureSample(icon_tex, icon_sampler, in.uv);
    if (c.a < 0.1) { discard; }
    return vec4<f32>(c.rgb * in.color, c.a);
}
"#;

pub struct Gpu {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub adapter_info: String,
}

impl Gpu {
    pub fn new() -> Result<Self, String> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::default());
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
        }))
        .ok_or_else(|| "no adapter available".to_string())?;
        let info = adapter.get_info();
        let adapter_info = format!("{:?} {} ({:?})", info.backend, info.name, info.device_type);
        let (device, queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("xycl"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
            },
            None,
        ))
        .map_err(|e| format!("no device: {e}"))?;
        Ok(Self { device, queue, adapter_info })
    }
}

pub struct WorldRenderer {
    opaque_pipeline: wgpu::RenderPipeline,
    translucent_pipeline: wgpu::RenderPipeline,
    outline_pipeline: wgpu::RenderPipeline,
    sky_pipeline: wgpu::RenderPipeline,
    bind_group: wgpu::BindGroup,
    bind_group_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    atlas_texture: wgpu::Texture,
    entity_bind_group: Option<wgpu::BindGroup>,
    uniform_buffer: wgpu::Buffer,
    opaque: Option<(wgpu::Buffer, u32)>,
    translucent: Option<(wgpu::Buffer, u32)>,
    entities: Option<(wgpu::Buffer, u32)>,
    overlay: Option<(wgpu::Buffer, u32)>,
    outline: Option<(wgpu::Buffer, u32)>,
    sky: Option<(wgpu::Buffer, u32)>,
    sky_bind_group: Option<wgpu::BindGroup>,
    /// Per-chunk vertex buffers so incremental remeshes only upload the changed chunk.
    chunks: Vec<ChunkBuffers>,
    hand_pipeline: wgpu::RenderPipeline,
    hand_bind_group: wgpu::BindGroup,
    hand_uniform_buffer: wgpu::Buffer,
    hand: Option<(wgpu::Buffer, u32)>,
    item_pipeline: wgpu::RenderPipeline,
    item_world_pipeline: wgpu::RenderPipeline,
    icon_bind_group: Option<wgpu::BindGroup>,
    hand_item: Option<(wgpu::Buffer, u32)>,
    item_sprites: Option<(wgpu::Buffer, u32)>,
    /// Distance fog range in world blocks (start fully clear, end fully fogged).
    fog_start: f32,
    fog_end: f32,
    /// Optional fog/clear color override (underwater or lava), otherwise derived from sky light.
    fog_color_override: Option<[f32; 3]>,
    night_vision: f32,
    darkness: f32,
    screen_intensity: f32,
    screen_angle: f32,
    weather_pipeline: wgpu::RenderPipeline,
    weather: Option<(wgpu::Buffer, u32)>,
    border_pipeline: wgpu::RenderPipeline,
    border: Option<(wgpu::Buffer, u32)>,
    cloud_bind_group: Option<wgpu::BindGroup>,
    clouds: Option<(wgpu::Buffer, u32)>,
    /// Last uploaded frame index per animated atlas cell.
    anim_frame: HashMap<u16, usize>,
}

struct ChunkBuffers {
    key: (i32, i32),
    opaque: Option<(wgpu::Buffer, u32)>,
    translucent: Option<(wgpu::Buffer, u32)>,
}

fn make_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    format: wgpu::TextureFormat,
    blend: bool,
    depth_compare: wgpu::CompareFunction,
    depth_write: bool,
) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("world"),
        source: wgpu::ShaderSource::Wgsl(SHADER.into()),
    });
    let vertex_layout = wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<Vertex>() as wgpu::BufferAddress,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x2, 2 => Float32x3, 3 => Float32x2],
    };
    let targets = [Some(wgpu::ColorTargetState {
        format,
        blend: if blend { Some(wgpu::BlendState::ALPHA_BLENDING) } else { None },
        write_mask: wgpu::ColorWrites::ALL,
    })];
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(if blend { "world-translucent" } else { "world-opaque" }),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: "vs",
            compilation_options: Default::default(),
            buffers: &[vertex_layout],
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: "fs",
            compilation_options: Default::default(),
            targets: &targets,
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            strip_index_format: None,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: None,
            unclipped_depth: false,
            polygon_mode: wgpu::PolygonMode::Fill,
            conservative: false,
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: depth_write,
            depth_compare,
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
    })
}

fn make_outline_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("outline"),
        source: wgpu::ShaderSource::Wgsl(OUTLINE_SHADER.into()),
    });
    let vertex_layout = wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<Vertex>() as wgpu::BufferAddress,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &wgpu::vertex_attr_array![0 => Float32x3],
    };
    let targets = [Some(wgpu::ColorTargetState {
        format,
        blend: Some(wgpu::BlendState::ALPHA_BLENDING),
        write_mask: wgpu::ColorWrites::ALL,
    })];
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("world-outline"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: "vs",
            compilation_options: Default::default(),
            buffers: &[vertex_layout],
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: "fs",
            compilation_options: Default::default(),
            targets: &targets,
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::LineList,
            strip_index_format: None,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: None,
            unclipped_depth: false,
            polygon_mode: wgpu::PolygonMode::Fill,
            conservative: false,
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: false,
            depth_compare: wgpu::CompareFunction::LessEqual,
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
    })
}

fn make_weather_pipeline_topo(device: &wgpu::Device, layout: &wgpu::PipelineLayout, format: wgpu::TextureFormat, topology: wgpu::PrimitiveTopology, label: &str) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(label),
        source: wgpu::ShaderSource::Wgsl(WEATHER_SHADER.into()),
    });
    let vertex_layout = wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<Vertex>() as wgpu::BufferAddress,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &[
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 0, shader_location: 0 },
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 20, shader_location: 2 },
        ],
    };
    let targets = [Some(wgpu::ColorTargetState { format, blend: Some(wgpu::BlendState::ALPHA_BLENDING), write_mask: wgpu::ColorWrites::ALL })];
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(layout),
        vertex: wgpu::VertexState { module: &shader, entry_point: "vs", compilation_options: Default::default(), buffers: &[vertex_layout] },
        fragment: Some(wgpu::FragmentState { module: &shader, entry_point: "fs", compilation_options: Default::default(), targets: &targets }),
        primitive: wgpu::PrimitiveState { topology, strip_index_format: None, front_face: wgpu::FrontFace::Ccw, cull_mode: None, unclipped_depth: false, polygon_mode: wgpu::PolygonMode::Fill, conservative: false },
        depth_stencil: Some(wgpu::DepthStencilState { format: wgpu::TextureFormat::Depth32Float, depth_write_enabled: false, depth_compare: wgpu::CompareFunction::Less, stencil: wgpu::StencilState::default(), bias: wgpu::DepthBiasState::default() }),
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
    })
}
fn make_weather_pipeline(device: &wgpu::Device, layout: &wgpu::PipelineLayout, format: wgpu::TextureFormat) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("weather"),
        source: wgpu::ShaderSource::Wgsl(WEATHER_SHADER.into()),
    });
    let vertex_layout = wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<Vertex>() as wgpu::BufferAddress,
        step_mode: wgpu::VertexStepMode::Vertex,
        // Explicit offsets: the weather shader skips location 1 (uv), so location 2 must sit
        // at byte 20 (pos 12 + uv 8), not directly after pos as vertex_attr_array! would.
        attributes: &[
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 0, shader_location: 0 },
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 20, shader_location: 2 },
        ],
    };
    let targets = [Some(wgpu::ColorTargetState {
        format,
        blend: Some(wgpu::BlendState::ALPHA_BLENDING),
        write_mask: wgpu::ColorWrites::ALL,
    })];
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("world-weather"),
        layout: Some(layout),
        vertex: wgpu::VertexState { module: &shader, entry_point: "vs", compilation_options: Default::default(), buffers: &[vertex_layout] },
        fragment: Some(wgpu::FragmentState { module: &shader, entry_point: "fs", compilation_options: Default::default(), targets: &targets }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::LineList,
            strip_index_format: None,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: None,
            unclipped_depth: false,
            polygon_mode: wgpu::PolygonMode::Fill,
            conservative: false,
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: false,
            depth_compare: wgpu::CompareFunction::Less,
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
    })
}

fn make_item_pipeline(device: &wgpu::Device, layout: &wgpu::PipelineLayout, format: wgpu::TextureFormat) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("hand-item"),
        source: wgpu::ShaderSource::Wgsl(ITEM_HAND_SHADER.into()),
    });
    let vertex_layout = wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<Vertex>() as wgpu::BufferAddress,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x2],
    };
    let targets = [Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL })];
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("hand-item"),
        layout: Some(layout),
        vertex: wgpu::VertexState { module: &shader, entry_point: "vs", compilation_options: Default::default(), buffers: &[vertex_layout] },
        fragment: Some(wgpu::FragmentState { module: &shader, entry_point: "fs", compilation_options: Default::default(), targets: &targets }),
        primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleList, strip_index_format: None, front_face: wgpu::FrontFace::Ccw, cull_mode: None, unclipped_depth: false, polygon_mode: wgpu::PolygonMode::Fill, conservative: false },
        depth_stencil: Some(wgpu::DepthStencilState { format: wgpu::TextureFormat::Depth32Float, depth_write_enabled: false, depth_compare: wgpu::CompareFunction::Always, stencil: wgpu::StencilState::default(), bias: wgpu::DepthBiasState::default() }),
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
    })
}

fn make_item_world_pipeline(device: &wgpu::Device, layout: &wgpu::PipelineLayout, format: wgpu::TextureFormat) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("item-world"),
        source: wgpu::ShaderSource::Wgsl(ITEM_WORLD_SHADER.into()),
    });
    let vertex_layout = wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<Vertex>() as wgpu::BufferAddress,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x2, 2 => Float32x3],
    };
    let targets = [Some(wgpu::ColorTargetState { format, blend: Some(wgpu::BlendState::ALPHA_BLENDING), write_mask: wgpu::ColorWrites::ALL })];
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("item-world"),
        layout: Some(layout),
        vertex: wgpu::VertexState { module: &shader, entry_point: "vs", compilation_options: Default::default(), buffers: &[vertex_layout] },
        fragment: Some(wgpu::FragmentState { module: &shader, entry_point: "fs", compilation_options: Default::default(), targets: &targets }),
        primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleList, strip_index_format: None, front_face: wgpu::FrontFace::Ccw, cull_mode: None, unclipped_depth: false, polygon_mode: wgpu::PolygonMode::Fill, conservative: false },
        depth_stencil: Some(wgpu::DepthStencilState { format: wgpu::TextureFormat::Depth32Float, depth_write_enabled: false, depth_compare: wgpu::CompareFunction::LessEqual, stencil: wgpu::StencilState::default(), bias: wgpu::DepthBiasState::default() }),
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
    })
}
fn make_sky_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("sky"),
        source: wgpu::ShaderSource::Wgsl(SKY_SHADER.into()),
    });
    let vertex_layout = wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<Vertex>() as wgpu::BufferAddress,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x2],
    };
    let targets = [Some(wgpu::ColorTargetState {
        format,
        blend: Some(wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
        }),
        write_mask: wgpu::ColorWrites::ALL,
    })];
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("sky"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: "vs",
            compilation_options: Default::default(),
            buffers: &[vertex_layout],
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: "fs",
            compilation_options: Default::default(),
            targets: &targets,
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            strip_index_format: None,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: None,
            unclipped_depth: false,
            polygon_mode: wgpu::PolygonMode::Fill,
            conservative: false,
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: false,
            depth_compare: wgpu::CompareFunction::Less,
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
    })
}

impl WorldRenderer {
    pub fn new(gpu: &Gpu, atlas: &Atlas, format: wgpu::TextureFormat) -> Self {
        let device = &gpu.device;
        let queue = &gpu.queue;
        let atlas_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("atlas"),
            size: wgpu::Extent3d { width: ATLAS_SIZE, height: ATLAS_SIZE, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            wgpu::ImageCopyTexture {
                texture: &atlas_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &atlas.pixels,
            wgpu::ImageDataLayout {
                offset: 0,
                bytes_per_row: Some(ATLAS_SIZE * 4),
                rows_per_image: Some(ATLAS_SIZE),
            },
            wgpu::Extent3d { width: ATLAS_SIZE, height: ATLAS_SIZE, depth_or_array_layers: 1 },
        );
        let atlas_view = atlas_texture.create_view(&wgpu::TextureViewDescriptor::default());
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("atlas"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });
        let uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("camera"),
            size: 128,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("world"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("world"),
            layout: &bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: uniform_buffer.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&atlas_view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&sampler) },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("world"),
            bind_group_layouts: &[&bind_group_layout],
            push_constant_ranges: &[],
        });
        let opaque_pipeline = make_pipeline(device, &pipeline_layout, format, false, wgpu::CompareFunction::Less, true);
        let translucent_pipeline = make_pipeline(device, &pipeline_layout, format, true, wgpu::CompareFunction::Less, false);
        let hand_pipeline = make_pipeline(device, &pipeline_layout, format, false, wgpu::CompareFunction::Always, false);
        let outline_pipeline = make_outline_pipeline(device, &pipeline_layout, format);
        let weather_pipeline = make_weather_pipeline(device, &pipeline_layout, format);
        let border_pipeline = make_weather_pipeline_topo(device, &pipeline_layout, format, wgpu::PrimitiveTopology::TriangleList, "world-border");
        let sky_pipeline = make_sky_pipeline(device, &pipeline_layout, format);
        let item_pipeline = make_item_pipeline(device, &pipeline_layout, format);
        let item_world_pipeline = make_item_world_pipeline(device, &pipeline_layout, format);
        let hand_uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("hand-camera"),
            size: 128,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let hand_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("hand"),
            layout: &bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: hand_uniform_buffer.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&atlas_view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&sampler) },
            ],
        });
        Self {
            opaque_pipeline,
            translucent_pipeline,
            outline_pipeline,
            sky_pipeline,
            bind_group,
            bind_group_layout,
            sampler,
            atlas_texture,
            entity_bind_group: None,
            uniform_buffer,
            opaque: None,
            entities: None,
            translucent: None,
            overlay: None,
            outline: None,
            sky: None,
            sky_bind_group: None,
            chunks: Vec::new(),
            hand_pipeline,
            hand_bind_group,
            hand_uniform_buffer,
            hand: None,
            item_pipeline,
            item_world_pipeline,
            icon_bind_group: None,
            hand_item: None,
            item_sprites: None,
            fog_start: 100.0,
            fog_end: 180.0,
            fog_color_override: None,
            night_vision: 0.0,
            darkness: 0.0,
            screen_intensity: 0.0,
            screen_angle: 0.0,
            weather_pipeline,
            weather: None,
            border_pipeline,
            border: None,
            cloud_bind_group: None,
            clouds: None,
            anim_frame: HashMap::new(),
        }
    }

    fn upload(device: &wgpu::Device, queue: &wgpu::Queue, data: &[Vertex], label: &str) -> Option<(wgpu::Buffer, u32)> {
        if data.is_empty() {
            return None;
        }
        let bytes = bytemuck::cast_slice(data);
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: bytes.len() as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&buffer, 0, bytes);
        Some((buffer, data.len() as u32))
    }

    /// Upload per-frame vertex data, reusing the previous buffer when it is large enough
    /// (avoids creating a fresh GPU buffer every frame for entities/particles).
    fn upload_dynamic(device: &wgpu::Device, queue: &wgpu::Queue, slot: &mut Option<(wgpu::Buffer, u32)>, data: &[Vertex], label: &str) {
        if data.is_empty() {
            *slot = None;
            return;
        }
        let need = (data.len() * std::mem::size_of::<Vertex>()) as u64;
        if slot.as_ref().map_or(true, |(buf, _)| buf.size() < need) {
            let cap = need.next_power_of_two().max(4096);
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: cap,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            *slot = Some((buffer, 0));
        }
        if let Some((buffer, count)) = slot.as_mut() {
            queue.write_buffer(buffer, 0, bytemuck::cast_slice(data));
            *count = data.len() as u32;
        }
    }

    /// Replace the dynamic (per-frame) entity vertex list drawn with the opaque pipeline.
    pub fn upload_entities(&mut self, gpu: &Gpu, vertices: &[Vertex]) {
        Self::upload_dynamic(&gpu.device, &gpu.queue, &mut self.entities, vertices, "entities");
    }



    /// Load the tiled cloud texture (environment/clouds.png). Grayscale masks are converted to white with alpha.
    pub fn set_clouds_from_png(&mut self, gpu: &Gpu, png_bytes: &[u8]) -> bool {
        let Some((w, h, mut rgba)) = crate::atlas::decode_png(png_bytes) else { return false; };
        let opaque = rgba.chunks_exact(4).all(|p| p[3] == 255);
        if opaque {
            for p in rgba.chunks_exact_mut(4) {
                let lum = ((p[0] as u16 + p[1] as u16 + p[2] as u16) / 3) as u8;
                p[0] = 255; p[1] = 255; p[2] = 255; p[3] = lum;
            }
        }
        let device = &gpu.device;
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("clouds"),
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        gpu.queue.write_texture(
            wgpu::ImageCopyTexture { texture: &texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            &rgba,
            wgpu::ImageDataLayout { offset: 0, bytes_per_row: Some(w * 4), rows_per_image: Some(h) },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let cloud_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("clouds"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        self.cloud_bind_group = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("clouds"),
            layout: &self.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: self.uniform_buffer.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&cloud_sampler) },
            ],
        }));
        true
    }

    /// Upload the tiled cloud layer vertices (drawn with alpha blending into the world pass).
    pub fn upload_clouds(&mut self, gpu: &Gpu, vertices: &[Vertex]) {
        Self::upload_dynamic(&gpu.device, &gpu.queue, &mut self.clouds, vertices, "clouds");
    }

    /// Upload the 64x64-cell entity skin atlas; entity vertices then sample this texture.
    /// Replace the block texture atlas pixels (e.g. after applying a server resource pack).
    /// UV cell assignment is unchanged, so existing meshes stay valid.
    pub fn update_atlas(&mut self, gpu: &Gpu, atlas: &Atlas) {
        gpu.queue.write_texture(
            wgpu::ImageCopyTexture {
                texture: &self.atlas_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &atlas.pixels,
            wgpu::ImageDataLayout {
                offset: 0,
                bytes_per_row: Some(ATLAS_SIZE * 4),
                rows_per_image: Some(ATLAS_SIZE),
            },
            wgpu::Extent3d { width: ATLAS_SIZE, height: ATLAS_SIZE, depth_or_array_layers: 1 },
        );
        self.anim_frame.clear();
    }

    /// Advance `.png.mcmeta` animated textures (water, lava, fire, portal, ...) to `tick`.
    /// Only cells whose frame changed are re-uploaded; call once per frame or every 50 ms.
    pub fn update_animated_atlas(&mut self, gpu: &Gpu, atlas: &Atlas, tick: u32) {
        for anim in &atlas.animations {
            if anim.frames.is_empty() {
                continue;
            }
            let idx = anim.frame_at(tick).min(anim.frames.len() - 1);
            if self.anim_frame.get(&anim.cell) == Some(&idx) {
                continue;
            }
            let pixels = cell_pixels(&anim.frames[idx]);
            let col = anim.cell as u32 % GRID;
            let row = anim.cell as u32 / GRID;
            gpu.queue.write_texture(
                wgpu::ImageCopyTexture {
                    texture: &self.atlas_texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d { x: col * CELL, y: row * CELL, z: 0 },
                    aspect: wgpu::TextureAspect::All,
                },
                &pixels,
                wgpu::ImageDataLayout {
                    offset: 0,
                    bytes_per_row: Some(CELL * 4),
                    rows_per_image: Some(CELL),
                },
                wgpu::Extent3d { width: CELL, height: CELL, depth_or_array_layers: 1 },
            );
            self.anim_frame.insert(anim.cell, idx);
        }
    }

    pub fn set_entity_atlas(&mut self, gpu: &Gpu, atlas: &crate::entity::EntityAtlas) {
        let device = &gpu.device;
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("entity-atlas"),
            size: wgpu::Extent3d { width: atlas.width, height: atlas.height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        gpu.queue.write_texture(
            wgpu::ImageCopyTexture {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &atlas.pixels,
            wgpu::ImageDataLayout {
                offset: 0,
                bytes_per_row: Some(atlas.width * 4),
                rows_per_image: Some(atlas.height),
            },
            wgpu::Extent3d { width: atlas.width, height: atlas.height, depth_or_array_layers: 1 },
        );
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("entity-atlas"),
            layout: &self.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: self.uniform_buffer.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.sampler) },
            ],
        });
        self.entity_bind_group = Some(bind_group);
    }

    pub fn upload_mesh(&mut self, gpu: &Gpu, opaque: &[Vertex], translucent: &[Vertex]) {
        self.opaque = Self::upload(&gpu.device, &gpu.queue, opaque, "opaque");
        self.translucent = Self::upload(&gpu.device, &gpu.queue, translucent, "translucent");
    }

    /// Upload (or replace) the GPU buffers of one chunk. Empty chunks remove their buffers.
    pub fn upload_chunk(&mut self, gpu: &Gpu, key: (i32, i32), mesh: &ChunkMesh) {
        let opaque = Self::upload(&gpu.device, &gpu.queue, &mesh.opaque, "chunk-opaque");
        let translucent = Self::upload(&gpu.device, &gpu.queue, &mesh.translucent, "chunk-translucent");
        self.remove_chunk(key);
        if opaque.is_some() || translucent.is_some() {
            self.chunks.push(ChunkBuffers { key, opaque, translucent });
        }
    }

    /// Drop the GPU buffers of a chunk that left the world.
    pub fn remove_chunk(&mut self, key: (i32, i32)) {
        self.chunks.retain(|c| c.key != key);
    }

    pub fn clear_chunks(&mut self) {
        self.chunks.clear();
    }

    pub fn chunk_count(&self) -> usize {
        self.chunks.len()
    }

    /// Replace the overlay vertex list (block crack animations) drawn last with alpha blending.
    pub fn upload_overlay(&mut self, gpu: &Gpu, vertices: &[Vertex]) {
        Self::upload_dynamic(&gpu.device, &gpu.queue, &mut self.overlay, vertices, "overlay");
    }

    /// Replace the block-selection wireframe (12 lines, drawn after everything else).
    pub fn upload_outline(&mut self, gpu: &Gpu, vertices: &[Vertex]) {
        self.outline = Self::upload(&gpu.device, &gpu.queue, vertices, "outline");
    }

    /// Build the sun/moon sky texture (64x64 cells: sun left, full moon right) from the client jar.
    pub fn set_sky(&mut self, gpu: &Gpu, assets: &crate::assets::Assets) {
        let sun = assets
            .read("assets/minecraft/textures/environment/celestial/sun.png")
            .and_then(|b| crate::atlas::decode_png(&b))
            .map(|(w, h, px)| (w, h, px));
        let moon = assets
            .read("assets/minecraft/textures/environment/celestial/moon/full_moon.png")
            .and_then(|b| crate::atlas::decode_png(&b));
        let mut pixels = vec![0u8; 128 * 64 * 4];
        if let Some((w, h, px)) = &sun {
            for y in 0..64 {
                for x in 0..64 {
                    let sx = x * *w / 64;
                    let sy = y * *h / 64;
                    let s = ((sy * *w + sx) * 4) as usize;
                    let d = ((y * 128 + x) * 4) as usize;
                    pixels[d..d + 4].copy_from_slice(&px[s..s + 4]);
                }
            }
        }
        if let Some((w, h, px)) = &moon {
            for y in 0..64 {
                for x in 0..64 {
                    let sx = x * *w / 64;
                    let sy = y * *h / 64;
                    let s = ((sy * *w + sx) * 4) as usize;
                    let d = ((y * 128 + 64 + x) * 4) as usize;
                    pixels[d..d + 4].copy_from_slice(&px[s..s + 4]);
                }
            }
        }
        let device = &gpu.device;
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("sky"),
            size: wgpu::Extent3d { width: 128, height: 64, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        gpu.queue.write_texture(
            wgpu::ImageCopyTexture {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &pixels,
            wgpu::ImageDataLayout { offset: 0, bytes_per_row: Some(128 * 4), rows_per_image: Some(64) },
            wgpu::Extent3d { width: 128, height: 64, depth_or_array_layers: 1 },
        );
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("sky"),
            layout: &self.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: self.uniform_buffer.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.sampler) },
            ],
        });
        self.sky_bind_group = Some(bind_group);
    }

    /// Replace the celestial (sun/moon) quad list; positions are relative to the camera eye.
    pub fn upload_sky(&mut self, gpu: &Gpu, vertices: &[Vertex]) {
        self.sky = Self::upload(&gpu.device, &gpu.queue, vertices, "sky");
    }

    /// Replace the first-person held block mesh (view-space vertices, drawn with depth always).
    pub fn upload_hand(&mut self, gpu: &Gpu, vertices: &[Vertex]) {
        self.hand = Self::upload(&gpu.device, &gpu.queue, vertices, "hand");
    }

    /// Upload the item icon atlas and bind it for first-person held item sprites.
    pub fn set_icon_atlas(&mut self, gpu: &Gpu, icons: &crate::icons::IconAtlas) {
        if icons.pixels.len() < (icons.width * icons.height * 4) as usize { return; }
        let device = &gpu.device;
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("icon-atlas"),
            size: wgpu::Extent3d { width: icons.width, height: icons.height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        gpu.queue.write_texture(
            wgpu::ImageCopyTexture { texture: &texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            &icons.pixels,
            wgpu::ImageDataLayout { offset: 0, bytes_per_row: Some(icons.width * 4), rows_per_image: Some(icons.height) },
            wgpu::Extent3d { width: icons.width, height: icons.height, depth_or_array_layers: 1 },
        );
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        self.icon_bind_group = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("icon-atlas"),
            layout: &self.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: self.uniform_buffer.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.sampler) },
            ],
        }));
    }

    /// Replace the first-person held item sprite (NDC quad).
    pub fn upload_hand_item(&mut self, gpu: &Gpu, vertices: &[Vertex]) {
        self.hand_item = Self::upload(&gpu.device, &gpu.queue, vertices, "hand-item");
    }

    /// Replace world-space billboard sprites for dropped item entities (icon atlas).
    pub fn upload_item_sprites(&mut self, gpu: &Gpu, vertices: &[Vertex]) {
        Self::upload_dynamic(&gpu.device, &gpu.queue, &mut self.item_sprites, vertices, "item-sprites");
    }

    /// Upload rain/snow streak lines (world-space line segments drawn with alpha blending).
    pub fn upload_weather(&mut self, gpu: &Gpu, vertices: &[Vertex]) {
        Self::upload_dynamic(&gpu.device, &gpu.queue, &mut self.weather, vertices, "weather");
    }
    /// Upload world-border wall triangles (drawn with the weather shader, triangle list).
    pub fn upload_border(&mut self, gpu: &Gpu, vertices: &[Vertex]) {
        Self::upload_dynamic(&gpu.device, &gpu.queue, &mut self.border, vertices, "border");
    }

    /// Set the world fog range in blocks (vanilla fades the far plane into the sky color).
    pub fn set_fog(&mut self, start: f32, end: f32) {
        self.fog_start = start;
        self.fog_end = end;
    }

    /// Override the fog/background color (e.g. blue underwater, orange in lava).
    pub fn set_fog_color_override(&mut self, color: Option<[f32; 3]>) {
        self.fog_color_override = color;
    }

    pub fn set_lightmap_effects(&mut self, night_vision: f32, darkness: f32) {
        self.night_vision = night_vision.clamp(0.0, 1.0);
        self.darkness = darkness.clamp(0.0, 1.0);
    }

    pub fn set_spinning_effect(&mut self, intensity: f32, angle_deg: f32) {
        self.screen_intensity = intensity.clamp(0.0, 1.0);
        self.screen_angle = angle_deg;
    }

    pub fn render(
        &self,
        gpu: &Gpu,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        depth: &wgpu::TextureView,
        camera: &Camera,
        sky_darken: f32,
    ) {
        let mut vp = camera.view_proj();
        if self.screen_intensity > 0.0 {
            let transform = spinning_screen_transform(self.screen_intensity, self.screen_angle);
            vp = mat_mul(&vp, &transform);
        }
        let mut uniform = [0.0f32; 32];
        uniform[..16].copy_from_slice(&vp);
        uniform[16] = sky_darken.clamp(0.0, 1.0);
        uniform[17] = self.night_vision;
        uniform[18] = self.darkness;
        uniform[20] = camera.eye[0];
        uniform[21] = camera.eye[1];
        uniform[22] = camera.eye[2];
        uniform[24] = self.fog_start.max(0.0);
        uniform[25] = self.fog_end.max(self.fog_start + 1.0);
        let fog_rgb = self.fog_color_override.unwrap_or_else(|| sky_color_for_darken(sky_darken));
        uniform[28] = fog_rgb[0];
        uniform[29] = fog_rgb[1];
        uniform[30] = fog_rgb[2];
        gpu.queue.write_buffer(&self.uniform_buffer, 0, bytemuck::cast_slice(&uniform));
        let clear = wgpu::Color { r: fog_rgb[0] as f64, g: fog_rgb[1] as f64, b: fog_rgb[2] as f64, a: 1.0 };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("world"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(clear),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: depth,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        pass.set_bind_group(0, &self.bind_group, &[]);
        if let (Some((buf, count)), Some(bg)) = (&self.sky, &self.sky_bind_group) {
            pass.set_pipeline(&self.sky_pipeline);
            pass.set_bind_group(0, bg, &[]);
            pass.set_vertex_buffer(0, buf.slice(..));
            pass.draw(0..*count, 0..1);
            pass.set_bind_group(0, &self.bind_group, &[]);
        }
        if let Some((buf, count)) = &self.opaque {
            pass.set_pipeline(&self.opaque_pipeline);
            pass.set_vertex_buffer(0, buf.slice(..));
            pass.draw(0..*count, 0..1);
        }
        let frustum = crate::math::frustum_planes(&vp);
        let chunk_visible = |key: (i32, i32)| -> bool {
            let x0 = key.0 as f32 * 16.0;
            let z0 = key.1 as f32 * 16.0;
            crate::math::aabb_in_frustum(&frustum, [x0, MIN_Y as f32, z0], [x0 + 16.0, 320.0, z0 + 16.0])
        };
        if !self.chunks.is_empty() {
            pass.set_pipeline(&self.opaque_pipeline);
            for c in &self.chunks {
                if !chunk_visible(c.key) { continue; }
                if let Some((buf, count)) = &c.opaque {
                    pass.set_vertex_buffer(0, buf.slice(..));
                    pass.draw(0..*count, 0..1);
                }
            }
        }
        if let Some((buf, count)) = &self.entities {
            pass.set_pipeline(&self.opaque_pipeline);
            if let Some(bg) = &self.entity_bind_group {
                pass.set_bind_group(0, bg, &[]);
            }
            pass.set_vertex_buffer(0, buf.slice(..));
            pass.draw(0..*count, 0..1);
            if self.entity_bind_group.is_some() {
                pass.set_bind_group(0, &self.bind_group, &[]);
            }
        }
        if let (Some((buf, count)), Some(bg)) = (&self.item_sprites, &self.icon_bind_group) {
            pass.set_pipeline(&self.item_world_pipeline);
            pass.set_bind_group(0, bg, &[]);
            pass.set_vertex_buffer(0, buf.slice(..));
            pass.draw(0..*count, 0..1);
            pass.set_bind_group(0, &self.bind_group, &[]);
        }
        if let Some((buf, count)) = &self.translucent {
            pass.set_pipeline(&self.translucent_pipeline);
            pass.set_vertex_buffer(0, buf.slice(..));
            pass.draw(0..*count, 0..1);
        }
        if !self.chunks.is_empty() {
            pass.set_pipeline(&self.translucent_pipeline);
            for c in &self.chunks {
                if !chunk_visible(c.key) { continue; }
                if let Some((buf, count)) = &c.translucent {
                    pass.set_vertex_buffer(0, buf.slice(..));
                    pass.draw(0..*count, 0..1);
                }
            }
        }
        if let (Some((buf, count)), Some(bg)) = (&self.clouds, &self.cloud_bind_group) {
            pass.set_pipeline(&self.translucent_pipeline);
            pass.set_bind_group(0, bg, &[]);
            pass.set_vertex_buffer(0, buf.slice(..));
            pass.draw(0..*count, 0..1);
            pass.set_bind_group(0, &self.bind_group, &[]);
        }
        if let Some((buf, count)) = &self.overlay {
            pass.set_pipeline(&self.translucent_pipeline);
            pass.set_vertex_buffer(0, buf.slice(..));
            pass.draw(0..*count, 0..1);
        }
        if let Some((buf, count)) = &self.weather {
            pass.set_pipeline(&self.weather_pipeline);
            pass.set_bind_group(0, &self.bind_group, &[]);
            pass.set_vertex_buffer(0, buf.slice(..));
            pass.draw(0..*count, 0..1);
        }
        if let Some((buf, count)) = &self.border {
            pass.set_pipeline(&self.border_pipeline);
            pass.set_bind_group(0, &self.bind_group, &[]);
            pass.set_vertex_buffer(0, buf.slice(..));
            pass.draw(0..*count, 0..1);
        }
        if let Some((buf, count)) = &self.outline {
            pass.set_pipeline(&self.outline_pipeline);
            pass.set_vertex_buffer(0, buf.slice(..));
            pass.draw(0..*count, 0..1);
        }
        if let Some((buf, count)) = &self.hand {
            let proj = crate::math::perspective_rh(70f32.to_radians(), camera.aspect.max(0.01), 0.05, 10.0);
            let mut hu = [0.0f32; 32];
            hu[..16].copy_from_slice(&proj);
            hu[16] = 1.0;
            hu[24] = 1000.0;
            hu[25] = 1001.0;
            gpu.queue.write_buffer(&self.hand_uniform_buffer, 0, bytemuck::cast_slice(&hu));
            pass.set_pipeline(&self.hand_pipeline);
            pass.set_bind_group(0, &self.hand_bind_group, &[]);
            pass.set_vertex_buffer(0, buf.slice(..));
            pass.draw(0..*count, 0..1);
        }
        if let (Some((buf, count)), Some(bg)) = (&self.hand_item, &self.icon_bind_group) {
            pass.set_pipeline(&self.item_pipeline);
            pass.set_bind_group(0, bg, &[]);
            pass.set_vertex_buffer(0, buf.slice(..));
            pass.draw(0..*count, 0..1);
        }
    }
}

fn align256(v: u32) -> u32 {
    (v + 255) & !255
}

/// Render one frame offscreen and save it as an RGBA PNG.
pub fn render_offscreen_png(
    gpu: &Gpu,
    renderer: &WorldRenderer,
    camera: &Camera,
    sky_darken: f32,
    width: u32,
    height: u32,
    path: &str,
) -> Result<(), String> {
    let device = &gpu.device;
    let queue = &gpu.queue;
    let color = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("offscreen-color"),
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = color.create_view(&wgpu::TextureViewDescriptor::default());
    let depth = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("offscreen-depth"),
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Depth32Float,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let depth_view = depth.create_view(&wgpu::TextureViewDescriptor::default());
    let row = align256(width * 4);
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("readback"),
        size: (row * height) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("frame") });
    renderer.render(gpu, &mut encoder, &view, &depth_view, camera, sky_darken);
    encoder.copy_texture_to_buffer(
        wgpu::ImageCopyTexture {
            texture: &color,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::ImageCopyBuffer {
            buffer: &readback,
            layout: wgpu::ImageDataLayout {
                offset: 0,
                bytes_per_row: Some(row),
                rows_per_image: Some(height),
            },
        },
        wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
    );
    queue.submit(Some(encoder.finish()));
    let slice = readback.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |r| {
        let _ = tx.send(r);
    });
    device.poll(wgpu::Maintain::Wait);
    rx.recv().map_err(|e| format!("map channel: {e}"))?.map_err(|e| format!("map failed: {e}"))?;
    let data = slice.get_mapped_range();
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        let start = (y * row) as usize;
        rgba.extend_from_slice(&data[start..start + (width * 4) as usize]);
    }
    drop(data);
    readback.unmap();
    let file = std::fs::File::create(path).map_err(|e| format!("create {path}: {e}"))?;
    let w = std::io::BufWriter::new(file);
    let mut enc = png::Encoder::new(w, width, height);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().map_err(|e| format!("png header: {e}"))?;
    writer.write_image_data(&rgba).map_err(|e| format!("png data: {e}"))?;
    Ok(())
}

pub type SharedGpu = Arc<Gpu>;

#[cfg(test)]
mod tests {
    use super::{darkness_lightmap_scale, night_vision_scale, sky_color_for_darken, sky_darken_for_time};
    #[test]
    fn daylight_curve_follows_day_time() {
        assert!((sky_darken_for_time(6000) - 1.0).abs() < 1e-4);
        assert!((sky_darken_for_time(18000) - 0.2).abs() < 1e-4);
        assert!((sky_darken_for_time(0) - 0.6).abs() < 1e-4);
        assert!((sky_darken_for_time(12000) - 0.6).abs() < 1e-4);
        assert!((sky_darken_for_time(30000) - 1.0).abs() < 1e-4);
    }
    #[test]
    fn fog_color_fades_between_night_and_day() {
        let night = sky_color_for_darken(0.2);
        let day = sky_color_for_darken(1.0);
        assert!((night[0] - 0.02).abs() < 1e-4 && (night[2] - 0.08).abs() < 1e-4);
        assert!((day[0] - 0.55).abs() < 1e-4 && (day[2] - 0.95).abs() < 1e-4);
    }
    #[test]
    fn night_vision_fades_in_last_ten_seconds() {
        assert!((night_vision_scale(201) - 1.0).abs() < 1e-4);
        assert!((night_vision_scale(-1) - 1.0).abs() < 1e-4);
        assert!((night_vision_scale(200) - 0.7).abs() < 1e-4);
        let expected = 0.7 + 0.3 * (126.0f32 * std::f32::consts::PI * 0.2).sin();
        assert!((night_vision_scale(126) - expected).abs() < 1e-4);
    }
    #[test]
    fn darkness_pulses_and_scales_with_blend() {
        assert!((darkness_lightmap_scale(1.0, 0.0) - 0.45).abs() < 1e-4);
        assert!(darkness_lightmap_scale(1.0, 20.0) < 1e-4);
        assert!(darkness_lightmap_scale(1.0, 40.0) < 1e-4);
        assert!((darkness_lightmap_scale(1.0, 80.0) - 0.45).abs() < 1e-4);
        assert!((darkness_lightmap_scale(0.5, 0.0) - 0.225).abs() < 1e-4);
        assert!(darkness_lightmap_scale(1.0, -80.0) > 0.0);
    }
}

/// Daylight factor (0.2 = midnight, 1.0 = noon) for a Minecraft day time in ticks.
pub fn sky_darken_for_time(day_time: i64) -> f32 {
    let ticks = day_time.rem_euclid(24000) as f32;
    let phase = ticks / 24000.0 * std::f32::consts::TAU;
    let day = (0.5 + 0.5 * phase.sin()).clamp(0.0, 1.0);
    0.2 + 0.8 * day
}

/// Horizon / fog color for a daylight factor: midnight navy to daytime sky blue.
pub fn sky_color_for_darken(sky_darken: f32) -> [f32; 3] {
    let t = ((sky_darken - 0.2) / 0.8).clamp(0.0, 1.0);
    [
        0.02 + (0.55 - 0.02) * t,
        0.03 + (0.72 - 0.03) * t,
        0.08 + (0.95 - 0.08) * t,
    ]
}

pub fn night_vision_scale(duration_ticks: i32) -> f32 {
    if duration_ticks <= 0 || duration_ticks > 200 {
        1.0
    } else {
        0.7 + 0.3 * ((duration_ticks as f32) * std::f32::consts::PI * 0.2).sin()
    }
}

pub fn darkness_lightmap_scale(blend: f32, tick_count: f32) -> f32 {
    (tick_count * std::f32::consts::PI * 0.025).cos().max(0.0) * 0.45 * blend.clamp(0.0, 1.0)
}
