//! Render the generated single-player terrain offscreen (desktop verification).
use std::path::Path;
use xycl_game::local::{height_at, LocalWorld, TerrainIds};
use xycl_game::Player;
use xycl_render::assets::Assets;
use xycl_render::atlas::Atlas;
use xycl_render::blockstate::BlockStateTable;
use xycl_render::gpu::{render_offscreen_png, Gpu, WorldRenderer};
use xycl_render::math::Camera;
use xycl_render::mesh::build_world_mesh;
use xycl_render::models::BlockModels;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let jar = args.get(1).cloned().unwrap_or_else(|| "D:\\启动器工作区\\minecraft-26.4\\client.jar".into());
    let out = args.get(2).cloned().unwrap_or_else(|| "D:\\启动器工作区\\xycl\\tmp_local.png".into());
    let assets = Assets::open(Path::new(&jar)).expect("open client jar");
    let atlas = Atlas::build(&assets);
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
    println!("ids={ids:?} solids={}", solids.len());
    let mut local = LocalWorld::new(ids, 2);
    let spawn = local.spawn_point();
    println!("spawn={spawn:?} height={} chunks={}", height_at(0, 0), local.world.chunks.len());
    let mut player = Player::new(spawn, 0.0, 0.0);
    let solid = |x: i32, y: i32, z: i32| {
        let s = local.world.block_state(x, y, z);
        s != 0 && *solids.get(s as usize).unwrap_or(&true)
    };
    for _ in 0..120 { player.tick(1.0 / 60.0, &Default::default(), &solid); }
    println!("settled pos={:?} on_ground={}", player.position, player.on_ground);
    // Place a torch near spawn to verify the flood-filled block light.
    let torch = table.find_state("minecraft:torch", &[]).expect("torch");
    let (tx, tz) = (spawn[0].floor() as i32 + 2, spawn[2].floor() as i32 + 4);
    let ty = (0..120).rev().find(|y| local.world.block_state(tx, *y, tz) != 0).map(|y| y + 1).unwrap_or(80);
    local.world.set_block_state(tx, ty, tz, torch);
    let props = |state: u32| -> (u8, u8) {
        if state == 0 { return (0, 0); }
        let solid = *solids.get(state as usize).unwrap_or(&true);
        xycl_game::light::block_light_props(table.block_name(state).unwrap_or("minecraft:air"), solid)
    };
    xycl_game::light::relight_region(&mut local.world, 0, 0, 2, &props);
    println!("torch at ({tx},{ty},{tz}) light={:?}", local.world.light_at(tx, ty, tz));
    println!("ground beside torch light={:?}", local.world.light_at(tx, ty - 1, tz));
    let meshes = build_world_mesh(&local.world, &mut models, &atlas);
    let total: usize = meshes.values().map(|m| m.vertex_count()).sum();
    println!("meshed {} chunks, {} verts", meshes.len(), total);
    let gpu = Gpu::new().expect("gpu");
    let mut renderer = WorldRenderer::new(&gpu, &atlas, wgpu::TextureFormat::Rgba8UnormSrgb);
    for (key, m) in &meshes {
        renderer.upload_chunk(&gpu, *key, m);
    }
    let sky_assets = Assets::open(Path::new(&jar)).expect("open client jar for sky");
    renderer.set_sky(&gpu, &sky_assets);
    renderer.upload_sky(&gpu, &xycl_render::mesh::build_sky_mesh(6000));
    let hand_geom = models.state_geometry(ids.dirt);
    renderer.upload_hand(&gpu, &xycl_render::mesh::build_hand_mesh(&hand_geom, &atlas));
    let icon_assets = Assets::open(Path::new(&jar)).expect("open client jar for icons");
    let icons = xycl_render::icons::IconAtlas::build(&icon_assets);
    renderer.set_icon_atlas(&gpu, &icons);
    if let Some(cell) = icons.cells.get("minecraft:diamond_sword").copied() {
        println!("hand item icon cell={cell:?}");
        renderer.upload_hand(&gpu, &[]);
        renderer.upload_hand_item(&gpu, &xycl_render::mesh::build_hand_item_mesh(cell, icons.width, icons.height, icons.cell));
    }
    let eye = player.eye_position();
    let yr = 25.0f64.to_radians();
    let pr = 40.0f64.to_radians();
    let dir = [-yr.sin() * pr.cos(), -pr.sin(), yr.cos() * pr.cos()];
    if let Some((hx, hy, hz, _)) = xycl_game::local::raycast(&local.world, eye, dir, 6.0) {
        println!("outline target=({hx},{hy},{hz})");
        renderer.upload_outline(&gpu, &xycl_render::mesh::build_block_outline([hx, hy, hz]));
    }
    let camera = Camera {
        eye: [eye[0] as f32, eye[1] as f32, eye[2] as f32],
        yaw_deg: 25.0,
        pitch_deg: 15.0,
        fov_y_deg: 70.0,
        aspect: 1280.0 / 720.0,
    };
    render_offscreen_png(&gpu, &renderer, &camera, xycl_render::gpu::sky_darken_for_time(6000), 1280, 720, &out).expect("render");
    println!("wrote {out}");

    // Second view from inside a carved cave so the tunnel and dim cave light can be checked.
    let mut cave = None;
    'search: for y in (-30..40).rev() {
        for z in -10..10 {
            for x in -10..10 {
                if local.world.block_state(x, y, z) == 0 && xycl_game::local::is_cave(x, y, z) && local.world.block_state(x, y, z + 1) == 0 {
                    cave = Some((x, y, z));
                    break 'search;
                }
            }
        }
    }
    if let Some((x, y, z)) = cave {
        renderer.upload_hand(&gpu, &[]);
        renderer.upload_outline(&gpu, &[]);
        let cave_cam = Camera { eye: [x as f32 + 0.5, y as f32 + 0.1, z as f32 + 0.5], yaw_deg: 0.0, pitch_deg: 0.0, fov_y_deg: 85.0, aspect: 1280.0 / 720.0 };
        let cave_out = out.replace("tmp_torch", "tmp_cave2");
        render_offscreen_png(&gpu, &renderer, &cave_cam, 0.25, 1280, 720, &cave_out).expect("render cave");
        println!("cave at ({x},{y},{z}) wrote {cave_out}");
    } else {
        println!("no cave found near spawn");
    }
}