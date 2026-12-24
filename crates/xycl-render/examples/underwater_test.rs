//! Offscreen render from inside a local water block to verify the underwater fog override.
use std::path::Path;
use xycl_game::local::{LocalWorld, TerrainIds};
use xycl_render::assets::Assets;
use xycl_render::atlas::Atlas;
use xycl_render::blockstate::BlockStateTable;
use xycl_render::gpu::{render_offscreen_png, Gpu, WorldRenderer};
use xycl_render::math::Camera;
use xycl_render::mesh::build_world_mesh;
use xycl_render::models::BlockModels;

fn main() {
    let jar = std::env::args().nth(1).unwrap_or_else(|| "D:\\启动器工作区\\minecraft-26.4\\client.jar".into());
    let out = std::env::args().nth(2).unwrap_or_else(|| "D:\\启动器工作区\\xycl\\tmp_underwater.png".into());
    let assets = Assets::open(Path::new(&jar)).expect("open jar");
    let atlas = Atlas::build(&assets);
    let mut models = BlockModels::new(assets);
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
    let local = LocalWorld::new(ids, 2);
    let mut found = None;
    'outer: for cx in -2..=2 {
        for cz in -2..=2 {
            for y in 56..64 {
                if local.world.block_state(cx * 16 + 8, y, cz * 16 + 8) == ids.water {
                    found = Some((cx * 16 + 8, y, cz * 16 + 8, y + 8));
                    break 'outer;
                }
            }
        }
    }
    let (wx, wy, wz, _) = found.expect("no water near origin");
    let meshes = build_world_mesh(&local.world, &mut models, &atlas);
    let gpu = Gpu::new().expect("gpu");
    let mut renderer = WorldRenderer::new(&gpu, &atlas, wgpu::TextureFormat::Rgba8UnormSrgb);
    for (key, m) in &meshes { renderer.upload_chunk(&gpu, *key, m); }
    renderer.set_fog(0.0, 18.0);
    renderer.set_fog_color_override(Some([0.05, 0.18, 0.42]));
    let camera = Camera { eye: [wx as f32 + 0.5, wy as f32 + 0.5, wz as f32 + 0.5], yaw_deg: 30.0, pitch_deg: 0.0, fov_y_deg: 70.0, aspect: 1280.0 / 720.0 };
    render_offscreen_png(&gpu, &renderer, &camera, 1.0, 1280, 720, &out).expect("render");
    println!("underwater at ({wx},{wy},{wz}) wrote {out}");
}