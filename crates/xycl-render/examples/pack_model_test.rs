//! Verify that a resource pack blockstate/model JSON overrides baked block models.
use std::io::Write;
use std::path::Path;
use xycl_render::assets::Assets;
use xycl_render::blockstate::BlockStateTable;
use xycl_render::models::BlockModels;

fn main() {
    let jar = std::env::args().nth(1).unwrap_or_else(|| "D:\\启动器工作区\\minecraft-26.4\\client.jar".into());
    let table = BlockStateTable::load();
    let dirt = table.find_state("minecraft:dirt", &[]).expect("dirt state");
    let gold = table.find_state("minecraft:gold_block", &[]).expect("gold state");
    let mut base = BlockModels::new(Assets::open(Path::new(&jar)).expect("open jar"));
    let dirt_tex = base.state_geometry(dirt).quads[0].texture.clone();
    let gold_tex = base.state_geometry(gold).quads[0].texture.clone();
    assert_ne!(dirt_tex, gold_tex, "baseline textures should differ");
    // Build a tiny resource pack overriding dirt's blockstate to the gold block model.
    let pack_path = std::env::temp_dir().join("xycl_pack_model_test.zip");
    {
        let file = std::fs::File::create(&pack_path).expect("create pack");
        let mut zip = zip::ZipWriter::new(file);
        let opts = zip::write::SimpleFileOptions::default();
        zip.start_file("assets/minecraft/blockstates/dirt.json", opts).expect("start");
        zip.write_all(br#"{"variants":{"":{"model":"minecraft:block/gold_block"}}}"#).expect("write");
        zip.finish().expect("finish zip");
    }
    let mut assets = Assets::open(Path::new(&jar)).expect("open jar");
    let n = assets.add_pack(&pack_path).expect("add pack");
    println!("pack entries={n}");
    let mut patched = BlockModels::new(assets);
    let dirt_tex_after = patched.state_geometry(dirt).quads[0].texture.clone();
    println!("dirt texture: {dirt_tex} -> {dirt_tex_after} (gold={gold_tex})");
    assert_eq!(dirt_tex_after, gold_tex, "pack blockstate override should use gold_block model");
    println!("PACK_MODEL_TEST OK");
}