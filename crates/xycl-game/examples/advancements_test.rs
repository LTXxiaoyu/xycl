//! Live check: advancement sync, open/close tab actions and progress state.
use std::time::{Duration, Instant};
use xycl_game::GameClient;

fn main() {
    let addr = std::env::args().nth(1).unwrap_or_else(|| "127.0.0.1:25565".into());
    let name = std::env::args().nth(2).unwrap_or_else(|| "XyclAdv".into());
    let mut c = GameClient::connect(&addr, &name, Duration::from_secs(20)).expect("connect");
    c.set_verbose(true);
    c.run_for(Duration::from_secs(4)).expect("poll");
    let total = c.advancements().len();
    let completed = c.advancements().iter().filter(|(id, pos)| c.advancement_progress_for(id).map_or(false, |p| p.is_complete(&pos.advancement))).count();
    println!("NAME {name} total={total} completed={completed} show={} tab={:?} revision={}", c.show_advancements(), c.selected_advancement_tab(), c.advancement_revision());
    let mut ids: Vec<_> = c.advancements().keys().cloned().collect();
    ids.sort();
    for id in ids.iter().take(8) {
        let pos = &c.advancements()[id];
        if let Some(d) = &pos.advancement.display {
            let p = c.advancement_progress_for(id);
            println!("entry {id} title={:?} frame={} icon={} background={:?} hidden={} requirements={} progress={:?}", d.title, d.frame.name(), d.icon_item, d.background, d.hidden, pos.advancement.requirements.len(), p.map(|p| p.count_completed(&pos.advancement)));
        }
    }
    let before = c.advancement_revision();
    c.seen_advancements_open("minecraft:story/root").expect("open");
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline { c.run_for(Duration::from_millis(150)).expect("poll"); if c.advancement_revision() != before { break; } }
    println!("after open show={} tab={:?} revision={} total={} delta={}", c.show_advancements(), c.selected_advancement_tab(), c.advancement_revision(), c.advancements().len(), c.advancement_revision().wrapping_sub(before));
    c.run_for(Duration::from_millis(600)).expect("poll");
    println!("after open settle show={} tab={:?} revision={}", c.show_advancements(), c.selected_advancement_tab(), c.advancement_revision());
    c.seen_advancements_closed().expect("close");
    c.run_for(Duration::from_millis(600)).expect("poll");
    println!("after close show={} tab={:?} revision={}", c.show_advancements(), c.selected_advancement_tab(), c.advancement_revision());
}
