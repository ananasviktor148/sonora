//! Shared update-artifact trust roots and verification.
//!
//! Desktop (`updater.rs`) and Android (JNI) both verify GitHub release downloads
//! against [`SONORA_UPDATE_MINISIGN_PUBLIC_KEY`]. Replace that single constant when
//! the owner publishes a corrected production public key. Never embed a private key.

use std::fs;
use std::path::Path;

use minisign_verify::{PublicKey, Signature};
use sha2::{Digest, Sha256};

/// Official minisign public key used to verify Sonora release artifacts.
///
/// Shared by the desktop updater and the Android JNI verifier so the key can be
/// replaced in one place. The value currently embedded is the owner-supplied
/// string. It is 42 decoded bytes, but the algorithm prefix is `SL` rather than
/// the usual minisign Ed25519 prefix `Ed` (keys that start with `RW`). Until a
/// corrected key is installed, signature verification fails closed and updates
/// will not install.
pub const SONORA_UPDATE_MINISIGN_PUBLIC_KEY: &str =
    "U0xYf3NSxR2N0kRzit1yRDpK6dO1pJSIE2KqHnMjyFxlkfHhAVd/zSLo";

/// Maximum accepted size of a published `.sha256` or `.minisig` sidecar.
pub const MAX_SIDECAR_BYTES: usize = 64 * 1024;

/// Parse a minisign public key from a base64 string or a `minisign.pub` file body.
pub fn parse_minisign_public_key(raw: &str) -> Result<PublicKey, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Minisign public key is empty.".to_string());
    }
    if trimmed.contains('\n') {
        PublicKey::decode(trimmed).map_err(|e| format!("Invalid minisign public key: {}", e))
    } else {
        PublicKey::from_base64(trimmed).map_err(|e| format!("Invalid minisign public key: {}", e))
    }
}

/// Load the embedded production public key. Fails closed if the constant cannot be parsed.
pub fn production_public_key() -> Result<PublicKey, String> {
    parse_minisign_public_key(SONORA_UPDATE_MINISIGN_PUBLIC_KEY)
}

/// Parse a published SHA-256 sidecar.
///
/// Accepted formats:
/// - a single 64-character hex digest
/// - `sha256sum` style: `<hex>  <filename>` or `<hex> *<filename>`
pub fn parse_sha256_digest_file(contents: &str) -> Result<[u8; 32], String> {
    let line = contents
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with('#'))
        .ok_or_else(|| "SHA-256 digest file is empty.".to_string())?;
    let hex = line
        .split_whitespace()
        .next()
        .ok_or_else(|| "SHA-256 digest file is empty.".to_string())?;
    decode_sha256_hex(hex)
}

pub fn decode_sha256_hex(hex: &str) -> Result<[u8; 32], String> {
    let hex = hex.trim();
    if hex.len() != 64 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("SHA-256 digest must be 64 hexadecimal characters.".to_string());
    }
    let mut out = [0u8; 32];
    for i in 0..32 {
        out[i] = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16)
            .map_err(|_| "SHA-256 digest must be 64 hexadecimal characters.".to_string())?;
    }
    Ok(out)
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|b| format!("{:02x}", b)).collect()
}

pub fn sha256_file(path: &Path) -> Result<[u8; 32], String> {
    let bytes = fs::read(path).map_err(|e| format!("Could not read update file: {}", e))?;
    Ok(Sha256::digest(&bytes).into())
}

/// Verify a downloaded artifact against a published digest and detached minisign signature.
///
/// Missing or invalid digests/signatures fail closed.
pub fn verify_update_artifact(
    artifact_path: &Path,
    sha256_sidecar: &str,
    minisig_text: &str,
    public_key: &PublicKey,
) -> Result<(), String> {
    if sha256_sidecar.trim().is_empty() {
        return Err("Update SHA-256 digest is missing.".to_string());
    }
    if minisig_text.trim().is_empty() {
        return Err("Update minisign signature is missing.".to_string());
    }

    let expected = parse_sha256_digest_file(sha256_sidecar)?;
    let bytes =
        fs::read(artifact_path).map_err(|e| format!("Could not read update file: {}", e))?;
    let actual: [u8; 32] = Sha256::digest(&bytes).into();
    if actual != expected {
        return Err("Update SHA-256 digest does not match the downloaded file.".to_string());
    }

    let signature = Signature::decode(minisig_text)
        .map_err(|e| format!("Invalid minisign signature: {}", e))?;
    public_key
        .verify(&bytes, &signature, true)
        .map_err(|_| "Update minisign signature is invalid.".to_string())?;
    Ok(())
}

/// Verify using the embedded production public key.
pub fn verify_update_artifact_with_embedded_key(
    artifact_path: &Path,
    sha256_sidecar: &str,
    minisig_text: &str,
) -> Result<(), String> {
    let key = production_public_key()?;
    verify_update_artifact(artifact_path, sha256_sidecar, minisig_text, &key)
}

/// Verify sidecar files stored next to a downloaded artifact (`<file>.sha256`, `<file>.minisig`).
pub fn verify_staged_update_artifact(artifact_path: &Path) -> Result<(), String> {
    let sha_path = sidecar_path(artifact_path, ".sha256");
    let sig_path = sidecar_path(artifact_path, ".minisig");
    let sha = read_sidecar(&sha_path, "SHA-256 digest")?;
    let sig = read_sidecar(&sig_path, "minisign signature")?;
    verify_update_artifact_with_embedded_key(artifact_path, &sha, &sig)
}

pub fn sidecar_path(artifact_path: &Path, suffix: &str) -> std::path::PathBuf {
    let mut name = artifact_path
        .file_name()
        .map(|n| n.to_os_string())
        .unwrap_or_default();
    name.push(suffix);
    artifact_path.with_file_name(name)
}

fn read_sidecar(path: &Path, label: &str) -> Result<String, String> {
    let meta = fs::metadata(path).map_err(|_| format!("Update {} file is missing.", label))?;
    if meta.len() as usize > MAX_SIDECAR_BYTES {
        return Err(format!("Update {} file is too large.", label));
    }
    fs::read_to_string(path).map_err(|e| format!("Could not read update {}: {}", label, e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    const TEST_PUB: &str = include_str!("../tests/fixtures/update_minisign/test_minisign.pub");
    const TEST_SIG: &str =
        include_str!("../tests/fixtures/update_minisign/sample_update.bin.minisig");
    const TEST_SHA: &str =
        include_str!("../tests/fixtures/update_minisign/sample_update.bin.sha256");

    fn fixture(name: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/update_minisign")
            .join(name)
    }

    fn test_public_key() -> PublicKey {
        parse_minisign_public_key(TEST_PUB).expect("throwaway test public key must parse")
    }

    #[test]
    fn embedded_minisign_public_key_parses() {
        parse_minisign_public_key(SONORA_UPDATE_MINISIGN_PUBLIC_KEY).expect(
            "embedded production minisign public key must parse; the owner-supplied key is expected to fail until a corrected RW... Ed25519 key is installed",
        );
    }

    #[test]
    fn parses_sha256_sidecar_hex_and_sha256sum_formats() {
        let hex = "18b25ec629426928f841ed37609c628df70dfb8dea7dc5c3deb975beded5710d";
        assert_eq!(
            parse_sha256_digest_file(hex).unwrap(),
            decode_sha256_hex(hex).unwrap()
        );
        assert_eq!(
            parse_sha256_digest_file(TEST_SHA).unwrap(),
            decode_sha256_hex(hex).unwrap()
        );
        assert!(parse_sha256_digest_file("").is_err());
        assert!(parse_sha256_digest_file("not-a-digest").is_err());
        assert!(parse_sha256_digest_file("abcd").is_err());
    }

    #[test]
    fn verifies_throwaway_fixture_digest_and_signature() {
        let key = test_public_key();
        verify_update_artifact(&fixture("sample_update.bin"), TEST_SHA, TEST_SIG, &key)
            .expect("valid throwaway fixture should verify");
    }

    #[test]
    fn rejects_tampered_payload_digest_mismatch_and_bad_signature() {
        let key = test_public_key();
        let err = verify_update_artifact(&fixture("tampered_update.bin"), TEST_SHA, TEST_SIG, &key)
            .expect_err("tampered payload must fail");
        assert!(
            err.contains("SHA-256") || err.contains("signature"),
            "unexpected error: {}",
            err
        );

        let bad_digest =
            "0000000000000000000000000000000000000000000000000000000000000000  sample_update.bin\n";
        assert!(
            verify_update_artifact(&fixture("sample_update.bin"), bad_digest, TEST_SIG, &key,)
                .is_err()
        );

        assert!(
            verify_update_artifact(&fixture("sample_update.bin"), TEST_SHA, "", &key,).is_err()
        );
        assert!(
            verify_update_artifact(&fixture("sample_update.bin"), "", TEST_SIG, &key,).is_err()
        );

        let bad_sig = TEST_SIG.replacen("RUSOnxpu", "SUSOnxpu", 1);
        assert_ne!(bad_sig, TEST_SIG);
        assert!(
            verify_update_artifact(&fixture("sample_update.bin"), TEST_SHA, &bad_sig, &key,)
                .is_err()
        );
    }

    #[test]
    fn production_key_constant_is_the_owner_supplied_value() {
        assert_eq!(
            SONORA_UPDATE_MINISIGN_PUBLIC_KEY,
            "U0xYf3NSxR2N0kRzit1yRDpK6dO1pJSIE2KqHnMjyFxlkfHhAVd/zSLo"
        );
        assert_ne!(
            SONORA_UPDATE_MINISIGN_PUBLIC_KEY,
            TEST_PUB.lines().nth(1).unwrap().trim()
        );
    }
}
