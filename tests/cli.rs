use std::process::Command;

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_dpkg-statoverride"))
}

fn sandbox() -> (tempfile::TempDir, std::path::PathBuf) {
    let d = tempfile::tempdir().unwrap();
    let adm = d.path().join("adm");
    std::fs::create_dir_all(&adm).unwrap();
    (d, adm)
}

#[test]
fn add_list_remove_roundtrip() {
    let (_t, adm) = sandbox();
    let a = adm.to_str().unwrap();
    // Arrange + Act + Assert
    let out = bin()
        .args(["--admindir", a, "--add", "root", "root", "644", "/etc/x"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let db = std::fs::read_to_string(adm.join("statoverride")).unwrap();
    assert_eq!(db, "root root 644 /etc/x\n");
    let out = bin().args(["--admindir", a, "--list"]).output().unwrap();
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "root root 644 /etc/x\n"
    );
    let out = bin()
        .args(["--admindir", a, "--remove", "/etc/x"])
        .output()
        .unwrap();
    assert!(out.status.success());
    assert!(
        !adm.join("statoverride").exists()
            || std::fs::read_to_string(adm.join("statoverride"))
                .unwrap()
                .is_empty()
    );
}

#[test]
fn duplicate_and_missing_errors() {
    let (_t, adm) = sandbox();
    let a = adm.to_str().unwrap();
    bin()
        .args(["--admindir", a, "--add", "root", "root", "644", "/etc/x"])
        .output()
        .unwrap();
    // duplicate → exit 2, "already exists; aborting"
    let out = bin()
        .args(["--admindir", a, "--add", "root", "root", "600", "/etc/x"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8(out.stderr).unwrap();
    assert!(err.contains("already exists; aborting"));
    // missing remove → warning only, exit 2
    let out = bin()
        .args(["--admindir", a, "--remove", "/etc/nope"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8(out.stderr).unwrap();
    assert!(err.contains("no override present"));
    assert!(!err.contains("error:"));
}

#[test]
fn force_statoverride_semantics() {
    let (_t, adm) = sandbox();
    let a = adm.to_str().unwrap();
    bin()
        .args(["--admindir", a, "--add", "root", "root", "644", "/etc/x"])
        .output()
        .unwrap();
    // --force-statoverride-add replaces with warning, exit 0
    let out = bin()
        .args([
            "--force-statoverride-add",
            "--admindir",
            a,
            "--add",
            "root",
            "root",
            "600",
            "/etc/x",
        ])
        .output()
        .unwrap();
    assert!(out.status.success());
    assert!(String::from_utf8(out.stderr)
        .unwrap()
        .contains("--force specified"));
    let db = std::fs::read_to_string(adm.join("statoverride")).unwrap();
    assert_eq!(db, "root root 600 /etc/x\n");
    // --force-statoverride-remove on missing → exit 0
    let out = bin()
        .args([
            "--force-statoverride-remove",
            "--admindir",
            a,
            "--remove",
            "/etc/nope",
        ])
        .output()
        .unwrap();
    assert!(out.status.success());
}

#[test]
fn mode_canonicalization_and_validation() {
    let (_t, adm) = sandbox();
    let a = adm.to_str().unwrap();
    // leading zeros stripped: 0755 → 755
    bin()
        .args(["--admindir", a, "--add", "root", "root", "0755", "/etc/a"])
        .output()
        .unwrap();
    let db = std::fs::read_to_string(adm.join("statoverride")).unwrap();
    assert!(db.contains("755 /etc/a"));
    // invalid modes rejected
    for m in ["999", "88", "10000", "abc", ""] {
        let out = bin()
            .args(["--admindir", a, "--add", "root", "root", m, "/etc/b"])
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(2), "mode {m}");
        assert!(String::from_utf8(out.stderr)
            .unwrap()
            .contains("invalid statoverride mode"));
    }
}

#[test]
fn list_exit_codes_and_glob() {
    let (_t, adm) = sandbox();
    let a = adm.to_str().unwrap();
    // empty db → exit 1
    let out = bin().args(["--admindir", a, "--list"]).output().unwrap();
    assert_eq!(out.status.code(), Some(1));
    bin()
        .args(["--admindir", a, "--add", "root", "root", "644", "/etc/glob"])
        .output()
        .unwrap();
    let out = bin()
        .args(["--admindir", a, "--list", "/etc/g*"])
        .output()
        .unwrap();
    assert!(out.status.success());
    assert!(String::from_utf8(out.stdout).unwrap().contains("/etc/glob"));
    let out = bin()
        .args(["--admindir", a, "--list", "/zzz*"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
}
