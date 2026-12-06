//! The VND-016 review of a signed package, before any write. Order: the
//! detached signature exists, the manifest exists, the signing key is
//! pinned, the signature verifies over the manifest's exact bytes, the
//! manifest decodes for this vendor, every manifest path stays inside the
//! package (not absolute, no `..`, no symlink on the way), the package
//! holds exactly the listed regular files, and each file's SHA-256 matches.
use super::{manifest_path, sha256, signature_path, PackageFile, Refused};
use arc_ipc::plugins::{
    package_update::{
        DetachedSignature, PackageManifest, TrustedKeys, UpdateCheck, ALGORITHM_ED25519,
        FORMAT_VERSION, MAX_FILE_BYTES, MAX_PATH_BYTES,
    },
    VendorId,
};
use ed25519_dalek::{Signature, VerifyingKey};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Component, Path, PathBuf},
};

/// A verified package: its files and the pinned key that signed it.
#[derive(Debug)]
pub(crate) struct Verified {
    pub(crate) files: Vec<PackageFile>,
    pub(crate) key_id: String,
}

fn refused(check: UpdateCheck, subject: impl Into<String>, detail: String) -> Refused {
    Refused {
        check,
        subject: subject.into(),
        detail,
    }
}

/// `bytes` of lower-case hex as `N` bytes.
fn unhex<const N: usize>(text: &str) -> Option<[u8; N]> {
    let digits = text.as_bytes();
    if digits.len() != N * 2 {
        return None;
    }
    let value = |digit: u8| match digit {
        b'0'..=b'9' => Some(digit - b'0'),
        b'a'..=b'f' => Some(digit - b'a' + 10),
        _ => None,
    };
    let mut bytes = [0u8; N];
    for (index, pair) in digits.chunks(2).enumerate() {
        bytes[index] = value(pair[0])? << 4 | value(pair[1])?;
    }
    Some(bytes)
}

/// A regular file of at most [`MAX_FILE_BYTES`]; `Ok(None)` when absent.
fn read_small(path: &Path) -> io::Result<Option<Vec<u8>>> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    if !metadata.is_file() || metadata.len() > MAX_FILE_BYTES as u64 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "not a regular file within the size limit",
        ));
    }
    fs::read(path).map(Some)
}

/// The user-pinned trusted-key file; a missing or malformed file is an
/// actionable error, not a verification result.
pub(crate) fn load_keys(path: &Path) -> Result<TrustedKeys, String> {
    let shown = path.display();
    let invalid = |why: &str| {
        format!(
            "PLUGINS_UPDATE_KEYS_INVALID\nThe trusted-key file {shown} {why}. Pin each key as \
{{\"format_version\": 1, \"keys\": [{{\"key_id\": ..., \"algorithm\": \"ed25519\", \"public_key\": <64 hex>}}]}}. Nothing was written."
        )
    };
    let bytes = read_small(path)
        .map_err(|error| invalid(&format!("cannot be read ({error})")))?
        .ok_or_else(|| invalid("does not exist"))?;
    let keys: TrustedKeys = serde_json::from_slice(&bytes)
        .map_err(|error| invalid(&format!("is not valid ({error})")))?;
    if keys.format_version != FORMAT_VERSION || keys.keys.is_empty() {
        return Err(invalid("has no format_version 1 key list"));
    }
    let mut ids = BTreeSet::new();
    for key in &keys.keys {
        let valid = key.algorithm == ALGORITHM_ED25519
            && !key.key_id.is_empty()
            && ids.insert(key.key_id.as_str())
            && unhex::<32>(&key.public_key)
                .is_some_and(|bytes| VerifyingKey::from_bytes(&bytes).is_ok());
        if !valid {
            return Err(invalid(&format!(
                "has an invalid or repeated entry {:?}",
                key.key_id
            )));
        }
    }
    Ok(keys)
}

/// A manifest path: relative, `/`-separated, only normal components.
fn safe_relative(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= MAX_PATH_BYTES
        && !path.chars().any(|c| c.is_control() || c == '\\')
        && path
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..")
        && Path::new(path)
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
}

/// A symlink at `path` or at any directory on the way to it.
fn through_symlink(package: &Path, path: &str) -> bool {
    let mut current = package.to_path_buf();
    path.split('/').any(|part| {
        current.push(part);
        fs::symlink_metadata(&current).is_ok_and(|metadata| metadata.file_type().is_symlink())
    })
}

/// Every entry below `package`: regular files with their bytes; a symlink
/// or special file is returned as the first refused path.
fn walk(package: &Path) -> Result<BTreeMap<String, Vec<u8>>, Refused> {
    let mut files = BTreeMap::new();
    let mut pending = vec![PathBuf::new()];
    let unreadable = |path: &Path, error: io::Error| {
        refused(
            UpdateCheck::ChecksumMismatch,
            path.display().to_string(),
            format!("{} cannot be read ({error}).", path.display()),
        )
    };
    while let Some(relative) = pending.pop() {
        let entries =
            fs::read_dir(package.join(&relative)).map_err(|e| unreadable(&relative, e))?;
        for entry in entries {
            let entry = entry.map_err(|e| unreadable(&relative, e))?;
            let path = relative.join(entry.file_name());
            let text = path.to_string_lossy().into_owned();
            let kind = entry.file_type().map_err(|e| unreadable(&path, e))?;
            if kind.is_symlink() {
                return Err(refused(
                    UpdateCheck::PathEscape,
                    text.clone(),
                    format!("{text} is a symlink, which could lead outside the package."),
                ));
            } else if kind.is_dir() {
                pending.push(path);
            } else if kind.is_file() {
                let bytes = fs::read(package.join(&path)).map_err(|e| unreadable(&path, e))?;
                files.insert(text, bytes);
            } else {
                return Err(refused(
                    UpdateCheck::ChecksumMismatch,
                    text.clone(),
                    format!("{text} is not a regular file the manifest can describe."),
                ));
            }
        }
    }
    Ok(files)
}

/// Verify `package` for `vendor` against the keys pinned in `key_file`.
pub(crate) fn verify(
    package: &Path,
    vendor: VendorId,
    keys: &TrustedKeys,
    key_file: &Path,
) -> Result<Verified, Refused> {
    let signature_file = signature_path(package);
    let manifest_file = manifest_path(package);
    let (sig_shown, manifest_shown) = (
        signature_file.display().to_string(),
        manifest_file.display().to_string(),
    );
    let bad_signature = |why: &str| {
        refused(
            UpdateCheck::SignatureInvalid,
            sig_shown.clone(),
            format!("The detached signature {sig_shown} {why}."),
        )
    };
    let signature_bytes = match read_small(&signature_file) {
        Ok(Some(bytes)) => bytes,
        Ok(None) => {
            return Err(refused(
                UpdateCheck::SignatureMissing,
                sig_shown.clone(),
                format!("There is no detached signature at {sig_shown}; an unsigned package is never installed."),
            ))
        }
        Err(error) => return Err(bad_signature(&format!("cannot be read ({error})"))),
    };
    let manifest_bytes = match read_small(&manifest_file) {
        Ok(Some(bytes)) => bytes,
        Ok(None) => {
            return Err(refused(
                UpdateCheck::ChecksumMismatch,
                manifest_shown.clone(),
                format!("There is no checksum manifest at {manifest_shown}."),
            ))
        }
        Err(error) => {
            return Err(refused(
                UpdateCheck::ChecksumMismatch,
                manifest_shown.clone(),
                format!("The checksum manifest {manifest_shown} cannot be read ({error})."),
            ))
        }
    };
    let key_id = check_signature(
        &signature_bytes,
        &manifest_bytes,
        keys,
        key_file,
        &sig_shown,
    )?;
    let manifest_refused = |why: String| {
        refused(
            UpdateCheck::ChecksumMismatch,
            manifest_shown.clone(),
            format!("The signed manifest {manifest_shown} {why}."),
        )
    };
    let manifest: PackageManifest = serde_json::from_slice(&manifest_bytes)
        .map_err(|error| manifest_refused(format!("is not a package manifest ({error})")))?;
    if manifest.format_version != FORMAT_VERSION || manifest.vendor != vendor {
        return Err(manifest_refused(format!(
            "does not describe a format_version 1 {} package",
            vendor.as_str()
        )));
    }
    for entry in &manifest.files {
        if !safe_relative(&entry.path) || through_symlink(package, &entry.path) {
            return Err(refused(
                UpdateCheck::PathEscape,
                entry.path.clone(),
                format!(
                    "The manifest path {:?} is absolute, contains .. or leaves the package through a symlink.",
                    entry.path
                ),
            ));
        }
    }
    let shown = package.display().to_string();
    match fs::symlink_metadata(package) {
        Ok(metadata) if metadata.is_dir() => {}
        Ok(metadata) if metadata.file_type().is_symlink() => {
            return Err(refused(
                UpdateCheck::PathEscape,
                shown.clone(),
                format!("The package directory {shown} is a symlink, which could lead elsewhere."),
            ))
        }
        _ => {
            return Err(refused(
                UpdateCheck::ChecksumMismatch,
                shown.clone(),
                format!("{shown} is not a package directory the manifest can describe."),
            ))
        }
    }
    let mut on_disk = walk(package)?;
    let mut listed = BTreeSet::new();
    let mismatch = |path: &str, why: &str| {
        refused(
            UpdateCheck::ChecksumMismatch,
            path,
            format!("The signed manifest does not describe the package: {path} {why}."),
        )
    };
    for entry in &manifest.files {
        if !listed.insert(entry.path.as_str()) {
            return Err(mismatch(&entry.path, "is listed twice"));
        }
        if unhex::<32>(&entry.sha256).is_none() {
            return Err(mismatch(
                &entry.path,
                "has a checksum that is not a SHA-256 digest",
            ));
        }
        if !on_disk.contains_key(&entry.path) {
            return Err(mismatch(&entry.path, "is listed but missing"));
        }
    }
    if let Some(extra) = on_disk.keys().find(|path| !listed.contains(path.as_str())) {
        return Err(mismatch(extra, "is present but not listed"));
    }
    let mut files = Vec::new();
    for entry in &manifest.files {
        let bytes = on_disk
            .remove(&entry.path)
            .expect("listed files are present");
        if sha256(&bytes) != entry.sha256 {
            return Err(refused(
                UpdateCheck::FileTampered,
                entry.path.clone(),
                format!(
                    "{} does not match the SHA-256 digest the signed manifest records.",
                    entry.path
                ),
            ));
        }
        files.push((entry.path.clone(), bytes));
    }
    files.sort();
    Ok(Verified { files, key_id })
}

/// The detached Ed25519 signature `signature_bytes` (shown as `sig_shown`)
/// over `signed`, by a key pinned in `keys`; the signing key id.
fn check_signature(
    signature_bytes: &[u8],
    signed: &[u8],
    keys: &TrustedKeys,
    key_file: &Path,
    sig_shown: &str,
) -> Result<String, Refused> {
    let bad_signature = |why: &str| {
        refused(
            UpdateCheck::SignatureInvalid,
            sig_shown,
            format!("The detached signature {sig_shown} {why}."),
        )
    };
    let signature: DetachedSignature = serde_json::from_slice(signature_bytes)
        .map_err(|error| bad_signature(&format!("is not a signature record ({error})")))?;
    if signature.format_version != FORMAT_VERSION || signature.algorithm != ALGORITHM_ED25519 {
        return Err(bad_signature("is not a format_version 1 ed25519 signature"));
    }
    let key = keys
        .keys
        .iter()
        .find(|key| key.key_id == signature.key_id)
        .and_then(|key| unhex::<32>(&key.public_key))
        .and_then(|bytes| VerifyingKey::from_bytes(&bytes).ok())
        .ok_or_else(|| {
            refused(
                UpdateCheck::KeyUnknown,
                key_file.display().to_string(),
                format!(
                    "The package is signed by the key {:?}, which is not pinned in the trusted-key file {}.",
                    signature.key_id,
                    key_file.display()
                ),
            )
        })?;
    let bytes = unhex::<64>(&signature.signature)
        .ok_or_else(|| bad_signature("does not hold a 64-byte hex signature"))?;
    key.verify_strict(signed, &Signature::from_bytes(&bytes))
        .map_err(|_| bad_signature("does not verify over the manifest bytes"))?;
    Ok(signature.key_id)
}

/// Phase 5 seam (contract, frozen; used by `crate::release`): the same
/// detached-signature review as [`verify`] over any signed bytes. A
/// missing `signature_file` is `signature_missing`; the signing key id on
/// success.
pub(crate) fn check_detached(
    signature_file: &Path,
    signed: &[u8],
    keys: &TrustedKeys,
    key_file: &Path,
) -> Result<String, Refused> {
    let sig_shown = signature_file.display().to_string();
    match read_small(signature_file) {
        Ok(Some(bytes)) => check_signature(&bytes, signed, keys, key_file, &sig_shown),
        Ok(None) => Err(refused(
            UpdateCheck::SignatureMissing,
            sig_shown.clone(),
            format!("There is no detached signature at {sig_shown}."),
        )),
        Err(error) => Err(refused(
            UpdateCheck::SignatureInvalid,
            sig_shown.clone(),
            format!("The detached signature {sig_shown} cannot be read ({error})."),
        )),
    }
}
