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
    let day_override: Option<i64> = args.get(4).and_then(|s| s.parse().ok());
    let name = format!("R{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() % 1_000_000).unwrap_or(0));
    let mut client = GameClient::connect(&addr, &name, Duration::from_secs(20)).expect("connect");
    client.set_verbose(false);
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_secs(12) {
        let _ = client.run_for(Duration::from_millis(250));
        if client.chunks_received() >= 12 { break; }
    }
    let pos = client.position().unwrap_or([0.0, 80.0, 0.0]);
    println!("connected: pos={:?} dim={:?} chunks_received={} stored={}", pos, client.dimension(), client.chunks_received(), client.world().chunks.len());
    {
        let w = client.world();
        let (x, y, z) = (pos[0].floor() as i32, pos[1].floor() as i32, pos[2].floor() as i32);
        println!("light above head {:?} at feet {:?} below ground {:?}", w.light_at(x, y + 3, z), w.light_at(x, y, z), w.light_at(x, y - 6, z));
        let mut masks = 0usize;
        for c in w.chunks.values() {
            if let Some(l) = &c.light {
                let pc = |m: &[u8]| m.iter().map(|b| b.count_ones() as usize).sum::<usize>();
                if pc(&l.sky_y_mask) != l.sky_updates.len() || pc(&l.block_y_mask) != l.block_updates.len() {
                    println!("light mask mismatch at chunk {} {}: skybits={} skyupd={} blockbits={} blockupd={}", c.x, c.z, pc(&l.sky_y_mask), l.sky_updates.len(), pc(&l.block_y_mask), l.block_updates.len());
                }
                masks += 1;
            }
        }
        println!("chunks with light data: {masks}");
        let mut zero = 0usize;
        let mut full = 0usize;
        let mut mid = 0usize;
        let mut blocklit = 0usize;
        for c in w.chunks.values() {
            for si in 0..c.sections.len() {
                let base_y = MIN_Y + (si as i32) * 16;
                for ly in (0..16).step_by(4) {
                    for lz in (0..16).step_by(4) {
                        for lx in (0..16).step_by(4) {
                            let (s, b) = w.light_at(c.x * 16 + lx, base_y + ly, c.z * 16 + lz);
                            match s { 0 => zero += 1, 15 => full += 1, _ => mid += 1 };
                            if b > 0 { blocklit += 1; }
                        }
                    }
                }
            }
        }
        println!("sky light samples: zero={zero} mid={mid} full={full} blocklit={blocklit}");
    }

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
    renderer.set_fog(40.0, 200.0);

    let center = client.world().center.unwrap_or((pos[0].floor() as i32 >> 4, pos[2].floor() as i32 >> 4));
    println!("center={:?} eye_pos={:?} min_y={}", center, pos, MIN_Y);
    let camera = Camera {
        eye: [pos[0] as f32, pos[1] as f32 + 1.62, pos[2] as f32],
        yaw_deg: 0.0,
        pitch_deg: 5.0,
        fov_y_deg: 70.0,
        aspect: 1280.0 / 720.0,
    };
    let day_time = day_override.unwrap_or(client.day_time());
    let sky_assets = Assets::open(Path::new(&jar)).expect("open client jar for sky");
    renderer.set_sky(&gpu, &sky_assets);
    renderer.upload_sky(&gpu, &xycl_render::mesh::build_sky_mesh(day_time));
    let border = client.world_border();
    let border_size = border.current_size(std::time::Instant::now());
    println!("border center=({}, {}) size={}", border.center_x, border.center_z, border_size);
    renderer.upload_border(&gpu, &xycl_render::mesh::build_border_mesh(border.center_x, border.center_z, border_size, camera.eye, 256.0));
    render_offscreen_png(&gpu, &renderer, &camera, xycl_render::gpu::sky_darken_for_time(day_time), 1280, 720, &out).expect("render");
    println!("wrote {out}");
}
