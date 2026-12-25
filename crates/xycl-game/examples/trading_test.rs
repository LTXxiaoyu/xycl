//! Live check: villager interaction -> MERCHANT_OFFERS decode -> select/move/take result.
use std::time::{Duration, Instant};
use xycl_game::GameClient;

fn main() {
    let addr = std::env::args().nth(1).unwrap_or_else(|| "127.0.0.1:25565".into());
    let name = std::env::args().nth(2).unwrap_or_else(|| "XyclTrade".into());
    let mut c = GameClient::connect(&addr, &name, Duration::from_secs(20)).expect("connect");
    c.set_verbose(true);
    c.run_for(Duration::from_millis(1200)).expect("poll");
    let pos = c.position().unwrap_or([0.0; 3]);
    println!("PLAYER {name} pos={pos:?}");
    // RCON is expected to summon a villager next to the player after this line.
    let deadline = Instant::now() + Duration::from_secs(25);
    let mut target = None;
    while Instant::now() < deadline && target.is_none() {
        c.run_for(Duration::from_millis(100)).expect("poll");
        for (id, e) in c.entities() {
            let kind_name = c.entity_type_name(e.kind as u32).unwrap_or("?");
            if kind_name.ends_with("villager") {
                let d2: f64 = (e.pos[0] - pos[0]).powi(2) + (e.pos[2] - pos[2]).powi(2);
                println!("sees villager id={id} kind={kind_name} pos={:?} dist2={d2:.2}", e.pos);
                if d2 < 25.0 {
                    target = Some(*id);
                    break;
                }
            }
        }
    }
    let Some(id) = target else { println!("NO_VILLAGER"); return; };
    println!("interact with {id}");
    c.interact_entity(id, 0, [0.0, 0.0, 0.0], false).expect("interact");
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline && c.merchant_offers().is_none() {
        c.run_for(Duration::from_millis(100)).expect("poll");
    }
    match c.open_container() {
        Some(o) => println!("container id={} menu={} title={} slots={} state={}", o.id, o.menu_type, o.title, o.slots.len(), o.state_id),
        None => println!("container=None"),
    }
    let Some(offers) = c.merchant_offers().cloned() else { println!("NO_OFFERS"); return; };
    println!("offers container={} count={} level={} xp={} progress={} restock={}",
        offers.container_id, offers.offers.len(), offers.villager_level, offers.villager_xp, offers.show_progress, offers.can_restock);
    for (i, o) in offers.offers.iter().enumerate() {
        println!("offer {i} a={}x{} ({:?}) b={:?} result={}x{} ({:?}) out={} uses={}/{} xp={} diff={} mult={} demand={}",
            o.cost_a.count, o.cost_a.item_id, c.item_name(o.cost_a.item_id.max(0) as u32),
            o.cost_b.as_ref().map(|b| (b.count, b.item_id, c.item_name(b.item_id.max(0) as u32).map(String::from))),
            o.result.count, o.result.item_id, c.item_name(o.result.item_id.max(0) as u32),
            o.out_of_stock, o.uses, o.max_uses, o.xp, o.special_price_diff, o.price_multiplier, o.demand);
    }
    if offers.offers.is_empty() { return; }
    c.select_trade(0).expect("select trade");
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut ready = false;
    while Instant::now() < deadline && !ready {
        c.run_for(Duration::from_millis(100)).expect("poll");
        ready = c.open_container().map_or(false, |o| o.slots.len() > 2 && !o.slots[2].is_empty());
    }
    if let Some(o) = c.open_container() {
        println!("after select slots={} cursor={:?}", o.slots.len(), c.cursor_item());
        for (i, s) in o.slots.iter().take(3).enumerate() {
            println!(" menu slot {i} = {:?} name={:?}", s, c.item_name(s.item_id.max(0) as u32));
        }
        if o.slots.len() > 2 && !o.slots[2].is_empty() && c.cursor_item().is_empty() {
            c.container_click(2, 0, 0).expect("take result");
            let deadline = Instant::now() + Duration::from_secs(5);
            while Instant::now() < deadline && c.cursor_item().is_empty() {
                c.run_for(Duration::from_millis(100)).expect("poll");
            }
            println!("cursor after take={:?}", c.cursor_item());
            // Merchant menu: player inventory starts at slot 3, hotbar 0 is slot 30.
            c.container_click(30, 0, 0).expect("move result to hotbar");
            c.run_for(Duration::from_millis(600)).expect("poll");
            println!("cursor after move={:?} inv0={:?}", c.cursor_item(), c.inventory_item(0));
        }
    }
    c.close_container().ok();
    c.run_for(Duration::from_millis(300)).expect("poll");
    println!("after close: container={:?} offers={:?}", c.open_container().map(|o| o.id), c.merchant_offers().map(|m| m.offers.len()));
}