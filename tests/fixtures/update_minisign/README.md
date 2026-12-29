# Throwaway minisign test fixtures

These files are **unit-test material only**. They are not the Sonora production
update signing key, and they must never be used to sign release artifacts.

- `test_minisign.pub` / `test_minisign.key`: unencrypted throwaway keypair generated
  solely so digest and signature verification tests can run offline.
- `sample_update.bin` and its `.sha256` / `.minisig` sidecars: a valid signed payload.
- `tampered_update.bin`: the same payload with bytes changed, used to assert fail-closed
  verification.

The production public key lives only in `SONORA_UPDATE_MINISIGN_PUBLIC_KEY`.
Do not copy this test key into that constant.
