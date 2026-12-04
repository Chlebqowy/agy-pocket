Please split large files into multiple files, one per part
Please try to minimise redundancy, reuse functions, generalise them if needed
Please try to make all the UI consistent, maintain an aesthetic.
Maintain ARCHITECTURE.md
Test on a real phone if present, in a VM only when planning a new release or when it's not present
Include support for aarch64 and x86_64
Commit regularly with every feature, add yourself to your commits
Make sure everything you do is completely legal and follows the ToS of the agents
Versions are A.B.C+D, not SemVer (see "Version numbers" in README.md): the biggest change in a release picks the part. When bumping, update android-egui/Cargo.toml (and Cargo.lock), bridge/package.json (and package-lock.json), the native versionName and versionCode (A*1000000+B*10000+C*100+D) in android/app/build.gradle.kts, a fastlane changelog named after the versionCode, and docs/fdroid
When a change breaks compatibility, raise the matching compatibility number (`TERMUX_BRIDGE_COMPAT`, `BRIDGE_COMPAT`, or `PEER_COMPAT`; see README "Version numbers"). `PEER_COMPAT` is shared with Acrux: raise `PEER_COMPAT` both in `android-egui/src/version.rs` and in `src/lib.rs` of the `acrux` repo (`~/sol` on the phone) to the same number, and commit and push both. Never change one side only
