use std::time::Duration;
use xycl_game::GameClient;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let addr = args.get(1).cloned().unwrap_or_else(|| "127.0.0.1:25565".to_string());
    let name = args.get(2).cloned().unwrap_or_else(|| "Steve".to_string());
    let secs: u64 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(5);
    let mut client = match GameClient::connect(&addr, &name, Duration::from_secs(20)) {
        Ok(c) => c,
        Err(e) => { eprintln!("connect failed: {e}"); std::process::exit(1); }
    };
    client.set_verbose(true);
    println!("JOINED addr={addr} user={name} player_id={:?} position={:?}", client.player_id(), client.position());
    if let Err(e) = client.run_for(Duration::from_secs(secs)) { eprintln!("session error: {e}"); std::process::exit(2); }
    println!("SESSION_OK player_id={:?} position={:?} dimension={:?} chunks={} loaded={}", client.player_id(), client.position(), client.dimension(), client.chunks_received(), client.world().chunks.len());
}
