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
    let mut client = GameClient::connect("127.0.0.1:25565", "WeatherProbe", Duration::from_secs(15)).expect("connect");
    while !client.is_play() { let _ = client.run_for(Duration::from_millis(100)); }
    println!("rcon clear: {}", rcon("weather clear 600"));
    let t = std::time::Instant::now();
    while t.elapsed() < Duration::from_millis(600) { let _ = client.run_for(Duration::from_millis(100)); }
    println!("after clear: raining={} rain={:.2} thunder={:.2}", client.is_raining(), client.rain_level(), client.thunder_level());
    println!("rcon rain: {}", rcon("weather rain 600"));
    let t = std::time::Instant::now();
    while t.elapsed() < Duration::from_millis(8000) { let _ = client.run_for(Duration::from_millis(100)); }
    println!("after rain: raining={} rain={:.2} thunder={:.2}", client.is_raining(), client.rain_level(), client.thunder_level());
    assert!(client.is_raining(), "expected raining");
    assert!(client.rain_level() > 0.2, "expected rain level, got {}", client.rain_level());
    println!("rcon clear2: {}", rcon("weather clear 600"));
    let t = std::time::Instant::now();
    while t.elapsed() < Duration::from_millis(15000) { let _ = client.run_for(Duration::from_millis(100)); }
    println!("after clear2: raining={} rain={:.2} thunder={:.2}", client.is_raining(), client.rain_level(), client.thunder_level());
    assert!(!client.is_raining(), "expected rain to stop");
    println!("weather_test OK");
}