//! Isolated world-border wall render against the sky.
use std::path::Path;
use xycl_render::assets::Assets;
use xycl_render::atlas::Atlas;
use xycl_render::gpu::{render_offscreen_png, Gpu, WorldRenderer};
use xycl_render::math::Camera;
use xycl_render::mesh::build_border_mesh;

fn main() {
    let jar = std::env::args().nth(1).unwrap_or_else(|| "D:\\启动器工作区\\minecraft-26.4\\client.jar".into());
    let out = std::env::args().nth(2).unwrap_or_else(|| "D:\\启动器工作区\\xycl\\tmp_border.png".into());
    let assets = Assets::open(Path::new(&jar)).expect("open jar");
    let atlas = Atlas::build(&assets);
    let gpu = Gpu::new().expect("gpu");
    let mut renderer = WorldRenderer::new(&gpu, &atlas, wgpu::TextureFormat::Rgba8UnormSrgb);
    let verts = build_border_mesh(0.0, 0.0, 20.0, [0.0, 80.0, 0.0], 256.0);
    println!("border verts={} sample={:?}", verts.len(), verts.first().map(|v| (v.pos, v.color)));
    renderer.upload_border(&gpu, &verts);
    let camera = Camera { eye: [0.0, 80.0, 0.0], yaw_deg: 0.0, pitch_deg: 0.0, fov_y_deg: 70.0, aspect: 1280.0 / 720.0 };
    render_offscreen_png(&gpu, &renderer, &camera, 1.0, 1280, 720, &out).expect("render");
    println!("wrote {out}");
}