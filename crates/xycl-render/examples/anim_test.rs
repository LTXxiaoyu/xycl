//! Render a water block at two animation ticks to verify `.png.mcmeta` atlas animation.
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
    let assets = Assets::open(Path::new(&jar)).expect("open jar");
    let atlas = Atlas::build(&assets);
    println!("animated textures={}", atlas.animations.len());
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
    let mut local = LocalWorld::new(ids, 0);
    let wx = 4; let wz = 4;
    let top = (0..120).rev().find(|y| local.world.block_state(wx, *y, wz) != 0).unwrap_or(70) + 1;
    local.world.set_block_state(wx, top - 1, wz, ids.stone);
    local.world.set_block_state(wx, top, wz, ids.water);
    let meshes = build_world_mesh(&local.world, &mut models, &atlas);
    let gpu = Gpu::new().expect("gpu");
    let mut renderer = WorldRenderer::new(&gpu, &atlas, wgpu::TextureFormat::Rgba8UnormSrgb);
    for (key, m) in &meshes { renderer.upload_chunk(&gpu, *key, m); }
    let camera = Camera { eye: [wx as f32 + 0.5, top as f32 + 1.6, wz as f32 - 2.2], yaw_deg: 0.0, pitch_deg: 20.0, fov_y_deg: 60.0, aspect: 1280.0 / 720.0 };
    for (name, tick) in [("tmp_anim0.png", 0u32), ("tmp_anim8.png", 8u32)] {
        renderer.update_animated_atlas(&gpu, &atlas, tick);
        let out = format!("D:\\启动器工作区\\xycl\\{name}");
        render_offscreen_png(&gpu, &renderer, &camera, 1.0, 1280, 720, &out).expect("render");
        println!("wrote {out} tick={tick}");
    }
}