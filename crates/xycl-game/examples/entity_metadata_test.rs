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

fn kind_is(kind: i32, name: &str) -> bool {
    xycl_game::builtin::entity_type_name(kind as u32) == Some(name)
}

fn main() -> Result<(), String> {
    let addr = std::env::args().nth(1).unwrap_or_else(|| "127.0.0.1:25565".into());
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() % 1_000_000).unwrap_or(0);
    let name = format!("MetaTest{stamp}");
    let mut client = GameClient::connect(&addr, &name, Duration::from_secs(20)).map_err(|e| e.to_string())?;
    run_for(&mut client, 1500);
    if !client.is_play() { return Err("not in play state".into()); }
    println!("op: {}", rcon(&format!("op {name}")));
    println!("difficulty: {}", rcon("difficulty normal"));
    let _ = rcon("kill @e[tag=xyclmeta]");
    let pos = client.player().position;
    let (x, y, z) = (pos[0] + 2.5, pos[1], pos[2] + 2.5);
    for (entity, nbt) in [
        ("minecraft:sheep", "{Color:11b,Tags:[\"xyclmeta\"]}"),
        ("minecraft:slime", "{Size:3,Tags:[\"xyclmeta\"]}"),
        ("minecraft:zombie", "{IsBaby:1b,Tags:[\"xyclmeta\"]}"),
    ] {
        println!("summon {entity}: {}", rcon(&format!("summon {entity} {x:.2} {y:.2} {z:.2} {nbt}")));
    }
    let got = wait_until(&mut client, 6000, |c| {
        let ents: Vec<_> = c.entities().values().collect();
        let sheep = ents.iter().any(|e| kind_is(e.kind, "minecraft:sheep") && e.sheep_wool == Some(11));
        // NBT Size 3 becomes internal size 4 (Slime.setSize(NBT Size + 1)).
        let slime = ents.iter().any(|e| kind_is(e.kind, "minecraft:slime") && e.slime_size == Some(4));
        let baby = ents.iter().any(|e| kind_is(e.kind, "minecraft:zombie") && e.baby);
        sheep && slime && baby
    });
    for e in client.entities().values() {
        let k = xycl_game::builtin::entity_type_name(e.kind as u32).unwrap_or("?");
        if k == "minecraft:sheep" || k == "minecraft:slime" || k == "minecraft:zombie" {
            println!("{k}: wool={:?} size={:?} baby={} pos={:?}", e.sheep_wool, e.slime_size, e.baby, e.pos);
        }
    }
    let _ = rcon("kill @e[tag=xyclmeta]");
    let _ = rcon("difficulty peaceful");
    if !got { return Err("entity metadata not decoded".into()); }
    println!("ENTITY_META_OK");
    Ok(())
}