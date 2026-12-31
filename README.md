<div align="center">

<img src="docs/images/icon.png" alt="" width="112">

# Yoake

**Keep your Mac awake until the work is done**

[![CI](https://github.com/seijikohara/yoake/actions/workflows/ci.yml/badge.svg?branch=develop)](https://github.com/seijikohara/yoake/actions/workflows/ci.yml)
[![Latest release](https://img.shields.io/github/v/release/seijikohara/yoake?label=release)](https://github.com/seijikohara/yoake/releases/latest)
[![License](https://img.shields.io/github/license/seijikohara/yoake)](LICENSE)

[Install](#install) | [User guide](docs/guide.md) | [Contribute](CONTRIBUTING.md)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/panel-dawn-dark.png">
  <img src="docs/images/panel-dawn-light.png" alt="The panel with a sunrise and the title “Awake until cargo build ends”. Below it are the lengths of a session, the running commands, two switches, and two programs that also keep the Mac awake: Safari with a video and a backup of Time Machine." width="340">
</picture>

</div>

Yoake is a menu bar app that controls the sleep of Macs with Apple silicon.
It is a native app, written in Rust. [GPUI](https://gpui.rs) draws the windows on the GPU.

- **An explanation for a Mac that stays awake:** Yoake lists the other programs that keep your Mac awake now. It gives the reason in plain words, such as "Time Machine makes a backup".
- **Sessions that end with the work:** The Mac stays awake until a command in a terminal ends, an app quits, or the Mac has little work.
- **Sessions that end at a time:** Select a length from 15 minutes to 5 hours, a time of the day, or no end.
- **Sleep after the work:** Yoake can let the Mac sleep when the session ends. A message gives you 15 seconds to cancel the sleep.
- **Rules:** The Mac stays awake automatically while a condition is true. A condition can be an app, a command, a schedule, an external display, a power adapter, or busy processors.
- **Protection of the battery:** The Mac can sleep below a charge that you select, in the low power mode, or without a power adapter.
- **Commands for scripts:** A script starts and stops a session with an address such as `yoake://start?for=90m`.
- **No network access:** Yoake contains no cloud service, no account, and no telemetry.

The name means "dawn" in Japanese. The sun in the panel rises during a session with a planned end.

## Install

| Requirement | Value |
| --- | --- |
| Mac | Apple silicon. Yoake does not support an Intel processor. |
| macOS | 14 or later. Development and tests use macOS 26, and earlier versions are untested. |
| Permissions | None. Yoake also needs no administrator rights. |

### Install with Homebrew

1. Run the command:

   ```sh
   brew install --cask seijikohara/tap/yoake
   ```

2. [Approve the app](#approve-the-app).

| Task | Command |
| --- | --- |
| Update the app | `brew upgrade --cask yoake` |
| Remove the app | `brew uninstall --cask yoake` |
| Remove the app and your settings | `brew uninstall --zap --cask yoake` |
| Install the nightly build | `brew install --cask seijikohara/tap/yoake@nightly` |
| Update the nightly build | `brew upgrade --cask yoake@nightly` |

- **Release:** The cask contains a new release within one day.
- **Nightly build:** The build contains the latest commit of the `develop` branch. `brew upgrade` skips the build unless you name the cask, because the build has no version.
- **One cask:** You can install only one of the two casks at the same time.

### Install without Homebrew

1. Download a build:

   | Build | Content | Download |
   | --- | --- | --- |
   | Release | The latest release, from the `main` branch | [`Yoake-arm64.zip`](https://github.com/seijikohara/yoake/releases/latest/download/Yoake-arm64.zip) |
   | Nightly | The latest commit of the `develop` branch | [`Yoake-nightly-arm64.zip`](https://github.com/seijikohara/yoake/releases/download/nightly/Yoake-nightly-arm64.zip) |

2. Open the archive.
3. Move **Yoake** to the **Applications** folder.
4. [Approve the app](#approve-the-app).

> [!NOTE]
> Yoake does not update itself. To update the app, repeat the steps.

### Approve the app

macOS blocks the first start of Yoake, because Apple has not notarized the app.

- **Reason:** The notarization needs a paid Apple Developer account, which the project does not have.
- **Repetition:** macOS asks again after each update, because macOS cannot recognize two builds as the same app.

> [!IMPORTANT]
> Approve the app only if you trust the repository.

1. Open **Yoake**. macOS shows a warning.
2. In the warning, select **Done**, not **Move to Trash**.
3. Open **System Settings** > **Privacy & Security**.
4. Under **Security**, select **Open Anyway** next to the message about Yoake. The button disappears about one hour after step 1.
5. Enter your login password.

Apple describes the steps in [Safely open apps on your Mac](https://support.apple.com/en-us/102445).

### Verify the download

GitHub signs a record of the origin of each build.
Before you open the archive, run the command to make sure that the repository produced your download:

```sh
gh attestation verify Yoake-arm64.zip --repo seijikohara/yoake
```

- **Nightly build:** Use the name of the nightly archive, `Yoake-nightly-arm64.zip`.
- **Error:** If the command reports an error, delete the archive, and download the archive again.

## First steps

Yoake runs in the menu bar. Click the sun in the menu bar to open the panel:

| Goal | Action |
| --- | --- |
| See what keeps the Mac awake | Read the list at the lower end of the panel |
| Stay awake for one hour | Click **1 hour** |
| Stay awake until a command ends | Start the command in a terminal, and click it below **Until this ends** |
| Stay awake until an app quits | Click **An app quits**, and click the app |
| Let the Mac sleep after the work | Turn on **Sleep when the session ends** |
| End the session | Click **Stop** |
| Start a session without a click | Click **Rules**, and add a rule |

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/settings-rules-dark.png">
  <img src="docs/images/settings-rules-light.png" alt="The settings with three rules: while Final Cut Pro runs, Monday to Friday from 09:00 to 18:00, and while ffmpeg runs. The last rule is off." width="560">
</picture>

The [user guide](docs/guide.md) explains the panel, the rules, the settings, and the commands for scripts.

## Performance

| State | Measurement | Value |
| --- | --- | --- |
| In the menu bar | Memory | 23 MB |
| In the menu bar | CPU time in 10 min | 0.02 s |
| On the disk | Size of the app | 14 MB |

The values come from a release build on December 31, 2026. These conditions apply:

- **Mac:** Apple M2 Pro with 32 GB of memory and macOS 26.7.5.
- **Memory:** The physical footprint that the command `footprint` reports.
- **In the menu bar:** No session is active, and the settings contain no rules.

Without a session and without rules, a closed panel needs no timer. Yoake then waits until macOS reports a change.

## Limits

- **Closed lid:** A notebook sleeps when you close its lid, also during a session. To change this behavior, an app needs administrator rights, which Yoake does not request.
- **Other reasons for sleep:** Yoake prevents only the sleep after a time without input. The Mac still sleeps if you select **Sleep** in the Apple menu or if the battery is empty.
- **Commands in the list:** The panel lists only the commands that you started in a terminal with your own account.
- **Commands with `sudo`:** The panel shows only the name of the program, because macOS hides the arguments. A shell, `ssh`, or a script that a shell runs is not in the list with `sudo`, because Yoake cannot recognize its end.
- **Names of commands:** A Java program appears as `java` if its name has more than 24 characters, looks like a password, or comes from an argument file.
- **Secrets in commands:** Yoake shows the first words of a command and leaves out options and probable passwords. It cannot recognize a short secret that you pass as a normal argument. The history and the command `pmset -g assertions` then also show the secret.
- **Little work:** Yoake measures the processors, the network, and the disks, but not the graphics processor. A download below 100 kB/s or a copy below 2 MB/s counts as little work.
- **Delay of a rule:** Yoake looks for commands every 10 seconds, so a rule can miss a short command. A rule for busy processors ends 60 to 70 seconds after the work.
- **Apps without an icon in the Dock:** The lists also contain background programs of other developers, because macOS does not tell which apps have an icon in the menu bar.
- **Other programs:** Yoake derives the reasons from the names of the programs and their requests. It cannot end these requests.
- **History:** The history contains the last 250 sessions and the last 250 active times of rules. The limit keeps the file below 400 kB, also if the Mac slept many times in each session.
- **End of the app:** A session ends when Yoake quits. After the next start, one click in the panel continues it. A session without an end, or with an end after little work, cannot continue.
- **Unexpected end of the app:** Yoake saves the time every 5 minutes. After a crash, the end in the history can be up to 5 minutes too early.
- **Not included:** Yoake does not move the pointer to simulate input.

## Prior art

| Project | Idea |
| --- | --- |
| [Amphetamine](https://apps.apple.com/us/app/amphetamine/id937984704) | Sessions that end with an app, and conditions that start a session |
| [Caffeine](https://www.caffeine-app.net) | An icon in the menu bar that keeps the Mac awake |
| [KeepingYouAwake](https://keepingyouawake.app) | Fixed lengths of a session, and an end at a low charge of the battery |
| `caffeinate` in macOS | A request to stay awake that ends with a process |

Yoake is an independent project. It contains no code from these products.

## License

- **Yoake:** [MIT license](LICENSE)
- **Dependencies:** The app contains the licenses in `Contents/Resources/ThirdPartyLicenses.txt`.
