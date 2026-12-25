//! Live dialog probe: lists synchronized dialog definitions and exercises SHOW_DIALOG.
use std::time::{Duration, Instant};
use xycl_game::GameClient;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let addr = args.get(1).cloned().unwrap_or_else(|| "127.0.0.1:25565".into());
    let name = args.get(2).cloned().unwrap_or_else(|| "XyclDlg".into());
    let click: Option<usize> = args.get(3).and_then(|s| s.parse().ok());
    let input: Option<String> = args.get(4).cloned();
    let mut client = GameClient::connect(&addr, &name, Duration::from_secs(20)).expect("connect");
    let regs = client.registries();
    for id in 0..regs.len("minecraft:dialog") as u32 {
        if let Some(n) = regs.name_of("minecraft:dialog", id) {
            println!("DIALOG_DEF id={id} name={n} data={:?}", regs.data_of("minecraft:dialog", id));
        }
    }
    client.set_verbose(false);
    let started = Instant::now();
    let mut last = client.dialog_revision();
    let mut seen_chat = client.chat().len();
    let mut acted = false;
    while started.elapsed() < Duration::from_secs(25) {
        client.run_for(Duration::from_millis(100));
        if let Some(url) = client.take_dialog_url() { println!("OPEN_URL {url}"); }
        if let Some(clip) = client.take_dialog_clipboard() { println!("CLIPBOARD {clip}"); }
        if let Some(sug) = client.take_dialog_suggestion() { println!("SUGGEST {sug}"); }
        let chat = client.chat();
        if chat.len() > seen_chat {
            for line in chat.iter().skip(chat.len().saturating_sub(chat.len() - seen_chat)).take(chat.len() - seen_chat) { println!("CHAT {line}"); }
            seen_chat = chat.len();
        }
        if client.dialog_revision() != last {
            last = client.dialog_revision();
            if let Some(active) = client.dialog_screen() {
                println!("SHOWN kind={} title={:?} buttons={}", active.dialog.kind.name(), active.dialog.title, active.buttons.len());
                for (i, b) in active.buttons.iter().enumerate() {
                    println!("  BTN {i} role={} label={:?} width={} action={:?}", b.role.name(), b.label, b.width, b.action.as_ref().map(|a| a.kind_name()));
                }
                for (k, v) in &active.inputs { println!("  INPUT {k}={v:?}"); }
                for body in &active.dialog.body { println!("  BODY {body:?}"); }
                if !acted {
                    if let Some(spec) = &input {
                        if let Some((k, v)) = spec.split_once('=') { println!("SET_INPUT {k}={v:?} -> {}", client.set_dialog_input(k, v)); }
                    }
                    if let Some(idx) = click {
                        println!("CLICK {idx}");
                        if let Err(e) = client.dialog_click(idx) { println!("CLICK_ERR {e}"); }
                        acted = true;
                    }
                }
            } else { println!("CLEARED"); }
        }
    }
}