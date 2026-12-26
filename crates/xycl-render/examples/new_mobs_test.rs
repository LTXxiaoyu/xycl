//! Offscreen render of the new mob models: villager, slime, magma cube and ghast.
use std::collections::HashMap;
use std::path::Path;
use xycl_game::builtin::ENTITY_TYPE_NAMES;
use xycl_game::local::{LocalWorld, TerrainIds};
use xycl_game::Entity;
use xycl_render::assets::Assets;
use xycl_render::atlas::Atlas;
use xycl_render::blockstate::BlockStateTable;
use xycl_render::entity::{build_entity_mesh, EntityAtlas};
use xycl_render::gpu::{render_offscreen_png, sky_darken_for_time, Gpu, WorldRenderer};
use xycl_render::math::Camera;
use xycl_render::mesh::build_world_mesh;
use xycl_render::models::BlockModels;

fn kind_id(name: &str) -> i32 {
    ENTITY_TYPE_NAMES.iter().position(|n| *n == name).unwrap_or_else(|| panic!("no entity kind {name}")) as i32
}

fn main() {
    let jar = std::env::args().nth(1).unwrap_or_else(|| "D:\\启动器工作区\\minecraft-26.4\\client.jar".into());
    let out = std::env::args().nth(2).unwrap_or_else(|| "D:\\启动器工作区\\xycl\\tmp_new_mobs.png".into());
    let assets = Assets::open(Path::new(&jar)).expect("open client jar");
    let atlas = Atlas::build(&assets);
    let entity_atlas = EntityAtlas::build(&assets);
    let mut models = BlockModels::new(assets);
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
    fn surface(world: &xycl_game::world::World, table: &BlockStateTable, x: i32, z: i32) -> i32 {
        for y in (0..120).rev() {
            let s = world.block_state(x, y, z);
            let n = table.block_name(s).unwrap_or("");
            if n.ends_with("grass_block") || n.ends_with("dirt") || n.ends_with("stone") || n.ends_with("sand") || n.ends_with("gravel") || n.ends_with("snow_block") {
                return y + 1;
            }
        }
        64
    }
    let meshes = build_world_mesh(&local.world, &mut models, &atlas);
    let gpu = Gpu::new().expect("gpu");
    let mut renderer = WorldRenderer::new(&gpu, &atlas, wgpu::TextureFormat::Rgba8UnormSrgb);
    renderer.set_entity_atlas(&gpu, &entity_atlas);
    for (key, m) in &meshes { renderer.upload_chunk(&gpu, *key, m); }
    let mut entities = HashMap::new();
    let mut add = |id: i32, name: &str, x: f64, z: f64, yaw: f32| {
        let gy = surface(&local.world, table, x.floor() as i32, z.floor() as i32) as f64;
        entities.insert(id, Entity { id, uuid: [id as u8; 16], kind: kind_id(name), pos: [x, gy, z], goal_pos: [x, gy, z], velocity: [0.3, 0.0, 0.0], yaw, goal_yaw: yaw, pitch: 0.0, goal_pitch: 0.0, head_yaw: yaw, goal_head_yaw: yaw, on_ground: true, hurt_ticks: 0, death_ticks: 0, shared_flags: 0, swing_ticks: 0, swing_offhand: false, item: None, equipment: [None; 6], ..Default::default() });
    };
    add(1, "minecraft:villager", -2.2, 4.0, 180.0);
    add(2, "minecraft:slime", 0.0, 4.0, 180.0);
    add(3, "minecraft:magma_cube", 1.6, 4.0, 180.0);
    add(4, "minecraft:ghast", 1.5, 12.0, 180.0);
    add(5, "minecraft:iron_golem", -4.0, 4.0, 180.0);
    add(6, "minecraft:snow_golem", 4.5, 4.0, 180.0);
    add(7, "minecraft:squid", 0.8, 6.5, 180.0);
    add(8, "minecraft:enderman", -6.5, 4.0, 180.0);
    add(9, "minecraft:wolf", 2.9, 3.2, 180.0);
    add(10, "minecraft:fox", 5.2, 3.2, 180.0);
    add(11, "minecraft:bee", -4.4, 2.6, 180.0);
    add(12, "minecraft:endermite", 2.2, 2.5, 180.0);
    add(13, "minecraft:silverfish", 3.0, 2.5, 180.0);
    add(14, "minecraft:bat", 3.8, 2.5, 180.0);
    add(15, "minecraft:vex", 4.6, 2.5, 180.0);
    add(16, "minecraft:piglin", -0.6, 2.7, 180.0);
    add(17, "minecraft:pillager", -5.4, 2.7, 180.0);
    add(18, "minecraft:vindicator", -6.6, 2.7, 180.0);
    add(19, "minecraft:evoker", -7.8, 2.7, 180.0);
    add(20, "minecraft:illusioner", -9.0, 2.7, 180.0);
    let verts = build_entity_mesh(&entities, &|kind| ENTITY_TYPE_NAMES.get(kind as usize).map(|s| s.to_string()), &entity_atlas, &local.world, 0.9);
    println!("new mob verts={} entities={}", verts.len(), entities.len());
    renderer.upload_entities(&gpu, &verts);
    let sy = surface(&local.world, table, 0, 1);
    let camera = Camera { eye: [0.0, sy as f32 + 6.0, -1.5], yaw_deg: 0.0, pitch_deg: 14.0, fov_y_deg: 75.0, aspect: 1280.0 / 720.0 };
    render_offscreen_png(&gpu, &renderer, &camera, sky_darken_for_time(6000), 1280, 720, &out).expect("render");
    println!("wrote {out}");
}