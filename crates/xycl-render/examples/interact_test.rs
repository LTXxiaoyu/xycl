//! Integration probe for block interaction: gives itself blocks over RCON,
//! places a block with `use_item`, then mines it back with `set_mining`.
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};
use xycl_game::GameClient;
use xycl_render::assets::Assets;
use xycl_render::models::BlockModels;

fn rcon(cmd: &str) -> String {
    let mut s = TcpStream::connect(("127.0.0.1", 25575)).expect("rcon connect");
    s.set_read_timeout(Some(Duration::from_secs(3))).ok();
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
    s.write_all(&pkt(1, 3, "xycltest")).ok();
    let mut buf = [0u8; 1024];
    let _ = s.read(&mut buf);
    s.write_all(&pkt(2, 2, cmd)).ok();
    let mut all = Vec::new();
    let _ = s.read_to_end(&mut all);
    if all.len() < 14 { return String::new(); }
    String::from_utf8_lossy(&all[12..all.len() - 2]).to_string()
}

fn main() {
    let jar = std::env::args().nth(1).unwrap_or_else(|| "D:\\启动器工作区\\minecraft-26.4\\client.jar".into());
    let addr = std::env::args().nth(2).unwrap_or_else(|| "127.0.0.1:25565".into());
    let name = std::env::args().nth(3).unwrap_or_else(|| "Miner".into());
    let assets = Assets::open(std::path::Path::new(&jar)).expect("assets");
    let mut models = BlockModels::new(assets);
    let table = models.collision_table();
    let mut c = GameClient::connect(&addr, &name, Duration::from_secs(20)).expect("connect");
    c.set_verbose(true);
    c.set_solid_states(table);
    let deadline = Instant::now() + Duration::from_secs(15);
    while Instant::now() < deadline {
        c.run_for(Duration::from_millis(100)).expect("pump");
        if c.chunks_received() >= 9 && c.player().on_ground { break; }
    }
    let spawn = c.position().expect("position");
    println!("spawn={spawn:?} on_ground={} chunks={}", c.player().on_ground, c.chunks_received());
    println!("rcon gamemode: {:?}", rcon(&format!("gamemode creative {name}")));
    println!("rcon give: {:?}", rcon(&format!("give {name} minecraft:dirt 64")));
    c.run_for(Duration::from_millis(300)).expect("pump");
    // Scan yaw values for a floor top-face with free air above it, far enough
    // from the player that the placement is not blocked by their own body.
    let mut chosen: Option<(f32, f32, xycl_game::RayHit)> = None;
    for step in 0..24 {
        let yaw = step as f32 * 15.0;
        c.set_look(yaw, 35.0);
        if let Some(h) = c.raycast(5.0) {
            if h.face == 1 {
                let pp = [h.pos[0], h.pos[1] + 1, h.pos[2]];
                let dx = pp[0] as f64 + 0.5 - spawn[0];
                let dz = pp[2] as f64 + 0.5 - spawn[2];
                if c.world().block_state(pp[0], pp[1], pp[2]) == 0 && (dx * dx + dz * dz).sqrt() > 1.2 {
                    chosen = Some((yaw, 35.0, h));
                    break;
                }
            }
        }
    }
    let Some((cyaw, cpitch, hit)) = chosen else { println!("NO_VALID_TARGET"); return; };
    c.set_look(cyaw, cpitch);
    c.run_for(Duration::from_millis(200)).expect("pump");
    let hit = c.raycast(5.0).unwrap_or(hit);
    println!("raycast={hit:?} yaw={cyaw} pitch={cpitch}");
    let place_pos = [
        hit.pos[0] + match hit.face { 4 => -1, 5 => 1, _ => 0 },
        hit.pos[1] + match hit.face { 0 => -1, 1 => 1, _ => 0 },
        hit.pos[2] + match hit.face { 2 => -1, 3 => 1, _ => 0 },
    ];
    let before_place = c.world().block_state(place_pos[0], place_pos[1], place_pos[2]);
    println!("target={:?} face={} place_pos={place_pos:?} state_before={before_place}", hit.pos, hit.face);
    // One use action, then pump a bit for the server response.
    println!("use_item -> {:?}", c.use_item());
    let mut seen = 0u64;
    for _ in 0..20 {
        c.run_for(Duration::from_millis(100)).expect("pump");
        if c.world().block_state(place_pos[0], place_pos[1], place_pos[2]) != before_place { seen += 1; break; }
    }
    let placed_state = c.world().block_state(place_pos[0], place_pos[1], place_pos[2]);
    println!("after place: state={placed_state} changed={} updates={} uses={} seen={seen}", placed_state != before_place, c.block_updates(), c.uses());
    if c.world().block_state(place_pos[0], place_pos[1], place_pos[2]) == 0 { println!("PLACE_FAILED"); return; }
    // Point exactly at the placed block (it sits one block above the old hit).
    let eye = [spawn[0], spawn[1] + xycl_game::EYE_HEIGHT, spawn[2]];
    let center = [place_pos[0] as f64 + 0.5, place_pos[1] as f64 + 0.75, place_pos[2] as f64 + 0.5];
    let d = [center[0] - eye[0], center[1] - eye[1], center[2] - eye[2]];
    let yaw = (-d[0]).atan2(d[2]).to_degrees() as f32;
    let pitch = (-d[1]).atan2((d[0] * d[0] + d[2] * d[2]).sqrt()).to_degrees() as f32;
    c.set_look(yaw, pitch);
    c.run_for(Duration::from_millis(150)).expect("pump");
    println!("aim={:?} raycast={:?}", (yaw, pitch), c.raycast(4.5));
    c.set_mining(true);
    let start = Instant::now();
    let mut broke = false;
    while start.elapsed() < Duration::from_secs(4) {
        c.run_for(Duration::from_millis(100)).expect("pump");
        if c.world().block_state(place_pos[0], place_pos[1], place_pos[2]) == 0 { broke = true; break; }
    }
    c.set_mining(false);
    c.run_for(Duration::from_millis(300)).expect("pump");
    println!("after mine: broke={broke} state={} updates={} destroyed={} mining={:?}", c.world().block_state(place_pos[0], place_pos[1], place_pos[2]), c.block_updates(), c.blocks_destroyed(), c.mining_target());
    println!("RESULT {} (updates={} uses={} destroyed={})", if placed_state != 0 && broke { "OK" } else { "FAILED" }, c.block_updates(), c.uses(), c.blocks_destroyed());
}
