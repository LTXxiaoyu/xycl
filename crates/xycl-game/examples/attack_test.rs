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

fn main() {
    let addr = "127.0.0.1:25565".to_string();
    let mut a = GameClient::connect(&addr, "AttackA", Duration::from_secs(15)).expect("connect A");
    let mut b = GameClient::connect(&addr, "AttackB", Duration::from_secs(15)).expect("connect B");
    for _ in 0..10 { let _ = a.run_for(Duration::from_millis(150)); let _ = b.run_for(Duration::from_millis(150)); }
    let ap = a.position().expect("A pos");
    let cmd = format!("tp AttackB {:.3} {:.3} {:.3}", ap[0] + 2.0, ap[1], ap[2]);
    println!("rcon: {} -> {}", cmd, rcon(&cmd));
    for _ in 0..10 { let _ = a.run_for(Duration::from_millis(150)); let _ = b.run_for(Duration::from_millis(150)); }
    a.set_input(xycl_game::PlayerInput { forward: true, ..Default::default() });
    let _ = a.run_for(Duration::from_millis(1200));
    a.set_input(xycl_game::PlayerInput::default());
    let _ = a.run_for(Duration::from_millis(150));
    println!("rcon A pos after walk: {} / client {:?}", rcon("data get entity AttackA Pos"), a.position());
    let ap = a.position().unwrap();
    let bp = b.position().unwrap();
    println!("A={:?} B={:?} healthB={}", ap, bp, b.health());
    let target = [bp[0], bp[1] + 0.9, bp[2]];
    let eye = [ap[0], ap[1] + 1.62, ap[2]];
    let d = [target[0] - eye[0], target[1] - eye[1], target[2] - eye[2]];
    let horiz = (d[0] * d[0] + d[2] * d[2]).sqrt();
    let yaw = (-d[0]).atan2(d[2]).to_degrees();
    let pitch = (-d[1]).atan2(horiz).to_degrees();
    a.set_look(yaw as f32, pitch as f32);
    let _ = a.run_for(Duration::from_millis(200));
    let target_id = a.entity_target(3.5);
    println!("look yaw={:.1} pitch={:.1} target_id={:?}", yaw, pitch, target_id);
    for (id, e) in a.entities().iter() {
        let d2 = (e.pos[0]-ap[0]).powi(2) + (e.pos[1]-ap[1]).powi(2) + (e.pos[2]-ap[2]).powi(2);
        if d2 < 16.0 { println!("  entity id={} kind={} uuid={:02x?} pos={:?} yaw={:.1} pitch={:.1}", id, e.kind, e.uuid, e.pos, e.yaw, e.pitch); }
    }
    println!("rcon difficulty: {}", rcon("difficulty normal"));
    let Some(id) = target_id else { println!("ATTACK_TEST FAIL no target"); std::process::exit(1); };
    a.attack_entity(id).expect("attack");
    for _ in 0..8 { let _ = a.run_for(Duration::from_millis(100)); let _ = b.run_for(Duration::from_millis(100)); }
    let hp = b.health();
    println!("B health after attack = {hp}");
    println!("rcon health: {}", rcon("data get entity AttackB Health"));
    println!("rcon hurt: {}", rcon("data get entity AttackB HurtTime"));
    println!("rcon pos: {}", rcon("data get entity AttackB Pos"));
    println!("rcon uuid: {}", rcon("data get entity AttackB UUID"));
    println!("A sees entities now: {:?}", a.entities().iter().filter(|(_,e)| (e.pos[0]-ap[0]).abs()<3.0 && (e.pos[2]-ap[2]).abs()<3.0).map(|(id,e)| (*id, e.pos)).collect::<Vec<_>>());
    let _ = a.run_for(Duration::from_millis(100));
    let probe = a.attack_entity(999_999);
    let pr = a.run_for(Duration::from_millis(600));
    println!("invalid-entity probe: send={:?} run={:?} other_traffic={}", probe, pr.as_ref().err().map(|e| e.to_string()), { let _ = b.run_for(Duration::from_millis(100)); a.entities().len() });
    if hp < 20.0 { println!("ATTACK_TEST OK"); } else { println!("ATTACK_TEST FAIL health unchanged"); std::process::exit(1); }
}
