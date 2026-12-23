use std::time::Duration;
use xycl_game::GameClient;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let addr = args.get(1).cloned().unwrap_or_else(|| "127.0.0.1:25565".to_string());
    let name = args.get(2).cloned().unwrap_or_else(|| "Chatter".to_string());
    let mut client = match GameClient::connect(&addr, &name, Duration::from_secs(20)) {
        Ok(c) => c,
        Err(e) => { eprintln!("connect failed: {e}"); std::process::exit(1); }
    };
    if let Err(e) = client.run_for(Duration::from_secs(2)) { eprintln!("run failed: {e}"); std::process::exit(2); }
    if let Err(e) = client.send_chat("hello from XYCL") { eprintln!("chat failed: {e}"); std::process::exit(3); }
    if let Err(e) = client.run_for(Duration::from_secs(1)) { eprintln!("run failed: {e}"); std::process::exit(4); }
    if let Err(e) = client.send_chat("/help") { eprintln!("command failed: {e}"); std::process::exit(3); }
    if let Err(e) = client.run_for(Duration::from_secs(2)) { eprintln!("run failed: {e}"); std::process::exit(4); }
    let chat: Vec<String> = client.chat().iter().cloned().collect();
    for line in &chat { println!("CHAT: {line}"); }
    let ok = chat.iter().any(|l| l.contains("hello from XYCL")) && chat.iter().any(|l| l.contains("help") || l.contains("指令") || l.contains("command"));
    println!("CHAT_TEST {}", if ok { "OK" } else { "MISSING" });
    if !ok { std::process::exit(5); }
}
