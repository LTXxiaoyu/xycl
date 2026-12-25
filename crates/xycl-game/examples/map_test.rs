//! Live check: held filled map item component, map data packets and tracked pixels.
use std::time::Duration;
use xycl_game::GameClient;

fn main() {
    let addr = std::env::args().nth(1).unwrap_or_else(|| "127.0.0.1:25565".into());
    let name = std::env::args().nth(2).unwrap_or_else(|| "XyclMap".into());
    let use_map = std::env::args().nth(3).as_deref() == Some("use");
    let mut c = GameClient::connect(&addr, &name, Duration::from_secs(20)).expect("connect");
    c.set_verbose(true);
    if use_map {
        c.run_for(Duration::from_secs(4)).expect("poll");
        println!("USE held_before={:?}", c.held_item().map(|s| (s.item_id, s.count, s.map_id)));
        match c.use_item() {
            Ok(hit) => println!("USE result={hit:?}"),
            Err(e) => println!("USE error={e}"),
        }
    }
    let mut last_revision = c.map_revision();
    let mut last_stack = c.held_item().and_then(|s| s.map_id);
    for _ in 0..300 {
        c.run_for(Duration::from_millis(200)).expect("poll");
        let stack_map = c.held_item().and_then(|s| s.map_id);
        let revision = c.map_revision();
        if stack_map != last_stack || revision != last_revision {
            println!("CHANGE held={:?} revision={} maps={:?} held_item={:?}", stack_map, revision, c.maps().keys().collect::<Vec<_>>(), c.held_item().map(|s| (s.item_id, s.count)));
            last_stack = stack_map;
            last_revision = revision;
        }
        if let Some(id) = stack_map {
            if let Some(map) = c.map(id) {
                let nonzero = map.colors.iter().filter(|&&v| v != 0).count();
                println!("MAP id={id} scale={} locked={} decorations={} nonzero={} first={:?}", map.scale, map.locked, map.decorations.len(), nonzero, &map.colors[..8]);
                if nonzero > 0 || revision > 0 { break; }
            }
        }
    }
    println!("DONE revision={} held={:?}", c.map_revision(), c.held_item().and_then(|s| s.map_id));
}
