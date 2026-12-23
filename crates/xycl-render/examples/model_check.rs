use std::collections::HashMap;
use std::path::Path;
use std::time::Instant;
use xycl_render::assets::Assets;
use xycl_render::atlas::Atlas;
use xycl_render::blockstate::BlockStateTable;
use xycl_render::models::BlockModels;

fn main() {
    let jar = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "D:\\启动器工作区\\minecraft-26.4\\client.jar".to_string());
    let assets = Assets::open(Path::new(&jar)).expect("open client jar");
    let t0 = Instant::now();
    let atlas = Atlas::build(&assets);
    println!("atlas: textures={} in {:?}", atlas.texture_count(), t0.elapsed());
    let t1 = Instant::now();
    let table = BlockStateTable::load();
    let mut models = BlockModels::new(assets);
    let mut missing = 0u32;
    let mut empty = 0u32;
    let mut total_quads = 0usize;
    let mut occluders = 0u32;
    let mut missing_by_block: HashMap<&'static str, u32> = HashMap::new();
    let mut missing_tex_names: HashMap<String, u32> = HashMap::new();
    for id in 0..table.len() as u32 {
        let g = models.state_geometry(id);
        total_quads += g.quads.len();
        if g.quads.is_empty() {
            empty += 1;
        }
        if g.occluder {
            occluders += 1;
        }
        let mut had_missing = false;
        for q in &g.quads {
            if q.texture.contains("missingno") {
                had_missing = true;
            } else {
                *missing_tex_names.entry(q.texture.clone()).or_default() += 1;
            }
        }
        if had_missing {
            missing += 1;
            if let Some(name) = table.block_name(id) {
                *missing_by_block.entry(name).or_default() += 1;
            }
        }
    }
    println!(
        "states={} quads={} empty={} missing_tex={} occluders={} in {:?}",
        table.len(), total_quads, empty, missing, occluders, t1.elapsed()
    );
    let mut top: Vec<(&str, u32)> = missing_by_block.into_iter().collect();
    top.sort_by(|a, b| b.1.cmp(&a.1));
    println!("missing blocks: {:?}", &top[..top.len().min(40)]);
    println!("resolved texture ids={}", missing_tex_names.len());
    for name in [
        "minecraft:stone", "minecraft:grass_block", "minecraft:oak_log", "minecraft:oak_leaves",
        "minecraft:water", "minecraft:dirt", "minecraft:oak_planks", "minecraft:short_grass",
    ] {
        if let Some(id) = (0..table.len() as u32).find(|i| table.block_name(*i) == Some(name)) {
            let g = models.state_geometry(id);
            println!(
                "{name}: state={id} quads={} occluder={} translucent={} tex0={:?}",
                g.quads.len(), g.occluder, g.translucent,
                g.quads.first().map(|q| q.texture.as_str())
            );
        }
    }
}
