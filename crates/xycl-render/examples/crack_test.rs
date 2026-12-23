use std::path::Path;
use std::time::{Duration, Instant};
use xycl_game::GameClient;
use xycl_render::assets::Assets;
use xycl_render::atlas::Atlas;
use xycl_render::gpu::{render_offscreen_png, sky_darken_for_time, Gpu, WorldRenderer};
use xycl_render::math::Camera;
use xycl_render::mesh::{build_crack_mesh, build_world_mesh};
use xycl_render::models::BlockModels;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let jar = args.get(1).cloned().unwrap_or_else(|| "D:\\启动器工作区\\minecraft-26.4\\client.jar".into());
    let addr = args.get(2).cloned().unwrap_or_else(|| "127.0.0.1:25565".into());
    let out = args.get(3).cloned().unwrap_or_else(|| "D:\\启动器工作区\\xycl\\tmp_crack.png".into());
    let mut client = GameClient::connect(&addr, "Crafter", Duration::from_secs(20)).expect("connect");
    client.set_verbose(false);
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_secs(12) {
        let _ = client.run_for(Duration::from_millis(250));
        if client.chunks_received() >= 12 { break; }
    }
    client.set_look(0.0, 55.0);
    client.set_mining(true);
    let t1 = Instant::now();
    while t1.elapsed() < Duration::from_secs(3) {
        let _ = client.run_for(Duration::from_millis(80));
        if let Some((_, stage)) = client.mining_progress() { if stage >= 4 { break; } }
    }
    let cracks = client.active_cracks();
    println!("cracks={:?} target={:?}", cracks, client.mining_target());
    let pos = client.position().unwrap_or([0.0, 80.0, 0.0]);
    let assets = Assets::open(Path::new(&jar)).expect("assets");
    let atlas = Atlas::build(&assets);
    let mut models = BlockModels::new(assets);
    let meshes = build_world_mesh(client.world(), &mut models, &atlas);
    let mut opaque = Vec::new();
    let mut translucent = Vec::new();
    for mesh in meshes.values() {
        opaque.extend_from_slice(&mesh.opaque);
        translucent.extend_from_slice(&mesh.translucent);
    }
    let gpu = Gpu::new().expect("gpu");
    let mut renderer = WorldRenderer::new(&gpu, &atlas, wgpu::TextureFormat::Rgba8UnormSrgb);
    renderer.upload_mesh(&gpu, &opaque, &translucent);
    let overlay = build_crack_mesh(&cracks, &atlas);
    println!("overlay verts={}", overlay.len());
    renderer.upload_overlay(&gpu, &overlay);
    let camera = Camera {
        eye: [pos[0] as f32, pos[1] as f32 + 1.62, pos[2] as f32],
        yaw_deg: 0.0,
        pitch_deg: 55.0,
        fov_y_deg: 70.0,
        aspect: 1280.0 / 720.0,
    };
    render_offscreen_png(&gpu, &renderer, &camera, sky_darken_for_time(client.day_time()), 1280, 720, &out).expect("render");
    println!("wrote {out}");
}

