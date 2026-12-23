//! Verify 26.4 title/subtitle/action bar packets against a local offline server.
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use xycl_game::GameClient;

fn rcon(cmd: &str) -> String {
    let mut stream = TcpStream::connect("127.0.0.1:25575").expect("rcon connect");
    stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let mut send = |id: i32, kind: i32, body: &str| {
        let payload = { let mut v = Vec::new(); v.extend_from_slice(&id.to_le_bytes()); v.extend_from_slice(&kind.to_le_bytes()); v.extend_from_slice(body.as_bytes()); v.extend_from_slice(&[0, 0]); v };
        stream.write_all(&(payload.len() as i32).to_le_bytes()).unwrap();
        stream.write_all(&payload).unwrap();
        let mut len = [0u8; 4]; stream.read_exact(&mut len).unwrap();
        let n = i32::from_le_bytes(len) as usize; let mut buf = vec![0u8; n]; stream.read_exact(&mut buf).unwrap();
        String::from_utf8_lossy(&buf[8..]).to_string()
    };
    send(1, 3, "xycltest");
    let out = send(2, 2, cmd);
    out
}

fn main() {
    let name = format!("Title{}", SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() % 1_000_000);
    let mut client = GameClient::connect("127.0.0.1:25565", &name, Duration::from_secs(15)).expect("connect");
    while !client.is_play() { let _ = client.run_for(Duration::from_millis(100)); }
    println!("rcon title: {}", rcon(&format!("title {name} title {{\"text\":\"Hello XYCL\"}}")));
    println!("rcon subtitle: {}", rcon(&format!("title {name} subtitle {{\"text\":\"Sub line\"}}")));
    println!("rcon actionbar: {}", rcon(&format!("title {name} actionbar {{\"text\":\"AB text\"}}")));
    let t0 = std::time::Instant::now();
    while t0.elapsed() < Duration::from_millis(800) { let _ = client.run_for(Duration::from_millis(100)); }
    let (title, subtitle) = client.title();
    println!("title={title:?} subtitle={subtitle:?} actionBar={:?}", client.action_bar());
    assert_eq!(title, "Hello XYCL");
    assert_eq!(subtitle, "Sub line");
    assert_eq!(client.action_bar(), "AB text");
    let t1 = std::time::Instant::now();
    while t1.elapsed() < Duration::from_millis(4500) { let _ = client.run_for(Duration::from_millis(100)); }
    let (title, subtitle) = client.title();
    println!("after timeout title={title:?} subtitle={subtitle:?} actionBar={:?}", client.action_bar());
    assert_eq!(title, "");
    assert_eq!(subtitle, "");
    println!("TITLE_TEST OK");
}