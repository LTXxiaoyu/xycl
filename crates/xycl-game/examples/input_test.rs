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

fn flag(client: &mut GameClient, name: &str, flag: &str) -> String {
    let out = rcon(&format!("execute as {name} at @s if predicate xycl:{flag}"));
    out.trim().to_string()
}

fn main() {
    let addr = std::env::args().nth(1).unwrap_or_else(|| "127.0.0.1:25565".into());
    let name = std::env::args().nth(2).unwrap_or_else(|| "XyclInput".into());
    let mut client = GameClient::connect(&addr, &name, Duration::from_secs(20)).expect("connect");
    let mut waited = 0;
    while !client.is_play() && waited < 10000 { let _ = client.run_for(Duration::from_millis(100)); waited += 100; }
    assert!(client.is_play(), "never reached play");
    run_for(&mut client, 1500);
    println!("initial: sprint={} sneak={}", flag(&mut client, &name, "sprinting"), flag(&mut client, &name, "sneaking"));

    let mut input = PlayerInput::default();
    input.forward = true;
    input.sprint = true;
    client.set_input(input);
    run_for(&mut client, 1500);
    println!("sprint on: sprint={} sneak={}", flag(&mut client, &name, "sprinting"), flag(&mut client, &name, "sneaking"));

    input.sprint = false;
    client.set_input(input);
    run_for(&mut client, 800);
    println!("sprint off: sprint={}", flag(&mut client, &name, "sprinting"));

    let mut sneak = PlayerInput::default();
    sneak.sneak = true;
    client.set_input(sneak);
    run_for(&mut client, 700);
    println!("sneak on: sneak={} sprint={}", flag(&mut client, &name, "sneaking"), flag(&mut client, &name, "sprinting"));

    client.set_input(PlayerInput::default());
    run_for(&mut client, 700);
    println!("sneak off: sneak={}", flag(&mut client, &name, "sneaking"));
    println!("DONE");
}
