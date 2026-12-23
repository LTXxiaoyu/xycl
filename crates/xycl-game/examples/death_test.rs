use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;
use xycl_game::GameClient;

fn rcon(cmd: &str) -> String {
    let mut s = TcpStream::connect("127.0.0.1:25575").expect("rcon connect");
    let mut send = |ty: i32, id: i32, payload: &str| {
        let mut body = Vec::new();
        body.extend_from_slice(&id.to_le_bytes());
        body.extend_from_slice(&ty.to_le_bytes());
        body.extend_from_slice(payload.as_bytes());
        body.push(0);
        body.push(0);
        let mut pkt = (body.len() as i32).to_le_bytes().to_vec();
        pkt.extend_from_slice(&body);
        s.write_all(&pkt).unwrap();
        let mut len = [0u8; 4];
        s.read_exact(&mut len).unwrap();
        let n = i32::from_le_bytes(len) as usize;
        let mut buf = vec![0u8; n];
        s.read_exact(&mut buf).unwrap();
        String::from_utf8_lossy(&buf[8..buf.len().saturating_sub(2)]).to_string()
    };
    let auth = send(3, 1, "xycltest");
    if auth.contains("failed") { panic!("rcon auth failed: {auth}"); }
    let resp = send(2, 2, cmd);
    std::thread::sleep(Duration::from_millis(150));
    resp
}

fn main() {
    let mut c = GameClient::connect("127.0.0.1:25565", "DeathTest", Duration::from_secs(15)).expect("connect");
    c.set_verbose(false);
    for _ in 0..10 { let _ = c.run_for(Duration::from_millis(150)); }
    let pos_before = c.position();
    println!("rcon gamemode: {}", rcon("gamemode survival DeathTest"));
    println!("rcon kill: {}", rcon("kill DeathTest"));
    let mut saw_death = false;
    let mut msg = String::new();
    for _ in 0..30 {
        let _ = c.run_for(Duration::from_millis(100));
        if let Some(m) = c.death_message() { saw_death = true; msg = m.to_string(); break; }
    }
    println!("death seen={} msg={:?} health={}", saw_death, msg, c.health());
    assert!(saw_death, "no death message");
    let _ = c.run_for(Duration::from_millis(300));
    c.respawn().expect("respawn send");
    let mut spawned = false;
    for _ in 0..60 {
        let _ = c.run_for(Duration::from_millis(150));
        if c.death_message().is_none() && c.position().is_some() { spawned = true; break; }
    }
    println!("respawned={} health={} pos={:?} (before {:?}) chunks={} dead={}", spawned, c.health(), c.position(), pos_before, c.chunks_received(), c.is_dead());
    assert!(spawned && !c.is_dead() && c.health() > 0.0, "respawn failed");
    let _ = c.run_for(Duration::from_millis(600));
    println!("after respawn: pos={:?} chunks={} health={}", c.position(), c.chunks_received(), c.health());
    println!("DEATH_TEST OK");
}
