# Signing Redline updates

The normal Windows and Linux x64 ZIPs are also the update payloads. A stable release needs one signed `.update` file beside each ZIP. Use Python 3.11 or newer and OpenSSL 3 or newer on the signing machine.

## Set up once

Generate an Ed25519 signing key outside the checkout. Keep a secure backup. Clients trust this key for future releases, so changing it requires a manual upgrade.

```sh
openssl genpkey -algorithm ED25519 -aes-256-cbc -out /secure/redline.pem
python3 packaging/sign-updates.py /secure/redline.pem
```

Set the GitHub Actions repository variable `REDLINE_UPDATE_PUBLIC_KEY` to the printed hex public key. Keep the private key off GitHub. The optimized download workflow embeds the public key and package version. Local builds can set the same environment variable. Without it, builds skip update checks and the signer refuses their ZIPs.

## Prepare each stable release

1. Set the Cargo version and build both optimized downloads with the Native checks workflow. The Windows installer job packages the tested Windows files with Inno Setup and checks installation, repair, file hashes, the Start menu shortcut and uninstall. Download the `Redline-Setup` artifact and extract `Redline-Setup.exe`. Keep both platform ZIPs as the automatic update payloads.
2. Check the contents and run the signer with the matching version. For example, for 0.5.0 run

   ```sh
   python3 packaging/sign-updates.py /secure/redline.pem 0.5.0 Redline-Linux-x64.zip Redline-Windows-x64.zip
   ```

3. Include `Redline-Setup.exe`, both ZIPs, both `.update` files, encoder source and checksums in the draft release. Verify all assets before publishing as the latest stable release with the matching tag (for example `v0.5.0`). Keep versioned assets immutable. Ship fixes under a higher version.

Each manifest starts with a 64-byte Ed25519 signature over the remaining JSON bytes. The signed fields identify the platform, version, ZIP SHA-256, app SHA-256 and Windows encoder SHA-256. Redline fetches the manifest from the latest release, then downloads the ZIP from the signed version's tag. Interrupted downloads never become launchable. The next check replaces any incomplete staging directory.

## Add an installer to an existing release

Run Native checks with `installer_only` enabled on a branch with the matching Cargo version. The Windows runner checks the published ZIP against its GitHub digest and builds the installer from that ZIP. Add the tested installer and its checksum to the release. Leave the published ZIP and signed manifest unchanged.
