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
        body.push(0); body.push(0);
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
    let mut a = GameClient::connect("127.0.0.1:25565", "MobTester", Duration::from_secs(15)).expect("connect");
    for _ in 0..10 { let _ = a.run_for(Duration::from_millis(150)); }
    let ap = a.position().expect("pos");
    let zp = [ap[0], ap[1], ap[2] + 2.0];
    let cmd = format!("summon minecraft:zombie {:.3} {:.3} {:.3} {{NoAI:1b}}", zp[0], zp[1], zp[2]);
    println!("rcon: {} -> {}", cmd, rcon(&cmd));
    let _ = a.run_for(Duration::from_millis(800));
    let target = [zp[0], zp[1] + 1.0, zp[2]];
    let eye = [ap[0], ap[1] + 1.62, ap[2]];
    let d = [target[0]-eye[0], target[1]-eye[1], target[2]-eye[2]];
    let horiz = (d[0]*d[0]+d[2]*d[2]).sqrt();
    let yaw = (-d[0]).atan2(d[2]).to_degrees();
    let pitch = (-d[1]).atan2(horiz).to_degrees();
    a.set_look(yaw as f32, pitch as f32);
    let _ = a.run_for(Duration::from_millis(250));
    let id = a.entity_target(4.0);
    println!("look yaw={:.1} pitch={:.1} target={:?} A={:?}", yaw, pitch, id, a.position());
    if let Some(id) = id {
        a.attack_entity(id).expect("attack");
        let _ = a.run_for(Duration::from_millis(1200));
    }
    println!("rcon zombie health: {}", rcon("data get entity @e[type=minecraft:zombie,limit=1] Health"));
    println!("rcon zombie hurt: {}", rcon("data get entity @e[type=minecraft:zombie,limit=1] HurtTime"));
    let _ = rcon("kill @e[type=minecraft:zombie]");
}
