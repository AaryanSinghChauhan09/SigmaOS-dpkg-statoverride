//! dpkg-statoverride CLI — dpkg-statoverride-compatible interface.

use sigmaos_dpkg_statoverride::{self as so, Command, Failure, ForceOp, Options};
use std::path::PathBuf;
use std::process::ExitCode;

const PROG: &str = "dpkg-statoverride";

fn usage() -> &'static str {
    "Usage: dpkg-statoverride [<option>…] <command>\n\
     \n\
     Commands:\n\
     \x20 --add <owner> <group> <mode> <path>\n\
     \x20                          add a new <path> entry into the database.\n\
     \x20 --remove <path>          remove <path> from the database.\n\
     \x20 --list [<glob-pattern>]  list current overrides in the database.\n\
     \n\
     Options:\n\
     \x20 --admindir <directory>   set the directory with the statoverride file.\n\
     \x20 --instdir <directory>    set the root directory, but not the admin dir.\n\
     \x20 --root <directory>       set the directory of the root filesystem.\n\
     \x20 --update                 immediately update <path> permissions.\n\
     \x20 --force                  deprecated alias for --force-all.\n\
     \x20 --force-<thing>[,…]      override problems (see --force-help).\n\
     \x20 --no-force-<thing>[,…]   stop when problems encountered.\n\
     \x20 --refuse-<thing>[,…]     ditto.\n\
     \x20 --quiet                  quiet operation, minimal output.\n\
     \x20 --help                   show this help message.\n\
     \x20 --version                show the version.\n"
}

/// Parse-level error: message + blank line + help hint, exit 2.
fn usage_error(msg: &str) -> i32 {
    eprintln!("{PROG}: error: {msg}");
    eprintln!();
    eprintln!("Use --help for help about overriding file stat information.");
    2
}

/// Parse a comma-separated force-option list; returns Err(bad_name).
fn parse_force_csv(csv: &str, enable: bool, ops: &mut Vec<ForceOp>) -> Result<(), String> {
    for name in csv.split(',') {
        match so::force_name(name) {
            Some(n) => ops.push(if enable {
                ForceOp::Enable(n)
            } else {
                ForceOp::Disable(n)
            }),
            None => return Err(name.to_string()),
        }
    }
    Ok(())
}

fn parse_args() -> Result<Options, i32> {
    let mut opts = Options::default();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        match arg.as_str() {
            "--help" | "-h" => {
                print!("{}", usage());
                return Err(0);
            }
            "--version" => {
                println!("dpkg-statoverride (SigmaOS) 1.22.0");
                return Err(0);
            }
            "--add" => {
                // Real tool: --add consumes ALL remaining argv.
                opts.command = Command::Add;
                opts.add_args = args[i + 1..].to_vec();
                i = args.len();
                continue;
            }
            "--remove" => {
                // Real tool: --remove consumes ALL remaining argv.
                opts.command = Command::Remove;
                opts.remove_args = args[i + 1..].to_vec();
                i = args.len();
                continue;
            }
            "--list" => {
                opts.command = Command::List;
                // Optional glob: next arg only if it isn't an option.
                if i + 1 < args.len() && !args[i + 1].starts_with('-') {
                    opts.path = args[i + 1].clone();
                    i += 1;
                }
            }
            "--admindir" => {
                i += 1;
                match args.get(i) {
                    Some(v) => opts.admindir = PathBuf::from(v.clone()),
                    None => return Err(usage_error("--admindir option takes a value")),
                }
            }
            "--instdir" => {
                i += 1;
                match args.get(i) {
                    Some(v) => opts.instdir = Some(PathBuf::from(v.clone())),
                    None => return Err(usage_error("--instdir option takes a value")),
                }
            }
            "--root" => {
                i += 1;
                let Some(v) = args.get(i).cloned() else {
                    return Err(usage_error("--root option takes a value"));
                };
                let r = PathBuf::from(v);
                if opts.admindir.as_os_str() == "/var/lib/dpkg" {
                    opts.admindir = r.join("var/lib/dpkg");
                }
                opts.root = Some(r);
            }
            "--update" => opts.update = true,
            "--force" => {
                opts.deprecation_warnings
                    .push("deprecated --force option; use --force-all instead".to_string());
                opts.forces.push(ForceOp::All);
            }
            "--quiet" | "-q" => opts.quiet = true,
            s if s.starts_with("--admindir=") => {
                opts.admindir = PathBuf::from(&s["--admindir=".len()..]);
            }
            s if s.starts_with("--instdir=") => {
                opts.instdir = Some(PathBuf::from(&s["--instdir=".len()..]));
            }
            s if s.starts_with("--root=") => {
                let r = PathBuf::from(&s["--root=".len()..]);
                if opts.admindir.as_os_str() == "/var/lib/dpkg" {
                    opts.admindir = r.join("var/lib/dpkg");
                }
                opts.root = Some(r);
            }
            s if s.starts_with("--force-") => {
                let csv = &s["--force-".len()..];
                if let Err(bad) = parse_force_csv(csv, true, &mut opts.forces) {
                    return Err(usage_error(&format!("unknown force/refuse option '{bad}'")));
                }
            }
            s if s.starts_with("--no-force-") => {
                let csv = &s["--no-force-".len()..];
                if let Err(bad) = parse_force_csv(csv, false, &mut opts.forces) {
                    return Err(usage_error(&format!("unknown force/refuse option '{bad}'")));
                }
            }
            s if s.starts_with("--refuse-") => {
                let csv = &s["--refuse-".len()..];
                if let Err(bad) = parse_force_csv(csv, false, &mut opts.forces) {
                    return Err(usage_error(&format!("unknown force/refuse option '{bad}'")));
                }
            }
            // Bare --no-force / --refuse consume the next arg as a csv.
            "--no-force" | "--refuse" => {
                i += 1;
                let csv = args.get(i).cloned().unwrap_or_default();
                if let Err(bad) = parse_force_csv(&csv, false, &mut opts.forces) {
                    return Err(usage_error(&format!("unknown force/refuse option '{bad}'")));
                }
            }
            s if s.starts_with('-') => {
                return Err(usage_error(&format!("unknown option {s}")));
            }
            _ => {
                // Stray positional: real tool reports "need an action
                // option" when no command was given.
                return Err(usage_error("need an action option"));
            }
        }
        i += 1;
    }
    if opts.command == Command::None {
        return Err(usage_error("need an action option"));
    }
    if opts.command == Command::Add && opts.add_args.len() != 4 {
        return Err(usage_error("--add needs four arguments"));
    }
    if opts.command == Command::Remove && opts.remove_args.len() != 1 {
        return Err(usage_error("--remove needs a single argument"));
    }
    Ok(opts)
}

fn report(f: &Failure, quiet: bool) -> ExitCode {
    if !quiet {
        for w in &f.warnings {
            eprintln!("{PROG}: warning: {w}");
        }
    }
    if !f.message.is_empty() {
        eprintln!("{PROG}: error: {}", f.message);
    }
    ExitCode::from(2)
}

fn main() -> ExitCode {
    let opts = match parse_args() {
        Ok(o) => o,
        Err(code) => return ExitCode::from(code as u8),
    };
    // Parse-time deprecation warnings print regardless of --quiet.
    for w in &opts.deprecation_warnings {
        eprintln!("{PROG}: warning: {w}");
    }
    match so::run(&opts) {
        Ok(out) => {
            for w in &out.unconditional_warnings {
                eprintln!("{PROG}: warning: {w}");
            }
            if !opts.quiet {
                for w in &out.warnings {
                    eprintln!("{PROG}: warning: {w}");
                }
            }
            for m in &out.messages {
                println!("{m}");
            }
            // Real --list exits 1 when nothing matched.
            if opts.command == Command::List && out.listed == 0 {
                return ExitCode::from(1);
            }
            ExitCode::SUCCESS
        }
        Err(f) => report(&f, opts.quiet),
    }
}
