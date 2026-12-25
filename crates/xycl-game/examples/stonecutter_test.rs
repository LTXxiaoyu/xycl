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
    for _ in 0..4 {
        aim(client, [at[0] as f64 + 0.5, at[1] as f64 + 0.5, at[2] as f64 + 0.5]);
        if let Some(hit) = client.raycast(4.5) {
            run_for(client, 100);
            let _ = client.use_item_on(hit.pos, hit.face);
            if wait_until(client, 2500, |c| c.open_container().is_some()) {
                return client.open_container().cloned();
            }
        }
        run_for(client, 300);
    }
    None
}

fn open_ready(client: &mut GameClient, at: [i32; 3]) -> Option<OpenContainer> {
    open_block(client, at)?;
    wait_until(client, 2500, |c| c.open_container().map_or(false, |o| !o.slots.is_empty()));
    client.open_container().cloned()
}

fn dump(c: &GameClient, label: &str) {
    match c.open_container() {
        Some(o) => {
            println!("{} menu={} id={} slots={} props={:?}", label, o.menu_type, o.id, o.slots.len(), o.properties);
            for i in 0..3 {
                if let Some(s) = o.slots.get(i) {
                    if !s.is_empty() { println!("    slot {}: {} x{}", i, s.item_id_name().unwrap_or("?"), s.count); }
                }
            }
        }
        None => println!("{} no open container", label),
    }
    let cur = c.cursor_item();
    println!("{} cursor={} x{}", label, if cur.is_empty() { "empty" } else { cur.item_id_name().unwrap_or("?") }, cur.count);
    if let Some(s) = c.inventory_item(0) { println!("{} inv0={} x{}", label, s.item_id_name().unwrap_or("?"), s.count); }
}

fn minecraft_key(id: &str) -> &str { id.strip_prefix("minecraft:").unwrap_or(id) }

fn main() {
    let addr = std::env::args().nth(1).unwrap_or_else(|| "127.0.0.1:25565".into());
    let name = format!("Stone{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() % 1_000_000).unwrap_or(0));
    let mut client = GameClient::connect(&addr, &name, Duration::from_secs(20)).expect("connect");
    client.set_verbose(std::env::var("XYCL_DEBUG").is_ok());
    wait_until(&mut client, 10000, |c| c.is_play() && c.position().is_some() && c.chunks_received() >= 4);
    run_for(&mut client, 2500);
    println!("rcon peaceful: {}", rcon("difficulty peaceful").trim());
    let pos = client.position().expect("pos");
    let bx = pos[0].floor() as i32 + 2;
    let by = pos[1].floor() as i32;
    let bz = pos[2].floor() as i32;
    println!("POS {:.2} {:.2} {:.2} TARGET {} {} {} NAME {}", pos[0], pos[1], pos[2], bx, by, bz, name);
    println!("rcon give: {}", rcon(&format!("item replace entity {name} container.0 with minecraft:stone 8")).trim());
    println!("rcon setblock: {}", rcon(&format!("setblock {bx} {by} {bz} minecraft:stonecutter")).trim());
    run_for(&mut client, 600);
    if let Some(open) = open_ready(&mut client, [bx, by, bz]) {
        dump(&client, "CUT open");
        let base = open.slots.len() as i32 - 36;
        let hotbar0 = base + 27;
        client.container_click(hotbar0, 0, 0).expect("pick stone");
        run_for(&mut client, 600);
        dump(&client, "CUT picked");
        client.container_click(0, 0, 0).expect("place input");
        run_for(&mut client, 900);
        dump(&client, "CUT input");
        let item_id = client.open_container().and_then(|o| o.slots.first()).filter(|s| !s.is_empty()).map(|s| s.item_id).unwrap_or(-1);
        let mut filtered_indices: Vec<usize> = Vec::new();
        for (index, entry) in client.stonecutter_recipes().iter().enumerate() {
            let accepts = match &entry.input {
                xycl_game::recipe::ItemHolderSet::Tag(tag) => client.contains_in_tag("minecraft:item", tag, item_id),
                xycl_game::recipe::ItemHolderSet::Ids(ids) => ids.contains(&item_id),
            };
            if accepts { filtered_indices.push(index); }
        }
        let filtered_len = filtered_indices.len();
        println!("CUT input item_id={} total_recipes={} filtered={}", item_id, client.stonecutter_recipes().len(), filtered_len);
        for (button, index) in filtered_indices.iter().take(6).enumerate() {
            let result = format!("{:?}", client.stonecutter_recipes()[*index].result);
            println!("  button {} result {}", button, &result[..result.len().min(90)]);
        }
        let cid = open.id;
        for button in [0usize, 1usize.min(filtered_len.saturating_sub(1))] {
            if button >= filtered_len { continue; }
            client.container_button_click(cid, button as i32).expect("select recipe");
            run_for(&mut client, 800);
            let selected = client.open_container().and_then(|o| o.properties.get(&0)).copied().unwrap_or(-1);
            let result = client.open_container().and_then(|o| o.slots.get(1)).map(|s| (s.item_id_name().unwrap_or("?").to_string(), s.count));
            println!("CUT select button={} selected={} resultSlot={:?}", button, selected, result);
        }
        dump(&client, "CUT selected");
        if let Some(o) = client.open_container() {
            if o.slots.get(1).is_some_and(|s| !s.is_empty()) {
                client.container_click(1, 0, 0).expect("take result");
                run_for(&mut client, 700);
                dump(&client, "CUT took");
                client.container_click(hotbar0, 0, 0).expect("store result");
                run_for(&mut client, 700);
                dump(&client, "CUT stored");
            }
        }
        let _ = client.close_container();
        run_for(&mut client, 300);
        let _ = minecraft_key("");
    }
    println!("rcon clear: {}", rcon(&format!("setblock {bx} {by} {bz} air")).trim());
    println!("DONE");
}
