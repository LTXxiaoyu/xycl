//! Verify 26.4 title/subtitle/action bar packets against a local offline server.
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;
use xycl_game::GameClient;

fn rcon(cmd: &str) -> String {
    let mut last = String::new();
    for _ in 0..3 {
        match rcon_once(cmd) {
            Ok(out) => return out,
            Err(e) => { last = format!("rcon failed: {e}"); std::thread::sleep(Duration::from_millis(200)); }
        }
    }
    last
}

fn rcon_once(cmd: &str) -> Result<String, String> {
    let mut stream = TcpStream::connect("127.0.0.1:25575").expect("rcon connect");
    stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let mut send = |id: i32, kind: i32, body: &str| -> Result<String, String> {
        let payload = { let mut v = Vec::new(); v.extend_from_slice(&id.to_le_bytes()); v.extend_from_slice(&kind.to_le_bytes()); v.extend_from_slice(body.as_bytes()); v.extend_from_slice(&[0, 0]); v };
        stream.write_all(&(payload.len() as i32).to_le_bytes()).unwrap();
        stream.write_all(&payload).unwrap();
        loop {
            let mut len = [0u8; 4]; stream.read_exact(&mut len).map_err(|e| e.to_string())?;
            let n = i32::from_le_bytes(len) as usize; let mut buf = vec![0u8; n]; stream.read_exact(&mut buf).map_err(|e| e.to_string())?;
            let pid = i32::from_le_bytes(buf[0..4].try_into().unwrap());
            let pkind = i32::from_le_bytes(buf[4..8].try_into().unwrap());
            if pid != id { continue; }
            if kind == 3 && pkind != 2 { continue; }
            if kind == 2 && pkind != 0 { continue; }
            return Ok(String::from_utf8_lossy(&buf[8..]).to_string());
        }
    };
    send(1, 3, "xycltest")?;
    let out = send(2, 2, cmd)?;
    Ok(out)
}


fn main() {
    let mut client = GameClient::connect("127.0.0.1:25565", "BossProbe", Duration::from_secs(15)).expect("connect");
    while !client.is_play() { let _ = client.run_for(Duration::from_millis(100)); }
    println!("rcon remove: {}", rcon("bossbar remove xycl:test"));
    println!("rcon add: {}", rcon("bossbar add xycl:test {\"text\":\"XYCL Boss\"}"));
    println!("rcon max: {}", rcon("bossbar set xycl:test max 100"));
    println!("rcon value: {}", rcon("bossbar set xycl:test value 60"));
    println!("rcon players: {}", rcon("bossbar set xycl:test players BossProbe"));
    let t0 = std::time::Instant::now();
    while t0.elapsed() < Duration::from_millis(800) { let _ = client.run_for(Duration::from_millis(100)); }
    println!("bars: {:?}", client.boss_bars());
    assert_eq!(client.boss_bars().len(), 1);
    assert_eq!(client.boss_bars()[0].name, "XYCL Boss");
    assert!((client.boss_bars()[0].progress - 0.6).abs() < 1e-4, "progress {}", client.boss_bars()[0].progress);
    println!("rcon rename: {}", rcon("bossbar set xycl:test name {\"text\":\"Updated\"}"));
    let t1 = std::time::Instant::now();
    while t1.elapsed() < Duration::from_millis(600) { let _ = client.run_for(Duration::from_millis(100)); }
    println!("bars after rename: {:?}", client.boss_bars());
    assert_eq!(client.boss_bars()[0].name, "Updated");
    println!("rcon remove2: {}", rcon("bossbar remove xycl:test"));
    let t2 = std::time::Instant::now();
    while t2.elapsed() < Duration::from_millis(600) { let _ = client.run_for(Duration::from_millis(100)); }
    assert!(client.boss_bars().is_empty());
    println!("BOSS_TEST OK");
}
