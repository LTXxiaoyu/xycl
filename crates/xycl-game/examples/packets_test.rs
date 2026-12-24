//! Live check: connect to the local test server and print updated status fields
//! (difficulty, spawn, simulation distance, MOTD, title times, combat) while RCON triggers them.
use std::time::{Duration, Instant};
use xycl_game::GameClient;

fn snapshot(c: &GameClient) -> String {
    format!("diff={:?} diffLocked={} sim={} spawn={:?} motd={:?} times={:?} combat={} sign={:?} book={:?} cam={:?} in_combat={}",
        c.difficulty(), c.difficulty().1, c.simulation_distance(), c.spawn_position(), c.server_motd(), c.title_times(), c.in_combat(), c.sign_editor(), c.open_book(), c.camera_entity(), c.in_combat())
}

fn main() {
    let addr = std::env::args().nth(1).unwrap_or_else(|| "127.0.0.1:25565".into());
    let name = format!("Pk{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() % 1_000_000).unwrap_or(0));
    let mut client = GameClient::connect(&addr, &name, Duration::from_secs(20)).expect("connect");
    println!("NAME {name}");
    client.run_for(Duration::from_secs(1)).expect("settle");
    let pos = client.position().expect("position");
    println!("POS {} {} {}", pos[0], pos[1], pos[2]);
    let mut last = snapshot(&client);
    println!("STATE {last}");
    use std::io::Write;
    let _ = std::io::stdout().flush();
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(45) {
        client.run_for(Duration::from_millis(100)).expect("poll");
        let now = snapshot(&client);
        if now != last {
            println!("CHANGE {now}");
            let _ = std::io::stdout().flush();
            last = now;
        }
    }
    println!("DONE {}", snapshot(&client));
    let _ = client.run_for(Duration::from_millis(50));
}