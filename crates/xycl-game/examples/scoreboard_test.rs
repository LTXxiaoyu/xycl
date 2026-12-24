//! Verify 26.4 scoreboard/sidebar and tab list packets against a local server.
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};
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
    let mut stream = TcpStream::connect("127.0.0.1:25575").map_err(|e| e.to_string())?;
    stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let mut send = |id: i32, kind: i32, body: &str| -> Result<String, String> {
        let payload = {
            let mut v = Vec::new();
            v.extend_from_slice(&id.to_le_bytes());
            v.extend_from_slice(&kind.to_le_bytes());
            v.extend_from_slice(body.as_bytes());
            v.extend_from_slice(&[0, 0]);
            v
        };
        stream.write_all(&(payload.len() as i32).to_le_bytes()).map_err(|e| e.to_string())?;
        stream.write_all(&payload).map_err(|e| e.to_string())?;
        loop {
            let mut len = [0u8; 4];
            stream.read_exact(&mut len).map_err(|e| e.to_string())?;
            let n = i32::from_le_bytes(len) as usize;
            let mut buf = vec![0u8; n];
            stream.read_exact(&mut buf).map_err(|e| e.to_string())?;
            let pid = i32::from_le_bytes(buf[0..4].try_into().unwrap());
            let pkind = i32::from_le_bytes(buf[4..8].try_into().unwrap());
            if pid != id { continue; }
            if kind == 3 && pkind != 2 { continue; }
            if kind == 2 && pkind != 0 { continue; }
            return Ok(String::from_utf8_lossy(&buf[8..]).to_string());
        }
    };
    send(1, 3, "xycltest")?;
    send(2, 2, cmd)
}

fn pump(client: &mut GameClient, ms: u64) {
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_millis(ms) {
        if let Err(e) = client.run_for(Duration::from_millis(100)) { println!("PUMP_ERR: {e}"); return; }
    }
}

fn main() {
    let name = format!("SB{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() % 1_000_000).unwrap_or(0));
    let mut client = GameClient::connect("127.0.0.1:25565", &name, Duration::from_secs(15)).expect("connect");
    while !client.is_play() { let _ = client.run_for(Duration::from_millis(100)); }
    pump(&mut client, 400);
    println!("tab has self: {}", client.tab_list().players.values().any(|e| e.name == name && e.listed));
    assert!(client.tab_list().players.values().any(|e| e.name == name && e.listed), "self missing from tab list");
    println!("rcon remove: {}", rcon("scoreboard objectives remove xyclobj"));
    println!("rcon add: {}", rcon("scoreboard objectives add xyclobj dummy {\"text\":\"XYCL Board\"}"));
    println!("rcon setdisplay: {}", rcon("scoreboard objectives setdisplay sidebar xyclobj"));
    println!("rcon set1: {}", rcon(&format!("scoreboard players set {name} xyclobj 7")));
    println!("rcon set2: {}", rcon("scoreboard players set Alice xyclobj 3"));
    pump(&mut client, 800);
    let sb = client.scoreboard();
    println!("sidebar: {:?}", sb.sidebar);
    println!("objective: {:?}", sb.objectives.get("xyclobj"));
    let view = sb.sidebar_view().expect("sidebar view");
    println!("view: {:?}", view);
    assert_eq!(view.0, "XYCL Board");
    assert_eq!(view.1.len(), 2);
    assert_eq!(view.1[0], (name.clone(), 7));
    assert_eq!(view.1[1], ("Alice".to_string(), 3));
    println!("rcon remove2: {}", rcon("scoreboard objectives remove xyclobj"));
    pump(&mut client, 600);
    assert!(client.scoreboard().sidebar_view().is_none());
    println!("SCOREBOARD_TEST OK");
}