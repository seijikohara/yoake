# Contribute to Yoake

This document is for Rust developers who want to change Yoake.

## Build from source

You need [rustup](https://rustup.rs) and the Xcode Command Line Tools.
`rust-toolchain.toml` selects the Rust version.

| Task | Command |
| --- | --- |
| Run the app | `cargo run --release` |
| Build `target/bundle/Yoake.app` | `script/bundle` |
| Run the tests | `cargo test --workspace` |
| Run the linter | `cargo clippy --workspace --all-targets --all-features` |
| Check the format | `cargo fmt --all --check` |
| Render the images of the documentation | `cargo run --release --example screenshots --features fixtures -- docs/images` |
| Print what keeps your Mac awake, and the commands that the panel suggests | `cargo run --release --package yoake_macos --example report` |

A build on your own Mac needs no approval.
If the build fails with `xcrun: error: invalid active developer path`, run `xcode-select --install`.

With `cargo run`, the app has no bundle. These parts work only in `target/bundle/Yoake.app`:

- The setting **Start at login**
- The addresses that start with `yoake://`
- The check that only one instance runs. You can therefore run your build next to the installed app.

The terminal shows only errors by default. To see warnings also, set the environment variable `RUST_LOG=warn`.

## Source code

| Path | Content |
| --- | --- |
| `crates/yoake_core` | The decisions, without `unsafe` code and without calls to macOS |
| `crates/yoake_core/src/keeper.rs` | Decides from the session, the rules, and the battery whether the Mac stays awake |
| `crates/yoake_core/src/session.rs`, `rule.rs`, `battery.rs` | The end of a session, the conditions of the rules, and the limits of the battery |
| `crates/yoake_core/src/history.rs` | The periods in the history, their total time, and the unfinished work |
| `crates/yoake_core/src/load.rs` | The limits below which the Mac has little work |
| `crates/yoake_core/src/process.rs` | Selects the commands that a user waits for, and creates their titles |
| `crates/yoake_core/src/explanation.rs` | Explains the requests of other programs in plain words |
| `crates/yoake_core/src/request.rs` | Reads the addresses that start with `yoake://` |
| `crates/yoake_macos` | All calls to macOS: sleep, power supply, processes, apps, shortcut, menu bar, and login item. All `unsafe` code is in this crate. It does not depend on GPUI. |
| `crates/yoake` | The app |
| `crates/yoake/src/awake.rs` | The state of the app. It observes the Mac and applies the decision. |
| `crates/yoake/src/system.rs` | The interface between the app and `yoake_macos`. The tests replace it. |
| `crates/yoake/src/settings.rs` | The settings, the history, and the unfinished work in the user defaults |
| `crates/yoake/src/ui/panel` | The panel below the icon in the menu bar |
| `crates/yoake/src/ui/preferences` | The pages of the settings |
| `crates/yoake/src/fixtures.rs` | A fake Mac for the tests and the images of the documentation |
| `resources/Info.plist` | The properties of the app bundle |
| `script/bundle` | Creates and signs the app bundle |
| `script/third-party-licenses` | Prints the licenses of all dependencies |
| `.github/workflows/ci.yml` | Checks each pull request and each commit on `develop` |
| `.github/workflows/build.yml` | Tests a commit and builds the app bundle for the next two workflows |
| `.github/workflows/nightly.yml` | Replaces the nightly build |
| `.github/workflows/release.yml` | Publishes a release |

### Rules for a change

- **Decisions in `yoake_core`:** This crate gets an observation of the Mac and returns the decision. It never reads the clock or the state of the Mac itself, so a test can create every situation.
- **A fake Mac in the tests of the app:** A test must not change the sleep or the login items of the Mac. Use `FakeMac` and `FakeLoginItem`.
- **Few observations:** Each observation needs energy. If macOS reports a change, use the notification. Otherwise, add the longest useful interval to `next_observation`.
- **No secrets in a title:** The panel, the history, and the output of `pmset -g assertions` show the title of a command. If you change a title, add a test with a password or a token.
- **Plain words:** An explanation says what the program does for the user, not the name of the request. Add new programs to `PURPOSES`, with the most specific entry first.
- **A reason for each `unsafe` block:** Describe in a `SAFETY` comment why the call is correct.

## Sign the app with your own certificate

`script/bundle` creates an ad hoc signature by default. It is sufficient for a build on your own Mac.
macOS cannot recognize two builds with this signature as the same app.
To give all your builds the same identity, use a certificate from your own keychain:

1. Open **Keychain Access**, and select **Keychain Access** > **Certificate Assistant** > **Create a Certificate**.
2. Enter a name, such as `Yoake Development`.
3. Select the identity type **Self Signed Root** and the certificate type **Code Signing**.
4. Run the script with the name of the certificate:

   ```sh
   CODESIGN_IDENTITY="Yoake Development" script/bundle
   ```

Never add a certificate or its private key to the repository.

## Branches

| Branch | Content | A new commit publishes |
| --- | --- | --- |
| `develop` | The latest state. This is the default branch. | The prerelease `nightly`, which replaces the previous one |
| `main` | The released state | A release with a new tag |

To submit a change:

1. Create a branch from `develop`.
2. Use [Conventional Commits](https://www.conventionalcommits.org) for the commit messages.
3. Open a pull request to `develop`.
4. Merge the pull request with **Squash and merge** or **Rebase and merge** after the check succeeds.

## Publish a release

1. Open a pull request from `develop` to `main`:

   ```sh
   gh pr create --base main --head develop --title "Release" --body ""
   ```

2. Merge the pull request with **Create a merge commit** after the check succeeds.

The release workflow then tests the commit, builds the app, and creates the tag and the release.
The tag has the format `vYYYY.MM.DD-N`, for example `v2026.12.28-1`.
The date is the date in Japan. `N` counts the releases of that day and starts at 1.

To build the same commit again, run `gh workflow run release.yml --ref main`.
The new release gets the next number.

The [Homebrew tap](https://github.com/seijikohara/homebrew-tap) looks for a new release once a day.
To update the cask immediately, run `gh workflow run update.yml --repo seijikohara/homebrew-tap`.

If the release workflow fails, no release appears. Correct the cause, and run the workflow again.
If the nightly workflow fails, the previous nightly build stays available.

## Protected branches and tags

[Rulesets](https://github.com/seijikohara/yoake/rules) protect the branches and the release tags.
They apply to everyone, including administrators.

| Ruleset | Target | Rules |
| --- | --- | --- |
| `develop` | `develop` | No deletion and no force push. Changes need a pull request, a successful check, and a linear history. |
| `main` | `main` | No deletion and no force push. Changes need a pull request, a successful check, and a merge commit. |
| `release tags` | `v*` | A tag cannot move, and nobody can delete it. |

The tag `nightly` has no protection, because it moves with each nightly build.
