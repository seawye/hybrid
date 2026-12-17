//! Exercise the cdylib Cargo places next to this integration test.
#[cfg(unix)]
#[test]
fn restart_after_failure_and_login() {
    let binary = std::env::current_exe().expect("test executable");
    let library = binary.with_file_name(format!("libhybrid{}", std::env::consts::DLL_SUFFIX));
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let status = std::process::Command::new("bash")
        .current_dir(root)
        .arg("scripts/release/embed-smoke.sh")
        .arg(library)
        .status()
        .expect("start the C host");
    assert!(status.success());
}
