use std::path::{Path, PathBuf};
use std::process::Command;

fn temp_tree(tag: &str) -> PathBuf {
    static COUNTER: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir =
        std::env::temp_dir().join(format!("cncconvert-test-{}-{tag}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn write_valid_aud(path: &Path) {
    let audio = cnc_aud::Audio::new(8000, 1, vec![0, 1000, -1000, 2000, -2000, 0]);
    let bytes = cnc_aud::encode_pcm(&audio).unwrap();
    std::fs::write(path, bytes).unwrap();
}

fn run_convert(indir: &Path, outdir: &Path) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_cncconvert"))
        .arg(indir)
        .arg(outdir)
        .output()
        .unwrap()
}

#[test]
fn mixed_tree_exit1_wav_written() {
    let root = temp_tree("mixed");
    let indir = root.join("in");
    let outdir = root.join("out");
    std::fs::create_dir_all(&indir).unwrap();
    write_valid_aud(&indir.join("tone.aud"));
    std::fs::write(indir.join("junk.bin"), b"not an asset at all").unwrap();

    let out = run_convert(&indir, &outdir);
    assert_eq!(
        out.status.code(),
        Some(1),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(outdir.join("tone.wav").is_file(), "wav missing");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("batch: 1 ok, 1 failed"), "stdout: {stdout}");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("cncconvert: junk.bin:"), "stderr: {stderr}");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn clean_tree_exit0() {
    let root = temp_tree("clean");
    let indir = root.join("in");
    let outdir = root.join("out");
    std::fs::create_dir_all(indir.join("sub")).unwrap();
    write_valid_aud(&indir.join("sub").join("tone.aud"));

    let out = run_convert(&indir, &outdir);
    assert_eq!(
        out.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(outdir.join("sub").join("tone.wav").is_file(), "wav missing");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("batch: 1 ok, 0 failed"), "stdout: {stdout}");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn help_exit0_and_usage_exit2() {
    let help = Command::new(env!("CARGO_BIN_EXE_cncconvert"))
        .arg("--help")
        .output()
        .unwrap();
    assert_eq!(help.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&help.stdout).contains("usage: cncconvert"));

    let noargs = Command::new(env!("CARGO_BIN_EXE_cncconvert"))
        .output()
        .unwrap();
    assert_eq!(noargs.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&noargs.stderr).starts_with("cncconvert: "));
}

#[test]
fn dangling_symlink_at_output_fails_and_target_untouched() {
    let root = temp_tree("dangling");
    let indir = root.join("in");
    let outdir = root.join("out");
    std::fs::create_dir_all(&indir).unwrap();
    std::fs::create_dir_all(&outdir).unwrap();
    write_valid_aud(&indir.join("tone.aud"));
    let victim = root.join("victim.txt");
    std::os::unix::fs::symlink(&victim, outdir.join("tone.wav")).unwrap();

    let out = run_convert(&indir, &outdir);
    assert_eq!(
        out.status.code(),
        Some(1),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(!victim.exists(), "symlink target must not be created");
    let md = std::fs::symlink_metadata(outdir.join("tone.wav")).unwrap();
    assert!(md.file_type().is_symlink(), "output symlink must remain");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("batch: 0 ok, 1 failed"), "stdout: {stdout}");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("cncconvert: tone.aud:"), "stderr: {stderr}");
    assert!(stderr.contains("output is a symlink"), "stderr: {stderr}");
    let _ = std::fs::remove_dir_all(&root);
}

fn write_mix(path: &Path) {
    let data = b"mix-payload";
    let mut buf: Vec<u8> = Vec::new();
    buf.extend_from_slice(&1u16.to_le_bytes());
    buf.extend_from_slice(&(data.len() as u32).to_le_bytes());
    buf.extend_from_slice(&0x1234_5678u32.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes());
    buf.extend_from_slice(&(data.len() as u32).to_le_bytes());
    buf.extend_from_slice(data);
    std::fs::write(path, buf).unwrap();
}

fn run_convert_force(indir: &Path, outdir: &Path, force: bool) -> std::process::Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_cncconvert"));
    if force {
        cmd.arg("--force");
    }
    cmd.arg(indir).arg(outdir).output().unwrap()
}

#[test]
fn mix_extract_refuses_existing_without_force() {
    let root = temp_tree("mixnoforce");
    let indir = root.join("in");
    let outdir = root.join("out");
    std::fs::create_dir_all(&indir).unwrap();
    write_mix(&indir.join("test.mix"));
    let stem = outdir.join("test");
    std::fs::create_dir_all(&stem).unwrap();
    std::fs::write(stem.join("12345678.bin"), b"old").unwrap();

    let out = run_convert_force(&indir, &outdir, false);
    assert_eq!(
        out.status.code(),
        Some(1),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(std::fs::read(stem.join("12345678.bin")).unwrap(), b"old");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("batch: 0 ok, 1 failed"), "stdout: {stdout}");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("cncconvert: test.mix:"), "stderr: {stderr}");
    assert!(stderr.contains("output already exists"), "stderr: {stderr}");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn mix_extract_force_overwrites_existing() {
    let root = temp_tree("mixforce");
    let indir = root.join("in");
    let outdir = root.join("out");
    std::fs::create_dir_all(&indir).unwrap();
    write_mix(&indir.join("test.mix"));
    let stem = outdir.join("test");
    std::fs::create_dir_all(&stem).unwrap();
    std::fs::write(stem.join("12345678.bin"), b"old").unwrap();

    let out = run_convert_force(&indir, &outdir, true);
    assert_eq!(
        out.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        std::fs::read(stem.join("12345678.bin")).unwrap(),
        b"mix-payload"
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("batch: 1 ok, 0 failed"), "stdout: {stdout}");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn mix_extract_force_refuses_symlink_dir() {
    let root = temp_tree("mixlinkdir");
    let indir = root.join("in");
    let outdir = root.join("out");
    std::fs::create_dir_all(&indir).unwrap();
    std::fs::create_dir_all(&outdir).unwrap();
    write_mix(&indir.join("test.mix"));
    let target = root.join("target");
    std::fs::create_dir_all(&target).unwrap();
    std::fs::write(target.join("keep.txt"), b"keep").unwrap();
    std::os::unix::fs::symlink(&target, outdir.join("test")).unwrap();

    let out = run_convert_force(&indir, &outdir, true);
    assert_eq!(
        out.status.code(),
        Some(1),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        !target.join("12345678.bin").exists(),
        "symlink target must not gain entries"
    );
    assert_eq!(std::fs::read(target.join("keep.txt")).unwrap(), b"keep");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("output is a symlink"), "stderr: {stderr}");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn mix_extract_force_refuses_symlink_entry() {
    let root = temp_tree("mixlinkentry");
    let indir = root.join("in");
    let outdir = root.join("out");
    std::fs::create_dir_all(&indir).unwrap();
    write_mix(&indir.join("test.mix"));
    let stem = outdir.join("test");
    std::fs::create_dir_all(&stem).unwrap();
    let victim = root.join("victim.txt");
    std::fs::write(&victim, b"victim").unwrap();
    std::os::unix::fs::symlink(&victim, stem.join("12345678.bin")).unwrap();

    let out = run_convert_force(&indir, &outdir, true);
    assert_eq!(
        out.status.code(),
        Some(1),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(std::fs::read(&victim).unwrap(), b"victim");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("output is a symlink"), "stderr: {stderr}");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn completions_all_shells_and_unknown_shell_exit2() {
    for shell in ["bash", "zsh", "fish"] {
        let out = Command::new(env!("CARGO_BIN_EXE_cncconvert"))
            .arg("--completions")
            .arg(shell)
            .output()
            .unwrap();
        assert_eq!(
            out.status.code(),
            Some(0),
            "{shell} stderr: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(stdout.contains("cncconvert"), "{shell} stdout: {stdout}");
        assert!(stdout.contains("--force"), "{shell} stdout: {stdout}");
    }
    let bash = Command::new(env!("CARGO_BIN_EXE_cncconvert"))
        .arg("--completions")
        .arg("bash")
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&bash.stdout).contains("_cncconvert"));
    let zsh = Command::new(env!("CARGO_BIN_EXE_cncconvert"))
        .arg("--completions")
        .arg("zsh")
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&zsh.stdout).contains("#compdef cncconvert"));
    let fish = Command::new(env!("CARGO_BIN_EXE_cncconvert"))
        .arg("--completions")
        .arg("fish")
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&fish.stdout).contains("complete -c cncconvert"));

    let bad = Command::new(env!("CARGO_BIN_EXE_cncconvert"))
        .arg("--completions")
        .arg("tcsh")
        .output()
        .unwrap();
    assert_eq!(bad.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&bad.stderr);
    assert!(stderr.contains("tcsh"), "stderr: {stderr}");
    assert!(stderr.contains("unknown shell"), "stderr: {stderr}");
}

#[test]
fn man_synopsis() {
    let out = Command::new(env!("CARGO_BIN_EXE_cncconvert"))
        .arg("--man")
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains(".TH CNCCONVERT 1"), "stdout: {stdout}");
    assert!(stdout.contains("SYNOPSIS"), "stdout: {stdout}");
    assert!(stdout.contains("cncconvert"), "stdout: {stdout}");
    assert!(stdout.contains("--force"), "stdout: {stdout}");
}
