use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};
use xycl_game::debug::{DebugValue, SUB_NEIGHBOR_UPDATES, SUB_POIS};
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

fn main() -> Result<(), String> {
    let addr = std::env::args().nth(1).unwrap_or_else(|| "127.0.0.1:25565".into());
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() % 1_000_000).unwrap_or(0);
    let name = format!("DbgTest{stamp}");
    let mut client = GameClient::connect(&addr, &name, Duration::from_secs(20)).map_err(|e| e.to_string())?;
    run_for(&mut client, 1500);
    if !client.is_play() { return Err("not in play state".into()); }
    println!("op: {}", rcon(&format!("op {name}")));
    println!("difficulty: {}", rcon("difficulty peaceful"));
    let pos = client.player().position;
    let bx = pos[0].floor() as i32 + 3;
    let by = pos[1].floor() as i32 + 3;
    let bz = pos[2].floor() as i32;
    client.request_debug_subscriptions(&[SUB_POIS, SUB_NEIGHBOR_UPDATES]).map_err(|e| e.to_string())?;
    run_for(&mut client, 400);
    println!("setblock: {}", rcon(&format!("setblock {bx} {by} {bz} composter replace")));
    let target = [bx, by, bz];
    let got_poi = wait_until(&mut client, 6000, |c| {
        c.debug_blocks().get(&target).is_some_and(|u| u.subscription == SUB_POIS && matches!(u.value, Some(DebugValue::Poi(_))))
    });
    let updates = client.debug_update_count();
    let events = client.debug_event_count();
    let neighbor = client.debug_blocks().values().filter(|u| u.subscription == SUB_NEIGHBOR_UPDATES).count();
    println!("poi at {target:?}: {got_poi} updates={updates} events={events} neighbor_blocks={neighbor}");
    if let Some(u) = client.debug_blocks().get(&target) { println!("value: {:?}", u.value); }
    let _ = rcon(&format!("setblock {bx} {by} {bz} air replace"));
    if !got_poi { return Err("no POI debug update for placed composter".into()); }
    println!("DEBUG_OK");
    Ok(())
}
