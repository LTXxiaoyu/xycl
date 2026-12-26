//! Render dropped item entities as world-space billboards (desktop verification).
use std::collections::HashMap;
use std::path::Path;
use xycl_game::local::{height_at, LocalWorld, TerrainIds};
use xycl_game::{builtin, Entity};
use xycl_render::assets::Assets;
use xycl_render::atlas::Atlas;
use xycl_render::blockstate::BlockStateTable;
use xycl_render::gpu::{render_offscreen_png, sky_darken_for_time, Gpu, WorldRenderer};
use xycl_render::icons::IconAtlas;
use xycl_render::math::Camera;
use xycl_render::mesh::{build_item_sprite_mesh, build_world_mesh};
use xycl_render::models::BlockModels;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let jar = args.get(1).cloned().unwrap_or_else(|| "D:\\启动器工作区\\minecraft-26.4\\client.jar".into());
    let out = args.get(2).cloned().unwrap_or_else(|| "D:\\启动器工作区\\xycl\\tmp_items.png".into());
    let assets = Assets::open(Path::new(&jar)).expect("open jar");
    let atlas = Atlas::build(&assets);
    let mut models = BlockModels::new(assets);
    let table = BlockStateTable::load();
    let pick = |name: &str| table.find_state(name, &[]).unwrap_or_else(|| panic!("missing state {name}"));
    let ids = TerrainIds {
        stone: pick("minecraft:stone"), dirt: pick("minecraft:dirt"),
        grass: table.find_state("minecraft:grass_block", &[("snowy", "false")]).expect("grass_block"),
        sand: pick("minecraft:sand"),
        log: table.find_state("minecraft:oak_log", &[("axis", "y")]).expect("oak_log"),
        leaves: table.find_state("minecraft:oak_leaves", &[("persistent", "false"), ("distance", "1"), ("waterlogged", "false")]).expect("oak_leaves"),
        water: table.find_state("minecraft:water", &[]).expect("water"),
        snow: pick("minecraft:snow_block"),
        gravel: pick("minecraft:gravel"),
    };
    let local = LocalWorld::new(ids, 1);
    let meshes = build_world_mesh(&local.world, &mut models, &atlas);
    let item_kind = builtin::entity_type_id("minecraft:item").expect("item entity id") as i32;
    let drops = ["minecraft:diamond_sword", "minecraft:golden_apple", "minecraft:iron_pickaxe", "minecraft:diamond", "minecraft:emerald", "minecraft:cooked_beef"];
    let mut entities: HashMap<i32, Entity> = HashMap::new();
    for (i, name) in drops.iter().enumerate() {
        let x = 0.5 + (i % 3) as f64 * 1.2 - 1.2;
        let z = 2.5 + (i / 3) as f64 * 1.2;
        let gy = height_at(x.floor() as i32, z.floor() as i32) as f64 + 1.0;
        let id = builtin::item_id(name).expect("item id") as u32;
        entities.insert(i as i32 + 1, Entity {
            id: i as i32 + 1, uuid: [i as u8; 16], kind: item_kind,
            pos: [x, gy, z], goal_pos: [x, gy, z], velocity: [0.0; 3],
            yaw: 0.0, goal_yaw: 0.0, pitch: 0.0, goal_pitch: 0.0, head_yaw: 0.0, goal_head_yaw: 0.0,
            on_ground: true, hurt_ticks: 0, death_ticks: 0, shared_flags: 0, swing_ticks: 0, swing_offhand: false,
            item: Some((id, 1)), equipment: [None; 6], ..Default::default()
        });
    }
    // A player holding a sword in the main hand and a shield in the offhand.
    let player_kind = builtin::entity_type_id("minecraft:player").expect("player id") as i32;
    let px = 0.5f64;
    let pz = 3.0f64;
    let py = height_at(0, 3) as f64 + 1.0;
    let mut equipment = [None; 6];
    equipment[0] = Some((builtin::item_id("minecraft:diamond_sword").expect("sword") as u32, 1));
    equipment[1] = Some((builtin::item_id("minecraft:shield").expect("shield") as u32, 1));
    entities.insert(99, Entity {
        id: 99, uuid: [99; 16], kind: player_kind,
        pos: [px, py, pz], goal_pos: [px, py, pz], velocity: [0.0; 3],
        yaw: 0.0, goal_yaw: 0.0, pitch: 0.0, goal_pitch: 0.0, head_yaw: 0.0, goal_head_yaw: 0.0,
        on_ground: true, hurt_ticks: 0, death_ticks: 0, shared_flags: 0, swing_ticks: 0, swing_offhand: false,
        item: None, equipment,
    });
    let gpu = Gpu::new().expect("gpu");
    let mut renderer = WorldRenderer::new(&gpu, &atlas, wgpu::TextureFormat::Rgba8UnormSrgb);
    for (key, m) in &meshes { renderer.upload_chunk(&gpu, *key, m); }
    let sky_assets = Assets::open(Path::new(&jar)).expect("open jar for sky");
    renderer.set_sky(&gpu, &sky_assets);
    renderer.upload_sky(&gpu, &xycl_render::mesh::build_sky_mesh(6000));
    let icon_assets = Assets::open(Path::new(&jar)).expect("open jar for icons");
    let icons = IconAtlas::build(&icon_assets);
    renderer.set_icon_atlas(&gpu, &icons);
    let verts = build_item_sprite_mesh(&entities, &|kind| builtin::entity_type_name(kind as u32).map(String::from), &icons, 0.0, 38.0, 0.4);
    println!("item sprite verts={} entities={}", verts.len(), entities.len());
    renderer.upload_item_sprites(&gpu, &verts);
    let eye = [0.5, height_at(0, 0) as f32 + 1.62 + 2.2, 0.5];
    let camera = Camera { eye, yaw_deg: 0.0, pitch_deg: 38.0, fov_y_deg: 70.0, aspect: 1280.0 / 720.0 };
    render_offscreen_png(&gpu, &renderer, &camera, sky_darken_for_time(6000), 1280, 720, &out).expect("render");
    println!("wrote {out}");
}
