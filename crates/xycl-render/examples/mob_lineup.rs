//! Offscreen line-up of every entity model kind on the local world.
use std::collections::HashMap;
use std::path::Path;
use xycl_game::builtin::ENTITY_TYPE_NAMES;
use xycl_game::local::{height_at, LocalWorld, TerrainIds};
use xycl_game::Entity;
use xycl_render::assets::Assets;
use xycl_render::atlas::Atlas;
use xycl_render::blockstate::BlockStateTable;
use xycl_render::entity::{build_entity_mesh, model_for, EntityAtlas};
use xycl_render::gpu::{render_offscreen_png, sky_darken_for_time, Gpu, WorldRenderer};
use xycl_render::math::Camera;
use xycl_render::mesh::build_world_mesh;
use xycl_render::models::BlockModels;

fn kind_id(name: &str) -> i32 {
    ENTITY_TYPE_NAMES.iter().position(|n| *n == name).unwrap_or_else(|| panic!("no entity kind {name}")) as i32
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let jar = args.get(1).cloned().unwrap_or_else(|| "D:\\启动器工作区\\minecraft-26.4\\client.jar".into());
    let out = args.get(2).cloned().unwrap_or_else(|| "D:\\启动器工作区\\xycl\\tmp_mobs.png".into());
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
        snow: pick("minecraft:snow_block"),
        gravel: pick("minecraft:gravel"),
    };
    let _ = solids;
    let local = LocalWorld::new(ids, 2);
    let meshes = build_world_mesh(&local.world, &mut models, &atlas);
    let (mut opaque, mut translucent) = (Vec::new(), Vec::new());
    for m in meshes.values() { opaque.extend_from_slice(&m.opaque); translucent.extend_from_slice(&m.translucent); }
    let kinds: Vec<&str> = [
        "minecraft:zombie", "minecraft:skeleton", "minecraft:creeper", "minecraft:pig", "minecraft:cow",
        "minecraft:sheep", "minecraft:chicken", "minecraft:spider", "minecraft:drowned", "minecraft:husk",
        "minecraft:stray", "minecraft:wither_skeleton", "minecraft:bogged", "minecraft:mooshroom",
        "minecraft:cave_spider", "minecraft:zombie_villager", "minecraft:villager", "minecraft:slime",
        "minecraft:magma_cube", "minecraft:ghast",
    ].iter().filter(|k| model_for(k).is_some()).map(|k| *k).collect();
    let mut entities = HashMap::new();
    let half = kinds.len() as f64 / 2.0;
    for (i, kind) in kinds.iter().enumerate() {
        let x: f64 = 0.5 + (i as f64 - half) * 1.4;
        let z: f64 = 7.5;
        let gy = height_at(x.floor() as i32, z.floor() as i32) as f64 + 1.0;
        let id = i as i32 + 1;
        entities.insert(id, Entity { id, uuid: [id as u8; 16], kind: kind_id(kind), pos: [x, gy, z], goal_pos: [x, gy, z], velocity: [0.25; 3].map(|v| v * if i % 2 == 0 { 1.0 } else { -1.0 }), yaw: 180.0, goal_yaw: 180.0, pitch: 0.0, goal_pitch: 0.0, head_yaw: 180.0, goal_head_yaw: 180.0, on_ground: true, hurt_ticks: 0, death_ticks: 0, shared_flags: 0, swing_ticks: 0, swing_offhand: false, item: None, equipment: [None; 6], ..Default::default() });
    }
    let gpu = Gpu::new().expect("gpu");
    let mut renderer = WorldRenderer::new(&gpu, &atlas, wgpu::TextureFormat::Rgba8UnormSrgb);
    renderer.set_entity_atlas(&gpu, &entity_atlas);
    renderer.upload_mesh(&gpu, &opaque, &translucent);
    let verts = build_entity_mesh(&entities, &|kind| ENTITY_TYPE_NAMES.get(kind as usize).map(|s| s.to_string()), &entity_atlas, &local.world, 0.9);
    println!("entity verts={} entities={}", verts.len(), entities.len());
    renderer.upload_entities(&gpu, &verts);
    let gy = height_at(0, 7) as f32;
    let camera = Camera { eye: [0.5, gy + 4.0, -5.0], yaw_deg: 0.0, pitch_deg: -6.0, fov_y_deg: 75.0, aspect: 1280.0 / 720.0 };
    render_offscreen_png(&gpu, &renderer, &camera, sky_darken_for_time(6000), 1280, 720, &out).expect("render");
    println!("wrote {out}");
}
