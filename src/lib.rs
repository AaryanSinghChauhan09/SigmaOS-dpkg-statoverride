//! dpkg-statoverride-compatible file stat override database manager.
//!
//! Manages `/var/lib/dpkg/statoverride` — `user group mode path` lines —
//! with --add/--remove/--list, --update chown+chmod, and the dpkg
//! force-option table (including statoverride-add/statoverride-remove).
//!
//! Users/groups resolve from `/etc/passwd` and `/etc/group` (NSS-only
//! entries are not visible — documented limitation). Database order is
//! insertion order; the real tool uses an internal hash order, so
//! multi-entry listings may differ in sequence only.

#![forbid(unsafe_code)]

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

/// One statoverride entry.
#[derive(Debug, Clone, PartialEq)]
pub struct StatOverride {
    pub user: String,
    pub group: String,
    /// Canonical octal mode (no leading zeros, e.g. "755", "4755", "0").
    pub mode: String,
    pub path: String,
}

impl StatOverride {
    pub fn render(&self) -> String {
        format!("{} {} {} {}", self.user, self.group, self.mode, self.path)
    }
}

/// Parse the statoverride database (whitespace-separated fields per line).
pub fn parse_db(text: &str) -> Result<Vec<StatOverride>, String> {
    let mut out = Vec::new();
    for (n, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() != 4 {
            return Err(format!("bad line in statoverride file at line {}", n + 1));
        }
        out.push(StatOverride {
            user: parts[0].to_string(),
            group: parts[1].to_string(),
            mode: parts[2].to_string(),
            path: parts[3].to_string(),
        });
    }
    Ok(out)
}

pub fn serialize_db(entries: &[StatOverride]) -> String {
    let mut s = String::new();
    for e in entries {
        s.push_str(&e.render());
        s.push('\n');
    }
    s
}

pub fn load_db(admindir: &Path) -> Result<Vec<StatOverride>, String> {
    let path = admindir.join("statoverride");
    match fs::read_to_string(&path) {
        Ok(t) => parse_db(&t),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(format!("cannot read {}: {e}", path.display())),
    }
}

/// Atomic write via statoverride-new + rename.
pub fn save_db(admindir: &Path, entries: &[StatOverride]) -> Result<(), String> {
    let path = admindir.join("statoverride");
    let tmp = admindir.join("statoverride-new");
    fs::write(&tmp, serialize_db(entries))
        .map_err(|e| format!("unable to create new file '{}': {e}", tmp.display()))?;
    fs::rename(&tmp, &path).map_err(|e| {
        format!(
            "unable to install new statoverride file '{}': {e}",
            path.display()
        )
    })?;
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Command {
    #[default]
    None,
    Add,
    Remove,
    List,
}

/// dpkg force-option names (mirrors `dpkg --force-help`).
pub const FORCE_NAMES: &[&str] = &[
    "all",
    "security-mac",
    "downgrade",
    "configure-any",
    "hold",
    "not-root",
    "bad-path",
    "bad-verify",
    "bad-version",
    "statoverride-add",
    "statoverride-remove",
    "overwrite",
    "overwrite-diverted",
    "overwrite-dir",
    "unsafe-io",
    "script-chrootless",
    "confnew",
    "confold",
    "confdef",
    "confmiss",
    "confask",
    "architecture",
    "breaks",
    "conflicts",
    "depends",
    "depends-version",
    "remove-reinstreq",
    "remove-protected",
    "remove-essential",
];

/// Ordered force-option mutations applied in argv order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ForceOp {
    Enable(&'static str),
    Disable(&'static str),
    All,
}

/// Resolve a force-option name to its static table entry.
pub fn force_name(name: &str) -> Option<&'static str> {
    FORCE_NAMES.iter().copied().find(|n| *n == name)
}

/// CLI options.
#[derive(Debug, Default)]
pub struct Options {
    pub command: Command,
    /// --add args: owner group mode path (all args after --add).
    pub add_args: Vec<String>,
    /// --remove path (all args after --remove; must be exactly one).
    pub remove_args: Vec<String>,
    /// --list glob pattern.
    pub path: String,
    pub admindir: PathBuf,
    pub instdir: Option<PathBuf>,
    pub root: Option<PathBuf>,
    /// --update: apply ownership/mode immediately.
    pub update: bool,
    /// --quiet: suppress runtime warnings.
    pub quiet: bool,
    /// Deprecation warning emitted at parse time (not suppressed).
    pub deprecation_warnings: Vec<String>,
    /// Ordered force ops.
    pub forces: Vec<ForceOp>,
}

impl Options {
    /// Final force state: name → enabled. Defaults mirror dpkg
    /// (security-mac and downgrade enabled).
    pub fn force_state(&self) -> HashMap<&'static str, bool> {
        let mut m: HashMap<&'static str, bool> = FORCE_NAMES
            .iter()
            .map(|n| (*n, matches!(*n, "security-mac" | "downgrade")))
            .collect();
        for op in &self.forces {
            match op {
                ForceOp::Enable(n) => {
                    if *n == "all" {
                        for v in m.values_mut() {
                            *v = true;
                        }
                    } else {
                        m.insert(n, true);
                    }
                }
                ForceOp::Disable(n) => {
                    if *n == "all" {
                        for v in m.values_mut() {
                            *v = false;
                        }
                    } else {
                        m.insert(n, false);
                    }
                }
                ForceOp::All => {
                    for v in m.values_mut() {
                        *v = true;
                    }
                }
            }
        }
        m
    }
}

#[derive(Debug, Default)]
pub struct Outcome {
    pub messages: Vec<String>,
    pub warnings: Vec<String>,
    /// Number of --list entries printed (main exits 1 when zero).
    pub listed: usize,
    /// Warnings printed even under --quiet (e.g. the --force-statoverride-add
    /// "already exists" notice — verified against the real tool).
    pub unconditional_warnings: Vec<String>,
}

/// Fatal failure. `message` empty means warnings-only failure (the real
/// tool's "no override present" case: warning text + exit 2).
#[derive(Debug)]
pub struct Failure {
    pub message: String,
    pub warnings: Vec<String>,
}

impl Failure {
    fn err(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            warnings: Vec::new(),
        }
    }
}

impl From<String> for Failure {
    fn from(message: String) -> Self {
        Self::err(message)
    }
}

/// Normalize a path the way the real tool does: ensure leading '/'.
pub fn normalize_path(p: &str) -> String {
    if p.starts_with('/') {
        p.to_string()
    } else {
        format!("/{p}")
    }
}

/// Validate + canonicalize a mode: nonempty octal digits, value ≤ 0o7777,
/// stored without leading zeros (real tool: strtoul base-8 + %o).
pub fn canonical_mode(mode: &str) -> Option<String> {
    if mode.is_empty() || !mode.bytes().all(|b| b.is_ascii_digit() && b < b'8') {
        return None;
    }
    let mut v: u64 = 0;
    for b in mode.bytes() {
        v = v * 8 + u64::from(b - b'0');
        if v > 0o7777 {
            return None;
        }
    }
    Some(format!("{v:o}"))
}

fn parse_colon_file(path: &str) -> Vec<Vec<String>> {
    fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .map(|l| l.split(':').map(|s| s.to_string()).collect())
        .collect()
}

/// User exists and resolve uid — from /etc/passwd.
pub fn lookup_user(name: &str) -> Option<u32> {
    parse_colon_file("/etc/passwd").into_iter().find_map(|f| {
        if f.first().map(String::as_str) == Some(name) {
            f.get(2)?.parse().ok()
        } else {
            None
        }
    })
}

/// Group exists and resolve gid — from /etc/group.
pub fn lookup_group(name: &str) -> Option<u32> {
    parse_colon_file("/etc/group").into_iter().find_map(|f| {
        if f.first().map(String::as_str) == Some(name) {
            f.get(2)?.parse().ok()
        } else {
            None
        }
    })
}

/// Resolve path under instdir/root for --update file operations.
fn fs_path(opts: &Options, path: &str) -> PathBuf {
    let p = path.trim_start_matches('/');
    if let Some(d) = &opts.instdir {
        return d.join(p);
    }
    if let Some(r) = &opts.root {
        return r.join(p);
    }
    PathBuf::from(path)
}

/// Apply --update: chown then chmod on the live file. Mirrors real
/// failure modes: missing file → warning; ownership failure → error.
fn apply_update(
    opts: &Options,
    entry: &StatOverride,
    warnings: &mut Vec<String>,
) -> Result<(), String> {
    let path = fs_path(opts, &entry.path);
    if !path.exists() {
        warnings.push(format!(
            "--update given but {} does not exist",
            path.display()
        ));
        return Ok(());
    }
    let uid =
        lookup_user(&entry.user).ok_or_else(|| format!("user '{}' does not exist", entry.user))?;
    let gid = lookup_group(&entry.group)
        .ok_or_else(|| format!("group '{}' does not exist", entry.group))?;
    chown_path(&path, &entry.user, &entry.group, uid, gid)
        .map_err(|e| format!("error setting ownership of '{}': {e}", path.display()))?;
    let mode = u32::from_str_radix(&entry.mode, 8)
        .map_err(|_| format!("invalid statoverride mode {}", entry.mode))?;
    set_mode(&path, mode)
        .map_err(|e| format!("error setting permissions of '{}': {e}", path.display()))?;
    Ok(())
}

#[cfg(unix)]
fn chown_path(path: &Path, user: &str, group: &str, _uid: u32, _gid: u32) -> std::io::Result<()> {
    // No safe std chown; use the system chown(1) with names.
    let status = std::process::Command::new("chown")
        .arg(format!("{user}:{group}"))
        .arg(path)
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            "Operation not permitted",
        ))
    }
}

#[cfg(unix)]
fn set_mode(path: &Path, mode: u32) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(mode))
}

#[cfg(not(unix))]
fn chown_path(
    _path: &Path,
    _user: &str,
    _group: &str,
    _uid: u32,
    _gid: u32,
) -> std::io::Result<()> {
    Ok(())
}

#[cfg(not(unix))]
fn set_mode(_path: &Path, _mode: u32) -> std::io::Result<()> {
    Ok(())
}

/// Shell-style glob for --list patterns (* ? [...]).
pub fn glob_match(pattern: &str, text: &str) -> bool {
    glob_inner(
        &pattern.chars().collect::<Vec<_>>(),
        &text.chars().collect::<Vec<_>>(),
    )
}

fn glob_inner(p: &[char], t: &[char]) -> bool {
    if p.is_empty() {
        return t.is_empty();
    }
    match p[0] {
        '*' => {
            let mut i = 0;
            while i < p.len() && p[i] == '*' {
                i += 1;
            }
            (0..=t.len()).any(|skip| glob_inner(&p[i..], &t[skip..]))
        }
        '?' => !t.is_empty() && glob_inner(&p[1..], &t[1..]),
        '[' => {
            if t.is_empty() {
                return false;
            }
            let mut j = 1;
            let mut negate = false;
            if j < p.len() && (p[j] == '!' || p[j] == '^') {
                negate = true;
                j += 1;
            }
            let mut matched = false;
            let mut first = true;
            while j < p.len() && (p[j] != ']' || first) {
                first = false;
                if j + 2 < p.len() && p[j + 1] == '-' && p[j + 2] != ']' {
                    if t[0] >= p[j] && t[0] <= p[j + 2] {
                        matched = true;
                    }
                    j += 3;
                } else {
                    if p[j] == t[0] {
                        matched = true;
                    }
                    j += 1;
                }
            }
            if j >= p.len() {
                return false;
            }
            matched != negate && glob_inner(&p[j + 1..], &t[1..])
        }
        c => !t.is_empty() && t[0] == c && glob_inner(&p[1..], &t[1..]),
    }
}

/// Execute the command.
pub fn run(opts: &Options) -> Result<Outcome, Failure> {
    let mut result = Outcome::default();
    let forces = opts.force_state();
    let force_add = forces.get("statoverride-add").copied().unwrap_or(false);
    let force_remove = forces.get("statoverride-remove").copied().unwrap_or(false);
    let mut db = load_db(&opts.admindir).map_err(Failure::from)?;

    match opts.command {
        Command::List => {
            for e in &db {
                if !opts.path.is_empty() && !glob_match(&opts.path, &e.path) {
                    continue;
                }
                result.messages.push(e.render());
                result.listed += 1;
            }
        }
        Command::Add => {
            if opts.add_args.len() != 4 {
                return Err(Failure::err("--add needs four arguments"));
            }
            let user = opts.add_args[0].clone();
            let group = opts.add_args[1].clone();
            let mode_raw = opts.add_args[2].clone();
            let path = normalize_path(&opts.add_args[3]);
            // Real tool checks the duplicate BEFORE user/group/mode.
            if let Some(idx) = db.iter().position(|e| e.path == path) {
                if force_add {
                    // Real tool emits the "--force specified" warning even
                    // when later validation fails.
                    let warn = vec![format!(
                        "an override for '{path}' already exists, but --force specified so will be ignored"
                    )];
                    if let Err(mut f) = validate_add_args(&user, &group, &mode_raw) {
                        f.warnings = warn;
                        return Err(f);
                    }
                    result.unconditional_warnings = warn;
                    let entry = StatOverride {
                        user,
                        group,
                        mode: canonical_mode(&mode_raw).unwrap(),
                        path: path.clone(),
                    };
                    if opts.update {
                        apply_update(opts, &entry, &mut result.warnings)?;
                    }
                    db[idx] = entry;
                    save_db(&opts.admindir, &db)?;
                    return Ok(result);
                }
                return Err(Failure::err(format!(
                    "an override for '{path}' already exists; aborting"
                )));
            }
            validate_add_args(&user, &group, &mode_raw)?;
            let mode = canonical_mode(&mode_raw).unwrap();
            let entry = StatOverride {
                user,
                group,
                mode,
                path: path.clone(),
            };
            if opts.update {
                apply_update(opts, &entry, &mut result.warnings)?;
            }
            db.push(entry);
            save_db(&opts.admindir, &db)?;
        }
        Command::Remove => {
            if opts.remove_args.len() != 1 {
                return Err(Failure::err("--remove needs a single argument"));
            }
            let path = normalize_path(&opts.remove_args[0]);
            match db.iter().position(|e| e.path == path) {
                Some(idx) => {
                    db.remove(idx);
                    save_db(&opts.admindir, &db)?;
                }
                None => {
                    let warn = || {
                        if opts.quiet {
                            Vec::new()
                        } else {
                            vec!["no override present".to_string()]
                        }
                    };
                    if force_remove {
                        result.warnings = warn();
                        return Ok(result);
                    }
                    // Real tool: warning text (unless --quiet), exit 2,
                    // no "error:" line.
                    return Err(Failure {
                        message: String::new(),
                        warnings: warn(),
                    });
                }
            }
        }
        Command::None => {
            return Err(Failure::err(
                "need an action option\n\nUse --help for help about overriding file stat information."
                    .to_string(),
            ));
        }
    }
    Ok(result)
}

/// user → group → mode validation order (after the duplicate check).
fn validate_add_args(user: &str, group: &str, mode_raw: &str) -> Result<(), Failure> {
    if lookup_user(user).is_none() {
        return Err(Failure::err(format!("user '{user}' does not exist")));
    }
    if lookup_group(group).is_none() {
        return Err(Failure::err(format!("group '{group}' does not exist")));
    }
    if canonical_mode(mode_raw).is_none() {
        return Err(Failure::err(format!(
            "invalid statoverride mode {mode_raw}"
        )));
    }
    Ok(())
}
