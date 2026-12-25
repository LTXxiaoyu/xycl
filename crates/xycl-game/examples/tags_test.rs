//! Live check: UPDATE_TAGS and RECIPE_BOOK_SETTINGS against the local server.
use std::time::Duration;
use xycl_game::GameClient;

fn main() {
    let addr = std::env::args().nth(1).unwrap_or_else(|| "127.0.0.1:25565".into());
    let name = format!("Tg{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() % 1_000_000).unwrap_or(0));
    let mut client = GameClient::connect(&addr, &name, Duration::from_secs(20)).expect("connect");
    client.run_for(Duration::from_secs(2)).expect("poll");
    let logs = client.tag_ids("minecraft:block", "minecraft:logs").map(|v| v.len()).unwrap_or(0);
    let planks = client.tag_ids("minecraft:item", "minecraft:planks").map(|v| v.len()).unwrap_or(0);
    let mineable = client.tag_ids("minecraft:block", "minecraft:mineable/pickaxe").map(|v| v.len()).unwrap_or(0);
    println!("TAGS logs={logs} planks={planks} pickaxe={mineable} recipe_book={:?}", client.recipe_book());
    if let Some(ids) = client.tag_ids("minecraft:block", "minecraft:logs") {
        println!("LOGS sample={:?}", &ids[..ids.len().min(8)]);
    }
    let _ = client.run_for(Duration::from_millis(50));
}