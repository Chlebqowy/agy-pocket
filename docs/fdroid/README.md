# F-Droid

`io.github.chlebqowy.orbit.yml` is the fdroiddata build recipe for Orbit (the native flavor).
It is in canonical form: `fdroid lint` passes and `fdroid rewritemeta` changes nothing
(checked with fdroidserver 2.4.2 against fdroiddata's `config/` and `srclibs/`).

- **Build**: F-Droid installs Rust (rustup srclib) and cargo-ndk, builds `android-egui` into
  `android/app/src/native/jniLibs` for arm64-v8a and x86_64, then runs Gradle's `native` flavor
  (`assembleNativeRelease`). F-Droid signs the APK itself.
- **Anti-features**: `NonFreeNet` (the agents use Anthropic, OpenAI and Google services) and
  `NonFreeAdd` (Orbit offers to install those vendors' proprietary CLIs into Termux).
- **Store listing**: `fastlane/metadata/android/en-US/` in this repo (F-Droid reads it from the
  tagged commit). Add `changelogs/<versionCode>.txt` for every release.
- **Updates**: `UpdateCheckMode: Tags` picks up new version tags (`v3.0.0+1`, `v3.1.1+3`; see
  "Version numbers" in the root README); bump `versionCode` and
  `versionName` in `android/app/build.gradle.kts` (native flavor) and `android-egui/Cargo.toml`.

## Submitting

1. Tag the release: `git tag v3.0.0+1 && git push origin v3.0.0+1` (the tag must contain this recipe's
   versionCode).
2. Fork https://gitlab.com/fdroid/fdroiddata, add this file as `metadata/io.github.chlebqowy.orbit.yml`,
   push to a branch and open a merge request. Its CI runs `fdroid lint` and a full `fdroid build`.
3. Answer the reviewers on the merge request.

The other route is a Request For Packaging issue at https://gitlab.com/fdroid/rfp/-/issues (the
"submission queue"): it asks the F-Droid volunteers to write the recipe themselves, which usually
takes longer. The Quick Start Guide recommends the merge request when the developer already has a
recipe. Either way the source must stay in a public repository (no login needed) with a FOSS licence
file and a tag for every release; F-Droid has no list of allowed hosts (GitHub, GitLab, Codeberg and
self-hosted Git all work).
