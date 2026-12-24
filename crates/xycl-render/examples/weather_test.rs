//! Offscreen render of single-player terrain in the rain to verify weather streak lines.
use std::path::Path;
use xycl_game::local::{LocalWorld, TerrainIds};
use xycl_game::Player;
use xycl_render::assets::Assets;
use xycl_render::atlas::Atlas;
use xycl_render::blockstate::BlockStateTable;
use xycl_render::gpu::{render_offscreen_png, Gpu, WorldRenderer};
use xycl_render::math::Camera;
use xycl_render::mesh::{build_weather_mesh, build_world_mesh};
use xycl_render::models::BlockModels;

fn main() {
    let jar = std::env::args().nth(1).unwrap_or_else(|| "D:\\启动器工作区\\minecraft-26.4\\client.jar".into());
    let out = std::env::args().nth(2).unwrap_or_else(|| "D:\\启动器工作区\\xycl\\tmp_weather.png".into());
    let snow = std::env::args().nth(3).map(|s| s == "snow").unwrap_or(false);
    let assets = Assets::open(Path::new(&jar)).expect("open client jar");
    let atlas = Atlas::build(&assets);
    let mut models = BlockModels::new(assets);
    let solids = models.collision_table();
    let table = BlockStateTable::load();
    let pick = |name: &str| table.find_state(name, &[]).unwrap_or_else(|| panic!("missing state {name}"));
    let ids = TerrainIds {
        stone: pick("minecraft:stone"),
        dirt: pick("minecraft:dirt"),
        grass: table.find_state("minecraft:grass_block", &[("snowy", "false")]).expect("grass_block"),
        sand: pick("minecraft:sand"),
        log: table.find_state("minecraft:oak_log", &[("axis", "y")]).expect("oak_log"),
        leaves: table.find_state("minecraft:oak_leaves", &[("persistent", "false"), ("distance", "1"), ("waterlogged", "false")]).expect("oak_leaves"),
        water: pick("minecraft:water"),
        snow: pick("minecraft:snow_block"),
        gravel: pick("minecraft:gravel"),
    };
    let local = LocalWorld::new(ids, 2);
    let spawn = local.spawn_point();
    let mut player = Player::new(spawn, 0.0, 0.0);
    let solid = |x: i32, y: i32, z: i32| {
        let s = local.world.block_state(x, y, z);
        s != 0 && *solids.get(s as usize).unwrap_or(&true)
    };
    for _ in 0..120 { player.tick(1.0 / 60.0, &Default::default(), &solid); }
    let meshes = build_world_mesh(&local.world, &mut models, &atlas);
    let gpu = Gpu::new().expect("gpu");
    let mut renderer = WorldRenderer::new(&gpu, &atlas, wgpu::TextureFormat::Rgba8UnormSrgb);
    for (key, m) in &meshes { renderer.upload_chunk(&gpu, *key, m); }
    let eye = player.eye_position();
    let eye = [eye[0] as f32, eye[1] as f32, eye[2] as f32];
    let weather = build_weather_mesh(eye, 1.0, 0.7, snow);
    println!("weather lines={} snow={snow}", weather.len() / 2);
    renderer.upload_weather(&gpu, &weather);
    renderer.set_fog(20.0, 48.0);
    let camera = Camera { eye, yaw_deg: 25.0, pitch_deg: 15.0, fov_y_deg: 70.0, aspect: 1280.0 / 720.0 };
    let sky = if snow { 0.55 } else { 0.5 };
    render_offscreen_png(&gpu, &renderer, &camera, sky, 1280, 720, &out).expect("render");
    println!("wrote {out}");
}