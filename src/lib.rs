//! Library for the `cargo-who` tool.
//!
//! Identifies which workspace crates depend on a given dependency,
//! showing the dependency tree between each workspace crate and the target.

#![deny(unsafe_code)]

pub mod cli;
pub mod display;
pub mod error;
pub mod graph;
pub mod metadata;
pub mod sbom;

use std::io::Write;
use std::path::Path;

use anyhow::Result;

use cli::WhoArgs;
use error::WhoError;
use graph::DependencyGraph;

/// Run the `cargo-who` tool with the given arguments.
///
/// Attempts SBOM detection first, falling back to `cargo metadata`.
/// Writes the dependency tree to the provided writer.
///
/// # Errors
///
/// Returns an error if both SBOM detection and `cargo metadata` fail,
/// or if writing to the output fails.
pub fn run(args: &WhoArgs, writer: &mut impl Write) -> Result<()> {
    let manifest_path = args.manifest_path();

    let graph = resolve_graph(&manifest_path)?;
    let trees = graph.find_users(&args.dependency);

    if trees.is_empty() {
        writeln!(writer, "No workspace crates found using '{}'.", args.dependency)?;
        return Ok(());
    }

    let output = display::format_trees(&trees, &args.dependency);
    write!(writer, "{output}")?;

    Ok(())
}

/// Resolve the dependency graph, trying SBOM first then `cargo metadata`.
fn resolve_graph(manifest_path: &Path) -> Result<DependencyGraph, WhoError> {
    match sbom::detect_and_parse(manifest_path) {
        Ok(graph) => Ok(graph),
        Err(_) => metadata::build_graph(manifest_path),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::{make_crate_id, CrateNode};
    use std::path::PathBuf;

    fn build_test_graph() -> DependencyGraph {
        let mut graph = DependencyGraph::new();

        graph.add_node(
            make_crate_id("my-app", "0.1.0"),
            CrateNode {
                name: "my-app".into(),
                version: "0.1.0".into(),
                is_workspace_member: true,
            },
        );
        graph.add_node(
            make_crate_id("serde", "1.0.188"),
            CrateNode {
                name: "serde".into(),
                version: "1.0.188".into(),
                is_workspace_member: false,
            },
        );

        graph.add_edge(
            &make_crate_id("my-app", "0.1.0"),
            make_crate_id("serde", "1.0.188"),
        );

        graph
    }

    #[test]
    fn test_run_with_matches() {
        let mut output = Vec::new();
        let args = WhoArgs {
            dependency: "serde".into(),
            manifest_path: Some(PathBuf::from("Cargo.toml")),
        };

        let graph = build_test_graph();
        let trees = graph.find_users(&args.dependency);
        assert!(!trees.is_empty());

        let formatted = display::format_trees(&trees, &args.dependency);
        write!(output, "{formatted}").unwrap();
        let result = String::from_utf8(output).unwrap();
        assert!(result.contains("my-app"));
        assert!(result.contains("serde"));
    }

    #[test]
    fn test_run_no_matches() {
        let graph = build_test_graph();
        let trees = graph.find_users("nonexistent");
        assert!(trees.is_empty());
    }

    #[test]
    fn test_run_with_real_project_found() {
        // Test the full run function with the real project manifest
        let args = WhoArgs {
            dependency: "serde".into(),
            manifest_path: Some(PathBuf::from("Cargo.toml")),
        };

        let mut output = Vec::new();
        let result = run(&args, &mut output);
        assert!(result.is_ok());

        let text = String::from_utf8(output).unwrap();
        assert!(text.contains("Crates using 'serde':"));
        assert!(text.contains("cargo-who"));
    }

    #[test]
    fn test_run_with_real_project_not_found() {
        // Test the full run function searching for a non-existent dependency
        let args = WhoArgs {
            dependency: "this-crate-definitely-does-not-exist-xyz".into(),
            manifest_path: Some(PathBuf::from("Cargo.toml")),
        };

        let mut output = Vec::new();
        let result = run(&args, &mut output);
        assert!(result.is_ok());

        let text = String::from_utf8(output).unwrap();
        assert!(text.contains("No workspace crates found"));
    }

    #[test]
    fn test_run_with_sbom_file() {
        let dir = tempfile::TempDir::new().unwrap();
        let manifest = dir.path().join("Cargo.toml");
        std::fs::write(&manifest, "").unwrap();

        let spdx_content = r#"{
            "spdxVersion": "SPDX-2.3",
            "SPDXID": "SPDXRef-DOCUMENT",
            "name": "test",
            "dataLicense": "CC0-1.0",
            "documentNamespace": "https://example.com",
            "packages": [
                {
                    "SPDXID": "SPDXRef-app",
                    "name": "test-app",
                    "versionInfo": "1.0.0",
                    "downloadLocation": "NOASSERTION"
                },
                {
                    "SPDXID": "SPDXRef-dep",
                    "name": "my-dep",
                    "versionInfo": "2.0.0",
                    "downloadLocation": "NOASSERTION"
                }
            ],
            "relationships": [
                {
                    "spdxElementId": "SPDXRef-DOCUMENT",
                    "relationshipType": "DESCRIBES",
                    "relatedSpdxElement": "SPDXRef-app"
                },
                {
                    "spdxElementId": "SPDXRef-app",
                    "relationshipType": "DEPENDS_ON",
                    "relatedSpdxElement": "SPDXRef-dep"
                }
            ]
        }"#;
        std::fs::write(dir.path().join("sbom.spdx.json"), spdx_content).unwrap();

        let args = WhoArgs {
            dependency: "my-dep".into(),
            manifest_path: Some(manifest),
        };

        let mut output = Vec::new();
        let result = run(&args, &mut output);
        assert!(result.is_ok());

        let text = String::from_utf8(output).unwrap();
        assert!(text.contains("test-app"));
        assert!(text.contains("my-dep"));
        assert!(text.contains("◀ target"));
    }

    #[test]
    fn test_resolve_graph_sbom_path() {
        let dir = tempfile::TempDir::new().unwrap();
        let manifest = dir.path().join("Cargo.toml");
        std::fs::write(&manifest, "").unwrap();

        let cdx = r#"{
            "bomFormat": "CycloneDX",
            "specVersion": "1.4",
            "version": 1,
            "metadata": {
                "component": {
                    "type": "application",
                    "name": "sbom-app",
                    "version": "1.0.0",
                    "bom-ref": "sbom-app@1.0.0"
                }
            },
            "components": [],
            "dependencies": []
        }"#;
        std::fs::write(dir.path().join("bom.json"), cdx).unwrap();

        let graph = resolve_graph(&manifest).unwrap();
        assert_eq!(graph.node_count(), 1);
    }

    #[test]
    fn test_resolve_graph_metadata_fallback() {
        // With the real Cargo.toml (no SBOM files next to it), should fall back
        let graph = resolve_graph(Path::new("Cargo.toml")).unwrap();
        assert!(graph.node_count() > 0);
    }
}
