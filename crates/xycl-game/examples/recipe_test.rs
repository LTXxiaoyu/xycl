//! Live check: UPDATE_RECIPES, RECIPE_BOOK_ADD and PLACE_GHOST_RECIPE against the local server.
use std::time::Duration;
use xycl_game::GameClient;

fn main() {
    let addr = std::env::args().nth(1).unwrap_or_else(|| "127.0.0.1:25565".into());
    let name = format!("Rc{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() % 1_000_000).unwrap_or(0));
    let mut client = GameClient::connect(&addr, &name, Duration::from_secs(20)).expect("connect");
    client.set_verbose(true);
    client.run_for(Duration::from_secs(4)).expect("poll");
    println!("sets={:?}", client.recipe_property_sets().keys().collect::<Vec<_>>());
    for (key, ids) in client.recipe_property_sets() {
        println!("SET {key} -> {:?}", &ids[..ids.len().min(12)]);
    }
    println!("stonecutter={}", client.stonecutter_recipes().len());
    if let Some(entry) = client.stonecutter_recipes().first() {
        println!("CUTTER input={:?} result={:?}", entry.input, entry.result);
    }
    let entries = client.recipe_book_entries();
    println!("book entries={}", entries.len());
    let mut ids: Vec<_> = entries.keys().copied().collect();
    ids.sort_unstable();
    for id in ids.iter().take(3) {
        let e = &entries[id];
        println!("BOOK {id} flags={} group={:?} cat={} display={:?}", e.flags, e.display.group, e.display.category, e.display.display);
    }
    println!("ghost={:?}", client.ghost_recipe());
    let _ = client.run_for(Duration::from_millis(50));
}
