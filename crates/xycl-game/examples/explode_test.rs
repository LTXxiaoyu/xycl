//! Live check: summon TNT next to the player on the local test server and verify
//! the client handles ClientboundExplode (particles + explosion sound).
use std::time::{Duration, Instant};
use xycl_game::GameClient;

fn main() {
    let addr = std::env::args().nth(1).unwrap_or_else(|| "127.0.0.1:25565".into());
    let name = format!("Exp{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() % 1_000_000).unwrap_or(0));
    let mut client = GameClient::connect(&addr, &name, Duration::from_secs(20)).expect("connect");
    client.run_for(Duration::from_secs(2)).expect("settle");
    let pos = client.position().expect("position");
    let _ = client.take_sounds();
    let before = client.particles().len();
    let (x, y, z) = (pos[0] + 3.0, pos[1] + 1.0, pos[2] + 3.0);
    println!("POS {x} {y} {z}");
    use std::io::Write;
    let _ = std::io::stdout().flush();
    let mut max_particles = before;
    let mut explosion_sound = false;
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(7) {
        client.run_for(Duration::from_millis(150)).expect("poll");
        max_particles = max_particles.max(client.particles().len());
        for s in client.take_sounds() {
            if s.event == "minecraft:entity.generic.explode" { explosion_sound = true; println!("explosion sound at {:?} vol={} pitch={}", s.pos, s.volume, s.pitch); }
        }
    }
    println!("before={before} max={max_particles} explode_sound={explosion_sound}");
    assert!(max_particles > before, "no explosion particles observed");
    assert!(explosion_sound, "no explosion sound observed");
}