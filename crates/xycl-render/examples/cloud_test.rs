//! Offscreen render of the tiled cloud layer against the clear sky.
use std::path::Path;
use xycl_render::assets::Assets;
use xycl_render::atlas::Atlas;
use xycl_render::gpu::{render_offscreen_png, Gpu, WorldRenderer};
use xycl_render::math::Camera;
use xycl_render::mesh::build_cloud_mesh;

fn main() {
    let jar = std::env::args().nth(1).unwrap_or_else(|| "D:\\启动器工作区\\minecraft-26.4\\client.jar".into());
    let out = std::env::args().nth(2).unwrap_or_else(|| "D:\\启动器工作区\\xycl\\tmp_clouds.png".into());
    let assets = Assets::open(Path::new(&jar)).expect("open jar");
    let atlas = Atlas::build(&assets);
    let png = assets.read("assets/minecraft/textures/environment/clouds.png").expect("clouds.png");
    let gpu = Gpu::new().expect("gpu");
    let mut renderer = WorldRenderer::new(&gpu, &atlas, wgpu::TextureFormat::Rgba8UnormSrgb);
    assert!(renderer.set_clouds_from_png(&gpu, &png), "decode clouds.png");
    renderer.set_fog(400.0, 1200.0);
    renderer.upload_clouds(&gpu, &build_cloud_mesh([0.0, 80.0, 0.0], 0.0));
    let camera = Camera { eye: [0.0, 80.0, 0.0], yaw_deg: 30.0, pitch_deg: -30.0, fov_y_deg: 70.0, aspect: 1280.0 / 720.0 };
    render_offscreen_png(&gpu, &renderer, &camera, 1.0, 1280, 720, &out).expect("render");
    println!("wrote {out}");
}