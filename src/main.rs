//! zpath — gerencie as pastas do PATH no zsh.

mod cli;
mod config;
mod detect;
mod gui;
mod install;
mod zsh;

use clap::Parser;

fn main() -> anyhow::Result<()> {
    let args = cli::Cli::parse();
    match args.command {
        Some(cmd) => cli::run(cmd),
        None => gui::run(),
    }
}
