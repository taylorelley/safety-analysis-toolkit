use anyhow::{Context, Result};
use clap::{Parser, Subcommand, ValueEnum};
use safety::{
    adapters, config, config::Config, coverage, discovery, evidence, mcp, model, report, runner,
    rust_import, trace, verification,
};

use std::{fs, path::PathBuf};
#[derive(Parser)]
#[command(version, about = "Local C/C++ analysis with reproducible evidence")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}
#[derive(Clone, Copy, ValueEnum)]
enum Format {
    Json,
    Markdown,
    Sarif,
}
#[derive(Clone, Copy, ValueEnum)]
enum Engine {
    Esbmc,
    FramaC,
}
#[derive(Subcommand)]
enum CoverageCommands {
    Import {
        #[arg(long)]
        profile: PathBuf,
        #[arg(long)]
        binary: PathBuf,
        #[arg(long)]
        provenance: Option<PathBuf>,
        #[arg(long, default_value = ".")]
        path: PathBuf,
        #[arg(long, value_enum, default_value = "json")]
        format: Format,
    },
}
#[derive(Subcommand)]
enum RustCommands {
    Compare {
        #[arg(long)]
        base: String,
        #[arg(long)]
        head: String,
        #[arg(long, default_value = ".")]
        path: PathBuf,
        #[arg(long, default_value_t = 0)]
        offset: usize,
        #[arg(long, default_value_t = 25)]
        limit: usize,
    },
    Snapshot {
        #[arg(long, default_value = ".")]
        path: PathBuf,
    },
    Import {
        bundle: PathBuf,
        #[arg(long, default_value = ".")]
        path: PathBuf,
        #[arg(long, value_enum, default_value = "json")]
        format: Format,
    },
}
#[derive(Subcommand)]
enum Commands {
    Rust {
        #[command(subcommand)]
        command: RustCommands,
    },
    Coverage {
        #[command(subcommand)]
        command: CoverageCommands,
    },
    Prove {
        source: PathBuf,
        #[arg(long, default_value = ".")]
        path: PathBuf,
        #[arg(long, value_enum)]
        engine: Engine,
        #[arg(long)]
        variant: Option<String>,
        #[arg(long)]
        method: Option<String>,
        #[arg(long)]
        harness: Option<PathBuf>,
        #[arg(long, default_value = "main")]
        entry: String,
        #[arg(long, default_value_t = 8)]
        unwind: u32,
        #[arg(long, default_value_t = 64)]
        bits: u32,
        /// Frama-C Eva precision level, 0 (fast) to 11 (precise); recorded in scope.
        #[arg(long, value_parser = clap::value_parser!(u8).range(0..=11))]
        precision: Option<u8>,
        #[arg(long, value_enum, default_value = "json")]
        format: Format,
    },
    /// List bundled and project guideline registries with their coverage.
    Guidelines {
        #[arg(long, default_value = ".")]
        path: PathBuf,
    },
    Trace {
        #[arg(default_value = ".")]
        path: PathBuf,
        #[arg(long, value_enum, default_value = "json")]
        format: Format,
    },
    Mcp {
        #[arg(long, default_value = ".")]
        path: PathBuf,
    },
    Init {
        #[arg(long, default_value = ".")]
        path: PathBuf,
        /// Native clang-tidy module to enable. Writes an explicit allowlist of
        /// the module and the supported tools resolved from PATH, for review.
        #[arg(long)]
        module: Option<PathBuf>,
    },
    Doctor {
        #[arg(default_value = ".")]
        path: PathBuf,
        #[arg(long, value_enum, default_value = "json")]
        format: Format,
    },
    Scan {
        #[arg(default_value = ".")]
        path: PathBuf,
        #[arg(long)]
        profile: Option<String>,
        #[arg(long, value_enum, default_value = "json")]
        format: Format,
    },
    Report {
        #[arg(default_value = ".")]
        path: PathBuf,
        #[arg(long)]
        run: Option<String>,
        #[arg(long, value_enum, default_value = "markdown")]
        format: Format,
    },
    Runs {
        #[arg(default_value = ".")]
        path: PathBuf,
        #[arg(long)]
        run: Option<String>,
    },
}
fn root(path: PathBuf) -> Result<PathBuf> {
    let p = path.canonicalize().context("workspace does not exist")?;
    anyhow::ensure!(p.is_dir(), "workspace must be a directory");
    Ok(p)
}
fn emit(run: &model::Run, format: Format) -> Result<()> {
    match format {
        Format::Json => println!("{}", serde_json::to_string_pretty(run)?),
        Format::Markdown => print!("{}", report::markdown(run)),
        Format::Sarif => println!("{}", serde_json::to_string_pretty(&report::sarif(run))?),
    }
    Ok(())
}
fn main() {
    let cli = Cli::parse();
    let is_mcp = matches!(cli.command, Commands::Mcp { .. });
    #[cfg(unix)]
    if !is_mcp {
        extern "C" fn interrupt(_: libc::c_int) {
            runner::CLI_CANCELLED.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        unsafe {
            libc::signal(libc::SIGINT, interrupt as *const () as libc::sighandler_t);
        }
    }
    let result = run(cli);
    let exit = match result {
        Ok(code) => code,
        Err(e) => {
            let error = serde_json::json!({"schema_version":1,"status":"invalid","complete":false,"error":format!("{e:#}")});
            if is_mcp {
                eprintln!("{error}")
            } else {
                println!("{error}")
            };
            if runner::cancelled() { 3 } else { 2 }
        }
    };
    std::process::exit(exit)
}
fn run(cli: Cli) -> Result<i32> {
    match cli.command {
        Commands::Rust { command } => match command {
            RustCommands::Compare {
                base,
                head,
                path,
                offset,
                limit,
            } => {
                let root = root(path)?;
                let c = Config::load(&root)?;
                let (comparison, exit) =
                    rust_import::compare::runs(&root, &c, &base, &head, offset, limit)?;
                println!("{}", serde_json::to_string_pretty(&comparison)?);
                Ok(exit)
            }

            RustCommands::Snapshot { path } => {
                let root = root(path)?;
                let c = Config::load(&root)?;
                println!(
                    "{}",
                    serde_json::to_string_pretty(&rust_import::snapshot(&root, &c)?)?
                );
                Ok(0)
            }
            RustCommands::Import {
                bundle,
                path,
                format,
            } => {
                let root = root(path)?;
                let c = Config::load(&root)?;
                let r = rust_import::import(&root, &c, &bundle)?;
                emit(&r, format)?;
                Ok(r.exit_code())
            }
        },
        Commands::Coverage {
            command:
                CoverageCommands::Import {
                    profile,
                    binary,
                    provenance,
                    path,
                    format,
                },
        } => {
            let root = root(path)?;
            let c = Config::load(&root)?;
            let r = coverage::import(&root, &c, &profile, &binary, provenance.as_deref())?;
            emit(&r, format)?;
            Ok(r.exit_code())
        }
        Commands::Prove {
            source,
            path,
            engine,
            variant,
            method,
            harness,
            entry,
            unwind,
            bits,
            precision,
            format,
        } => {
            let root = root(path)?;
            let c = Config::load(&root)?;
            let r = verification::verify(
                &root,
                &c,
                verification::Request {
                    source,
                    engine: match engine {
                        Engine::Esbmc => "esbmc",
                        Engine::FramaC => "frama-c",
                    }
                    .into(),
                    variant,
                    method,
                    unwind,
                    bits,
                    entry,
                    harness,
                    precision,
                },
            )?;
            emit(&r, format)?;
            Ok(r.exit_code())
        }
        Commands::Guidelines { path } => {
            let root = root(path)?;
            let c = Config::load(&root)?;
            let registries = safety::guidelines::load(&root, &c)?;
            println!(
                "{}",
                serde_json::to_string_pretty(&safety::guidelines::inventory(&registries))?
            );
            Ok(0)
        }
        Commands::Trace { path, format } => {
            let root = root(path)?;
            let c = Config::load(&root)?;
            let r = trace::analyze(&root, &c)?;
            emit(&r, format)?;
            Ok(r.exit_code())
        }
        Commands::Mcp { path } => {
            let root = root(path)?;
            tokio::runtime::Runtime::new()?.block_on(mcp::serve(root))?;
            Ok(0)
        }
        Commands::Init { path, module } => {
            let root = root(path)?;
            let mut c = Config::new(
                root.file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
            );
            if let Some(module) = module {
                let module = module
                    .canonicalize()
                    .with_context(|| format!("native module {}", module.display()))?;
                // A non-empty allowlist must name every executable, so record
                // the module plus each supported tool currently on PATH.
                let mut allowlist = vec![module.clone()];
                for name in discovery::SUPPORTED_TOOLS {
                    if let Some(tool) = discovery::executable(name, &[])
                        && !allowlist.contains(&tool)
                    {
                        allowlist.push(tool);
                    }
                }
                c.tools.clang_module = Some(module);
                c.tools.allowlist = allowlist;
                c.validate()?;
            }
            evidence::write_new(
                &root.join("safety.yaml"),
                serde_yaml::to_string(&c)?.as_bytes(),
            )?;
            let mut out = serde_json::json!({"status":"passed","complete":true,"config":root.join("safety.yaml"),"assurance":"unconfigured; advisory analysis only"});
            if c.tools.clang_module.is_some() {
                out["allowlist"] = serde_json::json!(c.tools.allowlist);
                out["review"] =
                    "Allowlist resolved from PATH at init; review every entry before use".into();
            }
            println!("{out}");
            Ok(0)
        }
        Commands::Doctor { path, format } => {
            let root = root(path)?;
            let c = Config::load(&root)?;
            let r = discovery::doctor(&root, &c)?;
            emit(&r, format)?;
            Ok(r.exit_code())
        }
        Commands::Scan {
            path,
            profile,
            format,
        } => {
            adapters::clang::profile_check(profile.as_deref())?;
            let root = root(path)?;
            let mut c = Config::load(&root)?;
            match profile.as_deref() {
                Some("misra-c-2012") => c.coding.c = Some("MISRA-C:2012".into()),
                Some("misra-cpp-2023") => c.coding.cpp = Some("MISRA-CPP:2023".into()),
                _ => {}
            }
            let r = adapters::clang::scan(&root, &c)?;
            emit(&r, format)?;
            Ok(r.exit_code())
        }
        Commands::Report { path, run, format } => {
            let root = root(path)?;
            let c = Config::load(&root)?;
            if let Some(id) = run {
                let r = evidence::load(&root, &c, &id)?;
                emit(&r, format)?;
                Ok(r.exit_code())
            } else {
                let (json, text, code) = report::consolidated(&root, &c)?;
                match format {
                    Format::Json => println!("{}", serde_json::to_string_pretty(&json)?),
                    Format::Markdown => print!("{text}"),
                    Format::Sarif => {
                        anyhow::bail!("SARIF export requires --run to preserve one operation scope")
                    }
                };
                Ok(code)
            }
        }
        Commands::Runs { path, run } => {
            let root = root(path)?;
            let c = Config::load(&root)?;
            if let Some(id) = run {
                let r = evidence::load(&root, &c, &id)?;
                emit(&r, Format::Json)?;
                return Ok(r.exit_code());
            }
            let mut runs = Vec::new();
            let base = root.join(&c.evidence.directory);
            if base.exists() {
                let base = config::inside(&root, &base)?;
                for entry in fs::read_dir(base)? {
                    let entry = entry?;
                    let id = entry.file_name().to_string_lossy().into_owned();
                    match evidence::load(&root,&c,&id){Ok(r)=>runs.push(serde_json::json!({"id":id,"status":r.status,"complete":r.complete,"operation":r.operation})),Err(e)=>runs.push(serde_json::json!({"id":id,"status":"incomplete","complete":false,"error":e.to_string()}))}
                }
            }
            runs.sort_by_key(|r| r["id"].as_str().unwrap_or("").to_string());
            let complete = runs.iter().all(|r| r.get("error").is_none());
            println!(
                "{}",
                serde_json::json!({"status":if complete{"passed"}else{"incomplete"},"complete":complete,"runs":runs})
            );
            Ok(if complete { 0 } else { 3 })
        }
    }
}
