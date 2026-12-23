use std::collections::HashMap;
use std::path::Path;
use xycl_game::local::{height_at, LocalWorld, TerrainIds};
use xycl_render::assets::Assets;
use xycl_render::atlas::Atlas;
use xycl_render::mesh::{build_chunks_mesh, build_world_mesh};
use xycl_render::models::BlockModels;

fn main() {
    let jar = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "D:\\启动器工作区\\minecraft-26.4\\client.jar".into());
    let assets = Assets::open(Path::new(&jar)).expect("assets");
    let atlas = Atlas::build(&assets);
    let mut models = BlockModels::new(assets);
    let ids = TerrainIds { stone: 1, dirt: 10, grass: 9, sand: 121, log: 140, leaves: 270, water: 89, snow: 8, gravel: 11 };
    let mut local = LocalWorld::new(ids, 1);
    let mut cache = HashMap::new();
    let coords: Vec<(i32, i32)> = local.world.chunks.keys().copied().collect();
    let meshes = build_chunks_mesh(&local.world, &coords, &mut models, &atlas, &mut cache);
    let _ = local.world.take_dirty();
    let y = height_at(3, 3) + 2;
    assert!(local.world.set_block_state(3, y, 3, ids.stone));
    let dirty = local.world.take_dirty();
    println!("dirty after interior edit: {dirty:?}");
    assert_eq!(dirty, vec![(0, 0)]);
    let rebuilt = build_chunks_mesh(&local.world, &dirty, &mut models, &atlas, &mut cache);
    let full = build_world_mesh(&local.world, &mut models, &atlas);
    let a = &rebuilt[&(0, 0)];
    let b = &full[&(0, 0)];
    assert_eq!(a.opaque.len(), b.opaque.len());
    assert_eq!(a.translucent.len(), b.translucent.len());
    for (x, y) in a.opaque.iter().zip(b.opaque.iter()) {
        assert_eq!(x.pos, y.pos);
        assert_eq!(x.uv, y.uv);
        assert_eq!(x.color, y.color);
        assert_eq!(x.light, y.light);
    }
    assert_eq!(meshes.len(), coords.len());
    println!(
        "INCREMENTAL OK chunks={} dirty={} vertices={}",
        meshes.len(),
        dirty.len(),
        a.vertex_count()
    );
}

