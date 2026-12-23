//! Render only the celestial sky (sun/moon) offscreen to verify UVs and blending.
use std::path::Path;
use xycl_render::assets::Assets;
use xycl_render::atlas::Atlas;
use xycl_render::gpu::{render_offscreen_png, sky_darken_for_time, Gpu, WorldRenderer};
use xycl_render::math::Camera;
use xycl_render::mesh::build_sky_mesh;

fn main() {
    let jar = std::env::args().nth(1).unwrap_or_else(|| "D:\\启动器工作区\\minecraft-26.4\\client.jar".into());
    let out = std::env::args().nth(2).unwrap_or_else(|| "D:\\启动器工作区\\xycl\\tmp_sky.png".into());
    let time: i64 = std::env::args().nth(3).and_then(|s| s.parse().ok()).unwrap_or(6000);
    let assets = Assets::open(Path::new(&jar)).expect("open jar");
    let atlas = Atlas::build(&assets);
    let gpu = Gpu::new().expect("gpu");
    let mut renderer = WorldRenderer::new(&gpu, &atlas, wgpu::TextureFormat::Rgba8UnormSrgb);
    renderer.set_sky(&gpu, &assets);
    renderer.upload_sky(&gpu, &build_sky_mesh(time));
    let camera = Camera { eye: [0.0, 0.0, 0.0], yaw_deg: 0.0, pitch_deg: -55.0, fov_y_deg: 70.0, aspect: 1280.0 / 720.0 };
    render_offscreen_png(&gpu, &renderer, &camera, sky_darken_for_time(time), 1280, 720, &out).expect("render");
    println!("sky time={time} wrote {out}");
}