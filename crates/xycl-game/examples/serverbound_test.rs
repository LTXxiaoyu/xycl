use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};
use xycl_game::GameClient;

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
        if len > 65536 { return all; }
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

fn main() {
    let addr = std::env::args().nth(1).unwrap_or_else(|| "127.0.0.1:25565".into());
    let name = format!("SbTest{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() % 1_000_000).unwrap_or(0));
    let mut client = GameClient::connect(&addr, &name, Duration::from_secs(20)).expect("connect");
    run_for(&mut client, 1500);
    println!("CONNECTED {name} play={}", client.is_play());
    println!("op: {}", rcon(&format!("op {name}")));
    println!("difficulty: {}", rcon("difficulty peaceful"));

    let results = [
        ("client_information", client.send_client_information()),
        ("chat_ack", client.acknowledge_chat(0)),
        ("lock_difficulty", client.lock_difficulty(false)),
        ("change_difficulty", client.change_difficulty(2)),
        ("change_game_mode", client.change_game_mode(1)),
        ("paddle_boat", client.paddle_boat(false, false)),
        ("player_abilities", client.send_player_abilities(false)),
        ("spectator_stop", client.spectator_action(None)),
        ("bundle_select", client.select_bundle_item(0, 0)),
        ("custom_payload", client.send_custom_payload("xycl:test", b"hello")),
        ("move_vehicle", client.move_vehicle(8.5, 71.0, 8.5, 0.0, 0.0, true)),
    ];
    for (label, result) in results {
        println!("SEND {label}: {:?}", result.map(|_| "ok"));
    }
    run_for(&mut client, 500);
    println!("AFTER_BATCH play={}", client.is_play());

    println!("setblock: {}", rcon("setblock 8 70 8 chest replace"));
    run_for(&mut client, 400);
    println!("query_block: {:?}", client.query_block_entity_tag(777, [8, 70, 8]).map(|_| "ok"));
    let got = wait_until(&mut client, 3000, |c| c.tag_query().map_or(false, |(tx, _)| *tx == 777));
    println!("TAG_QUERY arrived={got} value={:?}", client.tag_query().map(|(tx, nbt)| (*tx, nbt.is_some())));

    println!("give: {}", rcon(&format!("item replace entity {name} container.0 with minecraft:writable_book 1")));
    run_for(&mut client, 600);
    let book = client.edit_book(0, &["Hello XYCL".to_string(), "Second page".to_string()], Some("XYCL Book"));
    println!("edit_book: {:?}", book.map(|_| "ok"));
    run_for(&mut client, 600);
    println!("selected_item: {}", rcon(&format!("data get entity {name} SelectedItem")));

    // Ping round trip (PongResponse echoes the request time).
    let ping_time = 1_234_567_890i64;
    println!("ping_request: {:?}", client.ping_request(ping_time).map(|_| "ok"));
    let pong = wait_until(&mut client, 3000, |c| c.pong_time() == Some(ping_time));
    println!("PONG arrived={pong} time={:?}", client.pong_time());

    // Position / rotation / status move packets using the current position.
    let (px, py, pz) = client.position().map_or((8.5, 71.0, 8.5), |p| (p[0], p[1], p[2]));
    println!("move_pos: {:?}", client.send_move_player_pos(px, py, pz, true, false).map(|_| "ok"));
    println!("move_rot: {:?}", client.send_move_player_rot(180.0, 0.0, true, false).map(|_| "ok"));
    println!("move_status: {:?}", client.send_move_player_status(true, false).map(|_| "ok"));
    run_for(&mut client, 300);
    println!("AFTER_MOVE play={} pos={:?}", client.is_play(), client.position());

    // Command block data update.
    println!("setblock command_block: {}", rcon("setblock 8 70 8 command_block replace"));
    run_for(&mut client, 400);
    println!("set_command_block: {:?}", client.set_command_block([8, 70, 8], "say xycl-cmd", 0, true, false, false).map(|_| "ok"));
    run_for(&mut client, 400);
    println!("command_block_data: {}", rcon("data get block 8 70 8"));

    // Structure block data update.
    println!("setblock structure_block: {}", rcon("setblock 8 70 8 structure_block replace"));
    run_for(&mut client, 400);
    let structure = xycl_game::serverbound::StructureBlockUpdate {
        pos: [8, 70, 8], update_type: 0, mode: 3, name: "xycl:demo", offset: [0, 1, 0], size: [2, 3, 4],
        mirror: 1, rotation: 1, data: "xycl-meta", ignore_entities: true, strict: false,
        show_air: true, show_bounding_box: false, integrity: 0.5, seed: 300,
    };
    println!("set_structure_block: {:?}", client.set_structure_block(&structure).map(|_| "ok"));
    run_for(&mut client, 400);
    println!("structure_block_data: {}", rcon("data get block 8 70 8"));

    // Jigsaw block data update.
    println!("setblock jigsaw: {}", rcon("setblock 8 70 8 jigsaw replace"));
    run_for(&mut client, 400);
    println!("set_jigsaw_block: {:?}", client.set_jigsaw_block([8, 70, 8], "minecraft:bottom", "minecraft:building", "minecraft:woodland_mansion", "minecraft:planks", "rollable", 5, 2).map(|_| "ok"));
    run_for(&mut client, 400);
    println!("jigsaw_block_data: {}", rcon("data get block 8 70 8"));

    // Test block message/mode update.
    println!("setblock test_block: {}", rcon("setblock 8 70 8 test_block replace"));
    run_for(&mut client, 400);
    println!("set_test_block: {:?}", client.set_test_block([8, 70, 8], 0, "xycl-msg").map(|_| "ok"));
    run_for(&mut client, 400);
    println!("test_block_data: {}", rcon("data get block 8 70 8"));

    // Test instance block action (SET = 2).
    println!("setblock test_instance_block: {}", rcon("setblock 8 70 8 test_instance_block replace"));
    run_for(&mut client, 400);
    println!("test_instance_action: {:?}", client.test_instance_block_action([8, 70, 8], 2, Some("minecraft:default"), [3, 4, 5], 0, true, 0, None).map(|_| "ok"));
    run_for(&mut client, 600);
    println!("test_instance_data: {}", rcon("data get block 8 70 8"));
    println!("test_instance_status: {:?}", client.test_instance_status());

    // Command block minecart data update.
    println!("summon command_block_minecart: {}", rcon(&format!("summon command_block_minecart {px} {py} {pz}")));
    run_for(&mut client, 600);
    if let Some((id, kind)) = client.entities().iter().find(|(_, e)| client.entity_type_name(e.kind as u32) == Some("minecraft:command_block_minecart")).map(|(id, e)| (*id, e.kind)) {
        println!("cart entity id={id} kind={kind}");
        println!("set_command_minecart: {:?}", client.set_command_minecart(id, "say xycl-cart", true).map(|_| "ok"));
        run_for(&mut client, 400);
        println!("cart_data: {}", rcon(&format!("data get entity @e[type=minecraft:command_block_minecart,limit=1]")));
    } else {
        println!("cart entity not found");
    }

    println!("setblock air: {}", rcon("setblock 8 70 8 air replace"));
    println!("DONE play={} pos={:?}", client.is_play(), client.position());
}
