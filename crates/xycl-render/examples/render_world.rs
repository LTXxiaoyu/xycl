use std::path::Path;
use std::time::{Duration, Instant};
use xycl_game::GameClient;
use xycl_render::assets::Assets;
use xycl_render::atlas::Atlas;
use xycl_render::gpu::{render_offscreen_png, Gpu, WorldRenderer};
use xycl_render::math::Camera;
use xycl_render::mesh::{build_world_mesh, MIN_Y};
use xycl_render::models::BlockModels;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let jar = args.get(1).cloned().unwrap_or_else(|| "D:\\启动器工作区\\minecraft-26.4\\client.jar".into());
    let addr = args.get(2).cloned().unwrap_or_else(|| "127.0.0.1:25565".into());
    let out = args.get(3).cloned().unwrap_or_else(|| "D:\\启动器工作区\\xycl\\tmp_render.png".into());
    let mut client = GameClient::connect(&addr, "Steve", Duration::from_secs(20)).expect("connect");
    client.set_verbose(false);
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_secs(12) {
        let _ = client.run_for(Duration::from_millis(250));
        if client.chunks_received() >= 12 { break; }
    }
    let pos = client.position().unwrap_or([0.0, 80.0, 0.0]);
    println!("connected: pos={:?} dim={:?} chunks_received={} stored={}", pos, client.dimension(), client.chunks_received(), client.world().chunks.len());

    let assets = Assets::open(Path::new(&jar)).expect("open client jar");
    let atlas = Atlas::build(&assets);
    let mut models = BlockModels::new(assets);
    let tmesh = Instant::now();
    let meshes = build_world_mesh(client.world(), &mut models, &atlas);
    let total: usize = meshes.values().map(|m| m.vertex_count()).sum();
    println!("meshed {} chunks, {} verts in {:?}", meshes.len(), total, tmesh.elapsed());

    let mut opaque = Vec::new();
    let mut translucent = Vec::new();
    for m in meshes.values() {
        opaque.extend_from_slice(&m.opaque);
        translucent.extend_from_slice(&m.translucent);
    }
    println!("opaque={} translucent={}", opaque.len(), translucent.len());

    let gpu = Gpu::new().expect("gpu");
    println!("gpu: {}", gpu.adapter_info);
    let mut renderer = WorldRenderer::new(&gpu, &atlas, wgpu::TextureFormat::Rgba8UnormSrgb);
    renderer.upload_mesh(&gpu, &opaque, &translucent);

    let center = client.world().center.unwrap_or((pos[0].floor() as i32 >> 4, pos[2].floor() as i32 >> 4));
    println!("center={:?} eye_pos={:?} min_y={}", center, pos, MIN_Y);
    let camera = Camera {
        eye: [pos[0] as f32, pos[1] as f32 + 1.62, pos[2] as f32],
        yaw_deg: 30.0,
        pitch_deg: 20.0,
        fov_y_deg: 70.0,
        aspect: 1280.0 / 720.0,
    };
    render_offscreen_png(&gpu, &renderer, &camera, 1280, 720, &out).expect("render");
    println!("wrote {out}");
}
