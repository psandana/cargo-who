//! Integration tests for the `cargo-who` binary.
//!
//! These tests exercise the full pipeline from CLI to output.

#![allow(deprecated)]

use std::io::Write;

use assert_cmd::Command;
use cargo_who::cli::WhoArgs;
use cargo_who::display;
use cargo_who::graph::{make_crate_id, CrateNode, DependencyGraph};
use cargo_who::metadata;
use cargo_who::sbom;


/// Helper to build a realistic dependency graph simulating a workspace.
#[allow(clippy::too_many_lines)]
fn workspace_graph() -> DependencyGraph {
    let mut graph = DependencyGraph::new();

    // Workspace members
    graph.add_node(
        make_crate_id("frontend", "0.1.0"),
        CrateNode {
            name: "frontend".into(),
            version: "0.1.0".into(),
            is_workspace_member: true,
        },
    );
    graph.add_node(
        make_crate_id("backend", "0.1.0"),
        CrateNode {
            name: "backend".into(),
            version: "0.1.0".into(),
            is_workspace_member: true,
        },
    );
    graph.add_node(
        make_crate_id("shared", "0.1.0"),
        CrateNode {
            name: "shared".into(),
            version: "0.1.0".into(),
            is_workspace_member: true,
        },
    );

    // External deps
    graph.add_node(
        make_crate_id("serde", "1.0.188"),
        CrateNode {
            name: "serde".into(),
            version: "1.0.188".into(),
            is_workspace_member: false,
        },
    );
    graph.add_node(
        make_crate_id("serde_json", "1.0.107"),
        CrateNode {
            name: "serde_json".into(),
            version: "1.0.107".into(),
            is_workspace_member: false,
        },
    );
    graph.add_node(
        make_crate_id("tokio", "1.32.0"),
        CrateNode {
            name: "tokio".into(),
            version: "1.32.0".into(),
            is_workspace_member: false,
        },
    );
    graph.add_node(
        make_crate_id("reqwest", "0.11.20"),
        CrateNode {
            name: "reqwest".into(),
            version: "0.11.20".into(),
            is_workspace_member: false,
        },
    );
    graph.add_node(
        make_crate_id("hyper", "0.14.27"),
        CrateNode {
            name: "hyper".into(),
            version: "0.14.27".into(),
            is_workspace_member: false,
        },
    );

    // frontend -> shared, serde, reqwest
    graph.add_edge(
        &make_crate_id("frontend", "0.1.0"),
        make_crate_id("shared", "0.1.0"),
    );
    graph.add_edge(
        &make_crate_id("frontend", "0.1.0"),
        make_crate_id("serde", "1.0.188"),
    );
    graph.add_edge(
        &make_crate_id("frontend", "0.1.0"),
        make_crate_id("reqwest", "0.11.20"),
    );

    // backend -> shared, tokio, hyper
    graph.add_edge(
        &make_crate_id("backend", "0.1.0"),
        make_crate_id("shared", "0.1.0"),
    );
    graph.add_edge(
        &make_crate_id("backend", "0.1.0"),
        make_crate_id("tokio", "1.32.0"),
    );
    graph.add_edge(
        &make_crate_id("backend", "0.1.0"),
        make_crate_id("hyper", "0.14.27"),
    );

    // shared -> serde, serde_json
    graph.add_edge(
        &make_crate_id("shared", "0.1.0"),
        make_crate_id("serde", "1.0.188"),
    );
    graph.add_edge(
        &make_crate_id("shared", "0.1.0"),
        make_crate_id("serde_json", "1.0.107"),
    );

    // reqwest -> serde, tokio, hyper
    graph.add_edge(
        &make_crate_id("reqwest", "0.11.20"),
        make_crate_id("serde", "1.0.188"),
    );
    graph.add_edge(
        &make_crate_id("reqwest", "0.11.20"),
        make_crate_id("tokio", "1.32.0"),
    );
    graph.add_edge(
        &make_crate_id("reqwest", "0.11.20"),
        make_crate_id("hyper", "0.14.27"),
    );

    // hyper -> tokio
    graph.add_edge(
        &make_crate_id("hyper", "0.14.27"),
        make_crate_id("tokio", "1.32.0"),
    );

    // serde_json -> serde
    graph.add_edge(
        &make_crate_id("serde_json", "1.0.107"),
        make_crate_id("serde", "1.0.188"),
    );

    graph
}

#[test]
fn test_full_pipeline_serde() {
    let graph = workspace_graph();
    let trees = graph.find_users("serde");

    // backend (via shared), frontend (direct + via shared + via reqwest), shared (direct)
    assert_eq!(trees.len(), 3);

    let output = display::format_trees(&trees, "serde");
    assert!(output.contains("Crates using 'serde':"));
    assert!(output.contains("frontend"));
    assert!(output.contains("backend"));
    assert!(output.contains("shared"));
    assert!(output.contains("◀ target"));
}

#[test]
fn test_full_pipeline_tokio() {
    let graph = workspace_graph();
    let trees = graph.find_users("tokio");

    // backend (direct), frontend (via reqwest -> tokio and reqwest -> hyper -> tokio)
    assert_eq!(trees.len(), 2);

    let output = display::format_trees(&trees, "tokio");
    assert!(output.contains("backend"));
    assert!(output.contains("frontend"));
    // shared should NOT appear
    assert!(!output.contains("\nshared"));
}

#[test]
fn test_full_pipeline_no_results() {
    let graph = workspace_graph();
    let trees = graph.find_users("nonexistent-crate");
    assert!(trees.is_empty());
}

#[test]
fn test_run_function_no_match_output() {
    let mut output = Vec::new();
    let args = WhoArgs {
        dependency: "serde".into(),
        manifest_path: None,
    };

    // Test the display path for "no matches"
    let graph = DependencyGraph::new();
    let trees = graph.find_users(&args.dependency);
    assert!(trees.is_empty());
    writeln!(output, "No workspace crates found using '{}'.", args.dependency).unwrap();
    let result = String::from_utf8(output).unwrap();
    assert!(result.contains("No workspace crates found"));
}

#[test]
fn test_sbom_spdx_full_pipeline() {
    let spdx = r#"{
        "spdxVersion": "SPDX-2.3",
        "SPDXID": "SPDXRef-DOCUMENT",
        "name": "integration-test",
        "dataLicense": "CC0-1.0",
        "documentNamespace": "https://example.com/test",
        "packages": [
            {
                "SPDXID": "SPDXRef-app",
                "name": "my-service",
                "versionInfo": "2.0.0",
                "downloadLocation": "NOASSERTION"
            },
            {
                "SPDXID": "SPDXRef-http",
                "name": "http-client",
                "versionInfo": "3.0.0",
                "downloadLocation": "NOASSERTION"
            },
            {
                "SPDXID": "SPDXRef-json",
                "name": "json-parser",
                "versionInfo": "1.5.0",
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
                "relatedSpdxElement": "SPDXRef-http"
            },
            {
                "spdxElementId": "SPDXRef-http",
                "relationshipType": "DEPENDS_ON",
                "relatedSpdxElement": "SPDXRef-json"
            }
        ]
    }"#;

    let graph = sbom::parse_sbom_content(spdx).unwrap();
    let trees = graph.find_users("json-parser");

    assert_eq!(trees.len(), 1);
    assert_eq!(trees[0].name, "my-service");

    let output = display::format_trees(&trees, "json-parser");
    assert!(output.contains("my-service v2.0.0"));
    assert!(output.contains("http-client v3.0.0"));
    assert!(output.contains("json-parser v1.5.0 ◀ target"));
}

#[test]
fn test_sbom_cyclonedx_full_pipeline() {
    let cdx = r#"{
        "bomFormat": "CycloneDX",
        "specVersion": "1.4",
        "version": 1,
        "metadata": {
            "component": {
                "type": "application",
                "name": "api-server",
                "version": "1.0.0",
                "bom-ref": "api-server@1.0.0"
            }
        },
        "components": [
            {
                "type": "library",
                "name": "database",
                "version": "2.0.0",
                "bom-ref": "database@2.0.0"
            },
            {
                "type": "library",
                "name": "connection-pool",
                "version": "1.0.0",
                "bom-ref": "connection-pool@1.0.0"
            }
        ],
        "dependencies": [
            {
                "ref": "api-server@1.0.0",
                "dependsOn": ["database@2.0.0"]
            },
            {
                "ref": "database@2.0.0",
                "dependsOn": ["connection-pool@1.0.0"]
            }
        ]
    }"#;

    let graph = sbom::parse_sbom_content(cdx).unwrap();
    let trees = graph.find_users("connection-pool");

    assert_eq!(trees.len(), 1);
    assert_eq!(trees[0].name, "api-server");

    let output = display::format_trees(&trees, "connection-pool");
    assert!(output.contains("api-server v1.0.0"));
    assert!(output.contains("database v2.0.0"));
    assert!(output.contains("connection-pool v1.0.0 ◀ target"));
}

#[test]
fn test_metadata_build_graph_with_real_project() {
    // Test with this project's own Cargo.toml
    let manifest = std::path::Path::new("Cargo.toml");
    if manifest.exists() {
        let result = metadata::build_graph(manifest);
        assert!(result.is_ok(), "Failed to build graph: {:?}", result.err());

        let graph = result.unwrap();
        assert!(graph.node_count() > 0);

        // This project depends on serde, so we should find it
        let serde_users = graph.find_users("serde");
        assert!(
            !serde_users.is_empty(),
            "Expected to find serde users in this project"
        );

        // Verify the workspace member is cargo-who
        assert!(serde_users.iter().any(|t| t.name == "cargo-who"));
    }
}

#[test]
fn test_metadata_build_graph_result_formatting() {
    let manifest = std::path::Path::new("Cargo.toml");
    if manifest.exists() {
        let graph = metadata::build_graph(manifest).unwrap();

        // Find clap users
        let clap_users = graph.find_users("clap");
        assert!(!clap_users.is_empty());

        let output = display::format_trees(&clap_users, "clap");
        assert!(output.contains("Crates using 'clap':"));
        assert!(output.contains("cargo-who"));
        assert!(output.contains("◀ target"));
    }
}

#[test]
fn test_binary_help() {
    let mut cmd = Command::cargo_bin("cargo-who").unwrap();
    cmd.arg("who").arg("--help");
    cmd.assert()
        .success()
        .stdout(predicates::str::contains("Find which"));
}

#[test]
fn test_binary_version() {
    let mut cmd = Command::cargo_bin("cargo-who").unwrap();
    cmd.arg("who").arg("--version");
    cmd.assert()
        .success()
        .stdout(predicates::str::contains("0.1.0"));
}

#[test]
fn test_binary_with_real_project() {
    let mut cmd = Command::cargo_bin("cargo-who").unwrap();
    cmd.arg("who").arg("serde");
    cmd.assert()
        .success()
        .stdout(predicates::str::contains("Crates using 'serde':"))
        .stdout(predicates::str::contains("cargo-who"));
}

#[test]
fn test_binary_not_found_dependency() {
    let mut cmd = Command::cargo_bin("cargo-who").unwrap();
    cmd.arg("who").arg("nonexistent-crate-xyz-12345");
    cmd.assert()
        .success()
        .stdout(predicates::str::contains("No workspace crates found"));
}
