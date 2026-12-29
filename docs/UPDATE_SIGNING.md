# Sonora release signing

The in-app updater refuses to install a Windows installer or Android APK unless
**both** of the following are published on the GitHub release and verify:

1. A SHA-256 digest sidecar
2. A minisign (Ed25519) detached signature

Verification uses the public key in `SONORA_UPDATE_MINISIGN_PUBLIC_KEY`
(`src/update_trust.rs`). That constant is shared by desktop and Android.

## Files to publish for every release artifact

For each installable asset, publish two sidecar files with the same basename:

| Artifact | Digest sidecar | Signature sidecar |
|---|---|---|
| `Sonora-Setup-X.Y.Z-x64.exe` | `Sonora-Setup-X.Y.Z-x64.exe.sha256` | `Sonora-Setup-X.Y.Z-x64.exe.minisig` |
| `Sonora-X.Y.Z-arm64.apk` | `Sonora-X.Y.Z-arm64.apk.sha256` | `Sonora-X.Y.Z-arm64.apk.minisig` |

If either sidecar is missing, or the digest/signature does not match, the updater
fails closed and does not install.

### Digest format

`sha256sum` / `shasum -a 256` output, or a single 64-character hex digest:

```text
2c8f0a...  Sonora-Setup-X.Y.Z-x64.exe
```

The digest is lowercase or uppercase hex. Extra `sha256sum` filename columns are ignored.

### Signature format

A standard minisign detached signature file (`.minisig`) produced by minisign 0.11
or compatible, covering the artifact bytes. Default prehashed signatures are
accepted; legacy signatures are also accepted.

## Commands

Generate a production keypair **once**, offline. Keep the secret key off the
build machine that publishes GitHub assets if possible. Put **only** the public
key into `SONORA_UPDATE_MINISIGN_PUBLIC_KEY`.

```bash
minisign -G -p sonora-update.pub -s sonora-update.key
```

The public key line starts with `RW` for Ed25519. Copy that base64 line into
`SONORA_UPDATE_MINISIGN_PUBLIC_KEY`.

For each artifact:

```bash
# Digest sidecar
sha256sum Sonora-Setup-X.Y.Z-x64.exe > Sonora-Setup-X.Y.Z-x64.exe.sha256
sha256sum Sonora-X.Y.Z-arm64.apk > Sonora-X.Y.Z-arm64.apk.sha256

# Detached minisign signature of the artifact itself
minisign -Sm Sonora-Setup-X.Y.Z-x64.exe -s sonora-update.key
minisign -Sm Sonora-X.Y.Z-arm64.apk -s sonora-update.key
```

`minisign -Sm <file>` writes `<file>.minisig` next to the artifact.

Upload the installer/APK **and** both sidecars to the GitHub release.

## Current embedded key

The owner-supplied key currently in source is:

```text
U0xYf3NSxR2N0kRzit1yRDpK6dO1pJSIE2KqHnMjyFxlkfHhAVd/zSLo
```

It decodes to 42 bytes, but the algorithm prefix is `SL`, not minisign Ed25519
`Ed` (normal public keys start with `RW`). Until a corrected key is installed,
the parse check fails and updates cannot install.
