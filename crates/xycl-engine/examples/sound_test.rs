use std::path::Path;
use xycl_engine::sound::SoundRegistry;
use xycl_game::SoundEvent;

fn main() {
    let dir = std::env::args().nth(1).unwrap_or_else(|| "D:\\启动器工作区\\minecraft-26.4".into());
    let version = std::env::args().nth(2).unwrap_or_else(|| "26.4".into());
    let mut reg = SoundRegistry::open(Path::new(&dir), &version).expect("sound registry");
    println!("events={}", reg.event_count());
    let listener = [0.0, 80.0, 0.0];
    let events = [
        ("minecraft:block.grass.break", [2.0, 80.0, 0.0], 1.0, 1.0),
        ("minecraft:entity.zombie.ambient", [3.0, 80.0, 1.0], 1.0, 0.9),
        ("minecraft:block.stone.break", [1.0, 80.0, 0.0], 0.8, 1.1),
    ];
    let mut ok = 0;
    for (name, pos, volume, pitch) in events {
        let ev = SoundEvent { event: name.to_string(), source: 4, pos, entity: None, volume, pitch, seed: 0 };
        match reg.playback(&ev, listener) {
            Some(pb) => {
                let size = std::fs::metadata(&pb.path).map(|m| m.len()).unwrap_or(0);
                println!("PLAY {} -> {} vol={:.2} pitch={:.2} bytes={} event={}", name, pb.path, pb.volume, pb.pitch, size, pb.event);
                ok += 1;
            }
            None => println!("FAILED {name}"),
        }
    }
    // Distant sound should be attenuated to silence.
    let far = SoundEvent { event: "minecraft:block.grass.break".into(), source: 4, pos: [500.0, 80.0, 0.0], entity: None, volume: 1.0, pitch: 1.0, seed: 0 };
    println!("far={:?}", reg.playback(&far, listener).map(|p| p.volume));
    println!("SOUND_TEST OK played={ok}");
}