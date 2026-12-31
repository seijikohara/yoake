# Contribute to Yoake

The document is for Rust developers who want to change Yoake.

- **Language:** Yoake is a native macOS app, written in Rust.
- **User interface:** [GPUI](https://gpui.rs) draws the windows on the GPU. The controls and the icons come from [GPUI Kit](https://gpui-kit.com), which contains GPUI.
- **Data:** The app keeps the settings, the history, and the unfinished work as JSON in the user defaults of macOS.

## Build from source

You need [rustup](https://rustup.rs) and the Xcode Command Line Tools. `rust-toolchain.toml` selects the Rust version.

| Task | Command |
| --- | --- |
| Run the app | `cargo run --release` |
| Build `target/bundle/Yoake.app` | `script/bundle` |
| Run the tests | `cargo test --workspace` |
| Run the linter | `cargo clippy --workspace --all-targets --all-features` |
| Check the format | `cargo fmt --all --check` |
| Render the images of the documentation | `cargo run --release --example screenshots --features fixtures -- docs/images` |
| Print what keeps your Mac awake, and the commands that the panel suggests | `cargo run --release --package yoake_macos --example report` |

- **Approval:** A build on your own Mac needs no approval. The ad hoc signature of `script/bundle` is sufficient.
- **Log:** The terminal shows only errors by default. To see warnings also, set the environment variable `RUST_LOG=warn`.
- **Missing tools:** If the build fails with `xcrun: error: invalid active developer path`, run `xcode-select --install`.

With `cargo run`, the app has no bundle. The following parts work only in `target/bundle/Yoake.app`:

- The setting **Start at login**
- The addresses that start with `yoake://`
- The check that only one instance runs. Without the check, you can run your build next to the installed app.

## Source code

The workspace has three crates:

| Crate | Content | Rule |
| --- | --- | --- |
| `crates/yoake_core` | The decisions | No `unsafe` code and no calls to macOS |
| `crates/yoake_macos` | All calls to macOS: sleep, power supply, processes, apps, load, shortcut, menu bar, and login item | All `unsafe` code of the workspace, and no dependency on GPUI |
| `crates/yoake` | The app with its windows | Calls to macOS only through `yoake_macos` |

The app repeats one decision after each change of the Mac:

```mermaid
flowchart TD
    change["macOS reports a change, the timer ends, or the user gives a command"]
    observe["awake.rs observes the Mac through the interface in system.rs"]
    decide["keeper.rs decides from the session, the rules, and the battery"]
    demand{"Must the Mac stay awake?"}
    request["yoake_macos asks macOS to stay awake"]
    release["The app ends its request"]
    timer["awake.rs sets the timer if a later observation is necessary"]
    change --> observe --> decide --> demand
    demand -- Yes --> request --> timer
    demand -- No --> release --> timer
    timer -.-> change
```

### Files

| Path | Content |
| --- | --- |
| `crates/yoake_core/src/keeper.rs` | Decides from the session, the rules, and the battery whether the Mac stays awake |
| `crates/yoake_core/src/session.rs` | The end of a session and the sleep of the Mac during a session |
| `crates/yoake_core/src/rule.rs` | The conditions of the rules |
| `crates/yoake_core/src/battery.rs` | The limits of the battery |
| `crates/yoake_core/src/history.rs` | The entries of the history, their total time, and the unfinished work |
| `crates/yoake_core/src/load.rs` | The limits below which the Mac has little work |
| `crates/yoake_core/src/process.rs` | Selects the commands that a user waits for, and creates their titles |
| `crates/yoake_core/src/explanation.rs` | Explains the requests of other programs in plain words |
| `crates/yoake_core/src/request.rs` | Reads the addresses that start with `yoake://` |
| `crates/yoake/src/awake.rs` | The state of the app. The file observes the Mac and applies the decision. |
| `crates/yoake/src/system.rs` | The interface between the app and `yoake_macos`. The tests replace the interface. |
| `crates/yoake/src/settings.rs` | The settings, the history, and the unfinished work in the user defaults |
| `crates/yoake/src/theme.rs` | Selects the colors for the appearance of macOS, and defines the text sizes and the colors of the sky |
| `crates/yoake/assets/theme.json` | The colors of the controls in the light and in the dark appearance |
| `crates/yoake/src/assets.rs` | The list of the icons that the executable contains |
| `crates/yoake/src/windows.rs` | Opens the window of the settings, and finds the display for a window |
| `crates/yoake/src/popover.rs` | Opens the panel at the icon, and closes the panel after a click outside |
| `crates/yoake/src/ui/components.rs` | The building blocks that several windows use |
| `crates/yoake/src/ui/panel` | The panel below the icon in the menu bar |
| `crates/yoake/src/ui/preferences` | The pages of the settings |
| `crates/yoake/src/ui/toast.rs` | The messages at the lower edge of the display |
| `crates/yoake/src/fixtures.rs` | A fake Mac for the tests and the images of the documentation |
| `resources/Info.plist` | The properties of the app bundle |
| `script/bundle` | Creates and signs the app bundle |
| `script/third-party-licenses` | Prints the licenses of all dependencies |
| `script/Apache-2.0.txt` | The license text for packages without a license file |
| `.github/workflows/ci.yml` | Checks each pull request and each commit on `develop` |
| `.github/workflows/build.yml` | Tests a commit, and builds the app bundle for `nightly.yml` and `release.yml` |
| `.github/workflows/nightly.yml` | Replaces the nightly build |
| `.github/workflows/release.yml` | Publishes a release |

### Rules for a change

- **Decisions in `yoake_core`:** The crate gets an observation of the Mac and returns the decision. The crate never reads the clock or the state of the Mac, so a test can create every situation.
- **A fake Mac in the tests of the app:** A test must not change the sleep or the login items of the Mac. Use `FakeMac` and `FakeLoginItem`.
- **Few observations:** Each observation needs energy. If macOS reports a change, use the notification. Otherwise, add the longest useful interval to `next_observation`.
- **No secrets in a title:** The panel, the history, and the output of `pmset -g assertions` show the title of a command. If you change a title, add a test with a password or a token.
- **Plain words:** An explanation says what the program does for the user, not the name of the request. Add new programs to `PURPOSES`, with the most specific entry first.
- **A reason for each `unsafe` block:** Describe in a `SAFETY` comment why the call is correct.

## Components and dependencies

- **Components:** Build the window with the components of [GPUI Kit](https://gpui-kit.com). Create an own element only if GPUI Kit has no component with the function, and describe the reason in a comment.
- **Versions:** Keep each crate at its latest version. The command `cargo update --dry-run --verbose` lists the crates with a newer version.
- **Older versions:** If another crate needs an older version, write the reason above the entry in `Cargo.toml`.
- **Unused crates:** Remove each crate and each feature that the code does not use.

## Sign the app with your own certificate

By default, `script/bundle` creates an ad hoc signature, so macOS cannot recognize two builds as the same app.

A certificate from your own keychain gives your builds the same identity on your own Mac:

1. Open **Keychain Access**, and select **Keychain Access** > **Certificate Assistant** > **Create a Certificate**.
2. Enter a name, such as `Yoake Development`.
3. Select the identity type **Self Signed Root**.
4. Select the certificate type **Code Signing**.
5. Run the script with the name of the certificate:

   ```sh
   CODESIGN_IDENTITY="Yoake Development" script/bundle
   ```

> [!CAUTION]
> Never add a certificate or its private key to the repository.

## Branches

| Branch | Content | Effect of each new commit |
| --- | --- | --- |
| `develop` | The latest state. `develop` is the default branch. | A workflow replaces the prerelease `nightly`. |
| `main` | The released state | A workflow publishes a release with a new tag. |

To submit a change:

1. Create a branch from `develop`.
2. Write the commit messages in the format of [Conventional Commits](https://www.conventionalcommits.org).
3. Open a pull request to `develop`.
4. After the check succeeds, merge the pull request with **Squash and merge** or **Rebase and merge**.

## Publish a release

1. Open a pull request from `develop` to `main`:

   ```sh
   gh pr create --base main --head develop --title "Release" --body ""
   ```

2. After the check succeeds, merge the pull request with **Create a merge commit**.

The release workflow then tests the commit, builds the app, and creates the tag and the release.

- **Format of the tag:** `vYYYY.MM.DD-N`, for example `v2026.12.28-1`
- **Date:** The date in Japan at the start of the workflow
- **Number:** `N` counts the releases of the date and starts at 1.

| Situation | Action |
| --- | --- |
| You want to build the same commit again. | Run `gh workflow run release.yml --ref main`. The release gets the next number. |
| You want to update the cask before the daily update of the [Homebrew tap](https://github.com/seijikohara/homebrew-tap). | Run `gh workflow run update.yml --repo seijikohara/homebrew-tap`. |
| The release workflow fails. | Correct the cause, and run the workflow again. A failed workflow publishes no release. |
| The nightly workflow fails. | Correct the cause, and run the workflow again. The previous nightly build stays available. |

## Protected branches and tags

[Rulesets](https://github.com/seijikohara/yoake/rules) protect the branches and the release tags.
The rules apply to everyone, including administrators.

| Ruleset | Target | Rules |
| --- | --- | --- |
| `develop` | `develop` | No deletion and no force push. A change needs a pull request, a successful check, and a linear history. |
| `main` | `main` | No deletion and no force push. A change needs a pull request, a successful check, and a merge commit. |
| `release tags` | `v*` | Nobody can move or delete a tag. |

The tag `nightly` has no protection, because each nightly build moves the tag.

## Write the documents

The [document standard](https://github.com/seijikohara/homebrew-tap/blob/main/docs/document-standard.md) applies to all apps of the Homebrew tap.
The most important rules:

- **Sentences:** Write one fact in each sentence, in the active voice, with at most 25 words.
- **Nouns:** Repeat the noun instead of a demonstrative such as `this` or `those`.
- **Facts:** State measured values and conditions. Do not state an opinion or a guess.
- **Form:** Prefer a list or a table to a long explanation.
- **README:** Describe what the app does for its user. Technical elements belong in `CONTRIBUTING.md`.
