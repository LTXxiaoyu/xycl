use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;
use xycl_game::GameClient;

fn rcon(cmd: &str) -> String {
    let mut s = TcpStream::connect("127.0.0.1:25575").expect("rcon connect");
    let mut send = |ty: i32, id: i32, payload: &str| {
        let mut body = Vec::new();
        body.extend_from_slice(&id.to_le_bytes());
        body.extend_from_slice(&ty.to_le_bytes());
        body.extend_from_slice(payload.as_bytes());
        body.push(0);
        body.push(0);
        let mut pkt = (body.len() as i32).to_le_bytes().to_vec();
        pkt.extend_from_slice(&body);
        s.write_all(&pkt).unwrap();
        let mut len = [0u8; 4];
        s.read_exact(&mut len).unwrap();
        let n = i32::from_le_bytes(len) as usize;
        let mut buf = vec![0u8; n];
        s.read_exact(&mut buf).unwrap();
        String::from_utf8_lossy(&buf[8..buf.len().saturating_sub(2)]).to_string()
    };
    let auth = send(3, 1, "xycltest");
    if auth.contains("failed") { panic!("rcon auth failed: {auth}"); }
    let resp = send(2, 2, cmd);
    std::thread::sleep(Duration::from_millis(150));
    resp
}

fn dump(c: &GameClient, label: &str) {
    let hotbar: Vec<String> = c.hotbar().iter().map(|(slot, st)| format!("{slot}:{} x{} [{}]", st.item_id_name().unwrap_or("?"), st.count, st.display_name().unwrap_or("?"))).collect();
    println!("{label}: held_slot={} hotbar={:?} held={:?}", c.held_slot(), hotbar, c.held_item().map(|s| s.display_name()));
}

fn main() {
    let mut c = GameClient::connect("127.0.0.1:25565", "InvTest", Duration::from_secs(15)).expect("connect");
    c.set_verbose(true);
    let _ = c.run_for(Duration::from_millis(800));
    dump(&c, "fresh");
    println!("rcon: {}", rcon("give InvTest diamond_sword 1"));
    let _ = c.run_for(Duration::from_millis(400));
    dump(&c, "after sword");
    println!("rcon: {}", rcon("give InvTest stone 5"));
    let _ = c.run_for(Duration::from_millis(400));
    dump(&c, "after stone");
    println!("rcon: {}", rcon("item replace entity InvTest weapon.offhand with shield"));
    let _ = c.run_for(Duration::from_millis(400));
    dump(&c, "after offhand");
    println!("INVENTORY_TEST DONE");
}
