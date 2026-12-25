//! Live check: COMMANDS packet against the local server.
use std::time::Duration;
use xycl_game::commands::CommandNodeKind;
use xycl_game::GameClient;

fn main() {
    let addr = std::env::args().nth(1).unwrap_or_else(|| "127.0.0.1:25565".into());
    let name = format!("Cm{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() % 1_000_000).unwrap_or(0));
    let mut client = GameClient::connect(&addr, &name, Duration::from_secs(20)).expect("connect");
    client.set_verbose(true);
    client.run_for(Duration::from_secs(4)).expect("poll");
    let Some(tree) = client.command_tree() else {
        println!("NO COMMAND TREE");
        return;
    };
    let mut literals = 0usize;
    let mut arguments = 0usize;
    let mut executable = 0usize;
    let mut redirected = 0usize;
    let mut restricted = 0usize;
    let mut suggestions = 0usize;
    for node in &tree.nodes {
        match &node.kind {
            CommandNodeKind::Root => {}
            CommandNodeKind::Literal(_) => literals += 1,
            CommandNodeKind::Argument(_) => arguments += 1,
        }
        if node.is_executable() { executable += 1; }
        if node.redirect.is_some() { redirected += 1; }
        if node.is_restricted() { restricted += 1; }
        if node.has_custom_suggestions() { suggestions += 1; }
    }
    println!("nodes={} root={} literals={literals} arguments={arguments} executable={executable} redirected={redirected} restricted={restricted} suggestions={suggestions}", tree.nodes.len(), tree.root);
    if let Some(root) = tree.root_node() {
        println!("root children={:?}", root.children);
        for &child in root.children.iter().take(12) {
            if let Some(node) = tree.nodes.get(child as usize) {
                match &node.kind {
                    CommandNodeKind::Literal(name) => println!("  literal {name} children={} executable={}", node.children.len(), node.is_executable()),
                    CommandNodeKind::Argument(arg) => println!("  argument {} type={} value={:?}", arg.name, arg.argument_type.name(), arg.value),
                    CommandNodeKind::Root => println!("  root"),
                }
            }
        }
    }
    for (index, node) in tree.nodes.iter().enumerate() {
        if let CommandNodeKind::Argument(arg) = &node.kind {
            if arg.suggestions.is_some() || !matches!(arg.value, xycl_game::commands::ArgumentValue::None) {
                println!("ARG {index} {} type={} value={:?} suggestions={:?}", arg.name, arg.argument_type.name(), arg.value, arg.suggestions);
                if index > 0 { break; }
            }
        }
    }
    let _ = client.run_for(Duration::from_millis(50));
}
