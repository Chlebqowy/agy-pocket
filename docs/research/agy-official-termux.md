# Official Antigravity CLI (`agy`) on Termux without the wallentx fork

Research notes, 2026-11-30. Not legal advice; a sourced review to take to a lawyer. I could NOT download or inspect the archives (no shell in this session), so ELF/archive-content claims below are marked unverified.

## Bottom line

Google now ships an **official native Android build** (`android_arm64`, Bionic) via its own installer. Orbit does not need the glibc + proot route, the fork, or any patching: run Google's installer unmodified on Termux. The glibc/proot route is only a fallback for the `linux_arm64` build, which has the 39-bit VA problem. Using the proot+glibc route with the linux build is viable only on 48-bit-VA kernels.

## 1. Official install method

- Install script: `curl -fsSL https://antigravity.google/cli/install.sh | bash` (also documented by Arm: https://learn.arm.com/install-guides/antigravity/ , undated).
- Script behaviour (fetched 2026-11-30 from https://antigravity.google/cli/install.sh):
  - Platform detection: `uname -s` Linux becomes `android` if `uname -o` reports Android, else `linux`; arch `aarch64/arm64` becomes `arm64`; musl gives `linux_<arch>_musl`.
  - Manifest: `https://antigravity-cli-auto-updater-974169037036.us-central1.run.app/manifests/<platform>.json`, with `version`, `url`, `sha512`. The script verifies SHA-512 and aborts on mismatch.
  - Installs to `~/.local/bin/agy` (override `-d/--dir`). Exits without changes if the binary already exists. Afterwards runs `agy install` (failures ignored).
  - Reads no env vars of its own.
- Manifests I fetched (version 1.5.20):
  - android_arm64: `https://storage.googleapis.com/antigravity-public/antigravity-cli/1.5.20-6722198040346624/android-arm/cli_android_arm64.tar.gz`, sha512 `e3f157717cf178aee512c6a995302be72ab75feecc664e85bcad945db8113c8359d49a59b3a26e830752f5e72b4310505a1ac307a2022fae4642b53e0a0a864f`
  - linux_arm64: `https://storage.googleapis.com/antigravity-public/antigravity-cli/1.5.20-6722198040346624/linux-arm/cli_linux_arm64.tar.gz`, sha512 `03b1ead36217ab57eb10ab7ddeb2957133da12011b8b579786419a35c51a94757a66240af2cbd0e6de20a29020f9c8447d46baf8e812330f3f351e247f3755df`
  - Manifest URLs are the "latest" endpoint; the tarball URLs are versioned. Both are undocumented as a public API (only the script uses them), so they may change; the safest path is running the official script.
- Android support announced in release 1.2.15 (2026-10-02, secondary source https://www.havoptic.com/r/antigravity-cli-1.2.15): "added prebuilt native Android binaries of the CLI that can run directly in Termux". The fork maintainer confirms in https://github.com/wallentx/antigravity-cli-termux/issues/50 (comment 2026-11-21): "Google's official installer now pulls a native Android Bionic binary" and "no glibc dependency at all" (relayed by the issue summary; v1.5.13 tested).
- Archive contents (unverified, not downloaded): script extracts a member named `antigravity` from `.tar.gz`, else treats the download as a raw `agy`. It is a Go binary per issue 50 ("the official Go binary") with TCMalloc per https://discuss.ai.google.dev/t/solution-to-tcmalloc-memory-size-error-when-it-is-installed-antigravity-cli-in-chromebook-with-linux-arm-64/166801 (2026-05-26). ELF interpreter not verified; for the linux build it is presumably `/lib/ld-linux-aarch64.so.1` (which is why proot binding works), for android presumably `/system/bin/linker64`.
- Licence/terms: https://antigravity.google/terms (undated) does not mention modification or redistribution and does not name the CLI explicitly; it refers to the Universal Terms. Google Terms of Service, https://policies.google.com/terms (effective July 30, 2026): "You may not copy, modify, distribute, sell, or lease any part of our services or software." and reverse engineering is prohibited "except as allowed by applicable law". I found no separate open-source licence for the CLI binary. Reading: patching and redistributing (the fork) is the risky act; downloading unmodified from Google's own servers onto the user's own device is the intended use. Patching your own downloaded copy locally still arguably "modifies" software; avoid.

## 2. The wallentx fork: what and why

Source: https://github.com/wallentx/antigravity-cli-termux (README, as summarised by fetch tool; raw README not retrievable, so quotes are secondary).
- 39-bit VA: upstream TCMalloc "assumes a standard 48-bit Virtual Address (VA) space"; some Android setups restrict user space to 39 bits. "Running the unmodified binary results in segmentation faults or fatal allocation failures." A Python patcher rewrites bitmask and `ubfx` instructions, page alignment, `mmap` parameters, and the `faccessat2` wrapper. The community gist (forum post above) shifts TCMalloc tag bits from 42 to 35.
- Bootstrapper: a C `agy` launcher is needed because loading the patched glibc binary directly gives `invalid ELF header` (glibc vs Bionic).
- Old ARMv8.0 CPUs lack LSE atomics: "Illegal Instruction" unless run via `qemu-aarch64`.
- `agy.va39`: not explained in the README. It appears to be the patched engine binary that the `agy` bootstrapper launches (inference from the name and Orbit's installer extracting both files).
- Proot: README now says "PRoot environments can run Google's official Antigravity CLI binary directly" and points to the official script. No flags or env vars documented.
- Maintainer's current stance (issues 48, 50, 53, comments 2026-11-21): official native Android binary works, handles non-LSE CPUs without QEMU, supports `termux-clipboard-*` when `termux-api` is installed, uses upstream's updater; the fork may be superseded.
- Failures noted: issue 48 (https://github.com/wallentx/antigravity-cli-termux/issues/48), Infinix Hot 10: SIGSYS "bad system call" on `pidfd_open` (syscall 434) from `crashreporter.UploadPreviousCrashes`; `agy --version` works but running crashes silently; old-kernel seccomp filter. Unresolved whether the official android build avoids it; the reporter had not replied. Issue 50 reported the official binary ran on a 39-bit OnePlus 11R, but this concerned the Go binary as the issue author saw it; treat as unverified.

## 3. Self-update and credentials

- Self-update: https://www.antigravity.google/docs/cli/troubleshooting : "Antigravity CLI contains a native, statically linked self-updater that runs in the background." Disable: "Set the `AGY_CLI_DISABLE_AUTO_UPDATE` environment variable to `true` inside your shell profile". Updater state lives in `~/.gemini/antigravity-cli/updater/` (`last_check.timestamp`, `update.lock`, 15-minute debounce). The install script says it "automatically self-updates in the background during regular runs". Manual: `agy update` (secondary: https://www.issoh.co.jp/md/tech/12220). Self-update replaces Google's own binary with Google's own build, which is not a modification by Orbit. Whether it overwrites in place was not documented. Orbit may still pin with the env var; then Orbit must tell users to update via the installer.
- Credentials: the troubleshooting page says the CLI "uses secure keychain libraries (Apple Keychain, Linux secret-service through D-Bus, or Windows Credential Manager)". No file path documented. On Termux there is no secret-service daemon, so where the android build stores tokens is UNKNOWN; must be tested on-device. Settings: `~/.gemini/antigravity-cli/settings.json`, MCP: `~/.gemini/antigravity-cli/mcp_config.json` (Arm guide). Sign-in: first `agy` run prints an auth URL in remote sessions.

## 4. Recommended steps on Termux (unmodified)

```sh
pkg install -y curl ca-certificates          # termux-api optional, for clipboard
export AGY_CLI_DISABLE_AUTO_UPDATE=true      # optional, only if Orbit pins versions
rm -f ~/.local/bin/agy                       # script exits if agy already exists
curl -fsSL https://antigravity.google/cli/install.sh | bash
export PATH="$HOME/.local/bin:$PATH"
agy --version
```
Installer auto-picks `android_arm64` when `uname -o` is `Android`, verifies SHA-512, and installs unmodified. Orbit should call the official script (do not mirror or rehost the tarball; do not hardcode the storage URL). Remove `glibc-repo`, `glibc`, proot and the fork download from the Orbit install path for agy.

Fallback (not recommended): the linux_arm64 build in glibc+proot as for Claude Code: `proot -b $PREFIX/glibc/lib/ld-linux-aarch64.so.1:/lib/ld-linux-aarch64.so.1 ~/.local/bin/agy`. Inside proot the script would pick `linux`, not `android`, unless `uname -o` is faked. Unverified end to end.

## Risks

- 39-bit VA kernels: affects the linux_arm64 (glibc/TCMalloc 48-bit) build; unmodified fails with `MmapAligned() failed - unable to allocate with tag` + abort. Whether the android build is also 48-bit is not documented; issue 50's author claims it works on a 39-bit phone (unverified).
- Old kernels/seccomp: `pidfd_open` SIGSYS (issue 48). No unmodified workaround known; do not patch.
- Keyring: credential storage on Termux unknown.
- Official URLs and the manifest host are undocumented as stable APIs.
- Terms text did not explicitly cover the CLI; Google ToS forbids copying/modifying/distributing "software".

## Open questions

1. ELF interpreter, bundled files and licence file inside both tarballs (download and `readelf -l`).
2. Does the android build run on a 39-bit device and on the Infinix Hot 10 class (pidfd_open)?
3. Where does the android build store the token without a secret service?
4. Does self-update overwrite `~/.local/bin/agy` in place?

## Sources

- https://antigravity.google/cli/install.sh
- https://antigravity-cli-auto-updater-974169037036.us-central1.run.app/manifests/android_arm64.json and `.../linux_arm64.json`
- https://antigravity.google/terms ; https://policies.google.com/terms
- https://www.antigravity.google/docs/cli/troubleshooting
- https://learn.arm.com/install-guides/antigravity/
- https://github.com/wallentx/antigravity-cli-termux (+ issues 48, 50, 53)
- https://discuss.ai.google.dev/t/solution-to-tcmalloc-memory-size-error-when-it-is-installed-antigravity-cli-in-chromebook-with-linux-arm-64/166801
- https://www.havoptic.com/r/antigravity-cli-1.2.15 (secondary)
- https://www.issoh.co.jp/md/tech/12220 (secondary)
