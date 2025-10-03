# WARP.md

This file provides guidance to WARP (warp.dev) when working with code in this repository.

# Branch Party

## Project Overview

**Branch Party** is a Rust-based CLI tool for creating and maintaining "party branches."
A party branch is an automatically updated branch that merges multiple source branches (or other parties) into one for testing and deployment.

* **Goal:** simplify testing across multiple in-progress branches.
* **Features:**

  * Interactive CLI to select branches.
  * Configurable parties stored in YAML.
  * Recursive party membership (parties can include branches or other parties).
  * Deterministic merge ordering with conflict resolution policies.
  * JSON/Markdown run reports.
  * Safe GitOps (idempotent, no force pushes to protected branches).

---

## High-Level Requirements

* **Language:** Rust (stable, 2021 edition).
* **CLI framework:** `clap` with subcommands + autocompletion.
* **TUI / interactivity:** `inquire` (checkbox multi-select) or `ratatui` if full-screen.
* **Git integration:** `git2` crate, but may shell out to `git` for edge cases.
* **Serialization:** `serde`, `serde_yaml`, `serde_json`.
* **Graph handling:** `petgraph` for party DAG resolution.
* **Error handling:** `anyhow` or `color-eyre` for human-friendly errors.
* **Testing:** unit + integration with temp repos.

---

## CLI Commands

```
branch-party init                       # create default branch_party.yml
branch-party select --party <name>      # interactive branch selection, save to config
branch-party list                       # show all parties and members
branch-party graph --party <name>       # print dependency DAG, detect cycles
branch-party run --party <name>         # run merges into party branch
branch-party validate                   # check config and party DAG
```

---

## Config Schema (`branch_party.yml`)

```yaml
base_branch: main
parties:
  qa:
    members:
      - feature/a
      - feature/b
      - @payments
    merge_order: listed   # listed | newest_first | oldest_first
    conflict_policy:
      default: ours       # ours | theirs
      overrides:
        - { path: "Gemfile.lock", mode: "ours" }
        - { path: "yarn.lock",    mode: "theirs" }
  payments:
    members:
      - feature/pay-ux
      - feature/pay-api
```

* **`@party`** prefix references another party.
* Must detect cycles (invalid).

---

## Run Report Schema (`last_run.json`)

```json
{
  "destination": "branch-party/qa",
  "base": "main",
  "sources": ["feature/a", "feature/b", "feature/pay-ux", "feature/pay-api"],
  "merge_order": "listed",
  "results": [
    {"source":"feature/a","status":"merged","commit":"abc123","notes":""},
    {"source":"feature/b","status":"failed","notes":"conflict after overrides"}
  ],
  "created_branch": true,
  "pushed": true,
  "tag": "party-20251003.153000",
  "duration_ms": 1234
}
```

Markdown version (`last_run.md`) summarizes the above for humans.

---

## Project Structure

```
branch-party/
  Cargo.toml
  src/
    main.rs
    cli.rs           # CLI definitions (clap)
    config.rs        # Load/validate YAML
    party.rs         # DAG resolution, cycle detection
    gitops.rs        # Fetch, merge, conflict policy, push
    conflict.rs      # Ours/theirs overrides
    run.rs           # Orchestrator
    report.rs        # JSON + Markdown output
    tui.rs           # Interactive selection
tests/
  integration.rs     # temp repos, conflict scenarios
```

---

## Conflict Policy

* **Global default:** ours or theirs.
* **Overrides:** match file paths via glob patterns.
* **Algorithm:**

  1. Merge with strategy `-X ours/theirs`.
  2. Apply overrides (`git checkout --ours/--theirs path && git add path`).
  3. If unresolved, abort merge of that source, record as failed, continue.

---

## Development Commands

### Initial Setup
```bash
# Initialize the Rust workspace
cargo new --vcs git .
echo "[workspace]\nmembers = [\"crates/branch-party\", \"crates/branch_party_core\"]" >> Cargo.toml
mkdir -p crates
cargo new crates/branch_party_core --lib
cargo new crates/branch-party --bin

# Install development tools
cargo install cargo-watch cargo-nextest
```

### Building and Testing
```bash
# Build the project
cargo build
cargo build --release

# Run tests
cargo test
cargo nextest run  # if nextest is installed

# Run specific test
cargo test test_name
cargo test --package branch_party_core

# Watch for changes during development
cargo watch -x "test --lib"
cargo watch -x "run -- --help"
```

### Code Quality
```bash
# Format code
cargo fmt

# Check formatting without changing files
cargo fmt -- --check

# Run clippy lints
cargo clippy
cargo clippy -- -D warnings

# Run all quality checks
cargo fmt -- --check && cargo clippy -- -D warnings && cargo test
```

### Running the CLI
```bash
# Install locally for testing
cargo install --path crates/branch-party

# Run directly from source
cargo run --bin branch-party -- --help
cargo run --bin branch-party -- init
cargo run --bin branch-party -- plan --party qa

# Generate shell completions
cargo run --bin branch-party -- completions bash > branch-party.bash
```

### Integration Testing
```bash
# Run integration tests with temp git repos
cargo test --test integration

# Run smoke test script (when implemented)
scripts/smoke.sh

# Test with verbose output for debugging
cargo test -- --nocapture
RUST_LOG=debug cargo test test_name
```

---

## Architecture Overview

The project follows a workspace structure with separation of concerns:

### Crate Structure
- **`branch_party_core`**: Core business logic, data models, git operations
- **`branch-party`**: CLI interface, user interaction, command orchestration

### Key Architectural Patterns
- **Repository Pattern**: `GitRepo` trait abstracts git operations for testing
- **Command Pattern**: Each CLI subcommand is a separate module with consistent interface
- **Strategy Pattern**: Conflict resolution and merge ordering are pluggable strategies
- **Builder Pattern**: Configuration merges CLI args → env vars → config files → defaults

### Data Flow
1. **Config Resolution**: CLI → Env → Repo config → Global config → Defaults
2. **Plan Generation**: Config → Branch discovery → Dependency resolution → Merge plan
3. **Execution**: Plan → Git operations → Conflict handling → Report generation
4. **Reporting**: Results → JSON/Markdown → Storage → Display

### Error Handling Strategy
- Use `thiserror` for structured errors with context
- `anyhow` for CLI error propagation with user-friendly messages  
- Rich error context includes: operation, repo state, affected files
- Recoverable vs non-recoverable error classification

### Testing Strategy
- **Unit tests**: Pure functions, config parsing, graph algorithms
- **Integration tests**: Git operations with temporary repositories
- **Property tests**: Merge ordering invariants, config roundtrip
- **Snapshot tests**: CLI output formatting, report generation

---

## Agent Development Workflow

1. **Bootstrap:**

   * Generate `Cargo.toml` with dependencies.
   * Implement `cli.rs` scaffolding.

2. **Config & Party Resolution:**

   * Parse YAML config.
   * Expand parties → branches (DAG traversal).
   * Detect cycles.

3. **Interactive CLI:**

   * List remote branches via `git for-each-ref`.
   * Multi-select with `inquire`.
   * Save results to YAML under chosen party.

4. **Merge Engine:**

   * Create or update `branch-party/<party>`.
   * Merge sources in order.
   * Apply conflict policy.
   * Tag run.
   * Push branch if `--push`.

5. **Reporting:**

   * Write JSON + Markdown report.
   * Exit non-zero if any failures.

6. **Tests:**

   * Unit: config parsing, DAG, merge order, conflict overrides.
   * Integration: temp git repo with conflicts.
   * Snapshot tests for JSON + Markdown outputs.

---

## Stretch Goals

* GitHub Actions / GitLab CI template generator.
* `branch-party graph --party <name> --format svg` → render DAG with Graphviz.
* Plugin hooks (`.branch-party/hooks/*.sh`) to auto-fix conflicts.
* Binary distribution via GitHub Releases (cross-compile with `cross`).
