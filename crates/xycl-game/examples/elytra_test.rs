use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};
use xycl_game::{GameClient, PlayerInput};

fn rcon(cmd: &str) -> String {
    let mut s = TcpStream::connect(("127.0.0.1", 25575)).expect("rcon connect");
    s.set_read_timeout(Some(Duration::from_millis(1500))).ok();
    let pkt = |id: i32, kind: i32, body: &str| -> Vec<u8> {
        let mut data = Vec::new();
        data.extend_from_slice(&id.to_le_bytes());
        data.extend_from_slice(&kind.to_le_bytes());
        data.extend_from_slice(body.as_bytes());
        data.push(0); data.push(0);
        let mut out = (data.len() as i32).to_le_bytes().to_vec();
        out.extend_from_slice(&data);
        out
    };
    let recv = |s: &mut TcpStream| -> Vec<u8> {
        let mut all = Vec::new();
        let mut head = [0u8; 4];
        if s.read_exact(&mut head).is_err() { return all; }
        let len = i32::from_le_bytes(head) as usize;
        if len > 65536 { return all; }
        all.resize(4 + len, 0);
        all[..4].copy_from_slice(&head);
        let _ = s.read_exact(&mut all[4..]);
        all
    };
    s.write_all(&pkt(1, 3, "xycltest")).ok();
    let _ = recv(&mut s);
    s.write_all(&pkt(2, 2, cmd)).ok();
    let all = recv(&mut s);
    if all.len() < 14 { return String::new(); }
    String::from_utf8_lossy(&all[12..all.len() - 2]).to_string()
}

fn run_for(c: &mut GameClient, ms: u64) {
    let t = Instant::now();
    while t.elapsed() < Duration::from_millis(ms) { let _ = c.run_for(Duration::from_millis(50)); }
}

fn wait_until(c: &mut GameClient, ms: u64, mut pred: impl FnMut(&GameClient) -> bool) -> bool {
    let t = Instant::now();
    while t.elapsed() < Duration::from_millis(ms) {
        if pred(c) { return true; }
        let _ = c.run_for(Duration::from_millis(50));
    }
    pred(c)
}

fn main() -> Result<(), String> {
    let addr = std::env::args().nth(1).unwrap_or_else(|| "127.0.0.1:25565".into());
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() % 1_000_000).unwrap_or(0);
    let name = format!("ElytraT{stamp}");
    let mut client = GameClient::connect(&addr, &name, Duration::from_secs(20)).map_err(|e| e.to_string())?;
    run_for(&mut client, 1500);
    if !client.is_play() { return Err("not in play state".into()); }
    println!("op: {}", rcon(&format!("op {name}")));
    println!("difficulty: {}", rcon("difficulty peaceful"));
    println!("gamemode: {}", rcon(&format!("gamemode survival {name}")));
    println!("elytra: {}", rcon(&format!("item replace entity {name} armor.chest with minecraft:elytra")));
    if !wait_until(&mut client, 5000, |c| c.elytra_glidable()) {
        return Err(format!("elytra not equipped in slot 37: {:?}", client.inventory_item(37)));
    }
    println!("tp: {}", rcon(&format!("tp {name} 0 120 0")));
    if !wait_until(&mut client, 5000, |c| c.player().position[1] > 100.0) {
        return Err(format!("teleport not received: {:?}", client.player().position));
    }
    run_for(&mut client, 150);
    client.set_input(PlayerInput { jump: true, ..Default::default() });
    run_for(&mut client, 70);
    client.set_input(PlayerInput::default());
    run_for(&mut client, 70);
    client.set_input(PlayerInput { jump: true, ..Default::default() });
    run_for(&mut client, 70);
    client.set_input(PlayerInput::default());
    if !wait_until(&mut client, 1000, |c| c.is_fall_flying()) {
        return Err("double-tap did not start fall flying".into());
    }
    run_for(&mut client, 200);
    println!("server fall flying: {}", rcon(&format!("data get entity {name} FallFlying")));
    client.set_look(0.0, 30.0);
    run_for(&mut client, 1500);
    let p = client.player();
    let speed = (p.velocity[0] * p.velocity[0] + p.velocity[2] * p.velocity[2]).sqrt();
    println!("glide pos={:?} vel={:?} speed={speed:.2} on_ground={} flying={}", p.position, p.velocity, p.on_ground, client.is_fall_flying());
    if !client.is_fall_flying() || speed < 2.0 {
        return Err(format!("glide did not gain forward speed: {speed:.2}"));
    }
    println!("rocket: {}", rcon(&format!("item replace entity {name} weapon.mainhand with minecraft:firework_rocket[minecraft:fireworks={{flight_duration:2,explosions:[]}}] 16")));
    if !wait_until(&mut client, 5000, |c| c.held_item().and_then(|s| s.item_id_name()) == Some("minecraft:firework_rocket")) {
        return Err(format!("rocket not in main hand: {:?}", client.held_item()));
    }
    let before = client.player().velocity;
    client.use_item().map_err(|e| e.to_string())?;
    run_for(&mut client, 200);
    let after = client.player().velocity;
    let speed_after = (after[0] * after[0] + after[2] * after[2]).sqrt();
    let speed_before = (before[0] * before[0] + before[2] * before[2]).sqrt();
    println!("rocket boost speed {speed_before:.2} -> {speed_after:.2} vel={after:?} held={:?}", client.held_item().map(|s| (s.item_id_name(), s.count)));
    if speed_after < speed_before + 5.0 {
        return Err(format!("rocket boost not predicted: {speed_before:.2} -> {speed_after:.2}"));
    }
    if !wait_until(&mut client, 2000, |c| c.held_item().is_some_and(|s| s.count == 15)) {
        println!("warning: server did not reflect rocket consumption: {:?}", client.held_item().map(|s| (s.item_id_name(), s.count)));
    }
    println!("remove elytra: {}", rcon(&format!("item replace entity {name} armor.chest with minecraft:air")));
    if !wait_until(&mut client, 5000, |c| !c.is_fall_flying()) {
        return Err("fall flying did not stop after elytra removal".into());
    }
    println!("ELYTRA_ONLINE_OK");
    Ok(())
}
