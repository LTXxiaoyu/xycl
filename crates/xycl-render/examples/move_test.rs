//! Smoke test: connect to a local server, wait for spawn, walk forward 2s, verify movement and ground collision.
use std::time::{Duration, Instant};
use xycl_game::{GameClient, PlayerInput};
use xycl_render::assets::Assets;
use xycl_render::atlas::Atlas;
use xycl_render::models::BlockModels;

fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let jar = args.next().unwrap_or_else(|| r"D:\启动器工作区\minecraft-26.4\client.jar".to_string());
    let addr = args.next().unwrap_or_else(|| "127.0.0.1:25565".to_string());
    let assets = Assets::open(std::path::Path::new(&jar)).map_err(|e| e.to_string())?;
    let _atlas = Atlas::build(&assets);
    let mut models = BlockModels::new(assets);
    let mut client = GameClient::connect(&addr, "Mover", Duration::from_secs(20)).map_err(|e| e.to_string())?;
    client.set_verbose(true);
    let solid_table = models.collision_table();
    client.set_solid_states(solid_table);
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        client.run_for(Duration::from_millis(100)).map_err(|e| e.to_string())?;
        if client.position().is_some() && client.chunks_received() >= 1 && client.player().on_ground { break; }
        if Instant::now() > deadline { break; }
    }
    let p0 = client.player().position;
    println!("spawn pos={p0:?} on_ground={} chunks={} yaw={} pitch={}", client.player().on_ground, client.chunks_received(), client.look().0, client.look().1);
    client.set_look(0.0, 0.0);
    client.set_input(PlayerInput { forward: true, ..Default::default() });
    for _ in 0..20 { client.run_for(Duration::from_millis(100)).map_err(|e| e.to_string())?; }
    let p1 = client.player().position;
    println!("walked pos={p1:?} on_ground={} delta=({:.2},{:.2},{:.2})", client.player().on_ground, p1[0]-p0[0], p1[1]-p0[1], p1[2]-p0[2]);
    client.set_input(PlayerInput::default());
    for _ in 0..10 { client.run_for(Duration::from_millis(100)).map_err(|e| e.to_string())?; }
    let p2 = client.player().position;
    println!("stopped pos={p2:?} on_ground={} still_connected={}", client.player().on_ground, client.is_play());
    client.set_input(PlayerInput { jump: true, ..Default::default() });
    client.run_for(Duration::from_millis(200)).map_err(|e| e.to_string())?;
    println!("after jump press y={:.2} on_ground={}", client.player().position[1], client.player().on_ground);
    Ok(())
}
