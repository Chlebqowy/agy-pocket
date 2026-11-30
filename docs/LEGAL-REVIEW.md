# Orbit: terms and licence review (2026-11-30)

A sourced compliance review of how Orbit uses the agent CLIs, not legal advice. Quotes are from the
vendors' own pages as read on 2026-11-30; re-check them before a release, since all of them change.

## Summary

| Area | Verdict | Status |
|---|---|---|
| Driving the official CLIs with the user's own subscription, on the user's own device | OK with conditions | Conditions met |
| Claude Code on Termux: the binary was patched (`patchelf`) | **Not allowed**; now fixed | Fixed in 2.2.1: unmodified binary under proot |
| Claude Code JS fallback: `cli.js` shebang was edited | Risk; now fixed | Fixed in 2.2.1: wrapper runs `node cli.js` |
| Claude Code JS fallback: ripgrep symlink added inside the npm package's `vendor/` | Low risk | No shipped file changes; only used when the native build can't run |
| Antigravity (`agy`) on Termux: installed a third-party, binary-patched fork | **Risk**; now fixed | Fixed in 2.2.1: Google's own installer and its official Android build, unmodified |
| Codex on Termux | OK | Apache-2.0; Orbit fetches OpenAI's own platform binary from npm |
| A paid "premium" Orbit | Risk unless the paid part is unrelated to AI usage | Design constraint for 3.0 |
| Names and icons | OK with conditions | Use names only to say what Orbit works with |
| Google Play | Not realistic for the Termux mode; a bridge-only build is realistic | See below |
| F-Droid | OK with anti-features | `NonFreeNet`, likely `NonFreeAdd` |

## 1. Using consumer subscriptions through Orbit

Orbit never handles API keys or OAuth tokens. The bridge starts the official CLIs on the user's own
phone or PC, and each CLI signs in through its vendor's own flow and stores its own credentials.

**Anthropic** ([Claude Code legal and compliance](https://code.claude.com/docs/en/legal-and-compliance)):
- "Anthropic does not permit third-party developers to offer Claude.ai login into their own applications, or to route requests through Free, Pro, Max, or Ultra plan credentials on behalf of their users."
- "developers may not collect, store, or intermediate Claude.ai credentials or session tokens — sign-in to a Claude account must complete through Anthropic's own flow."
- "The Claude Code binary must not be modified." / "Claude Code must be installed and run as published by Anthropic, and customers may not remove, disable, or restrict any authentication method built into it"
- "Nor does it prevent an end user from signing in to the unmodified Claude Code binary with their own Claude subscription, including where a platform hosts Claude Code"
- "Advertised usage limits for Pro, Max, and Ultra plans assume ordinary, individual usage of Claude Code and the Agent SDK."
- "Customers may not pay for, resell, or intermediate Claude usage on their end users' behalf."

Reading: a user running the unmodified `claude` binary, signed in with their own plan, through a tool on
their own device, is the explicitly allowed case. What made Orbit non-compliant was the patched binary
(fixed, section 2). Keep these rules:
- Never read, copy, sync or upload `~/.claude/.credentials.json` or `~/.claude.json` tokens. Cloud and config
  sync must keep excluding them.
- Sign-in runs `claude /login` in the CLI itself. Orbit relays what the user types to that terminal and
  stores nothing. Safest form: show the login in the real terminal (TUI tab) rather than a custom form.
- Don't offer one account to several people (no shared or hosted bridges for others).
- `DISABLE_AUTOUPDATER=1` and `autoUpdates: false` are Claude Code's own settings; turning off the
  updater is not "removing an authentication method".

**OpenAI** ([Sign in with ChatGPT Terms](https://openai.com/policies/sign-in-with-chatgpt-terms/)) govern
apps that implement SIWC themselves. Orbit doesn't: Codex CLI signs in by itself (`codex login`) and
keeps its tokens in `~/.codex`. The same terms still show what OpenAI expects of tools around a user's
plan: "Requests must originate from the user's local runtime or a remote runtime only that user controls",
no "Pooling, transferring, reselling, gifting, or sharing ChatGPT plan usage or Authentication Tokens",
"Users must be able to use their ChatGPT plan through SIWC without paying you", and "Do not impersonate
OpenAI". Orbit fits all of these.

**Google**: Antigravity is governed by the Google Terms of Service plus the
[Antigravity Additional Terms](https://antigravity.google/terms). Google has suspended accounts that used
third-party software to reach the service with Antigravity OAuth (proxies that reuse the login). Running the
official `agy` binary locally and talking to it over its own ACP interface is the pattern community answers
treat as compliant, but there is no official statement. Orbit never touches agy's credentials.

## 2. Running the vendor binaries on Termux

- **Claude Code native build**: Orbit used to `patchelf` the ELF interpreter, which breaks "must not be
  modified". Since 2.2.1 `install-claude.sh` keeps the npm binary byte-for-byte (checked with `cmp`
  against the npm tarball) and starts it as `proot -b $PREFIX/glibc/lib/<loader>:<standard loader path>`,
  which maps Termux's glibc loader to the path the binary asks for. Verified on the x86_64 emulator
  with 2.1.332 (stream-json turns, Bash, the built-in find/grep). **Still to verify on an arm64 phone**,
  where proot is new and adds some syscall overhead.
- **Claude Code JS fallback (2.1.112)**: the shebang edit is gone; a wrapper runs `node cli.js`. A symlink
  to Termux's `rg` is added under the package's `vendor/ripgrep/` (no shipped file changes).
- **Codex**: Apache-2.0, so adapting it is allowed. Orbit downloads OpenAI's own platform package from npm.
- **agy**: before 2.2.1 `install-agy.sh` installed `wallentx/antigravity-cli-termux`, a community fork that
  patches and redistributes Google's proprietary CLI. Google now publishes an official Android (Bionic)
  arm64 build, chosen by its own installer (`https://antigravity.google/cli/install.sh`) when `uname -o` is
  Android. Since 2.2.1 Orbit runs that installer unchanged (SHA-512 checked by Google's script), so agy
  needs no glibc, proot or patch. Verified on an arm64 phone with a 39-bit address space (agy 1.5.20:
  `--version`, `models` with the existing sign-in). There is no x86_64 Android build. Details:
  `docs/research/agy-official-termux.md`.

## 3. Names, logos and icons

Use the product names only to say what Orbit works with ("works with Claude Code, Codex and Antigravity
CLIs"). Don't use them in the app name or icon, and don't suggest endorsement. The agent icons in the app
are Orbit's own drawings (spark, hexagon, planet), not vendor logos; keep it that way. Add a line to the
README and site: "Claude is a trademark of Anthropic, Codex and ChatGPT of OpenAI, Antigravity and Gemini
of Google. Orbit is not affiliated with them."

## 4. Paid tiers (plan 3.0)

Anthropic forbids paying for or intermediating Claude usage on users' behalf, and OpenAI wants users to be
able to use their plan "without paying you". A premium extension is safest if it sells features that
don't depend on which AI subscription is used and never charges for, meters or pools AI usage. Agent
pipelines that chain CLIs on the user's own device and account are ordinary individual use; running
them for other people is not.

## 5. Google Play

[Device and Network Abuse](https://support.google.com/googleplay/android-developer/answer/9888379): an app
"may not download executable code (such as dex, JAR, .so files) from a source other than Google Play", and
may not install other apps without consent. Orbit's Termux mode pushes a bridge, installs packages and
downloads CLI binaries through Termux, and Play-distributed Termux lacks `RUN_COMMAND` anyway. A Play
build is realistic only as a **bridge client**: it connects to a bridge the user runs on their own PC or
Linux machine, and links to instructions instead of installing anything. That's what the Settings bridge
guide and the "prefer a PC bridge" option are for. The Termux setup stays in the F-Droid/GitHub build.

## 6. F-Droid

[Anti-features](https://f-droid.org/docs/Anti-Features/): `NonFreeNet` ("apps that promote or depend
entirely on a proprietary network service") applies, since every agent is a proprietary AI service.
`NonFreeAdd` ("promote other Non-Free applications or plugins") likely applies too, because Orbit offers to
install proprietary CLIs. Neither blocks inclusion. Inclusion needs public source, a build from source
(the Rust library through cargo-ndk), no proprietary libraries (AndroidX `games-activity` is Apache-2.0),
and no Google dependency metadata blob in the APK.

## Open questions

- arm64 test of the proot launch for Claude Code (speed and correctness). On a OnePlus test phone the
  `termux.net` mirror's proot 5.1.107.80 had no loader; `install-claude.sh` now fetches the main repo's proot.
- Whether to show sign-in only in the real terminal, as the most conservative reading of "intermediate".
