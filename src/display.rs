// Copyright (c) Microsoft Corporation.
// Licensed under the MIT License.

//! Output formatting for dependency trees.
//!
//! Renders [`DepTree`] structures as human-readable tree diagrams
//! using Unicode box-drawing characters.

use std::fmt::Write;

use crate::graph::DepTree;

/// Formats a list of dependency trees as a human-readable string.
///
/// Produces output like:
/// ```text
/// Crates using 'serde':
///
/// my-app v0.1.0
/// ├── serde v1.0.188 ◀ target
/// └── reqwest v0.11.20
///     └── serde v1.0.188 ◀ target
/// ```
#[must_use]
pub fn format_trees(trees: &[DepTree], dependency: &str) -> String {
    let mut output = format!("Crates using '{dependency}':\n\n");

    for (i, tree) in trees.iter().enumerate() {
        if i > 0 {
            output.push('\n');
        }
        format_tree_node(tree, &mut output, "");
    }

    output
}

/// Recursively formats a single tree node with appropriate indentation and connectors.
fn format_tree_node(node: &DepTree, output: &mut String, prefix: &str) {
    let marker = if node.is_target { " ◀ target" } else { "" };

    let _ = writeln!(output, "{prefix}{} v{}{marker}", node.name, node.version);

    for (i, child) in node.children.iter().enumerate() {
        let is_last = i == node.children.len() - 1;
        let branch = if is_last { "└── " } else { "├── " };
        let next_prefix = if is_last {
            format!("{prefix}    ")
        } else {
            format!("{prefix}│   ")
        };

        let child_marker = if child.is_target { " ◀ target" } else { "" };
        let _ = writeln!(
            output,
            "{prefix}{branch}{} v{}{child_marker}",
            child.name, child.version,
        );

        // Recursively format grandchildren
        for (j, grandchild) in child.children.iter().enumerate() {
            format_subtree(grandchild, output, &next_prefix, j == child.children.len() - 1);
        }
    }
}

/// Recursively formats a subtree (grandchildren and deeper).
fn format_subtree(node: &DepTree, output: &mut String, prefix: &str, is_last: bool) {
    let branch = if is_last { "└── " } else { "├── " };
    let marker = if node.is_target { " ◀ target" } else { "" };

    let _ = writeln!(
        output,
        "{prefix}{branch}{} v{}{marker}",
        node.name, node.version,
    );

    let next_prefix = if is_last {
        format!("{prefix}    ")
    } else {
        format!("{prefix}│   ")
    };

    for (i, child) in node.children.iter().enumerate() {
        let child_is_last = i == node.children.len() - 1;
        format_subtree(child, output, &next_prefix, child_is_last);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_target(name: &str, version: &str) -> DepTree {
        DepTree {
            name: name.into(),
            version: version.into(),
            is_target: true,
            is_workspace_member: false,
            children: vec![],
        }
    }

    fn make_node(name: &str, version: &str, children: Vec<DepTree>) -> DepTree {
        DepTree {
            name: name.into(),
            version: version.into(),
            is_target: false,
            is_workspace_member: false,
            children,
        }
    }

    fn make_root(name: &str, version: &str, children: Vec<DepTree>) -> DepTree {
        DepTree {
            name: name.into(),
            version: version.into(),
            is_target: false,
            is_workspace_member: true,
            children,
        }
    }

    #[test]
    fn test_format_single_direct_dependency() {
        let trees = vec![make_root(
            "my-app",
            "0.1.0",
            vec![make_target("serde", "1.0.188")],
        )];

        let output = format_trees(&trees, "serde");
        assert!(output.contains("Crates using 'serde':"));
        assert!(output.contains("my-app v0.1.0"));
        assert!(output.contains("serde v1.0.188 ◀ target"));
    }

    #[test]
    fn test_format_transitive_dependency() {
        let trees = vec![make_root(
            "my-app",
            "0.1.0",
            vec![make_node(
                "reqwest",
                "0.11.20",
                vec![make_target("serde", "1.0.188")],
            )],
        )];

        let output = format_trees(&trees, "serde");
        assert!(output.contains("my-app v0.1.0"));
        assert!(output.contains("reqwest v0.11.20"));
        assert!(output.contains("serde v1.0.188 ◀ target"));
    }

    #[test]
    fn test_format_multiple_trees() {
        let trees = vec![
            make_root(
                "app-a",
                "1.0.0",
                vec![make_target("serde", "1.0.188")],
            ),
            make_root(
                "app-b",
                "2.0.0",
                vec![make_target("serde", "1.0.188")],
            ),
        ];

        let output = format_trees(&trees, "serde");
        assert!(output.contains("app-a v1.0.0"));
        assert!(output.contains("app-b v2.0.0"));
    }

    #[test]
    fn test_format_multiple_children() {
        let trees = vec![make_root(
            "my-app",
            "0.1.0",
            vec![
                make_target("serde", "1.0.188"),
                make_node(
                    "reqwest",
                    "0.11.20",
                    vec![make_target("serde", "1.0.188")],
                ),
            ],
        )];

        let output = format_trees(&trees, "serde");
        assert!(output.contains("├──"));
        assert!(output.contains("└──"));
    }

    #[test]
    fn test_format_deep_tree() {
        let trees = vec![make_root(
            "app",
            "1.0.0",
            vec![make_node(
                "a",
                "1.0.0",
                vec![make_node(
                    "b",
                    "1.0.0",
                    vec![make_target("target", "1.0.0")],
                )],
            )],
        )];

        let output = format_trees(&trees, "target");
        assert!(output.contains("app v1.0.0"));
        assert!(output.contains("a v1.0.0"));
        assert!(output.contains("b v1.0.0"));
        assert!(output.contains("target v1.0.0 ◀ target"));
    }

    #[test]
    fn test_format_header() {
        let trees = vec![make_root(
            "app",
            "1.0.0",
            vec![make_target("dep", "1.0.0")],
        )];

        let output = format_trees(&trees, "dep");
        assert!(output.starts_with("Crates using 'dep':"));
    }

    #[test]
    fn test_format_empty_trees() {
        let trees: Vec<DepTree> = vec![];
        let output = format_trees(&trees, "anything");
        assert_eq!(output, "Crates using 'anything':\n\n");
    }

    #[test]
    fn test_target_marker() {
        let trees = vec![make_root(
            "app",
            "1.0.0",
            vec![
                make_target("dep", "1.0.0"),
                make_node("mid", "1.0.0", vec![]),
            ],
        )];

        let output = format_trees(&trees, "dep");
        // Target should have marker
        assert!(output.contains("dep v1.0.0 ◀ target"));
        // Non-target should not
        assert!(output.contains("mid v1.0.0\n"));
        assert!(!output.contains("mid v1.0.0 ◀"));
    }
}
