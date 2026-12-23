//! Build the item icon atlas from the client jar and write PNG + JSON to a directory.
use std::path::Path;
use xycl_render::assets::Assets;
use xycl_render::icons::IconAtlas;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let jar = args.get(1).cloned().unwrap_or_else(|| "D:\\启动器工作区\\minecraft-26.4\\client.jar".into());
    let dir = args.get(2).cloned().unwrap_or_else(|| "D:\\启动器工作区\\xycl".into());
    let assets = Assets::open(Path::new(&jar)).expect("open client jar");
    let t0 = std::time::Instant::now();
    let icons = IconAtlas::build(&assets);
    icons.write_all(&dir).expect("write icons");
    println!("items={} loaded={} atlas={}x{} in {:?}", icons.icon_count(), icons.loaded, icons.width, icons.height, t0.elapsed());
}
