//! Live check: UPDATE_ADVANCEMENTS packet against the local server.
use std::time::Duration;
use xycl_game::GameClient;

fn main() {
    let addr = std::env::args().nth(1).unwrap_or_else(|| "127.0.0.1:25565".into());
    let name = format!("Ad{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() % 1_000_000).unwrap_or(0));
    let mut client = GameClient::connect(&addr, &name, Duration::from_secs(20)).expect("connect");
    client.set_verbose(true);
    client.run_for(Duration::from_secs(4)).expect("poll");
    let advancements = client.advancements();
    println!("advancements={} progress={} show={}", advancements.len(), client.advancement_progress().len(), client.show_advancements());
    let mut ids: Vec<_> = advancements.keys().cloned().collect();
    ids.sort();
    let mut with_display = 0usize;
    let mut roots = 0usize;
    let mut frames = [0usize; 3];
    for id in &ids {
        let a = &advancements[id];
        if a.advancement.display.is_some() { with_display += 1; }
        if a.advancement.parent.is_none() { roots += 1; }
        if let Some(d) = &a.advancement.display { frames[d.frame.id() as usize] += 1; }
    }
    println!("with_display={with_display} roots={roots} frames(task/challenge/goal)={frames:?}");
    for id in ids.iter().take(6) {
        let a = &advancements[id];
        let d = a.advancement.display.as_ref();
        println!("ADV {id} parent={:?} at=({},{}) title={:?} icon={:?} reqs={}", a.advancement.parent, a.x, a.y, d.map(|d| &d.title), d.map(|d| (d.icon_item, d.icon_count)), a.advancement.requirements.len());
    }
    for (id, p) in client.advancement_progress().iter().take(3) {
        println!("PROGRESS {id} criteria={} has_progress={}", p.criteria.len(), p.has_progress());
    }
    let _ = client.run_for(Duration::from_millis(50));
}
