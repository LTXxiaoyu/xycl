//! Live stress check: connect to a local server, poll for a while and print state counters.
//! RCON can drive most clientbound packets meanwhile; any decode error aborts via expect().
use std::io::Write;
use std::time::{Duration, Instant};
use xycl_game::GameClient;

fn main() {
    let addr = std::env::args().nth(1).unwrap_or_else(|| "127.0.0.1:25565".into());
    let secs: u64 = std::env::args().nth(2).and_then(|s| s.parse().ok()).unwrap_or(60);
    let name = format!("St{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() % 1_000_000).unwrap_or(0));
    let mut client = GameClient::connect(&addr, &name, Duration::from_secs(20)).expect("connect");
    println!("NAME {name}");
    let _ = std::io::stdout().flush();
    let start = Instant::now();
    let mut last_print = Instant::now();
    while start.elapsed() < Duration::from_secs(secs) {
        client.run_for(Duration::from_millis(100)).expect("poll");
        if last_print.elapsed() >= Duration::from_secs(5) {
            last_print = Instant::now();
            let pos = client.position().unwrap_or([0.0; 3]);
            println!("T={:?} pos=({:.1},{:.1},{:.1}) chunks={} entities={} hp={} food={} dialog={} inv={}",
                start.elapsed().as_secs(), pos[0], pos[1], pos[2], client.chunks_received(), client.entities().len(),
                client.health(), client.food(), client.dialog_visible(), (0..46).filter(|s| client.inventory_item(*s).is_some()).count());
            let _ = std::io::stdout().flush();
        }
    }
    println!("DONE chunks={} entities={}", client.chunks_received(), client.entities().len());
}