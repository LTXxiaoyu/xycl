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

fn open_ready(client: &mut GameClient, at: [i32; 3]) -> Option<OpenContainer> {
    for attempt in 0..4 {
        aim(client, [at[0] as f64 + 0.5, at[1] as f64 + 0.5, at[2] as f64 + 0.5]);
        if let Some(hit) = client.raycast(4.5) {
            run_for(client, 100);
            let _ = client.use_item_on(hit.pos, hit.face);
            if wait_until(client, 2500, |c| c.open_container().is_some()) {
                let open = client.open_container().cloned();
                if wait_until(client, 2500, |c| c.open_container().map_or(false, |o| !o.slots.is_empty())) {
                    return client.open_container().cloned();
                }
                println!("  attempt {attempt}: container content never arrived");
                return open;
            }
        }
        run_for(client, 300);
    }
    None
}

fn dump(c: &GameClient, label: &str) {
    if let Some(o) = c.open_container() {
        println!("{} menu={} id={} slots={} props={:?}", label, o.menu_type, o.id, o.slots.len(), o.properties);
        for (i, s) in o.slots.iter().enumerate().take(4) {
            if !s.is_empty() { println!("    slot {}: {} x{}", i, s.item_id_name().unwrap_or("?"), s.count); }
        }
        println!("{} patterns={:?}", label, c.loom_patterns());
    } else {
        println!("{} no open container", label);
    }
}

fn main() {
    let addr = std::env::args().nth(1).unwrap_or_else(|| "127.0.0.1:25565".into());
    let name = format!("Loom{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() % 1_000_000).unwrap_or(0));
    let mut client = GameClient::connect(&addr, &name, Duration::from_secs(20)).expect("connect");
    client.set_verbose(std::env::var("XYCL_DEBUG").is_ok());
    wait_until(&mut client, 10000, |c| c.is_play() && c.position().is_some() && c.chunks_received() >= 4);
    run_for(&mut client, 1500);
    let pos = client.position().expect("pos");
    let bx = pos[0].floor() as i32 + 2;
    let by = pos[1].floor() as i32;
    let bz = pos[2].floor() as i32;
    println!("POS {:.2} {:.2} {:.2} TARGET {} {} {} NAME {}", pos[0], pos[1], pos[2], bx, by, bz, name);
    rcon("difficulty peaceful");
    println!("  rcon loom: {}", rcon(&format!("setblock {bx} {by} {bz} minecraft:loom")).trim());
    println!("  rcon banner: {}", rcon(&format!("item replace entity {name} container.0 with minecraft:white_banner 1")).trim());
    println!("  rcon dye: {}", rcon(&format!("item replace entity {name} container.1 with minecraft:red_dye 1")).trim());
    println!("  rcon pattern: {}", rcon(&format!("item replace entity {name} container.2 with minecraft:creeper_banner_pattern 1")).trim());
    run_for(&mut client, 700);
    if let Some(open) = open_ready(&mut client, [bx, by, bz]) {
        dump(&client, "LOOM open");
        let base = open.slots.len() as i32 - 36;
        let hotbar0 = base + 27;
        let hotbar1 = base + 28;
        let hotbar2 = base + 29;
        client.container_click(hotbar0, 0, 0).expect("click banner");
        run_for(&mut client, 500);
        client.container_click(0, 0, 0).expect("place banner");
        run_for(&mut client, 500);
        client.container_click(hotbar1, 0, 0).expect("click dye");
        run_for(&mut client, 500);
        client.container_click(1, 0, 0).expect("place dye");
        run_for(&mut client, 900);
        dump(&client, "LOOM banner+dye");
        let props0 = client.open_container().and_then(|o| o.properties.get(&0)).copied();
        println!("LOOM props0={:?}", props0);
        client.container_button_click(open.id, 0).expect("select pattern 0");
        run_for(&mut client, 900);
        dump(&client, "LOOM selected");
        client.container_click(hotbar2, 0, 0).expect("click pattern item");
        run_for(&mut client, 500);
        client.container_click(2, 0, 0).expect("place pattern item");
        run_for(&mut client, 900);
        dump(&client, "LOOM with pattern item");
        if client.open_container().map_or(false, |o| o.slots.get(3).map_or(false, |s| !s.is_empty())) {
            client.container_click(3, 0, 0).expect("take result");
            run_for(&mut client, 700);
            let cur = client.cursor_item();
            println!("LOOM result cursor={} x{} name={:?}", if cur.is_empty() { "empty" } else { cur.item_id_name().unwrap_or("?") }, cur.count, cur.custom_name);
        }
        let _ = client.close_container();
        run_for(&mut client, 300);
    }
    println!("  rcon clear: {}", rcon(&format!("setblock {bx} {by} {bz} air")).trim());
    println!("DONE");
}