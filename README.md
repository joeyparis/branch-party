# Branch Party 🎉

A CLI tool for creating and maintaining "party branches" - automatically updated branches that merge multiple source branches into one for testing and deployment.

## Status

This is a **work in progress**. Currently implemented:

✅ **Core Foundation**
- Rust workspace with proper crate structure
- Configuration system with precedence (CLI > env > repo config > global config > defaults)
- Git repository abstraction layer with git2
- Complete CLI interface with clap
- Error handling with structured error types
- Data models for configurations, reports, and merge plans

✅ **Working Commands**
- `init` - Initialize configuration in current repository
- `list` - List all parties and their members  
- `validate` - Validate configuration and party definitions
- `completions` - Generate shell completions

🚧 **In Progress**
- Party resolution and merge planning (DAG traversal, cycle detection)
- Merge engine with conflict policies
- Reporting system (JSON/Markdown outputs)
- Full test coverage

❌ **Not Yet Implemented**
- `run` - Execute party merges
- `plan` - Show merge plan without executing
- `dry-run` - Simulate merges
- `status` - Show last run status
- `report` - Show run reports
- `clean` - Clean up party branches
- Interactive branch selection

## Quick Start

```bash
# Build the project
cargo build --release

# Initialize configuration with samples
cargo run --bin branch-party -- init --with-sample

# List configured parties  
cargo run --bin branch-party -- list

# Interactive branch selection
cargo run --bin branch-party -- select

# Create new party interactively
cargo run --bin branch-party -- select --new

# Configure specific party
cargo run --bin branch-party -- select --party my-party

# Validate configuration
cargo run --bin branch-party -- validate

# Get help
cargo run --bin branch-party -- --help
```

## Configuration

The tool creates `.branch-party/config.yaml` with this structure:

```yaml
base_branch: main
parties:
  qa:
    members:
      - feature/a
      - feature/b  
      - "@payments"  # Reference to another party
    merge_order: listed  # listed | newest_first | oldest_first
    conflict_policy:
      default: ours  # ours | theirs | union | manual
      overrides:
        - { path: "Gemfile.lock", mode: "ours" }
        - { path: "yarn.lock", mode: "theirs" }
```

## Architecture

- **`branch_party_core`** - Core library with business logic
- **`branch-party`** - CLI binary that uses the core library

Key modules:
- `config` - Configuration structures and parsing
- `config_loader` - Multi-source configuration loading with precedence
- `git` - Git repository operations via git2
- `model` - Data models for branches, merge plans, and repo state  
- `report` - Run report generation and serialization
- `error` - Structured error types with context

## Development

```bash
# Run tests
cargo test

# Check code
cargo check

# Format and lint
cargo fmt
cargo clippy

# Run with debug logging
RUST_LOG=debug cargo run --bin branch-party -- list

# Generate completions
cargo run --bin branch-party -- completions bash > branch-party.bash
```

## License

MIT OR Apache-2.0