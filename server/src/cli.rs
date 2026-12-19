//! Admin CLI commands: `nano-server user list|remove <name>`.

use crate::state::{read_accounts, write_accounts};
use std::path::Path;

/// Returns `true` when the CLI handled a `user` subcommand.
pub fn user_command(root: &Path, args: &[String]) -> bool {
    if args.first().map(String::as_str) != Some("user") {
        return false;
    }
    let mut accounts = read_accounts(root);
    match (args.get(1).map(String::as_str), args.get(2)) {
        (Some("remove"), Some(name)) => {
            if accounts.remove(name.as_str()).is_some() {
                if let Err(e) = write_accounts(root, &accounts) {
                    eprintln!("failed to save accounts: {e}");
                    std::process::exit(1);
                }
                println!(
                    "Removed '{name}'. Their saves are still in {}/users/{name}.",
                    root.display()
                );
            } else {
                eprintln!("no user called '{name}'");
                std::process::exit(1);
            }
        }
        (Some("list"), _) => {
            if accounts.is_empty() {
                println!("No users yet. They are created from the Nano app.");
            }
            for (name, acc) in &accounts {
                println!("{name}  ({} signed-in device(s))", acc.tokens.len());
            }
        }
        _ => {
            eprintln!("usage: nano-server user list | remove <name>");
            std::process::exit(2);
        }
    }
    true
}
