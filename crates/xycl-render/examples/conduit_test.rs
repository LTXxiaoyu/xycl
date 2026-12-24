//! Offscreen render of conduit block entities: inactive shell, active cage/wind/eye and hunting eye.
use std::path::Path;
use xycl_game::local::{LocalWorld, TerrainIds};
use xycl_game::nbt::Nbt;
use xycl_render::assets::Assets;
use xycl_render::atlas::Atlas;
use xycl_render::blockstate::BlockStateTable;
use xycl_render::entity::{build_block_entity_mesh, EntityAtlas};
use xycl_render::gpu::{render_offscreen_png, Gpu, WorldRenderer};
use xycl_render::math::Camera;
use xycl_render::mesh::build_world_mesh;
use xycl_render::models::BlockModels;

fn main() {
    let jar = std::env::args().nth(1).unwrap_or_else(|| "D:\\启动器工作区\\minecraft-26.4\\client.jar".into());
    let out = std::env::args().nth(2).unwrap_or_else(|| "D:\\启动器工作区\\xycl\\tmp_conduit.png".into());
    let assets = Assets::open(Path::new(&jar)).expect("open client jar");
    let atlas = Atlas::build(&assets);
    let mut models = BlockModels::new(assets);
    let entity_assets = Assets::open(Path::new(&jar)).expect("open client jar again");
    let entity_atlas = EntityAtlas::build(&entity_assets);
    let table = BlockStateTable::load();
    let pick = |name: &str| table.find_state(name, &[]).unwrap_or_else(|| panic!("missing {name}"));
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
    let conduit_state = pick("minecraft:conduit");
    let prismarine = pick("minecraft:prismarine");
    let sea_lantern = pick("minecraft:sea_lantern");
    let mut place_conduit = |world: &mut xycl_game::world::World, x: i32, y: i32, z: i32| {
        world.set_block_state(x, y, z, conduit_state);
        world.set_block_entity(x, y, z, 0, Nbt::Compound(vec![("id".into(), Nbt::String("minecraft:conduit".into()))]));
    };
    let cy = 80;
    // Inactive conduit.
    place_conduit(&mut local.world, 4, cy, 5);
    // Active conduit: 5x5 prismarine ring in the XY plane (24 frame blocks).
    place_conduit(&mut local.world, 0, cy, 5);
    for dx in -2..=2 { for dy in -2..=2 {
        if dx == 0 && dy == 0 { continue; }
        local.world.set_block_state(dx, cy + dy, 5, if (dx + dy) % 3 == 0 { sea_lantern } else { prismarine });
    }}
    // Hunting conduit: XY ring plus 3x3 shell around the center except the conduit (XY ring has 24, shell adds 24).
    place_conduit(&mut local.world, -4, cy, 5);
    for dx in -2..=2 { for dy in -2..=2 {
        if dx == 0 && dy == 0 { continue; }
        local.world.set_block_state(-4 + dx, cy + dy, 5, if (dx + dy) % 3 == 0 { sea_lantern } else { prismarine });
    }}
    for dx in -1..=1 { for dy in -1..=1 { for dz in -1..=1 {
        if dx == 0 && dy == 0 && dz == 0 { continue; }
        local.world.set_block_state(-4 + dx, cy + dy, 5 + dz, if (dx + dy + dz) % 2 == 0 { sea_lantern } else { prismarine });
    }}}
    let meshes = build_world_mesh(&local.world, &mut models, &atlas);
    let gpu = Gpu::new().expect("gpu");
    let mut renderer = WorldRenderer::new(&gpu, &atlas, wgpu::TextureFormat::Rgba8UnormSrgb);
    renderer.set_entity_atlas(&gpu, &entity_atlas);
    for (key, m) in &meshes { renderer.upload_chunk(&gpu, *key, m); }
    let verts = build_block_entity_mesh(&local.world, &entity_atlas, table, &|_, _, _| 0.0);
    println!("conduit verts={}", verts.len());
    renderer.upload_entities(&gpu, &verts);
    let camera = Camera { eye: [0.0, cy as f32 + 0.7, 2.9], yaw_deg: 0.0, pitch_deg: 0.0, fov_y_deg: 60.0, aspect: 1280.0 / 720.0 };
    render_offscreen_png(&gpu, &renderer, &camera, 1.0, 1280, 720, &out).expect("render");
    println!("wrote {out}");
}