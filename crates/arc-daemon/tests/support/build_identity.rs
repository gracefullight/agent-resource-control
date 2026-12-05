//! Shared by the daemon build script and the built-CLI fixture.
use sha2::{Digest, Sha256};
use std::{
    fmt::Write as _,
    fs, io,
    path::{Path, PathBuf},
};

pub fn inputs(root: &Path) -> Vec<PathBuf> {
    let mut paths = [
        "Cargo.toml",
        "Cargo.lock",
        "rust-toolchain.toml",
        "crates/arc-daemon/build.rs",
        "crates/arc-daemon/tests/support/build_identity.rs",
        "crates/arc-daemon/native",
        "crates/arc-storage/migrations",
    ]
    .map(|path| root.join(path))
    .to_vec();
    for name in [
        "arc-core",
        "arc-daemon",
        "arc-detector",
        "arc-ipc",
        "arc-meter",
        "arc-platform",
        "arc-policy",
        "arc-storage",
        "arc-traffic",
    ] {
        let krate = root.join("crates").join(name);
        paths.extend([krate.join("Cargo.toml"), krate.join("src")]);
    }
    paths
}

fn field(hash: &mut Sha256, bytes: &[u8]) {
    hash.update((bytes.len() as u64).to_le_bytes());
    hash.update(bytes);
}

fn hash_input(path: &Path, root: &Path, hash: &mut Sha256) -> io::Result<()> {
    let metadata = fs::symlink_metadata(path)?;
    field(
        hash,
        path.strip_prefix(root)
            .unwrap()
            .as_os_str()
            .as_encoded_bytes(),
    );
    if metadata.is_dir() {
        hash.update(b"D");
        let mut entries = fs::read_dir(path)?.collect::<io::Result<Vec<_>>>()?;
        entries.sort_unstable_by_key(|entry| entry.file_name());
        for entry in entries {
            hash_input(&entry.path(), root, hash)?;
        }
    } else if metadata.is_file() {
        hash.update(b"F");
        field(hash, format!("{:?}", metadata.modified()?).as_bytes());
        field(hash, &fs::read(path)?);
    } else {
        return Err(io::Error::other(format!(
            "unsupported daemon build input: {}",
            path.display()
        )));
    }
    Ok(())
}

pub fn digest(workspace: &Path) -> io::Result<String> {
    let root = workspace.canonicalize()?;
    let mut hash = Sha256::new();
    field(&mut hash, root.as_os_str().as_encoded_bytes());
    for input in inputs(&root) {
        hash_input(&input, &root, &mut hash)?;
    }
    let mut hex = String::with_capacity(64);
    for byte in hash.finalize() {
        write!(&mut hex, "{byte:02x}").expect("writing to String cannot fail");
    }
    Ok(hex)
}
