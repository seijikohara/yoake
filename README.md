<div align="center">

<img src="docs/images/icon.png" alt="Icon of Yoake" width="112">

# Yoake

**Yoake keeps your Mac awake until the work is done**

[![CI](https://github.com/seijikohara/yoake/actions/workflows/ci.yml/badge.svg?branch=develop)](https://github.com/seijikohara/yoake/actions/workflows/ci.yml)
[![Latest release](https://img.shields.io/github/v/release/seijikohara/yoake?label=release)](https://github.com/seijikohara/yoake/releases/latest)
[![License](https://img.shields.io/github/license/seijikohara/yoake)](LICENSE)

[Install](#install) | [First steps](#first-steps) | [Performance](#performance) | [Limits](#limits) | [User guide](docs/guide.md) | [Contribute](CONTRIBUTING.md)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/panel-dawn-dark.png">
  <img src="docs/images/panel-dawn-light.png" alt="The panel with a sunrise and the title “Awake until cargo build ends”. The panel lists the lengths of a session, three running commands, and two switches. Two other programs keep the Mac awake: Safari plays a video, and Time Machine makes a backup." width="340">
</picture>

</div>

Yoake is a menu bar app that controls the sleep of Macs with Apple silicon.

- **Reasons for a Mac that stays awake:** Yoake lists the other programs that keep your Mac awake. Each program has a reason in plain words, such as "Time Machine makes a backup".
- **Sessions that end with the work:** The Mac stays awake until a command in a terminal ends, an app quits, or the Mac has little work. A command with `sudo` is also possible.
- **Sessions that end at a time:** Select a length from 15 minutes to 5 hours, a time of the day, or no end.
- **Sessions after a restart:** If Yoake quits during a session, one click continues the session after the next start. The session needs an end time, a command, or an app as its end.
- **Sleep after the work:** Yoake can let the Mac sleep when the session ends. A message gives you 15 seconds to cancel the sleep.
- **Rules:** The Mac stays awake automatically while a condition is true. A condition can be an app, a command, a schedule, an external display, a power adapter, or busy processors.
- **Protection of the battery:** The Mac can sleep below a charge that you select, in the low power mode, or without a power adapter.
- **Start at login:** macOS can start Yoake when you log in. The setting is off after the installation.
- **History:** Yoake lists the last sessions and the times in which a rule kept the Mac awake. The history stays on your Mac.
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
| Remove the app, your settings, and your history | `brew uninstall --zap --cask yoake` |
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

Yoake runs in the menu bar. To open the panel, click the sun in the menu bar.

| Goal | Action |
| --- | --- |
| See what keeps the Mac awake | Read the list at the lower end of the panel. |
| Stay awake for one hour | Click **1 hour**. |
| Stay awake until a command ends | Start the command in a terminal, and click the command below **Until this ends**. |
| Stay awake until an app quits | Click **An app quits**, and click the app. |
| Let the Mac sleep after the work | Turn on **Sleep when the session ends**. |
| End the session | Click **Stop**. |
| Continue a session after a restart | Click the line below **Continue the last session**. |
| Start a session without a click | Click **Rules**, and add a rule. |
| Start Yoake when you log in | Click **Settings**, and turn on [**Start at login**](docs/guide.md#general). |

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/settings-rules-dark.png">
  <img src="docs/images/settings-rules-light.png" alt="The settings with three rules: while Final Cut Pro runs, Monday to Friday from 09:00 to 18:00, and while ffmpeg runs. The last rule is off." width="560">
</picture>

The [user guide](docs/guide.md) explains the panel, the rules, the settings, and the commands for scripts.

## Performance

| State | Measurement | Value |
| --- | --- | --- |
| In the menu bar | Memory | 18 MB |
| In the menu bar | CPU time in 10 min | 0.02 s |
| On the disk | Size of the app | 22 MB |

Without a session and without rules, a closed panel needs no timer. Yoake then waits until macOS reports a change.

<details>
<summary>Conditions of the measurement</summary>

- **Build:** A release build on December 31, 2026
- **Mac:** Apple M2 Pro with 32 GB of memory and macOS 26.7.5
- **Memory:** The physical footprint that the command `footprint` reports
- **In the menu bar:** No session is active, the settings contain no rules, and the display sleeps.

</details>

## Limits

### Sleep

- **Closed lid:** A notebook sleeps when you close its lid, also during a session. Only an app with administrator rights can change the behavior, and Yoake does not request administrator rights.
- **Other reasons for sleep:** Yoake prevents only the sleep after a time without input. The Mac still sleeps if you select **Sleep** in the Apple menu or if the battery is empty.
- **Input:** Yoake does not move the pointer to simulate input.
- **Other programs:** Yoake derives each reason from the name of the program and the name of its request. Yoake cannot end the request of another program.

### Commands and apps

- **Commands in the list:** The panel lists only the commands that you started in a terminal with your own account. The reason is that the list shows the work that you wait for.
- **Commands with `sudo`:** The panel shows only the name of the program, because macOS hides the arguments.
- **Shells with `sudo`:** The panel leaves out a shell, a script that a shell runs, and `ssh`. Each of them can also wait for your input, so Yoake cannot recognize whether the command ends.
- **Names of Java programs:** Yoake shows `java` for a name that is uncertain or that can be a secret. Examples are a name with more than 24 characters, a name that looks like a password, and a name in an argument file.
- **Secrets in commands:** Yoake shows the first words of a command, but no options and no text that looks like a password. Yoake cannot recognize a short secret that you pass as a normal argument. The panel, the history, and the output of `pmset -g assertions` then show the secret.
- **Apps without an icon in the Dock:** The lists also contain background programs of other developers, because macOS does not tell which apps have an icon in the menu bar.

### Little work and rules

- **Little work:** Yoake measures the processors, the network, and the disks, but not the graphics processor. Work that uses only the graphics processor therefore counts as little work.
- **Small transfers:** A download below 100 kB/s or a copy below 2 MB/s counts as little work, because messages, logs, and caches also cause traffic.
- **Short commands:** A rule can miss a command that runs for less than 10 seconds. Yoake looks for commands only every 10 seconds, because each check needs energy.
- **End of a rule for busy processors:** The rule ends 60 to 70 seconds after the work, because most work has short pauses.

### End of Yoake and history

- **End of the app:** A session ends when Yoake quits, because macOS then ends the request to stay awake. A session continues only after your click.
- **Sessions that cannot continue:** Yoake can continue only a session with a known end time, a running command, or a running app. A session without an end or until the Mac has little work cannot continue.
- **Crash:** Yoake saves the time every 5 minutes. After a crash, the end of an entry in the history can therefore be up to 5 minutes too early.
- **History:** The history contains the last 250 sessions and the last 250 active times of rules. The limit keeps the file below 400 kB, also if the Mac slept many times in each session.

## Prior art

| Project | Idea |
| --- | --- |
| [Amphetamine](https://apps.apple.com/us/app/amphetamine/id937984704) | Sessions that end with an app, and conditions that start a session |
| [Caffeine](https://www.caffeine-app.net) | An icon in the menu bar that keeps the Mac awake |
| [KeepingYouAwake](https://keepingyouawake.app) | Fixed lengths of a session, and an end at a low charge of the battery |
| `caffeinate` in macOS | A request to stay awake that ends with a process |

Yoake is an independent project and contains no code from the listed products.

## License

- **Yoake:** [MIT license](LICENSE)
- **Dependencies:** The app contains the licenses in `Contents/Resources/ThirdPartyLicenses.txt`.
