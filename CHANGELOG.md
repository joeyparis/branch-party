# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.1.1] - 2025-10-07

### Fixed
- **Critical bug**: Fixed merge operations leaving staged changes behind after completion
  - Merge operations now properly update the working directory index
  - Working directory files are correctly updated to match committed state
  - Party branches are left in clean state with no uncommitted changes
- Fixed compiler warnings for cleaner builds

### Technical Details
- Fixed `perform_merge` function in git.rs to properly write merge results to working directory
- Added working directory checkout after merge commits to ensure files match committed tree
- Improved error handling for merge conflicts with proper working directory state

## [0.1.0] - 2025-10-07

### Added
- Initial release of branch-party
- Core functionality for creating and maintaining party branches
- Automatic party branch creation and updates
- Git hooks for automatic updates on commits and merges
- Interactive branch selection
- Configurable merge strategies and conflict resolution
- Support for nested party dependencies
- CLI with comprehensive command set (init, run, list, plan, validate, etc.)
- YAML-based configuration system
- Protection against direct commits to party branches