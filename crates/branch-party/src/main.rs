use anyhow::Result;
use branch_party_core::{
    ConfigLoader, CliOverrides, GitRepo, MergePlanner, MergeExecutor, 
    ExecutionOptionsBuilder, format_plan, ConflictPolicy,
    MergeOrderStrategy, InteractiveSelector, GitHookManager
};
use clap::{CommandFactory, Parser, Subcommand};
use std::path::PathBuf;
use tracing::{info, error};

#[derive(Parser)]
#[command(author, version, about, long_about = None)]
struct Cli {
    /// Path to configuration file
    #[arg(long, global = true)]
    config: Option<PathBuf>,

    /// Verbose logging
    #[arg(short, long, global = true, action = clap::ArgAction::Count)]
    verbose: u8,

    /// Quiet mode (suppress non-error output)
    #[arg(short, long, global = true)]
    quiet: bool,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Initialize configuration in current repository
    Init {
        /// Include sample party configurations
        #[arg(long)]
        with_sample: bool,
        /// Install git hooks for automatic party updates
        #[arg(long)]
        with_hooks: bool,
        /// Disable git hooks installation (even if with_sample is true)
        #[arg(long)]
        no_hooks: bool,
        /// Force reinitialization if already initialized
        #[arg(long)]
        force: bool,
    },
    /// List all parties and their members
    List,
    /// Interactive branch selection for parties
    Select {
        /// Party name to configure (optional - will prompt if not provided)
        #[arg(long)]
        party: Option<String>,
        /// Create a new party instead of editing existing
        #[arg(long)]
        new: bool,
    },
    /// Show dependency graph for a party
    Graph {
        /// Party name to show graph for
        #[arg(long)]
        party: String,
        /// Output format
        #[arg(long, default_value = "text")]
        format: String,
    },
    /// Validate configuration and party definitions
    Validate,
    /// Show merge plan for a party without executing
    Plan {
        /// Party name
        #[arg(long)]
        party: Option<String>,
        /// Output format (text, json)
        #[arg(long, default_value = "text")]
        format: String,
        /// Base branch override
        #[arg(long)]
        base: Option<String>,
        /// Source branches (if not using party)
        sources: Vec<String>,
    },
    /// Dry run - simulate merges without making changes
    DryRun {
        /// Party name
        #[arg(long)]
        party: Option<String>,
        /// Base branch override
        #[arg(long)]
        base: Option<String>,
        /// Source branches (if not using party)
        sources: Vec<String>,
    },
    /// Execute party merge
    Run {
        /// Party name
        #[arg(long)]
        party: String,
        /// Push to remote after successful merge
        #[arg(long)]
        push: bool,
        /// Allow dirty working tree
        #[arg(long)]
        allow_dirty: bool,
        /// Skip confirmation prompt
        #[arg(long, short)]
        yes: bool,
    },
    /// Show status of last run
    Status,
    /// Show run report
    Report {
        /// Show last run report
        #[arg(long)]
        last: bool,
        /// Specific run ID
        #[arg(long)]
        id: Option<String>,
        /// Output format (text, json, table)
        #[arg(long, default_value = "text")]
        format: String,
    },
    /// Clean up party branches
    Clean {
        /// Specific party to clean
        #[arg(long)]
        party: Option<String>,
    },
    /// Generate shell completions
    Completions {
        /// Shell type
        shell: clap_complete::Shell,
    },
    /// Auto-update parties affected by branch changes (used by git hooks)
    AutoUpdate {
        /// Branch name that was updated
        branch: String,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();

    // Initialize logging
    init_logging(cli.verbose, cli.quiet)?;

    info!("Starting branch-party v{}", env!("CARGO_PKG_VERSION"));

    // Get current directory as repo path
    let repo_path = std::env::current_dir()?;
    let config_loader = ConfigLoader::new(repo_path.clone());

    // Create CLI overrides
    let mut cli_overrides = CliOverrides::new();
    if let Some(config_path) = cli.config {
        cli_overrides = cli_overrides.with_config_path(config_path);
    }

    match cli.command {
        Commands::Init { with_sample, with_hooks, no_hooks, force } => {
            // Check if already initialized
            if config_loader.is_initialized() && !force {
                println!("⚠️  branch-party is already initialized in this repository.");
                println!("   Configuration exists at: {}", config_loader.repo_config_path().display());
                println!("");
                println!("   Use --force to reinitialize and overwrite existing configuration.");
                println!("   Use --with-hooks to add git hooks to existing setup.");
                
                // Still allow hooks installation even if config exists
                if with_hooks {
                    let hook_manager = GitHookManager::new(&repo_path, &config_loader);
                    match hook_manager.install_hooks() {
                        Ok(()) => {
                            println!("");
                            println!("✅ Git hooks installed for automatic party updates.");
                            println!("   - Auto-updates will trigger when you commit to member branches");
                            println!("   - Direct commits to party branches are blocked for protection");
                            println!("   - Configure auto-update settings in .git/branch-party/config.yaml");
                        }
                        Err(e) => {
                            println!("");
                            println!("❌ Failed to install git hooks: {}", e);
                        }
                    }
                }
                return Ok(());
            }
            
            let config_path = config_loader.init_repo_config(with_sample)?;
            println!("✅ Initialized configuration at: {}", config_path.display());
            if with_sample {
                println!("   Sample parties created. Edit the configuration to match your branches.");
            }
            
            // Install git hooks if requested or if with_sample is true (unless no_hooks is specified)
            let should_install_hooks = with_hooks || (with_sample && !no_hooks);
            if should_install_hooks {
                let hook_manager = GitHookManager::new(&repo_path, &config_loader);
                match hook_manager.install_hooks() {
                    Ok(()) => {
                        println!("");
                        println!("✅ Git hooks installed for automatic party updates.");
                        println!("   - Auto-updates will trigger when you commit to member branches");
                        println!("   - Direct commits to party branches are blocked for protection");
                        println!("   - Configure auto-update settings in .git/branch-party/config.yaml");
                    }
                    Err(e) => {
                        println!("");
                        println!("⚠️  Failed to install git hooks: {}", e);
                        println!("   You can install them later with: branch-party init --with-hooks");
                    }
                }
            }
        }
        Commands::List => {
            let config = config_loader.load_config(Some(cli_overrides))?;
            if config.parties.is_empty() {
                println!("No parties configured. Run 'branch-party init --with-sample' to get started.");
            } else {
                println!("Configured parties:");
                for (name, party) in &config.parties {
                    println!("  {}: {} members", name, party.members.len());
                    for member in &party.members {
                        println!("    - {}", member);
                    }
                }
            }
        }
        Commands::Select { party, new } => {
            let git_repo = GitRepo::open(&repo_path)?;
            let selector = InteractiveSelector::new(&git_repo, &config_loader);
            
            if new {
                // Create a new party
                selector.create_new_party()?;
            } else if let Some(party_name) = party {
                // Configure specific party
                selector.select_branches_for_party(&party_name)?;
            } else {
                // Let user choose or create party
                selector.interactive_party_selection()?;
            }
        }
        Commands::Graph { party, format } => {
            println!("Graph visualization for party '{}' (format: {}) - Not yet implemented", party, format);
        }
        Commands::Validate => {
            let config = config_loader.load_config(Some(cli_overrides))?;
            config_loader.validate_config(&config)?;
            println!("Configuration is valid.");
        }
        Commands::Plan { party, format, base, sources } => {
            let config = config_loader.load_config(Some(cli_overrides.clone()))?;
            let git_repo = GitRepo::open(&repo_path)?;
            let planner = MergePlanner::new(&config, &git_repo);

            let plan = if let Some(party_name) = party {
                // Plan for a specific party
                planner.create_plan(&party_name)?
            } else if !sources.is_empty() {
                // Plan from explicit branch list
                let base_branch = base.unwrap_or_else(|| config.base_branch.clone());
                let strategy = MergeOrderStrategy::Listed; // Could make this configurable
                let conflict_policy = ConflictPolicy::default(); // Could make this configurable
                planner.create_plan_from_branches(&base_branch, &sources, strategy, conflict_policy)?
            } else {
                return Err(anyhow::anyhow!("Must specify either --party or provide source branches"));
            };

            // Validate the plan
            planner.validate_plan(&plan)?;

            // Display the plan
            match format.as_str() {
                "json" => {
                    println!("{}", serde_json::to_string_pretty(&plan)?);
                }
                "text" | _ => {
                    let verbose = cli.verbose > 0;
                    println!("{}", format_plan(&plan, verbose));
                }
            }
        }
        Commands::DryRun { party, base, sources } => {
            let config = config_loader.load_config(Some(cli_overrides.clone()))?;
            let git_repo = GitRepo::open(&repo_path)?;
            let planner = MergePlanner::new(&config, &git_repo);

            let plan = if let Some(party_name) = party {
                // Dry run for a specific party
                planner.create_plan(&party_name)?
            } else if !sources.is_empty() {
                // Dry run from explicit branch list
                let base_branch = base.unwrap_or_else(|| config.base_branch.clone());
                let strategy = MergeOrderStrategy::Listed;
                let conflict_policy = ConflictPolicy::default();
                planner.create_plan_from_branches(&base_branch, &sources, strategy, conflict_policy)?
            } else {
                return Err(anyhow::anyhow!("Must specify either --party or provide source branches"));
            };

            info!("Performing dry run for {} sources", plan.sources.len());
            
            let executor = MergeExecutor::new(&git_repo)
                .with_progress_bar(!cli.quiet);
            
            let options = ExecutionOptionsBuilder::new()
                .dry_run()
                .build();

            match executor.execute_plan(&plan, &options) {
                Ok(report) => {
                    println!("\nDry Run Results:");
                    println!("  Total sources: {}", report.results.len());
                    println!("  Successful: {}", report.success_count());
                    println!("  Failed: {}", report.failure_count());
                    println!("  Skipped: {}", report.skip_count());
                    
                    if report.failure_count() > 0 {
                        println!("\nFailed merges:");
                        for result in &report.results {
                            if matches!(result.status, branch_party_core::MergeStatus::Failed | branch_party_core::MergeStatus::Conflicted) {
                                println!("  - {}: {}", result.source, result.notes);
                            }
                        }
                    }
                }
                Err(e) => {
                    error!("Dry run failed: {}", e);
                    return Err(e.into());
                }
            }
        }
        Commands::Run { party, push, allow_dirty, yes } => {
            let config = config_loader.load_config(Some(cli_overrides.clone()))?;
            let git_repo = GitRepo::open(&repo_path)?;
            let planner = MergePlanner::new(&config, &git_repo);

            // Create the merge plan
            let plan = planner.create_plan(&party)?;
            
            // Validate the plan
            planner.validate_plan(&plan)?;

            info!("Executing merge plan for party: {}", party);
            info!("Sources: {:?}", plan.sources);
            
            // Show plan summary unless --yes is specified
            if !yes {
                println!("\nMerge Plan:");
                println!("{}", format_plan(&plan, false));
                
                // In a real implementation, we'd prompt for confirmation here
                // For now, we'll just continue
                println!("Proceeding with execution...");
            }
            
            let executor = MergeExecutor::new(&git_repo)
                .with_progress_bar(!cli.quiet);
            
            let mut options_builder = ExecutionOptionsBuilder::new();
            if push {
                options_builder = options_builder.push_after_success();
            }
            if allow_dirty {
                options_builder = options_builder.allow_dirty();
            }
            let options = options_builder.build();

            match executor.execute_plan(&plan, &options) {
                Ok(report) => {
                    println!("\nExecution Results:");
                    println!("  Duration: {}ms", report.duration_ms);
                    println!("  Total sources: {}", report.results.len());
                    println!("  Successful: {}", report.success_count());
                    println!("  Failed: {}", report.failure_count());
                    
                    if report.created_branch {
                        println!("  Party branch created: {}", plan.destination);
                    }
                    
                    if report.pushed {
                        println!("  Pushed to remote: Yes");
                    }
                    
                    if let Some(ref tag) = report.tag {
                        println!("  Tagged: {}", tag);
                    }
                    
                    if report.failure_count() > 0 {
                        println!("\nFailed merges:");
                        for result in &report.results {
                            if matches!(result.status, branch_party_core::MergeStatus::Failed | branch_party_core::MergeStatus::Conflicted) {
                                println!("  - {}: {}", result.source, result.notes);
                            }
                        }
                        std::process::exit(1);
                    } else {
                        println!("\n✅ All merges completed successfully!");
                    }
                }
                Err(e) => {
                    error!("Execution failed: {}", e);
                    return Err(e.into());
                }
            }
        }
        Commands::Status => {
            println!("Status - Not yet implemented");
        }
        Commands::Report { last: _, id: _, format: _ } => {
            println!("Report - Not yet implemented");
        }
        Commands::Clean { party: _ } => {
            println!("Clean - Not yet implemented");
        }
        Commands::AutoUpdate { branch } => {
            let hook_manager = GitHookManager::new(&repo_path, &config_loader);
            
            match hook_manager.should_auto_update(&branch) {
                Ok(affected_parties) => {
                    if !affected_parties.is_empty() {
                        info!("Branch '{}' affects parties: {:?}", branch, affected_parties);
                        if let Err(e) = hook_manager.execute_auto_update(affected_parties) {
                            error!("Auto-update failed: {}", e);
                            std::process::exit(1);
                        }
                    } else {
                        info!("Branch '{}' does not affect any parties or auto-update is disabled", branch);
                    }
                }
                Err(e) => {
                    error!("Failed to check auto-update requirements: {}", e);
                    std::process::exit(1);
                }
            }
        }
        Commands::Completions { shell } => {
            let mut app = Cli::command();
            let name = app.get_name().to_string();
            clap_complete::generate(shell, &mut app, name, &mut std::io::stdout());
        }
    }

    Ok(())
}

fn init_logging(verbose: u8, quiet: bool) -> Result<()> {
    use tracing_subscriber::{EnvFilter, fmt, prelude::*};

    let filter = if quiet {
        EnvFilter::new("error")
    } else {
        match verbose {
            0 => EnvFilter::new("branch_party=info"),
            1 => EnvFilter::new("branch_party=debug"),
            2 => EnvFilter::new("debug"),
            _ => EnvFilter::new("trace"),
        }
    };

    tracing_subscriber::registry()
        .with(fmt::layer().with_target(false).compact())
        .with(filter)
        .init();

    Ok(())
}
