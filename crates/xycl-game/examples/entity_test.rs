use std::time::Duration;
use xycl_game::GameClient;

fn main() {
    let addr = std::env::args().nth(1).unwrap_or_else(|| "127.0.0.1:25565".to_string());
    let a = GameClient::connect(&addr, "ProbeA", Duration::from_secs(15)).expect("connect A");
    let mut b = GameClient::connect(&addr, "ProbeB", Duration::from_secs(15)).expect("connect B");
    let mut a = a;
    for _ in 0..8 {
        a.run_for(Duration::from_millis(250)).expect("run A");
        b.run_for(Duration::from_millis(250)).expect("run B");
    }
    let ents = a.entities();
    println!("A sees {} entities", ents.len());
    for e in ents.values() {
        println!("  id={} kind={} uuid={:02x?} pos={:?} yaw={:.1} ground={}", e.id, e.kind, &e.uuid[..4], e.pos, e.yaw, e.on_ground);
    }
    let bpos = b.position();
    println!("B pos={:?}", bpos);
    let none = a.entities().is_empty();
    if none {
        println!("ENTITY_TEST FAIL no entities");
        std::process::exit(1);
    }
    println!("ENTITY_TEST OK");
}
