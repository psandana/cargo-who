// Copyright (c) Microsoft Corporation.
// Licensed under the MIT License.

//! `cargo-who`: Find which crates use a specific dependency.

use anyhow::Result;
use clap::Parser;
use tracing_subscriber::fmt::format::FmtSpan;

use cargo_who::cli::CargoCli;

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_target(false)
        .with_level(false)
        .with_span_events(FmtSpan::NONE)
        .without_time()
        .init();

    let CargoCli::Who(args) = CargoCli::parse();
    cargo_who::run(&args)
}
