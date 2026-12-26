//! Close-up offscreen render of the four illager models.
use std::collections::HashMap;
use std::path::Path;
use xycl_game::builtin::ENTITY_TYPE_NAMES;
use xycl_game::local::{LocalWorld, TerrainIds};
use xycl_game::Entity;
use xycl_render::assets::Assets;
use xycl_render::atlas::Atlas;
use xycl_render::blockstate::BlockStateTable;
use xycl_render::entity::{build_entity_mesh, EntityAtlas};
use xycl_render::gpu::{render_offscreen_png, Gpu, WorldRenderer};
use xycl_render::math::Camera;
use xycl_render::mesh::build_world_mesh;
use xycl_render::models::BlockModels;

fn main() {
    let jar = std::env::args().nth(1).unwrap_or_else(|| "D:\\启动器工作区\\minecraft-26.4\\client.jar".into());
    let out = std::env::args().nth(2).unwrap_or_else(|| "D:\\启动器工作区\\xycl\\tmp_mobs3.png".into());
    let assets = Assets::open(Path::new(&jar)).expect("open jar");
    let atlas = Atlas::build(&assets);
    let entity_atlas = EntityAtlas::build(&assets);
    let mut models = BlockModels::new(assets);
    let table = BlockStateTable::load();
    let pick = |name: &str| table.find_state(name, &[]).unwrap_or_else(|| panic!("missing {name}"));
    let ids = TerrainIds {
        stone: pick("minecraft:stone"), dirt: pick("minecraft:dirt"),
        grass: table.find_state("minecraft:grass_block", &[("snowy", "false")]).expect("grass_block"),
        sand: pick("minecraft:sand"), log: table.find_state("minecraft:oak_log", &[("axis", "y")]).expect("oak_log"),
        leaves: table.find_state("minecraft:oak_leaves", &[("persistent", "false"), ("distance", "1"), ("waterlogged", "false")]).expect("oak_leaves"),
        water: pick("minecraft:water"), snow: pick("minecraft:snow_block"), gravel: pick("minecraft:gravel"),
    };
    let local = LocalWorld::new(ids, 2);
    fn surface(world: &xycl_game::world::World, table: &BlockStateTable, x: i32, z: i32) -> i32 {
        for y in (0..120).rev() {
            let n = table.block_name(world.block_state(x, y, z)).unwrap_or("");
            if n.ends_with("grass_block") || n.ends_with("dirt") || n.ends_with("stone") || n.ends_with("sand") || n.ends_with("gravel") { return y + 1; }
        }
        64
    }
    let meshes = build_world_mesh(&local.world, &mut models, &atlas);
    let gpu = Gpu::new().expect("gpu");
    let mut renderer = WorldRenderer::new(&gpu, &atlas, wgpu::TextureFormat::Rgba8UnormSrgb);
    renderer.set_entity_atlas(&gpu, &entity_atlas);
    for (key, m) in &meshes { renderer.upload_chunk(&gpu, *key, m); }
    let kinds = ["minecraft:blaze", "minecraft:zombified_piglin", "minecraft:piglin_brute", "minecraft:witch"];
    let mut entities = HashMap::new();
    for (i, name) in kinds.iter().enumerate() {
        let kind = ENTITY_TYPE_NAMES.iter().position(|n| n == name).unwrap_or_else(|| panic!("missing {name}")) as i32;
        let x: f64 = -0.6 - i as f64 * 1.0;
        let z: f64 = 2.6;
        let gy = surface(&local.world, table, x.floor() as i32, z.floor() as i32) as f64;
        let id = i as i32 + 1;
        entities.insert(id, Entity { id, uuid: [id as u8; 16], kind, pos: [x, gy, z], goal_pos: [x, gy, z], velocity: [0.0; 3], yaw: 180.0, goal_yaw: 180.0, pitch: 0.0, goal_pitch: 0.0, head_yaw: 180.0, goal_head_yaw: 180.0, on_ground: true, hurt_ticks: 0, death_ticks: 0, shared_flags: 0, swing_ticks: 0, swing_offhand: false, item: None, equipment: [None; 6], ..Default::default() });
    }
    let verts = build_entity_mesh(&entities, &|k| ENTITY_TYPE_NAMES.get(k as usize).map(|s| s.to_string()), &entity_atlas, &local.world, 0.3);
    println!("illager verts={}", verts.len());
    renderer.upload_entities(&gpu, &verts);
    let sy = surface(&local.world, table, 0, 1);
    let camera = Camera { eye: [0.0, sy as f32 + 1.5, -1.2], yaw_deg: 0.0, pitch_deg: 8.0, fov_y_deg: 75.0, aspect: 1280.0 / 720.0 };
    render_offscreen_png(&gpu, &renderer, &camera, 1.0, 1280, 720, &out).expect("render");
    println!("wrote {out}");
}