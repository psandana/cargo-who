//! `cargo-who`: Find which crates use a specific dependency.

use anyhow::Result;
use clap::Parser;

use cargo_who::cli::CargoCli;

fn main() -> Result<()> {
    let CargoCli::Who(args) = CargoCli::parse();
    cargo_who::run(&args, &mut std::io::stdout().lock())
}
