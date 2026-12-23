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
    let name = format!("Equip{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() % 1_000_000).unwrap_or(0));
    let mut client = GameClient::connect(&addr, &name, Duration::from_secs(20)).expect("connect");
    client.set_verbose(false);
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_secs(10) {
        let _ = client.run_for(Duration::from_millis(100));
        if client.is_play() && client.position().is_some() && client.chunks_received() >= 4 { break; }
    }
    let t1 = Instant::now();
    while t1.elapsed() < Duration::from_secs(2) { if let Err(e) = client.run_for(Duration::from_millis(100)) { println!("settle error: {e}"); break; } }
    println!("POS {:?} chunks={} dim={:?}", client.position(), client.chunks_received(), client.dimension());
    let reply = rcon(&format!("execute as {name} at @s run summon minecraft:zombie ~ ~1 ~3 {{HandItems:[{{id:\"minecraft:diamond_sword\",count:1}},{{id:\"minecraft:shield\",count:1}}],ArmorItems:[{{id:\"minecraft:iron_boots\",count:1}},{{}},{{}},{{}},{{}}]}}"));
    println!("summon: {}", reply.trim());
    let mut found = None;
    let t2 = Instant::now();
    while t2.elapsed() < Duration::from_secs(8) {
        if let Err(e) = client.run_for(Duration::from_millis(100)) { println!("run error: {e}"); break; }
        for e in client.entities().values() {
            let kind = client.entity_type_name(e.kind as u32).or_else(|| xycl_game::builtin::entity_type_name(e.kind as u32));
            if matches!(kind, Some("minecraft:zombie" | "minecraft:skeleton")) && e.equipment.iter().any(|s| s.is_some()) {
                found = Some((e.id, e.equipment));
                break;
            }
        }
        if found.is_some() { break; }
    }
    match found {
        Some((id, equipment)) => println!("EQUIPMENT_TEST OK id={id} equipment={equipment:?}"),
        None => {
            let mut hist = std::collections::BTreeMap::new();
            for e in client.entities().values() {
                let name = client.entity_type_name(e.kind as u32).or_else(|| xycl_game::builtin::entity_type_name(e.kind as u32));
                *hist.entry(format!("{:?}", name)).or_insert(0usize) += 1;
                if e.equipment.iter().any(|s| s.is_some()) { println!("entity {} {:?} equipment={:?}", e.id, name, e.equipment); }
            }
            let mut kinds: Vec<_> = hist.into_iter().collect(); kinds.sort_by(|a,b| b.1.cmp(&a.1));
            println!("EQUIPMENT_TEST FAILED entities={} kinds={:?}", client.entities().len(), &kinds[..kinds.len().min(12)]);
        }
    }
}