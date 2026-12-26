//! Live check: mount screen open (donkey with chest), layout columns and slot moves.
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};
use xycl_game::{GameClient, PlayerInput};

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
        if len > 8192 { return all; }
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

fn hotbar_slot(open: &xycl_game::OpenContainer, hotbar: i32) -> i32 {
    (open.slots.len() as i32 - 36) + 27 + hotbar
}

fn main() {
    let addr = std::env::args().nth(1).unwrap_or_else(|| "127.0.0.1:25565".into());
    let name = std::env::args().nth(2).unwrap_or_else(|| "XyclMount".into());
    let creature = std::env::args().nth(3).unwrap_or_else(|| "minecraft:donkey".into());
    let mut c = GameClient::connect(&addr, &name, Duration::from_secs(20)).expect("connect");
    c.set_verbose(true);
    wait_until(&mut c, 15000, |c| c.is_play() && c.position().is_some() && c.chunks_received() >= 4);
    run_for(&mut c, 1500);
    println!("  rcon peaceful: {}", rcon("difficulty peaceful").trim());
    let pos = c.position().expect("pos");
    let (sx, sy, sz) = (pos[0] + 2.0, pos[1], pos[2]);
    let nbt = if creature == "minecraft:donkey" { "{Tame:1b,ChestedHorse:1b,NoAI:1b}" } else { "{Owner:\"00000000-0000-0000-0000-000000000001\",NoAI:1b}" };
    println!("  rcon summon: {}", rcon(&format!("summon {creature} {sx} {sy} {sz} {nbt}")).trim());
    let mut target = None;
    let deadline = Instant::now() + Duration::from_secs(8);
    while Instant::now() < deadline && target.is_none() {
        c.run_for(Duration::from_millis(100)).ok();
        for (id, e) in c.entities() {
            let kind_name = c.entity_type_name(e.kind as u32).unwrap_or("?");
            if kind_name == creature {
                println!("sees {kind_name} id={id} pos={:?}", e.pos);
                target = Some(*id);
                break;
            }
        }
    }
    let Some(donkey) = target else { println!("NO_MOUNT"); return; };
    rcon(&format!("item replace entity {name} container.0 with minecraft:saddle 1"));
    let storage = creature == "minecraft:donkey";
    if storage { rcon(&format!("item replace entity {name} container.2 with minecraft:brick 5")); }
    let got = wait_until(&mut c, 4000, |c| c.inventory_item(0).map(|s| !s.is_empty()).unwrap_or(false) && (!storage || c.inventory_item(2).map(|s| !s.is_empty()).unwrap_or(false)));
    println!("  inventory loaded={got} hotbar0={:?} hotbar2={:?}", c.inventory_item(0).cloned(), c.inventory_item(2).cloned());
    c.set_input(PlayerInput { sneak: true, ..Default::default() });
    run_for(&mut c, 300);
    c.interact_entity(donkey, 0, [0.0, 0.0, 0.0], true).expect("interact");
    let opened = wait_until(&mut c, 4000, |c| c.open_container().is_some());
    let Some(open) = c.open_container().cloned() else { println!("NO_MOUNT_SCREEN opened={opened}"); return; };
    run_for(&mut c, 400);
    let open = c.open_container().cloned().unwrap_or(open);
    println!("MOUNT id={} menu={} title={} columns={} slots={}", open.id, open.menu_type, open.title, open.columns, open.slots.len());
    let with_slots = wait_until(&mut c, 3000, |c| c.open_container().map(|o| !o.slots.is_empty()).unwrap_or(false));
    let open = c.open_container().cloned().unwrap_or(open);
    println!("  slots loaded={with_slots} count={}", open.slots.len());
    let hot0 = hotbar_slot(&open, 0);
    let hot2 = hotbar_slot(&open, 2);
    c.container_click(hot0, 0, 0).expect("pick saddle");
    let picked = wait_until(&mut c, 2000, |c| c.cursor_item().item_id_name() == Some("minecraft:saddle"));
    println!("  pick saddle from hotbar{s} -> {picked} cursor={:?}", c.cursor_item(), s = hot0);
    c.container_click(0, 0, 0).expect("place saddle");
    let placed = wait_until(&mut c, 2000, |c| c.open_container().and_then(|o| o.slots.get(0)).map(|s| s.item_id_name() == Some("minecraft:saddle")).unwrap_or(false));
    println!("  place saddle -> {placed}");
    if storage {
        c.container_click(hot2, 0, 0).expect("pick brick");
        let picked = wait_until(&mut c, 2000, |c| c.cursor_item().item_id_name() == Some("minecraft:brick"));
        println!("  pick brick from hotbar{s} -> {picked} cursor={:?}", c.cursor_item(), s = hot2);
        c.container_click(2, 0, 0).expect("place brick");
        let placed = wait_until(&mut c, 2000, |c| c.open_container().and_then(|o| o.slots.get(2)).map(|s| s.item_id_name() == Some("minecraft:brick") && s.count == 5).unwrap_or(false));
        println!("  place brick into storage -> {placed}");
    }
    let open = c.open_container().cloned().unwrap();
    for i in 0..open.slots.len() {
        if !open.slots[i].is_empty() { println!("  slot {i}: {:?} x{}", open.slots[i].item_id_name(), open.slots[i].count); }
    }
    if storage {
        c.container_click(2, 0, 0).expect("take brick");
        let _ = wait_until(&mut c, 2000, |c| c.cursor_item().item_id_name() == Some("minecraft:brick"));
        c.container_click(hot2, 0, 0).expect("return brick");
        let returned = wait_until(&mut c, 2000, |c| c.inventory_item(2).map(|s| s.item_id_name() == Some("minecraft:brick") && s.count == 5).unwrap_or(false));
        println!("  return brick to hotbar -> {returned}");
    } else {
        c.container_click(0, 0, 0).expect("take saddle");
        let _ = wait_until(&mut c, 2000, |c| c.cursor_item().item_id_name() == Some("minecraft:saddle"));
        c.container_click(hot0, 0, 0).expect("return saddle");
        let returned = wait_until(&mut c, 2000, |c| c.inventory_item(0).map(|s| s.item_id_name() == Some("minecraft:saddle")).unwrap_or(false));
        println!("  return saddle to hotbar -> {returned}");
    }
    c.close_container().expect("close");
    run_for(&mut c, 300);
    println!("  after close container={:?}", c.open_container().map(|o| o.id));
    println!("DONE");
}