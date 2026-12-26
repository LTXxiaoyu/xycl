use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};
use xycl_game::GameClient;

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

fn count(c: &GameClient, slot: i32) -> i32 {
    c.inventory_item(slot).map(|s| s.count).unwrap_or(0)
}

fn main() -> Result<(), String> {
    let addr = std::env::args().nth(1).unwrap_or_else(|| "127.0.0.1:25565".into());
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() % 1_000_000).unwrap_or(0);
    let name = format!("DropTest{stamp}");
    let mut client = GameClient::connect(&addr, &name, Duration::from_secs(20)).map_err(|e| e.to_string())?;
    run_for(&mut client, 1500);
    if !client.is_play() { return Err("not in play state".into()); }
    println!("op: {}", rcon(&format!("op {name}")));
    println!("difficulty: {}", rcon("difficulty peaceful"));
    println!("gamemode: {}", rcon(&format!("gamemode survival {name}")));
    println!("clear: {}", rcon(&format!("clear {name}")));
    println!("give dirt: {}", rcon(&format!("give {name} minecraft:dirt 10")));
    println!("give stone: {}", rcon(&format!("give {name} minecraft:stone 3")));
    if !wait_until(&mut client, 5000, |c| count(c, 0) == 10 && count(c, 1) == 3) {
        return Err(format!("inventory not delivered: slot0={} slot1={}", count(&client, 0), count(&client, 1)));
    }
    println!("inventory delivered: slot0={} slot1={}", count(&client, 0), count(&client, 1));
    client.select_hotbar(0).map_err(|e| e.to_string())?;
    client.drop_item(false).map_err(|e| e.to_string())?;
    if !wait_until(&mut client, 5000, |c| count(c, 0) == 9) {
        return Err(format!("single drop not reflected: slot0={}", count(&client, 0)));
    }
    println!("after one drop: slot0={} slot1={}", count(&client, 0), count(&client, 1));
    client.drop_item(true).map_err(|e| e.to_string())?;
    if !wait_until(&mut client, 5000, |c| count(c, 0) == 0) {
        return Err(format!("stack drop not reflected: slot0={}", count(&client, 0)));
    }
    println!("after stack drop: slot0={} slot1={}", count(&client, 0), count(&client, 1));
    client.select_hotbar(1).map_err(|e| e.to_string())?;
    client.drop_item(false).map_err(|e| e.to_string())?;
    if !wait_until(&mut client, 5000, |c| count(c, 1) == 2) {
        return Err(format!("second slot drop not reflected: slot1={}", count(&client, 1)));
    }
    client.drop_item(true).map_err(|e| e.to_string())?;
    if !wait_until(&mut client, 5000, |c| count(c, 1) == 0) {
        return Err(format!("second stack drop not reflected: slot1={}", count(&client, 1)));
    }
    println!("after second slot: slot0={} slot1={}", count(&client, 0), count(&client, 1));
    println!("DROPS_OK");
    Ok(())
}
