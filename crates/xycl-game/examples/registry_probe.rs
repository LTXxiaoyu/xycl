use std::time::Duration;
use xycl_game::GameClient;

fn main() {
    let addr = std::env::args().nth(1).unwrap_or_else(|| "127.0.0.1:25565".into());
    let mut client = GameClient::connect(&addr, "Probe", Duration::from_secs(20)).expect("connect");
    let regs: Vec<String> = client.registries().registry_names().iter().map(|s| s.to_string()).collect();
    println!("registries={} names={:?}", regs.len(), &regs[..regs.len().min(30)]);
    println!("items={} entity_types={} blocks={}", client.registries().len("minecraft:item"), client.registries().len("minecraft:entity_type"), client.registries().len("minecraft:block"));
    for name in ["minecraft:stone", "minecraft:diamond_sword", "minecraft:oak_log"] {
        println!("{name} -> {:?}", client.registries().id_of("minecraft:item", name));
    }
    let _ = client.run_for(Duration::from_secs(1));
    println!("connected={} play={}", client.position().is_some(), client.is_play());
}
