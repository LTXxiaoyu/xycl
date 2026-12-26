//! Offscreen render of textured humanoid entities on the local world.
use std::collections::HashMap;
use std::path::Path;
use xycl_game::local::{height_at, LocalWorld, TerrainIds};
use xycl_game::{Entity, Player};
use xycl_render::assets::Assets;
use xycl_render::atlas::Atlas;
use xycl_render::blockstate::BlockStateTable;
use xycl_render::entity::{build_entity_mesh, EntityAtlas};
use xycl_render::gpu::{render_offscreen_png, Gpu, WorldRenderer};
use xycl_render::math::Camera;
use xycl_render::mesh::build_world_mesh;
use xycl_render::models::BlockModels;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let jar = args.get(1).cloned().unwrap_or_else(|| "D:\\启动器工作区\\minecraft-26.4\\client.jar".into());
    let out = args.get(2).cloned().unwrap_or_else(|| "D:\\启动器工作区\\xycl\\tmp_entity.png".into());
    let assets = Assets::open(Path::new(&jar)).expect("open client jar");
    let atlas = Atlas::build(&assets);
    let entity_atlas = EntityAtlas::build(&assets);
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
    water: table.find_state("minecraft:water", &[]).expect("water"),
        snow: table.find_state("minecraft:snow_block", &[]).expect("snow_block"),
        gravel: table.find_state("minecraft:gravel", &[]).expect("gravel"),
    };
    let local = LocalWorld::new(ids, 2);
    let spawn = local.spawn_point();
    let mut player = Player::new(spawn, 0.0, 0.0);
    let solid = |x: i32, y: i32, z: i32| {
        let s = local.world.block_state(x, y, z);
        s != 0 && *solids.get(s as usize).unwrap_or(&true)
    };
    for _ in 0..60 { player.tick(1.0 / 60.0, &Default::default(), &solid); }
    let meshes = build_world_mesh(&local.world, &mut models, &atlas);
    let (mut opaque, mut translucent) = (Vec::new(), Vec::new());
    for m in meshes.values() { opaque.extend_from_slice(&m.opaque); translucent.extend_from_slice(&m.translucent); }
    let mut entities = HashMap::new();
    for (id, x, z, yaw) in [(1i32, 0.5f64, 3.5f64, 180.0f32), (2, -1.5, 4.5, 150.0)] {
        let gy = height_at(x.floor() as i32, z.floor() as i32) as f64 + 1.0;
        entities.insert(id, Entity { id, uuid: [id as u8; 16], kind: 0, pos: [x, gy, z], goal_pos: [x, gy, z], velocity: [if id == 1 { 0.6 } else { 0.0 }, 0.0, 0.0], yaw, goal_yaw: yaw, pitch: 0.0, goal_pitch: 0.0, head_yaw: if id == 1 { yaw - 40.0 } else { yaw }, goal_head_yaw: if id == 1 { yaw - 40.0 } else { yaw }, on_ground: true, hurt_ticks: if id == 2 { 10 } else { 0 }, death_ticks: 0, shared_flags: 0, swing_ticks: if id == 2 { 3 } else { 0 }, swing_offhand: false, item: None, equipment: [None; 6], ..Default::default() });
    }
    entities.insert(3, Entity { id: 3, uuid: [3; 16], kind: 0, pos: [-3.5, height_at(-4, 4) as f64 + 1.0, 4.5], goal_pos: [-3.5, height_at(-4, 4) as f64 + 1.0, 4.5], velocity: [0.0; 3], yaw: 180.0, goal_yaw: 180.0, pitch: 0.0, goal_pitch: 0.0, head_yaw: 180.0, goal_head_yaw: 180.0, on_ground: true, hurt_ticks: 0, death_ticks: 10, shared_flags: 0x01, swing_ticks: 6, swing_offhand: false, item: None, equipment: [None; 6], ..Default::default() });
    let gpu = Gpu::new().expect("gpu");
    let mut renderer = WorldRenderer::new(&gpu, &atlas, wgpu::TextureFormat::Rgba8UnormSrgb);
    renderer.set_entity_atlas(&gpu, &entity_atlas);
    renderer.upload_mesh(&gpu, &opaque, &translucent);
    let kinds = |_id: i32| -> Option<String> { Some("minecraft:zombie".to_string()) };
    let verts = build_entity_mesh(&entities, &kinds, &entity_atlas, &local.world, 0.35);
    println!("entity verts={} entities={}", verts.len(), entities.len());
    renderer.upload_entities(&gpu, &verts);
    let eye = player.eye_position();
    let camera = Camera {
        eye: [eye[0] as f32, eye[1] as f32, eye[2] as f32],
        yaw_deg: 0.0,
        pitch_deg: 8.0,
        fov_y_deg: 70.0,
        aspect: 1280.0 / 720.0,
    };
    render_offscreen_png(&gpu, &renderer, &camera, xycl_render::gpu::sky_darken_for_time(6000), 1280, 720, &out).expect("render");
    println!("wrote {out}");
}
