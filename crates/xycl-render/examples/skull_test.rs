//! Offscreen render of head/skull block entities: ground rotations and wall facings.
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
    let out = std::env::args().nth(2).unwrap_or_else(|| "D:\\启动器工作区\\xycl\\tmp_skull.png".into());
    let assets = Assets::open(Path::new(&jar)).expect("open client jar");
    let atlas = Atlas::build(&assets);
    let mut models = BlockModels::new(assets);
    let entity_assets = Assets::open(Path::new(&jar)).expect("open client jar again");
    let entity_atlas = EntityAtlas::build(&entity_assets);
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
    let place = |world: &mut xycl_game::world::World, x: i32, y: i32, z: i32, block: &str, prop: (&str, &str)| -> (i32, i32, i32) {
        let state = table.find_state(block, &[prop]).unwrap_or_else(|| panic!("missing {block} {prop:?}"));
        world.set_block_state(x, y, z, state);
        world.set_block_entity(x, y, z, 0, Nbt::Compound(vec![("id".into(), Nbt::String(block.into()))]));
        (x, y, z)
    };
    let gy = surface(&local.world, table, 0, 3);
    let a = place(&mut local.world, -2, gy, 3, "minecraft:skeleton_skull", ("rotation", "0"));
    let b = place(&mut local.world, -1, gy, 3, "minecraft:zombie_head", ("rotation", "4"));
    let c = place(&mut local.world, 1, gy, 3, "minecraft:player_head", ("rotation", "8"));
    let d = place(&mut local.world, 2, gy, 3, "minecraft:dragon_head", ("rotation", "8"));
    let i = place(&mut local.world, 0, gy, 3, "minecraft:piglin_head", ("rotation", "8"));
    let wall_y = gy + 1;
    let e = place(&mut local.world, -2, wall_y, 4, "minecraft:dragon_wall_head", ("facing", "north"));
    let f = place(&mut local.world, -1, wall_y, 4, "minecraft:piglin_wall_head", ("facing", "north"));
    let g = place(&mut local.world, 1, wall_y, 4, "minecraft:player_wall_head", ("facing", "north"));
    let h = place(&mut local.world, 2, wall_y, 4, "minecraft:creeper_wall_head", ("facing", "north"));
    println!("dbg has_skull={} has_player={} name={:?} be_count={}", entity_atlas.has("skull:skeleton"), entity_atlas.has("skull:player"), table.block_name(local.world.block_state(-2, gy, 3)), local.world.iter_block_entities().count());
    let sy = surface(&local.world, table, 0, 1);
    let meshes = build_world_mesh(&local.world, &mut models, &atlas);
    let gpu = Gpu::new().expect("gpu");
    let mut renderer = WorldRenderer::new(&gpu, &atlas, wgpu::TextureFormat::Rgba8UnormSrgb);
    renderer.set_entity_atlas(&gpu, &entity_atlas);
    for (key, m) in &meshes { renderer.upload_chunk(&gpu, *key, m); }
    let verts = build_block_entity_mesh(&local.world, &entity_atlas, table, &|_, _, _| 0.0);
    println!("skulls floor={a:?},{b:?},{c:?},{d:?},{i:?} wall={e:?},{f:?},{g:?},{h:?} verts={}", verts.len());
    renderer.upload_entities(&gpu, &verts);
    let eye = [0.0, sy as f32 + 2.0, 0.5];
    let camera = Camera { eye, yaw_deg: 0.0, pitch_deg: 25.0, fov_y_deg: 70.0, aspect: 1280.0 / 720.0 };
    render_offscreen_png(&gpu, &renderer, &camera, 1.0, 1280, 720, &out).expect("render");
    println!("wrote {out}");
}
