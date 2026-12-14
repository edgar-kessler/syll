# Releasing Syll

1. Bump `version` in the root `Cargo.toml` (`[workspace.package]`) and add a `CHANGELOG.md` entry.
2. `cargo test --workspace`
3. Commit, then tag and push: `git tag v2.1.0 && git push origin main v2.1.0`.
4. The **Release** workflow builds `Syll-Windows-x64.zip`, `Syll-macOS-arm64.zip` and `Syll-macOS-arm64.dmg` and publishes them as the GitHub Release. Running copies of Syll pick the release up on their next update check (shortly after start, then every 6 hours).

## macOS signing

macOS ties Microphone and Accessibility permissions to the app's code signature. Builds signed
ad hoc get a new identity with every build, so users would have to grant the permissions again
after each update. Syll is therefore signed with a stable self-signed identity, **"Syll Code
Signing"**:

- CI: the secrets `MACOS_SIGNING_P12` (base64 of the `.p12`) and `MACOS_SIGNING_P12_PASSWORD`. Without them the workflow falls back to ad-hoc signing.
- Local installs: `scripts/install-macos.sh` signs with the same identity from the keychain `~/Library/Keychains/syll-signing.keychain-db` (passwords in `~/.syll-signing/`) and installs `/Applications/Syll.app`.

Keep the `.p12` safe – a new certificate means every user grants the permissions once more.
