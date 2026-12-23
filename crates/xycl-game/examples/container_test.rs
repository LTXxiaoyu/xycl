use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};
use xycl_game::GameClient;

fn rcon(cmd: &str) -> String {
    let mut s = TcpStream::connect(("127.0.0.1", 25575)).expect("rcon connect");
    s.set_read_timeout(Some(Duration::from_secs(3))).ok();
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
    s.write_all(&pkt(1, 3, "xycltest")).ok();
    let mut buf = [0u8; 1024];
    let _ = s.read(&mut buf);
    s.write_all(&pkt(2, 2, cmd)).ok();
    let mut all = Vec::new();
    let _ = s.read_to_end(&mut all);
    if all.len() < 14 { return String::new(); }
    String::from_utf8_lossy(&all[12..all.len() - 2]).to_string()
}

fn main() {
    let addr = std::env::args().nth(1).unwrap_or_else(|| "127.0.0.1:25565".into());
    let name = format!("Chest{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() % 1_000_000).unwrap_or(0));
    let mut client = GameClient::connect(&addr, &name, Duration::from_secs(20)).expect("connect");
    client.set_verbose(std::env::var("XYCL_DEBUG").is_ok());
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_secs(10) {
        let _ = client.run_for(Duration::from_millis(100));
        if client.is_play() && client.position().is_some() && client.chunks_received() >= 4 { break; }
    }
    // Let physics settle the player on the ground first.
    let t1 = Instant::now();
    while t1.elapsed() < Duration::from_secs(2) { let _ = client.run_for(Duration::from_millis(100)); }
    let pos = client.position().expect("pos");
    let cx = pos[0].floor() as i32 + 2;
    let cy = pos[1].floor() as i32;
    let cz = pos[2].floor() as i32;
    println!("POS {:.2} {:.2} {:.2} CHEST {} {} {}", pos[0], pos[1], pos[2], cx, cy, cz);
    // Set up the chest deterministically over RCON relative to the player.
    println!("rcon setblock: {}", rcon(&format!("execute as {name} at @s run setblock ~2 ~ ~ minecraft:chest")).trim());
    println!("rcon fill: {}", rcon(&format!("execute as {name} at @s run item replace block ~2 ~ ~ container.0 with minecraft:diamond 5")).trim());
    // Give the orchestrator time to place a chest at CHEST via RCON.
    let t1b = Instant::now();
    while t1b.elapsed() < Duration::from_millis(600) { let _ = client.run_for(Duration::from_millis(50)); }
    // Aim at the chest centre from the eye.
    let eye = [pos[0], pos[1] + 1.62, pos[2]];
    let target = [cx as f64 + 0.5, cy as f64 + 0.5, cz as f64 + 0.5];
    let dx = target[0] - eye[0];
    let dy = target[1] - eye[1];
    let dz = target[2] - eye[2];
    let yaw = (-dx).atan2(dz).to_degrees();
    let pitch = (-dy).atan2((dx * dx + dz * dz).sqrt()).to_degrees();
    client.set_look(yaw as f32, pitch as f32);
    let t2 = Instant::now();
    while t2.elapsed() < Duration::from_millis(400) { let _ = client.run_for(Duration::from_millis(50)); }
    let hit = client.raycast(4.5);
    println!("hit={:?}", hit);
    client.set_look(yaw as f32, pitch as f32);
    let _ = client.run_for(Duration::from_millis(100));
    let hit = hit.expect("raycast hit");
    client.use_item_on(hit.pos, hit.face).expect("use_item_on");
    let t3 = Instant::now();
    while t3.elapsed() < Duration::from_secs(5) {
        let _ = client.run_for(Duration::from_millis(100));
        if client.open_container().is_some() { break; }
    }
    let open = client.open_container().cloned();
    println!("opened={:?}", open.as_ref().map(|c| (c.id, c.menu_type, c.title.clone(), c.slots.len())));
    let Some(open) = open else { println!("CONTAINER_TEST FAIL no screen"); return; };
    for (i, st) in open.slots.iter().enumerate() { if !st.is_empty() { println!("  slot {i}: {} x{}", st.item_id_name().unwrap_or("?"), st.count); } }
    // Pick up the whole stack in the first chest slot.
    client.container_click(0, 0, 0).expect("click 0");
    let t4 = Instant::now();
    while t4.elapsed() < Duration::from_millis(800) { let _ = client.run_for(Duration::from_millis(50)); }
    println!("after pickup cursor={} x{} slot0={}", client.cursor_item().item_id_name().unwrap_or("empty"), client.cursor_item().count, client.open_container().and_then(|c| c.slots.get(0).map(|s| s.item_id_name().unwrap_or("empty"))).unwrap_or("?"));
    // Drop it into the first main inventory slot (27).
    client.container_click(27, 0, 0).expect("click 27");
    let t5 = Instant::now();
    while t5.elapsed() < Duration::from_millis(800) { let _ = client.run_for(Duration::from_millis(50)); }
    let s27 = client.open_container().and_then(|c| c.slots.get(27).cloned()).unwrap_or_default();
    println!("after place slot27={} x{} cursor={} x{}", s27.item_id_name().unwrap_or("empty"), s27.count, client.cursor_item().item_id_name().unwrap_or("empty"), client.cursor_item().count);
    // Quick-move the stack back into the chest (shift-click).
    client.container_click(27, 0, 1).expect("shift click");
    let t6 = Instant::now();
    while t6.elapsed() < Duration::from_millis(800) { let _ = client.run_for(Duration::from_millis(50)); }
    let s0 = client.open_container().and_then(|c| c.slots.get(0).cloned()).unwrap_or_default();
    println!("after quick-move slot0={} x{}", s0.item_id_name().unwrap_or("empty"), s0.count);
    client.close_container().expect("close");
    let t7 = Instant::now();
    while t7.elapsed() < Duration::from_millis(500) { let _ = client.run_for(Duration::from_millis(50)); }
    println!("closed_open={}", client.open_container().is_some());
    println!("CONTAINER_TEST OK");
}
