use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};
use xycl_game::{GameClient, OpenContainer};

fn rcon(cmd: &str) -> String {
    let mut s = TcpStream::connect(("127.0.0.1", 25575)).expect("rcon connect");
    s.set_read_timeout(Some(Duration::from_millis(1500))).ok();
    let pkt = |id: i32, kind: i32, body: &str| -> Vec<u8> {
        let mut data = Vec::new();
        data.extend_from_slice(&id.to_le_bytes());
        data.extend_from_slice(&kind.to_le_bytes());
        data.extend_from_slice(body.as_bytes());
        data.push(0); data.push(0);
        let mut out = (data.len() as i32).to_le_bytes().to_vec();
        out.extend_from_slice(&data);
        out
    };
    let recv = |s: &mut TcpStream| -> Vec<u8> {
        let mut all = Vec::new();
        let mut head = [0u8; 4];
        if s.read_exact(&mut head).is_err() { return all; }
        let len = i32::from_le_bytes(head) as usize;
        if len > 4096 { return all; }
        all.resize(4 + len, 0);
        all[..4].copy_from_slice(&head);
        let _ = s.read_exact(&mut all[4..]);
        all
    };
    s.write_all(&pkt(1, 3, "xycltest")).ok();
    let _ = recv(&mut s);
    s.write_all(&pkt(2, 2, cmd)).ok();
    let all = recv(&mut s);
    if all.len() < 14 { return String::new(); }
    String::from_utf8_lossy(&all[12..all.len() - 2]).to_string()
}

fn run_for(c: &mut GameClient, ms: u64) {
    let t = Instant::now();
    while t.elapsed() < Duration::from_millis(ms) { let _ = c.run_for(Duration::from_millis(50)); }
}

fn wait_until(c: &mut GameClient, ms: u64, mut pred: impl FnMut(&GameClient) -> bool) -> bool {
    let t = Instant::now();
    while t.elapsed() < Duration::from_millis(ms) {
        if pred(c) { return true; }
        let _ = c.run_for(Duration::from_millis(50));
    }
    pred(c)
}

fn aim(client: &mut GameClient, target: [f64; 3]) {
    let pos = client.position().expect("pos");
    let eye = [pos[0], pos[1] + 1.62, pos[2]];
    let dx = target[0] - eye[0];
    let dy = target[1] - eye[1];
    let dz = target[2] - eye[2];
    let yaw = (-dx).atan2(dz).to_degrees();
    let pitch = (-dy).atan2((dx * dx + dz * dz).sqrt()).to_degrees();
    client.set_look(yaw as f32, pitch as f32);
    run_for(client, 400);
}

fn open_block(client: &mut GameClient, at: [i32; 3]) -> Option<OpenContainer> {
    for attempt in 0..4 {
        let _ = &attempt;
        aim(client, [at[0] as f64 + 0.5, at[1] as f64 + 0.5, at[2] as f64 + 0.5]);
        let hit = client.raycast(4.5);
        if hit.is_none() { println!("  open_block attempt {} at {:?}: no block in reach", attempt, at); }
        if let Some(hit) = hit {
            run_for(client, 100);
            let res = client.use_item_on(hit.pos, hit.face);
            if let Err(e) = &res { println!("  use_item_on error: {e}"); }
            if wait_until(client, 2500, |c| c.open_container().is_some()) {
                return client.open_container().cloned();
            }
        }
        run_for(client, 300);
    }
    None
}

/// Open a block and wait until the container content packet has arrived so that
/// slot indices are valid before clicking.
fn open_ready(client: &mut GameClient, at: [i32; 3]) -> Option<OpenContainer> {
    let open = open_block(client, at)?;
    if wait_until(client, 2500, |c| {
        c.open_container().map_or(false, |o| !o.slots.is_empty())
    }) {
        client.open_container().cloned()
    } else {
        println!("  container content never arrived");
        Some(open)
    }
}

fn dump(c: &GameClient, label: &str) {
    let open = c.open_container();
    match open {
        Some(o) => {
            println!("{} menu={} id={} slots={} title={:?} props={:?}", label, o.menu_type, o.id, o.slots.len(), o.title, o.properties);
            for (i, s) in o.slots.iter().enumerate().take(4) {
                if !s.is_empty() { println!("    slot {}: {} x{} name={:?}", i, s.item_id_name().unwrap_or("?"), s.count, s.custom_name); }
            }
        }
        None => println!("{} no open container", label),
    }
    let cur = c.cursor_item();
    println!("{} cursor={} x{} name={:?}", label, if cur.is_empty() { "empty" } else { cur.item_id_name().unwrap_or("?") }, cur.count, cur.custom_name);
    for i in 0..2 {
        if let Some(s) = c.inventory_item(i) {
            println!("{} inv{}={} x{} name={:?}", label, i, s.item_id_name().unwrap_or("?"), s.count, s.custom_name);
        }
    }
}

fn main() {
    let addr = std::env::args().nth(1).unwrap_or_else(|| "127.0.0.1:25565".into());
    let name = format!("Station{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() % 1_000_000).unwrap_or(0));
    let mut client = GameClient::connect(&addr, &name, Duration::from_secs(20)).expect("connect");
    client.set_verbose(std::env::var("XYCL_DEBUG").is_ok());
    wait_until(&mut client, 10000, |c| c.is_play() && c.position().is_some() && c.chunks_received() >= 4);
    run_for(&mut client, 2500);
    let pos = client.position().expect("pos");
    let bx = pos[0].floor() as i32 + 2;
    let by = pos[1].floor() as i32;
    let bz = pos[2].floor() as i32;
    println!("POS {:.2} {:.2} {:.2} TARGET {} {} {} NAME {}", pos[0], pos[1], pos[2], bx, by, bz, name);
    println!("  rcon peaceful: {}", rcon("difficulty peaceful").trim());

    // --- Anvil ---
    println!("== anvil ==");
    println!("  rcon give: {}", rcon(&format!("item replace entity {name} container.0 with minecraft:diamond_sword 1")).trim());
    println!("  rcon xp: {}", rcon(&format!("xp set {name} 30 levels")).trim());
    println!("  rcon setblock: {}", rcon(&format!("setblock {bx} {by} {bz} minecraft:anvil")).trim());
    run_for(&mut client, 500);
    if let Some(open) = open_ready(&mut client, [bx, by, bz]) {
        dump(&client, "ANVIL open");
        let base = open.slots.len() as i32 - 36;
        let hotbar0 = base + 27;
        client.container_click(hotbar0, 0, 0).expect("click hotbar0");
        run_for(&mut client, 600);
        dump(&client, "ANVIL picked");
        client.container_click(0, 0, 0).expect("click input0");
        run_for(&mut client, 600);
        dump(&client, "ANVIL placed");
        client.rename_item("Excalibur").expect("rename");
        run_for(&mut client, 800);
        dump(&client, "ANVIL renamed");
        if let Some(o) = client.open_container() {
            if let Some(s) = o.slots.get(2) { println!("ANVIL result item={} x{} name={:?}", s.item_id_name().unwrap_or("?"), s.count, s.custom_name); }
        }
        client.container_click(2, 0, 0).expect("click result");
        run_for(&mut client, 700);
        dump(&client, "ANVIL took");
        client.container_click(hotbar0, 0, 0).expect("click hotbar0 back");
        run_for(&mut client, 700);
        dump(&client, "ANVIL stored");
        let _ = client.close_container();
        run_for(&mut client, 300);
    }
    println!("  rcon clear: {}", rcon(&format!("setblock {bx} {by} {bz} air")).trim());

    // --- Enchanting table ---
    println!("== enchanting ==");
    println!("  rcon give sword: {}", rcon(&format!("item replace entity {name} container.0 with minecraft:diamond_sword 1")).trim());
    println!("  rcon give lapis: {}", rcon(&format!("item replace entity {name} container.1 with minecraft:lapis_lazuli 3")).trim());
    println!("  rcon xp: {}", rcon(&format!("xp set {name} 30 levels")).trim());
    println!("  rcon setblock: {}", rcon(&format!("setblock {bx} {by} {bz} minecraft:enchanting_table")).trim());
    run_for(&mut client, 500);
    if let Some(open) = open_ready(&mut client, [bx, by, bz]) {
        dump(&client, "ENC open");
        let base = open.slots.len() as i32 - 36;
        let hotbar0 = base + 27;
        let hotbar1 = base + 28;
        client.container_click(hotbar0, 0, 0).expect("click hotbar0");
        run_for(&mut client, 600);
        client.container_click(0, 0, 0).expect("click enchant slot0");
        run_for(&mut client, 600);
        client.container_click(hotbar1, 0, 0).expect("click hotbar1");
        run_for(&mut client, 600);
        client.container_click(1, 0, 0).expect("click enchant slot1");
        run_for(&mut client, 900);
        dump(&client, "ENC loaded");
        if let Some(o) = client.open_container() {
            let costs = [o.properties.get(&0).copied().unwrap_or(0), o.properties.get(&1).copied().unwrap_or(0), o.properties.get(&2).copied().unwrap_or(0)];
            println!("ENC costs={:?}", costs);
            if costs[0] > 0 {
                client.container_button_click(o.id, 0).expect("enchant button 0");
                run_for(&mut client, 900);
                dump(&client, "ENC clicked");
                if let Some(o) = client.open_container() {
                    if let Some(s) = o.slots.get(0) { println!("ENC item after={} x{} name={:?} extra={:?}", s.item_id_name().unwrap_or("?"), s.count, s.custom_name, s); }
                }
            } else {
                println!("ENC no cost available, skipping button");
            }
        }
        let _ = client.close_container();
        run_for(&mut client, 300);
    }
    println!("  rcon clear: {}", rcon(&format!("setblock {bx} {by} {bz} air")).trim());

    // --- Brewing stand ---
    println!("== brewing ==");
    println!("  rcon give bottle: {}", rcon(&format!("item replace entity {name} container.0 with minecraft:potion[minecraft:potion_contents={{potion:\"minecraft:water\"}}] 1")).trim());
    println!("  rcon give wart: {}", rcon(&format!("item replace entity {name} container.1 with minecraft:nether_wart 1")).trim());
    println!("  rcon give blaze: {}", rcon(&format!("item replace entity {name} container.2 with minecraft:blaze_powder 1")).trim());
    println!("  rcon setblock: {}", rcon(&format!("setblock {bx} {by} {bz} minecraft:brewing_stand")).trim());
    run_for(&mut client, 500);
    if let Some(open) = open_ready(&mut client, [bx, by, bz]) {
        println!("  brewing menu={} title={:?} slots={}", open.menu_type, open.title, open.slots.len());
        dump(&client, "BREW open");
        let base = open.slots.len() as i32 - 36;
        let hotbar0 = base + 27;
        client.container_click(hotbar0, 0, 0).expect("click bottle");
        run_for(&mut client, 500);
        client.container_click(0, 0, 0).expect("place bottle");
        run_for(&mut client, 500);
        client.container_click(hotbar0 + 1, 0, 0).expect("click wart");
        run_for(&mut client, 500);
        client.container_click(3, 0, 0).expect("place wart");
        run_for(&mut client, 500);
        client.container_click(hotbar0 + 2, 0, 0).expect("click blaze");
        run_for(&mut client, 500);
        client.container_click(4, 0, 0).expect("place blaze");
        run_for(&mut client, 1200);
        dump(&client, "BREW loaded");
        let started = wait_until(&mut client, 15000, |c| {
            c.open_container().map_or(false, |o| o.properties.get(&0).copied().unwrap_or(0) > 0)
        });
        let props = client.open_container().map(|o| o.properties.clone()).unwrap_or_default();
        println!("BREW started={} props={:?}", started, props);
        let done = wait_until(&mut client, 30000, |c| {
            c.open_container().map_or(false, |o| o.properties.get(&0).copied().unwrap_or(0) == 0
                && o.slots.get(0).map_or(false, |s| s.item_id_name() == Some("minecraft:potion")))
        });
        let props = client.open_container().map(|o| o.properties.clone()).unwrap_or_default();
        println!("BREW done={} props={:?}", done, props);
        dump(&client, "BREW result");
        let _ = client.close_container();
        run_for(&mut client, 300);
    }
    println!("  rcon clear: {}", rcon(&format!("setblock {bx} {by} {bz} air")).trim());

    // --- Lectern ---
    println!("== lectern ==");
    let book = rcon(&format!("item replace entity {name} container.0 with minecraft:written_book[minecraft:written_book_content={{pages:[\"First page\",\"Second page\"],title:\"XYCL Book\",author:\"XYCL\"}}] 1"));
    println!("  rcon book: {}", book.trim());
    println!("  rcon setblock: {}", rcon(&format!("setblock {bx} {by} {bz} minecraft:lectern")).trim());
    run_for(&mut client, 500);
    client.select_hotbar(0).expect("select hotbar 0");
    run_for(&mut client, 150);
    if let Some(open) = open_ready(&mut client, [bx, by, bz]) {
        let cid = open.id;
        dump(&client, "LECTERN open");
        println!("LECTERN page={}", open.properties.get(&0).copied().unwrap_or(0));
        client.container_button_click(cid, 2).expect("next page");
        run_for(&mut client, 600);
        println!("LECTERN next page={}", client.open_container().and_then(|o| o.properties.get(&0)).copied().unwrap_or(0));
        client.container_button_click(cid, 1).expect("prev page");
        run_for(&mut client, 600);
        println!("LECTERN prev page={}", client.open_container().and_then(|o| o.properties.get(&0)).copied().unwrap_or(0));
        client.container_button_click(cid, 3).expect("take book");
        run_for(&mut client, 700);
        dump(&client, "LECTERN take");
        let _ = client.close_container();
        run_for(&mut client, 300);
    }
    println!("  rcon clear: {}", rcon(&format!("setblock {bx} {by} {bz} air")).trim());

    // --- Beacon ---
    println!("== beacon ==");
    for (half, y) in [(4i32, by - 4), (3, by - 3), (2, by - 2), (1, by - 1)] {
        let r = rcon(&format!("fill {} {} {} {} {} {} minecraft:iron_block", bx - half, y, bz - half, bx + half, y, bz + half));
        println!("  fill layer y={} half={}: {}", y, half, r.trim());
    }
    println!("  rcon beacon: {}", rcon(&format!("setblock {bx} {by} {bz} minecraft:beacon")).trim());
    println!("  rcon iron0: {}", rcon(&format!("item replace entity {name} container.0 with minecraft:iron_ingot 1")).trim());
    println!("  rcon iron1: {}", rcon(&format!("item replace entity {name} container.1 with minecraft:iron_ingot 1")).trim());
    run_for(&mut client, 500);
    if let Some(open) = open_ready(&mut client, [bx, by, bz]) {
        dump(&client, "BEACON open");
        // the beacon recomputes its pyramid level once every 80 ticks
        let levels_ready = wait_until(&mut client, 8000, |c| {
            c.open_container().map_or(false, |o| o.properties.get(&0).copied().unwrap_or(0) > 0)
        });
        let levels = client.open_container().and_then(|o| o.properties.get(&0)).copied().unwrap_or(0);
        println!("BEACON levels_ready={} levels={}", levels_ready, levels);
        if levels_ready {
            let open = client.open_container().cloned().expect("open");
            let base = open.slots.len() as i32 - 36;
            let hotbar0 = base + 27;
            let hotbar1 = base + 28;
            client.container_click(hotbar0, 0, 0).expect("click iron0");
            run_for(&mut client, 600);
            client.container_click(0, 0, 0).expect("place payment0");
            run_for(&mut client, 600);
            dump(&client, "BEACON paid0");
            let haste = xycl_game::builtin::MOB_EFFECT_NAMES.iter().position(|n| *n == "minecraft:haste").expect("haste id") as i32;
            let regen = xycl_game::builtin::MOB_EFFECT_NAMES.iter().position(|n| *n == "minecraft:regeneration").expect("regen id") as i32;
            println!("  effects haste={} regen={}", haste, regen);
            client.set_beacon_effects(Some(haste), None).expect("set beacon primary");
            run_for(&mut client, 800);
            dump(&client, "BEACON primary");
            client.container_click(hotbar1, 0, 0).expect("click iron1");
            run_for(&mut client, 600);
            client.container_click(0, 0, 0).expect("place payment1");
            run_for(&mut client, 600);
            dump(&client, "BEACON paid1");
            if levels >= 4 {
                client.set_beacon_effects(Some(haste), Some(regen)).expect("set beacon both");
                run_for(&mut client, 800);
                dump(&client, "BEACON both");
            } else {
                println!("BEACON levels {} < 4, skipping secondary", levels);
            }
        }
        let _ = client.close_container();
        run_for(&mut client, 300);
    }
    println!("== crafter ==");
    let _ = rcon(&format!("setblock {bx} {by} {bz} air"));
    println!("  rcon crafter: {}", rcon(&format!("setblock {bx} {by} {bz} minecraft:crafter")).trim());
    println!("  rcon planks0: {}", rcon(&format!("item replace entity {name} container.0 with minecraft:oak_planks 4")).trim());
    println!("  rcon planks1: {}", rcon(&format!("item replace entity {name} container.1 with minecraft:oak_planks 4")).trim());
    run_for(&mut client, 300);
    if let Some(open) = open_ready(&mut client, [bx, by, bz]) {
        println!("CRAFTER menu={} slots={} title={:?} props={:?}", open.menu_type, open.slots.len(), open.title, open.properties);
        // 合成器：槽 0..=8 为 3x3 输入格、9..=44 为玩家背包（36 槽）、45 为不可交互结果槽。
        client.container_click(36, 0, 0).expect("click planks0");
        run_for(&mut client, 250);
        client.container_click(0, 0, 0).expect("place planks0");
        run_for(&mut client, 250);
        client.container_click(37, 0, 0).expect("click planks1");
        run_for(&mut client, 250);
        client.container_click(3, 0, 0).expect("place planks1");
        run_for(&mut client, 400);
        let crafter_id = client.open_container().map_or(-1, |o| o.id);
        client.container_slot_state_changed(1, crafter_id, false).expect("disable slot 1");
        run_for(&mut client, 400);
        let disabled = wait_until(&mut client, 2000, |c| {
            c.open_container().map_or(false, |o| o.properties.get(&1) == Some(&1))
        });
        client.container_slot_state_changed(1, crafter_id, true).expect("enable slot 1");
        run_for(&mut client, 200);
        let reenabled = wait_until(&mut client, 2000, |c| {
            c.open_container().map_or(false, |o| o.properties.get(&1) == Some(&0))
        });
        println!("CRAFTER disabled={} reenabled={}", disabled, reenabled);
        client.container_slot_state_changed(3, crafter_id, true).expect("enable slot 3");
        run_for(&mut client, 400);
        let ready = wait_until(&mut client, 2000, |c| {
            c.open_container().map_or(false, |o| o.slots.get(45).map_or(false, |s| !s.is_empty()))
        });
        dump(&client, "CRAFTER placed");
        if let Some(o) = client.open_container() {
            if let Some(s) = o.slots.get(45) { println!("CRAFTER result_ready={} result={} x{}", ready, s.item_id_name().unwrap_or("?"), s.count); }
            println!("CRAFTER slot0={:?} slot3={:?} enabled0={:?} enabled3={:?} powered={:?}", o.slots.get(0).map(|s| s.item_id_name()), o.slots.get(3).map(|s| s.item_id_name()), o.properties.get(&0), o.properties.get(&3), o.properties.get(&9));
        }
        let _ = client.close_container();
        run_for(&mut client, 300);
    }
    let _ = rcon(&format!("setblock {bx} {by} {bz} air"));
    println!("STATION_TEST DONE");
}
