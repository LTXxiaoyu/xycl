use std::path::Path;
use std::time::{Duration, Instant};
use xycl_game::GameClient;
use xycl_render::assets::Assets;
use xycl_render::atlas::Atlas;
use xycl_render::gpu::{render_offscreen_png, Gpu, WorldRenderer};
use xycl_render::math::Camera;
use xycl_render::mesh::{build_particle_mesh, build_world_mesh};
use xycl_render::models::BlockModels;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let jar = args.get(1).cloned().unwrap_or_else(|| "D:\\启动器工作区\\minecraft-26.4\\client.jar".into());
    let addr = args.get(2).cloned().unwrap_or_else(|| "127.0.0.1:25565".into());
    let out = args.get(3).cloned().unwrap_or_else(|| "D:\\启动器工作区\\xycl\\tmp_particles.png".into());
    let mut client = GameClient::connect(&addr, "Steve", Duration::from_secs(20)).expect("connect");
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_secs(8) {
        let _ = client.run_for(Duration::from_millis(200));
        if client.chunks_received() >= 6 { break; }
    }
    let pos = client.position().unwrap_or([0.0, 80.0, 0.0]);
    println!("POS {} {} {}", pos[0], pos[1], pos[2]);
    let tw = Instant::now();
    while tw.elapsed() < Duration::from_secs(25) && client.particles().len() < 8 {
        let _ = client.run_for(Duration::from_millis(100));
    }
    println!("particles={}", client.particles().len());
    if client.particles().is_empty() { println!("NO_PARTICLES"); return; }
    let assets = Assets::open(Path::new(&jar)).expect("open client jar");
    let atlas = Atlas::build(&assets);
    let mut models = BlockModels::new(assets);
    let meshes = build_world_mesh(client.world(), &mut models, &atlas);
    let mut opaque = Vec::new();
    let mut translucent = Vec::new();
    for m in meshes.values() {
        opaque.extend_from_slice(&m.opaque);
        translucent.extend_from_slice(&m.translucent);
    }
    let gpu = Gpu::new().expect("gpu");
    let mut renderer = WorldRenderer::new(&gpu, &atlas, wgpu::TextureFormat::Rgba8UnormSrgb);
    renderer.upload_mesh(&gpu, &opaque, &translucent);
    let yaw = 30.0f32;
    let pitch = 10.0f32;
    let particle_verts = build_particle_mesh(client.particles().particles(), &atlas, yaw, pitch);
    println!("particle verts={}", particle_verts.len());
    renderer.upload_overlay(&gpu, &particle_verts);
    let camera = Camera {
        eye: [pos[0] as f32, pos[1] as f32 + 1.62, pos[2] as f32],
        yaw_deg: yaw,
        pitch_deg: pitch,
        fov_y_deg: 70.0,
        aspect: 1280.0 / 720.0,
    };
    render_offscreen_png(&gpu, &renderer, &camera, 1.0, 1280, 720, &out).expect("render");
    println!("wrote {out}");
}