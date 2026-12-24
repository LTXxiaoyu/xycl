//! Offscreen render of decorated pots with pottery sherd patterns on each side.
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

fn sherd(item: &str) -> Nbt {
    Nbt::Compound(vec![("item".into(), Nbt::String(format!("minecraft:{item}_pottery_sherd"))), ("count".into(), Nbt::Int(1))])
}

fn main() {
    let jar = std::env::args().nth(1).unwrap_or_else(|| "D:\\启动器工作区\\minecraft-26.4\\client.jar".into());
    let out = std::env::args().nth(2).unwrap_or_else(|| "D:\\启动器工作区\\xycl\\tmp_pot.png".into());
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
    let place = |world: &mut xycl_game::world::World, x: i32, y: i32, z: i32, facing: &str, front: &str, back: &str, left: &str, right: &str| {
        let state = table.find_state("minecraft:decorated_pot", &[("facing", facing), ("waterlogged", "false"), ("cracked", "false")]).unwrap_or_else(|| panic!("pot {facing}"));
        world.set_block_state(x, y, z, state);
        let sherds = Nbt::Compound(vec![
            ("front".into(), sherd(front)),
            ("back".into(), sherd(back)),
            ("left".into(), sherd(left)),
            ("right".into(), sherd(right)),
        ]);
        world.set_block_entity(x, y, z, 0, Nbt::Compound(vec![
            ("id".into(), Nbt::String("minecraft:decorated_pot".into())),
            ("sherds".into(), sherds),
        ]));
    };
    let gy = surface(&local.world, table, 0, 3);
    place(&mut local.world, -1, gy, 3, "south", "heart", "blade", "angler", "arms_up");
    place(&mut local.world, 0, gy, 3, "south", "snort", "burn", "flow", "guster");
    place(&mut local.world, 1, gy, 3, "south", "skull", "prize", "shelter", "miner");
    place(&mut local.world, 2, gy, 4, "east", "friend", "howl", "plenty", "mourner");
    let sy = surface(&local.world, table, 0, 1);
    let meshes = build_world_mesh(&local.world, &mut models, &atlas);
    let gpu = Gpu::new().expect("gpu");
    let mut renderer = WorldRenderer::new(&gpu, &atlas, wgpu::TextureFormat::Rgba8UnormSrgb);
    renderer.set_entity_atlas(&gpu, &entity_atlas);
    for (key, m) in &meshes { renderer.upload_chunk(&gpu, *key, m); }
    let verts = build_block_entity_mesh(&local.world, &entity_atlas, table, &|_, _, _| 0.0);
    println!("pots at y={gy} verts={}", verts.len());
    renderer.upload_entities(&gpu, &verts);
    let eye = [0.5, sy as f32 + 2.2, 0.3];
    let camera = Camera { eye, yaw_deg: 0.0, pitch_deg: 30.0, fov_y_deg: 70.0, aspect: 1280.0 / 720.0 };
    render_offscreen_png(&gpu, &renderer, &camera, 1.0, 1280, 720, &out).expect("render");
    println!("wrote {out}");
}