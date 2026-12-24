//! Offscreen render of standing and wall banners with colors and pattern layers.
use std::path::Path;
use xycl_game::local::{LocalWorld, TerrainIds};
use xycl_game::nbt::Nbt;
use xycl_render::assets::Assets;
use xycl_render::atlas::Atlas;
use xycl_render::blockstate::BlockStateTable;
use xycl_render::entity::{build_block_entity_mesh, prepare_banners, BannerAtlas, EntityAtlas};
use xycl_render::gpu::{render_offscreen_png, Gpu, WorldRenderer};
use xycl_render::math::Camera;
use xycl_render::mesh::build_world_mesh;
use xycl_render::models::BlockModels;

fn layer(pattern: &str, color: i32) -> Nbt {
    Nbt::Compound(vec![
        ("pattern".into(), Nbt::String(format!("minecraft:{pattern}"))),
        ("color".into(), Nbt::Int(color)),
    ])
}

fn main() {
    let jar = std::env::args().nth(1).unwrap_or_else(|| "D:\\启动器工作区\\minecraft-26.4\\client.jar".into());
    let out = std::env::args().nth(2).unwrap_or_else(|| "D:\\启动器工作区\\xycl\\tmp_banner.png".into());
    let assets = Assets::open(Path::new(&jar)).expect("open client jar");
    let atlas = Atlas::build(&assets);
    let mut models = BlockModels::new(assets);
    let entity_assets = Assets::open(Path::new(&jar)).expect("open client jar again");
    let mut entity_atlas = EntityAtlas::build(&entity_assets);
    let banner_atlas = BannerAtlas::load(&entity_assets);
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
    let mut local = LocalWorld::new(ids, 2);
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
    let standing = |world: &mut xycl_game::world::World, x: i32, z: i32, block: &str, patterns: Vec<Nbt>| {
        let y = 95;
        let state = table.find_state(block, &[("rotation", "8")]).unwrap_or_else(|| panic!("missing {block}"));
        world.set_block_state(x, y, z, state);
        let nbt = Nbt::Compound(vec![
            ("id".into(), Nbt::String(format!("minecraft:{}", block.trim_start_matches("minecraft:")))),
            ("patterns".into(), Nbt::List(patterns)),
        ]);
        world.set_block_entity(x, y, z, 0, nbt);
    };
    standing(&mut local.world, -3, 6, "minecraft:white_banner", vec![layer("border", 14), layer("skull", 15)]);
    standing(&mut local.world, -2, 6, "minecraft:blue_banner", vec![layer("cross", 4)]);
    standing(&mut local.world, -1, 6, "minecraft:red_banner", vec![]);
    standing(&mut local.world, 1, 6, "minecraft:yellow_banner", vec![layer("half_horizontal_bottom", 11), layer("stripe_middle", 15)]);
    standing(&mut local.world, 2, 6, "minecraft:black_banner", vec![layer("creeper", 7), layer("gradient", 0)]);
    standing(&mut local.world, 3, 6, "minecraft:green_banner", vec![layer("diagonal_left", 0), layer("triangle_bottom", 2)]);
    // Wall banners on a stone pillar facing north (toward the camera).
    for (i, color) in ["magenta", "cyan", "orange"].iter().enumerate() {
        let x = -1 + i as i32;
        let y = 95;
        local.world.set_block_state(x, y, 8, ids.stone);
        let wall_block = format!("minecraft:{color}_wall_banner");
        let state = table.find_state(&wall_block, &[("facing", "north")]).unwrap_or_else(|| panic!("missing {wall_block}"));
        local.world.set_block_state(x, y, 7, state);
        let nbt = Nbt::Compound(vec![
            ("id".into(), Nbt::String(wall_block.clone())),
            ("patterns".into(), Nbt::List(vec![layer("bricks", 15), layer("flower", 0)])),
        ]);
        local.world.set_block_entity(x, y, 7, 0, nbt);
    }
    let sy = surface(&local.world, table, 0, 1);
    let meshes = build_world_mesh(&local.world, &mut models, &atlas);
    let changed = prepare_banners(&local.world, &mut entity_atlas, &banner_atlas, table);
    println!("prepare changed={changed}");
    let gpu = Gpu::new().expect("gpu");
    let mut renderer = WorldRenderer::new(&gpu, &atlas, wgpu::TextureFormat::Rgba8UnormSrgb);
    renderer.set_entity_atlas(&gpu, &entity_atlas);
    for (key, m) in &meshes { renderer.upload_chunk(&gpu, *key, m); }
    let verts = build_block_entity_mesh(&local.world, &entity_atlas, table, &|_, _, _| 0.0);
    println!("banner verts={}", verts.len());
    renderer.upload_entities(&gpu, &verts);
    let eye = [0.0, 96.0, -1.0];
    println!("sy={sy} eye={eye:?}");
    let camera = Camera { eye, yaw_deg: 0.0, pitch_deg: 2.0, fov_y_deg: 75.0, aspect: 1280.0 / 720.0 };
    render_offscreen_png(&gpu, &renderer, &camera, 1.0, 1280, 720, &out).expect("render");
    println!("wrote {out}");
}