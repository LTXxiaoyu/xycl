use std::time::Duration;
use xycl_game::GameClient;
fn main() {
    let mut a = GameClient::connect("127.0.0.1:25565", "LoadProbe", Duration::from_secs(15)).expect("connect");
    a.set_verbose(false);
    for _ in 0..16 { let _ = a.run_for(Duration::from_millis(150)); }
    let p = a.position().unwrap();
    let (px, py, pz) = (p[0].floor() as i32, p[1] as i32, p[2].floor() as i32);
    for dy in -3..2 { println!("state at y={} : {}", py+dy, a.world().block_state(px, py+dy, pz)); }
    a.set_look(45.0, 75.0);
    let _ = a.run_for(Duration::from_millis(300));
    let hit = a.raycast(4.0).unwrap();
    println!("hit={:?} state={} chunks={}", hit, a.world().block_state(hit.pos[0], hit.pos[1], hit.pos[2]), a.chunks_received());
    match a.use_item() { Ok(h) => println!("use_item ok {:?}", h), Err(e) => println!("use_item err {e}") }
    let _ = a.run_for(Duration::from_millis(700));
    println!("after place: updates={} uses={} target_state={} above_state={}", a.block_updates(), a.uses(), a.world().block_state(hit.pos[0], hit.pos[1], hit.pos[2]), a.world().block_state(hit.pos[0], hit.pos[1]+2, hit.pos[2]));
    a.set_mining(true);
    let _ = a.run_for(Duration::from_millis(1800));
    a.set_mining(false);
    let _ = a.run_for(Duration::from_millis(400));
    println!("after mine: updates={} destroyed={} target_state={}", a.block_updates(), a.blocks_destroyed(), a.world().block_state(hit.pos[0], hit.pos[1], hit.pos[2]));
}
