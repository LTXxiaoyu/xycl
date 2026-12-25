//! Live check: serverbound recipe book, advancement tab and command suggestion actions.
use std::time::{Duration, Instant};
use xycl_game::recipe::{RecipeDisplay, SlotDisplay};
use xycl_game::GameClient;

fn kind(display: &RecipeDisplay) -> &'static str {
    match display {
        RecipeDisplay::Shapeless { .. } => "shapeless",
        RecipeDisplay::Shaped { .. } => "shaped",
        RecipeDisplay::Furnace { .. } => "furnace",
        RecipeDisplay::Stonecutter { .. } => "stonecutter",
        RecipeDisplay::Smithing { .. } => "smithing",
    }
}

fn result_item(display: &RecipeDisplay) -> Option<i32> {
    let result = match display {
        RecipeDisplay::Shapeless { result, .. } | RecipeDisplay::Shaped { result, .. } | RecipeDisplay::Furnace { result, .. } | RecipeDisplay::Stonecutter { result, .. } | RecipeDisplay::Smithing { result, .. } => result,
    };
    match result {
        SlotDisplay::Item(id) | SlotDisplay::ItemStack { item_id: id, .. } => Some(*id),
        _ => None,
    }
}

fn main() {
    let addr = std::env::args().nth(1).unwrap_or_else(|| "127.0.0.1:25565".into());
    let name = std::env::args().nth(2).unwrap_or_else(|| "XyclAct".into());
    let want_result: Option<i32> = std::env::args().nth(3).and_then(|s| s.parse().ok());
    let mut c = GameClient::connect(&addr, &name, Duration::from_secs(20)).expect("connect");
    c.set_verbose(true);
    if want_result.is_some() {
        // Wait for the RCON recipe unlock to reach us.
        let deadline = Instant::now() + Duration::from_secs(15);
        while Instant::now() < deadline {
            c.run_for(Duration::from_millis(200)).expect("poll");
            let have = c.recipe_book_entries().values().any(|e| matches!(e.display.display, RecipeDisplay::Shaped { .. } | RecipeDisplay::Shapeless { .. }) && result_item(&e.display.display) == want_result);
            if have { break; }
        }
    } else {
        c.run_for(Duration::from_secs(4)).expect("poll");
    }
    println!("NAME {name}");
    println!("book={:?}", c.recipe_book());
    let mut ids: Vec<_> = c.recipe_book_entries().keys().copied().collect();
    ids.sort_unstable();
    for id in ids.iter().take(12) {
        let e = &c.recipe_book_entries()[id];
        let result = match &e.display.display {
            RecipeDisplay::Shapeless { result, .. } | RecipeDisplay::Shaped { result, .. } | RecipeDisplay::Furnace { result, .. } | RecipeDisplay::Stonecutter { result, .. } | RecipeDisplay::Smithing { result, .. } => result,
        };
        let item = match result {
            xycl_game::recipe::SlotDisplay::Item(id) | xycl_game::recipe::SlotDisplay::ItemStack { item_id: id, .. } => format!("{id}:{}", c.item_name(*id as u32).unwrap_or("?")),
            other => format!("{other:?}"),
        };
        println!("entry {id} flags={} kind={} cat={} group={:?} result={item}", e.flags, kind(&e.display.display), e.display.category, e.display.group);
    }
    let target = ids.iter().copied().find(|id| {
        let e = &c.recipe_book_entries()[id];
        matches!(e.display.display, RecipeDisplay::Shaped { .. } | RecipeDisplay::Shapeless { .. })
            && want_result.map_or(true, |w| result_item(&e.display.display) == Some(w))
    });
    println!("target={target:?}");
    c.set_recipe_book_settings(0, true, true).expect("settings on");
    c.set_recipe_book_settings(1, true, true).expect("settings on 1");
    c.run_for(Duration::from_millis(300)).expect("poll");
    println!("book after open={:?}", c.recipe_book());
    if let Some(id) = target {
        if let Some(e) = c.recipe_book_entries().get(&id) { println!("flags before seen={}", e.flags); }
        c.seen_recipe(id).expect("seen recipe");
        if let Some(e) = c.recipe_book_entries().get(&id) { println!("flags after seen={}", e.flags); }
        c.run_for(Duration::from_millis(200)).expect("poll");
    }
    c.request_command_suggestions(4242, "hel").expect("suggest");
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline && c.command_suggestions().is_none() {
        c.run_for(Duration::from_millis(100)).expect("poll");
    }
    match c.command_suggestions() {
        Some(s) => println!("suggestions id={} start={} length={} entries={:?}", s.id, s.start, s.length, s.entries),
        None => println!("suggestions=None"),
    }
    c.seen_advancements_open("minecraft:story/root").expect("adv open");
    c.run_for(Duration::from_millis(500)).expect("poll");
    println!("tab={:?} advancements={}", c.selected_advancement_tab(), c.advancements().len());
    c.seen_advancements_closed().expect("adv closed");
    c.run_for(Duration::from_millis(300)).expect("poll");
    println!("tab after close={:?}", c.selected_advancement_tab());
    if let Some(id) = target {
        let deadline = Instant::now() + Duration::from_secs(20);
        let mut have_items = false;
        while Instant::now() < deadline {
            c.run_for(Duration::from_millis(200)).expect("poll");
            let some = (0..36).any(|s| c.inventory_item(s).is_some());
            if some { have_items = true; break; }
        }
        println!("have_items={have_items}");
        if have_items {
            for s in 0..9 { if let Some(st) = c.inventory_item(s) { println!("inv {s}={:?} name={:?}", st, c.item_name(st.item_id as u32)); } }
            println!("cursor before={:?}", c.cursor_item());
            c.place_recipe(id, false).expect("place recipe");
            c.run_for(Duration::from_millis(300)).expect("poll");
            c.container_click(0, 0, 0).expect("click result");
            // The client asks the server for a full resync on every click, so wait for the
            // authoritative cursor instead of assuming it has arrived after a fixed delay.
            let deadline = Instant::now() + Duration::from_secs(5);
            while Instant::now() < deadline && c.cursor_item().is_empty() {
                c.run_for(Duration::from_millis(100)).expect("poll");
            }
            println!("cursor after take={:?}", c.cursor_item());
            let slot0_before = c.inventory_item(0).cloned();
            c.container_click(36, 0, 0).expect("return to hotbar");
            let deadline = Instant::now() + Duration::from_secs(5);
            while Instant::now() < deadline && slot0_before.as_ref() == c.inventory_item(0) {
                c.run_for(Duration::from_millis(100)).expect("poll");
            }
            println!("cursor after return={:?}", c.cursor_item());
            for s in 0..9 { if let Some(st) = c.inventory_item(s) { println!("after inv {s}={:?} name={:?}", st, c.item_name(st.item_id as u32)); } }
        }
    }
    c.set_recipe_book_settings(0, false, false).expect("settings off");
    c.set_recipe_book_settings(1, false, false).expect("settings off 1");
    c.run_for(Duration::from_millis(300)).expect("poll");
    println!("book final={:?}", c.recipe_book());
}
