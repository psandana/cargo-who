// Copyright (c) Microsoft Corporation.
// Licensed under the MIT License.

//! Command-line interface definitions for `cargo-who`.

use std::path::PathBuf;

use clap::{Args, Parser};

/// Cargo subcommand entry point.
///
/// Handles the `cargo who` invocation pattern where cargo passes
/// "who" as the first argument to the `cargo-who` binary.
#[derive(Parser, Debug)]
#[command(name = "cargo", bin_name = "cargo")]
pub enum CargoCli {
    /// Find which crates use a specific dependency.
    Who(WhoArgs),
}

/// Arguments for the `cargo who` command.
#[derive(Args, Debug, Clone)]
#[command(
    version,
    about = "Find which workspace crates use a specific dependency"
)]
pub struct WhoArgs {
    /// The dependency name to search for.
    pub dependency: String,

    /// Path to the Cargo.toml manifest.
    #[arg(long)]
    pub manifest_path: Option<PathBuf>,
}

impl WhoArgs {
    /// Returns the manifest path, defaulting to `./Cargo.toml`.
    #[must_use]
    pub fn manifest_path(&self) -> PathBuf {
        self.manifest_path
            .clone()
            .unwrap_or_else(|| PathBuf::from("Cargo.toml"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    #[test]
    fn test_parse_basic_args() {
        let cli = CargoCli::parse_from(["cargo", "who", "serde"]);
        let CargoCli::Who(args) = cli;
        assert_eq!(args.dependency, "serde");
        assert!(args.manifest_path.is_none());
    }

    #[test]
    fn test_parse_with_manifest_path() {
        let cli = CargoCli::parse_from([
            "cargo",
            "who",
            "tokio",
            "--manifest-path",
            "/some/Cargo.toml",
        ]);
        let CargoCli::Who(args) = cli;
        assert_eq!(args.dependency, "tokio");
        assert_eq!(
            args.manifest_path,
            Some(PathBuf::from("/some/Cargo.toml"))
        );
    }

    #[test]
    fn test_manifest_path_default() {
        let args = WhoArgs {
            dependency: "serde".into(),
            manifest_path: None,
        };
        assert_eq!(args.manifest_path(), PathBuf::from("Cargo.toml"));
    }

    #[test]
    fn test_manifest_path_custom() {
        let args = WhoArgs {
            dependency: "serde".into(),
            manifest_path: Some(PathBuf::from("/custom/Cargo.toml")),
        };
        assert_eq!(args.manifest_path(), PathBuf::from("/custom/Cargo.toml"));
    }
}
