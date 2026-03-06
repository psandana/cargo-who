# cargo-who

A cargo subcommand to find which workspace crates use a specific dependency, showing the full dependency tree path.

## Installation

```bash
cargo install --path .
```

## Usage

```bash
cargo who <dependency>
```

### Options

- `--manifest-path <PATH>` — Path to Cargo.toml (defaults to `./Cargo.toml`)
- `--help` — Print help
- `--version` — Print version

### Example

```bash
$ cargo who serde

Crates using 'serde':

my-app v0.1.0
├── serde v1.0.188 ◀ target
└── reqwest v0.11.20
    └── serde v1.0.188 ◀ target

my-lib v0.2.0
└── serde v1.0.188 ◀ target
```

## How it works

1. **SBOM detection** — Looks for SBOM files (`sbom.spdx.json`, `bom.json`, `sbom.cdx.json`, etc.) in the project directory. Supports both SPDX 2.3 and CycloneDX 1.4+ JSON formats.
2. **Cargo metadata fallback** — If no SBOM files are found, falls back to `cargo metadata` to resolve the dependency graph.
3. **Dependency tree** — Builds a pruned dependency tree showing only the paths from each workspace member to the target dependency.

## License

MIT
