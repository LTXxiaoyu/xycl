//! Live check: server applies a mob effect to the connected player; the client should track it.
use std::io::Write;
use std::time::{Duration, Instant};
use xycl_game::GameClient;

fn main() {
    let addr = std::env::args().nth(1).unwrap_or_else(|| "127.0.0.1:25565".into());
    let name = format!("Fx{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() % 1_000_000).unwrap_or(0));
    let mut client = GameClient::connect(&addr, &name, Duration::from_secs(20)).expect("connect");
    println!("NAME {name}");
    let _ = std::io::stdout().flush();
    let start = Instant::now();
    let mut seen = false;
    while start.elapsed() < Duration::from_secs(10) {
        client.run_for(Duration::from_millis(150)).expect("poll");
        if !client.effects().is_empty() {
            seen = true;
            println!("EFFECTS {:?}", client.effects());
            break;
        }
    }
    assert!(seen, "no mob effects observed");
    // Wait for the effect to expire (20s duration was requested by the test script; use remaining ticks).
    let remaining = client.effects().first().map(|e| e.2).unwrap_or(0) as u64;
    println!("remaining ticks={remaining}");
    let _ = client.effects();
}