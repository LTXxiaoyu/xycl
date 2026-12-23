use std::time::Duration;
use xycl_game::GameClient;

fn main() {
    let mut c = GameClient::connect("127.0.0.1:25565", "SlotTest", Duration::from_secs(15)).expect("connect");
    c.set_verbose(true);
    let _ = c.run_for(Duration::from_millis(800));
    println!("initial held={} hotbar={:?}", c.held_slot(), c.hotbar().iter().map(|(s, i)| (s, i.item_id_name().map(|x| x.to_string()))).collect::<Vec<_>>());
    for slot in [3, 7, 0, 9, -1] {
        let r = c.select_hotbar(slot);
        let _ = c.run_for(Duration::from_millis(300));
        println!("select {slot}: result={:?} client_held={}", r.map(|_| "ok").map_err(|e| e.to_string()), c.held_slot());
        assert_eq!(c.held_slot(), if (0..=8).contains(&slot) { slot } else { c.held_slot() });
    }
    println!("SLOT_TEST OK");
}
