# Use Yoake

The guide is for people who installed Yoake. For the installation, read the [README](../README.md#install).

- [Open the panel](#open-the-panel)
- [Find out what keeps the Mac awake](#find-out-what-keeps-the-mac-awake)
- [Keep the Mac awake](#keep-the-mac-awake)
- [Add a rule](#add-a-rule)
- [Protect the battery](#protect-the-battery)
- [Read the history](#read-the-history)
- [Change the settings](#change-the-settings)
- [Control Yoake from a script](#control-yoake-from-a-script)
- [Solve a problem](#solve-a-problem)
- [Keyboard shortcuts](#keyboard-shortcuts)

## Open the panel

Yoake has an icon in the menu bar:

| Icon | Meaning |
| --- | --- |
| An empty sun at the horizon | Yoake does not keep the Mac awake. |
| A filled sun at the horizon | Yoake keeps the Mac awake. |
| A warning triangle | [macOS rejects the request](#messages) to stay awake. |

Next to the icon, you see the remaining hours and minutes of a session with a planned end, such as `1:05`.

| Goal | Action |
| --- | --- |
| Open or close the panel | Click the icon. |
| Close the panel | Press <kbd>Esc</kbd>, or click outside the panel. |
| Open the menu | Click the icon with the right button, or hold <kbd>⌃</kbd> and click the icon. |

The menu contains the commands **Start or Stop**, **Settings…**, and **Quit Yoake**.
**Start or Stop** has the same effect as the [shortcut](#general).

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/panel-night-dark.png">
  <img src="images/panel-night-light.png" alt="The panel with a night sky and the title “This Mac can sleep”. The list at the lower end shows two programs: Safari plays a video, and Time Machine makes a backup." width="340">
</picture>

### Read the state

The sky at the top of the panel shows the state:

| Title | Meaning |
| --- | --- |
| **Awake until …** | A session keeps the Mac awake. The line below shows the remaining or the elapsed time, and whether the Mac sleeps after the session. |
| **A rule keeps this Mac awake** | The condition of a rule is true. The line below names the rule. |
| **This Mac can still sleep** | A session or a rule needs the Mac, but macOS rejected the request to stay awake. Click **Try again**. Yoake also repeats the request every minute. |
| **This Mac can sleep** | Yoake does not keep the Mac awake. The line below explains what happens next. |
| **The work is done** | The session ended, and the Mac sleeps in a few seconds. To cancel the sleep, click **Stay awake**. |

If macOS rejects only a change of **Keep the displays on**, the Mac stays awake with the earlier setting.
The line below the title then shows **macOS rejected the change for the displays**, and you can click **Try again**.

While Yoake does not keep the Mac awake, the line below the title shows the first fact that applies:

1. Rules wait, because a setting [protects the battery](#protect-the-battery).
2. Other programs still keep the Mac awake.
3. The Mac sleeps after a time without input. The time comes from the System Settings.

## Find out what keeps the Mac awake

Every program can ask macOS to stay awake. A Mac then does not sleep, also if nobody uses the Mac.

Yoake lists the programs at the lower end of the panel:

- **Title:** The list has the title **Keeping this Mac awake**. While Yoake itself keeps the Mac awake, the title is **Also keeping this Mac awake**.
- **Name:** Each entry has the name of the program. The name can belong to a part of macOS, such as `backupd`.
- **Reason:** Each entry has a reason in plain words. For an unknown request, the reason is the text of the program itself.
- **Displays:** **The displays stay on** means that the program also prevents the displays from turning off.
- **Update:** While the panel is open, Yoake updates the list every 2 seconds.
- **No list:** If no other program keeps the Mac awake, the panel has no list.
- **Normal work of macOS:** Yoake leaves out requests that belong to the normal work of macOS. For example, a Mac stays awake while a display is on.

> [!NOTE]
> Yoake cannot end the request of another program.

The table contains frequent reasons and what you can do:

| Reason | Action |
| --- | --- |
| **A command in a terminal asked for it**, or **A command keeps the Mac awake until … ends** | End the command `caffeinate`, or wait for the other command. |
| **Sound plays or records**, or **Sound plays or records for …** | Stop the sound in the named app. |
| **A video plays**, or **A web page is active** | Pause the video, or close the page. |
| **A meeting or a call is in progress** | Leave the meeting. |
| **A download is in progress** | Wait for the end, or pause the download. |
| **Time Machine makes a backup** | Wait for the end. |
| **macOS downloads or installs an update** | Wait for the end. |
| **Docker runs containers** | Stop the containers. |
| **The program gave no reason** | Quit the program if you do not need the program. |

## Keep the Mac awake

A session keeps the Mac awake until its end. Only one session exists at a time, so another session replaces the first one.

### Select an end

| End | Action |
| --- | --- |
| After some time | Below **Keep awake for**, click **15 min**, **30 min**, **1 hour**, **2 hours**, or **5 hours**. |
| When you stop the session | Below **Keep awake for**, click **No end**. |
| At a time of the day | Next to **Until**, [set the time](#set-a-time), and click **Start**. |
| When a command ends | Below **Until this ends**, click the command. |
| When an app quits | Below **Until this ends**, click **An app quits**, and click the app. |
| When the Mac has little work | Below **Until this ends**, click **This Mac has little work**. |

- **Next day:** A time that has passed today belongs to the next day.
- **Change of the clock:** A session with a length keeps its length if the clock of the Mac changes. A session until a time of the day follows the clock.

### Set a time

The panel and the rules use the same field for a time of the day:

| Goal | Action |
| --- | --- |
| Change the time by 15 minutes | Click **−** or **+**. |
| Change the time by one hour | Hold <kbd>⇧</kbd>, and click **−** or **+**. |
| Enter an exact time | Click the hour or the minute, and type the digits. |

The field accepts only times from 00:00 to 23:59. The [keyboard shortcuts](#keyboard-shortcuts) also change the time.

### Wait for a command

The panel lists the commands that a shell in a terminal runs. The newest command is the first.

1. Start the command in a terminal.
2. Click the command below **Until this ends**.

The session continues until the command ends. The result of the command does not matter, and Yoake checks every 3 seconds whether the command still runs.

Each line shows the command, its folder, and the time since its start.
For a program that another program runs, the line shows a name from the arguments:

| Program | Name | Example |
| --- | --- | --- |
| Java archive | The file name without the version | `java -jar plantuml.jar` appears as **plantuml**. |
| Java class | The last part of the class name | `java com.example.Server` appears as **Server**. |
| Gradle and Maven | The command | The lines show **gradle build** and **mvn install**. |
| Script in an installed package | The command or the package | `node …/node_modules/typescript/lib/tsc.js` appears as **tsc**. |

Yoake shows up to three words of a command, but no options and no text that looks like a password.

A command with `sudo` appears after you enter the password, for example as **sudo make**.
The line has no arguments and no folder, because macOS hides both from your account.

The list does not contain the following programs:

- Programs that run until you quit them, such as editors, pagers, `tmux`, and `top`
- Commands that another account started
- A shell, a script that a shell runs, and `ssh`, if you started the program with `sudo`
- A connection with `ssh`, unless you passed a command to `ssh`

> [!WARNING]
> Yoake cannot recognize a short secret that you pass as a normal argument.
> The panel, the history, and the output of `pmset -g assertions` then show the secret.

### Wait for an app or for little work

The list below **An app quits** has two parts:

- **Apps with an icon in the Dock:** The apps are at the start of the list.
- **Not in the Dock:** The other apps follow, for example an app that is only in the menu bar. The list leaves out the background programs of macOS.

If the app hides its icon later, the session still continues until the app quits.

**This Mac has little work** ends the session after 10 minutes in which every value in the table stays below its limit.
Each value is the average of the last minute, so a short peak can stay below the limit.

| Value | Limit | Reason for the limit |
| --- | --- | --- |
| Busy processor cores, with 8 cores or more | 0.8 cores, as the sum of all cores | A program with one busy thread uses one core. |
| Busy processor cores, with fewer than 8 cores | 10% of the cores, for example 0.6 of 6 cores | A program with one busy thread uses one core. |
| Network traffic | 100 kB/s in the busiest interface | A download with 1 Mbit/s needs 125 kB/s. |
| Disk traffic | 2 MB/s on the busiest disk | A copy to a slow memory stick needs more. |

- **Restart of the 10 minutes:** A higher value or a sleep of the Mac starts the 10 minutes again.
- **Traffic on the same Mac:** Yoake does not count the traffic between programs on the same Mac.
- **Graphics processor:** Yoake does not measure the graphics processor.

### Change or stop the session

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/panel-morning-dark.png">
  <img src="images/panel-morning-light.png" alt="The panel with a risen sun, the title “Awake until 00:48”, and the text “16 min left”. Below the text are the buttons “Stop” and “Add 30 min”." width="340">
</picture>

| Goal | Action |
| --- | --- |
| End the session immediately | Click **Stop**. |
| Add time to a session with a planned end | Click **Add 30 min**. |
| Prevent the displays from turning off | Turn on **Keep the displays on**. |
| Let the Mac sleep after the session | Turn on **Sleep when the session ends**. |

- **Effect of the two switches:** The switches change the current session and all later sessions that you start in the panel or with the shortcut.
- **Effect of Stop on rules:** **Stop** also stops each active rule. A stopped rule starts again when its condition becomes true the next time.
- **Immediate start of a stopped rule:** In the settings, turn the rule off and on.
- **End of Yoake:** A session also ends when you quit Yoake.

### Continue the last session

A session can end with Yoake: you quit the app, you restart the Mac, or the app crashes.
The session does not continue automatically.

1. Open Yoake, and click its icon in the menu bar.
2. Click the line below **Continue the last session**.

The session keeps its original end and both switches. The panel shows the line only if one condition is true:

- The time at which the session ends is in the future.
- The command or the app that the session waits for still runs.

> [!NOTE]
> A session without an end or until the Mac has little work cannot continue.
> The line disappears when you start another session or quit Yoake again.

If macOS sets the clock back after the end of Yoake, the end of a session with a length moves too. The session therefore does not become longer.

### Let the Mac sleep after the work

With **Sleep when the session ends**, a message appears at the end: **The work is done. This Mac sleeps in 15 s**.

| Goal | Action |
| --- | --- |
| Cancel the sleep | Click **Stay awake** in the message or in the panel. |
| Close only the message | Click the text of the message. The Mac still sleeps. |

> [!WARNING]
> The Mac then sleeps although a rule or another program needs the Mac.
> Turn the switch off if other work must continue after the session.

The Mac does not sleep immediately in the following cases:

- **Stop:** You click **Stop**.
- **Battery:** The protection of the battery ends the session.
- **End during a sleep:** The planned end passed, or the command ended, while the Mac slept, for example with a closed lid. The session ends when the Mac wakes. If the end is then more than 60 seconds ago, the Mac stays awake.
- **Closed lid during the 15 seconds:** Yoake cancels its own sleep when you open the Mac later.

Another message does not replace the announcement of the sleep:

- **Wait:** The other message waits until you click **Stay awake** or close the announcement.
- **Several messages:** If several messages wait, only the last one appears.

## Add a rule

A rule keeps the Mac awake while its condition is true, without a click.

1. Click **Rules** in the panel. The settings open.
2. Click **Add rule**.
3. Select a condition, and enter its details.
4. To prevent the displays from turning off, turn on **Keep the displays on**.
5. Click **Save rule**. The rule works immediately.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/settings-rules-dark.png">
  <img src="images/settings-rules-light.png" alt="The page Rules with three rules. Each line has a switch, the condition, a pencil, and a trash can." width="560">
</picture>

### Select a condition

| Condition | Details | The Mac stays awake |
| --- | --- | --- |
| **An app runs** | Select a running app. If the app is not in the list, open the app. | While the app runs, also in the background |
| **A command runs** | Enter the [name of the program](#enter-the-name-of-a-command), such as `ffmpeg`. | While a program with the name runs with your account, also outside a terminal |
| **Days and times** | Select the days, and [set the time](#set-a-time) of the start and of the end. | On the selected days between both times |
| **External display** | None | While at least one external display is connected |
| **Power adapter** | None | While the Mac uses a power adapter |
| **Busy processors** | Select 10%, 25%, 50%, or 75%. | While the load of all processors has at least the selected value. The rule ends after the load was lower for 60 seconds. |

Two periods of **Days and times** are longer than one day of the calendar:

- **End before the start:** The period ends on the next day.
- **Equal times:** The period has 24 hours.

Some rules react with a delay:

| Condition | Delay |
| --- | --- |
| **An app runs** | None if macOS reports the start and the end of the app. Otherwise, the delay is up to one minute. |
| **A command runs** | Up to 10 seconds. A rule can miss a shorter command. |
| **Busy processors** | Up to 10 seconds at the start. The end has a delay of 60 to 70 seconds, so a short pause of the work does not end the rule. |
| **Days and times** | Up to one minute |

### Enter the name of a command

Enter the exact name with the same capital letters, without a path and without arguments.

| Program | Name | Name for all programs of the same type |
| --- | --- | --- |
| Tool that runs in Java | The name that the panel shows, such as `gradle` | `java` matches every Java program. |
| Script | The name of the script that the panel shows | The name of the interpreter. For example, `python3` matches every script that `python3` runs. |

### Read the state of a rule

| Text below the rule | Meaning |
| --- | --- |
| **Active now** | The rule keeps the Mac awake. |
| **The condition is true, but the rule has no effect now** | A [limit of the battery](#protect-the-battery) applies, or macOS rejected the request to stay awake. |

Several rules can be active at the same time. The Mac stays awake until the last one ends.

### Change or remove a rule

| Goal | Action |
| --- | --- |
| Turn a rule off or on | Click its switch. |
| Change a rule | Click the pencil, change the details, and click **Save**. |
| Discard the changes | Click **Cancel**, or press <kbd>Esc</kbd>. |
| Remove a rule | Click the trash can. |

> [!CAUTION]
> Yoake removes a rule without a question. You cannot restore the rule.

## Protect the battery

Click **Settings** in the panel, and select **Battery**.
The page shows the charge of the battery, and the mark on the scale is the lowest charge.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/settings-battery-dark.png">
  <img src="images/settings-battery-light.png" alt="The page Battery with a charge of 86%, a mark at 20%, and three settings" width="560">
</picture>

Bold values are the defaults:

| Setting | Values | Effect |
| --- | --- | --- |
| **Lowest charge** | Off, 10%, **20%**, 30%, 50% | Without a power adapter, the Mac can sleep below the selected charge. |
| **Allow sleep in the low power mode** | On, **Off** | The Mac can sleep while the low power mode is on, also with a power adapter. |
| **Stay awake only with a power adapter** | On, **Off** | The Mac can sleep while the Mac uses the battery. |

When a limit applies, a message explains the reason:

- **Session:** The current session ends and does not start again.
- **Rules:** The rules wait until no limit applies. The rules then work again.

You can still start a session while a limit applies:

- **Same limit:** Yoake does not end the session because of a limit that applied at the start. The page **Battery** shows that your session keeps the Mac awake.
- **Other limit:** Another limit still ends the session. For example, a session that you start without a power adapter ends below the lowest charge.
- **Repeated limit:** If a limit ends during the session and then applies again, the limit ends the session.

## Read the history

Click **Settings** in the panel, and select **History**.
The page lists the last 250 sessions and the last 250 times in which a rule kept the Mac awake.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/settings-history-dark.png">
  <img src="images/settings-history-light.png" alt="The page History with a total of 8 hours and 1 minute, four sessions, and one rule" width="560">
</picture>

Each line shows the end of the session or the condition of the rule, the kind, the result, the length, and the start.

| Result | Meaning |
| --- | --- |
| **Session: completed** | The session reached its end. |
| **Session: completed, then sleep** | The session reached its end, and Yoake announced the sleep of the Mac. |
| **Session: stopped** | You stopped the session. |
| **Session: replaced by another session** | You started another session. |
| **Session: ended with Yoake** | You quit Yoake, the Mac restarted, or Yoake crashed. |
| **Session: ended to protect the battery** | A [limit of the battery](#protect-the-battery) ended the session. |
| **Rule: completed** | The condition of the rule became false. |
| **Rule: stopped** | You clicked **Stop**, or you changed, turned off, or removed the rule. |
| **Rule: interrupted by sleep** | The Mac slept while the rule was active. If the condition is still true after the sleep, the next entry starts. |
| **Rule: ended with Yoake** | You quit Yoake, the Mac restarted, or Yoake crashed while the rule was active. |
| **Rule: ended to protect the battery** | A [limit of the battery](#protect-the-battery) ended the effect of the rule. |

After a crash, the end of an entry can be up to 5 minutes too early, because Yoake saves the time every 5 minutes.

The total above the list is the time in which a listed session or a listed rule applied:

- **Period:** The total covers the last 7 days.
- **Several entries at once:** The time counts only once.
- **Active session and active rules:** The total does not contain the current session or an active rule.
- **Sleep during a session:** The session stays one entry, and its length contains the sleep. Only the total excludes the sleep.
- **Sleep during a rule:** The entry ends at the start of the sleep. The list omits an entry of less than one minute before a sleep, because a closed Mac can work for short times.
- **Many sleeps:** For a session with more than 20 sleeps, the total also excludes the shortest times between the sleeps.

To delete all entries:

1. Click **Clear history**. The window asks **Clear the history?**
2. Click **Clear history** in the question. To keep the entries, click **Cancel**, or press <kbd>Esc</kbd> or <kbd>Return</kbd>.

The history exists only on your Mac.

> [!CAUTION]
> You cannot restore a deleted history.

## Change the settings

To open the settings, click **Settings** in the panel, or press <kbd>⌘,</kbd> while the panel is open.

- **Pages:** The window has the pages **General**, **Rules**, **Battery**, and **History**.
- **Saving:** Yoake saves each change immediately.
- **Appearance:** Yoake follows the light or dark appearance of macOS.
- **Older version:** After a change to an older version, Yoake uses the default for each unknown setting and leaves out unknown rules. All other settings stay the same.

### General

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/settings-general-dark.png">
  <img src="images/settings-general-light.png" alt="The page General with the start at login, the remaining time in the menu bar, the shortcut, and the length of the session" width="560">
</picture>

Bold values are the defaults:

| Setting | Values | Effect |
| --- | --- | --- |
| **Start at login** | On, **Off** | macOS starts Yoake when you log in. |
| **Show the remaining time in the menu bar** | **On**, Off | The time of a session with a planned end appears next to the icon. |
| **Shortcut to start or stop** | **None**, or your keys | The shortcut works in every app. The shortcut stops the session and the active rules. If Yoake does not keep the Mac awake, the shortcut starts a session. |
| **Length of the session** | 15 min, 30 min, **1 hour**, 2 hours, 5 hours, No end | The value applies to the session that the shortcut and the command **Start or Stop** start. |

The page also shows the version of Yoake. **Yoake on GitHub** opens the website of the project.

### Set the shortcut

1. Click the field next to **Shortcut to start or stop**. The field shows **Press the keys**.
2. Press the keys of the shortcut. A shortcut needs <kbd>⌘</kbd>, <kbd>⌃</kbd>, or <kbd>⌥</kbd>. A function key works alone.

<kbd>⌫</kbd> removes the shortcut, and <kbd>Esc</kbd> cancels the change.

### Start Yoake at login

While **Start at login** is on, the System Settings list Yoake in the login items.
If you remove Yoake from the login items, the setting changes to **Off**.

> [!IMPORTANT]
> macOS asks for another [approval](../README.md#approve-the-app) after each update.
> Start the app once after an update and approve the app, so that Yoake can start at the next login.

## Control Yoake from a script

Scripts and other apps control Yoake with addresses. macOS starts Yoake if the app does not run.

The option `-g` of `open` keeps the current app in front:

```sh
open -g "yoake://start?for=90m"
```

| Address | Effect |
| --- | --- |
| `yoake://start` | Starts a session without an end. |
| `yoake://start?for=1h30m` | Starts a session with a length. The units are `h`, `m`, and `s`, from the largest to the smallest. The longest time is 365 days. |
| `yoake://start?until=23:30` | Starts a session until a clock shows the time. The clock has 24 hours. |
| `yoake://start?pid=4242` | Starts a session until the process with the number ends. |
| `yoake://start?app=com.apple.dt.Xcode` | Starts a session until the app with the bundle identifier quits. |
| `yoake://start?quiet=10m` | Starts a session until the Mac had [little work](#wait-for-an-app-or-for-little-work) for the time, in whole minutes. |
| `yoake://stop` | Stops the session and the active rules. |

An address has at most one end. You can add two options to a start:

| Option | Effect | Without the option |
| --- | --- | --- |
| `screen=on` | The displays stay on. | The switch **Keep the displays on** decides. |
| `then=sleep` | The Mac sleeps after the session. | The Mac does not sleep immediately. The switch **Sleep when the session ends** has no effect. |

Separate the options with `&`, and put the address in quotation marks.

For example, the following line at the start of a script keeps the Mac awake until the script ends. The Mac then sleeps.

```sh
open -g "yoake://start?pid=$$&then=sleep"
```

## Solve a problem

| Problem | Cause and solution |
| --- | --- |
| The Mac sleeps during a session. | You closed the lid, you selected **Sleep** in the Apple menu, or the battery is empty. Yoake prevents only the sleep after a time without input. |
| The displays turn off during a session. | Turn on **Keep the displays on** in the panel. A rule has its own switch. |
| The Mac does not sleep after a session. | Another program keeps the Mac awake. [Read the list](#find-out-what-keeps-the-mac-awake) in the panel. |
| A command is not in the panel. | The command runs outside a terminal, or the command is one of the [programs without a line](#wait-for-a-command). Select **This Mac has little work** instead. |
| **This Mac has little work** ends the session too early. | The work stays below all [limits](#wait-for-an-app-or-for-little-work). Select the command, the app, or a time instead. |
| A rule does not work. | [Find the cause](#find-out-why-a-rule-does-not-work) in the panel. |
| The icon is not in the menu bar. | The menu bar has too little space. Close another app, or open Yoake again to see the panel or the settings. |

If the solution does not help, [open an issue](https://github.com/seijikohara/yoake/issues).

### Find out why a rule does not work

Open the panel, and read the title and the line below the title:

| Text in the panel | Solution |
| --- | --- |
| **Rules wait** | A [limit of the battery](#protect-the-battery) applies. Remove the cause, or change the setting on the page **Battery**. |
| **This Mac can still sleep** | Click **Try again**. |
| Another text | Compare the [name of the command](#enter-the-name-of-a-command), and make sure that you did not stop the rule. |

### Messages

A message appears at the lower edge of the display. To close the message, click the message.

| Message | Cause and solution |
| --- | --- |
| **Yoake is ready. Click the sun in the menu bar** | The message appears only after the first start. |
| The reason for the end, such as **cargo build ended** or **Your session ended at 23:30**, and **This Mac can sleep again** | The session reached its end. No action is necessary. |
| The reason for the end, and **A rule still keeps this Mac awake: …** | The session reached its end, but the named rule is active. To let the Mac sleep, click **Stop** in the panel. |
| **macOS rejected the request to stay awake (error …). Click the icon of Yoake in the menu bar, and click Try again** | The Mac can sleep although a session or a rule needs the Mac, or the displays do not follow a change. The panel shows which case applies. If **Try again** does not help, restart the Mac. |
| **This Mac does not sleep, because macOS rejected the request (error …). Select Sleep in the Apple menu** | The session ended, but Yoake could not let the Mac sleep. Select **Sleep** in the Apple menu. |
| **This Mac can sleep again, because the charge is below 20%** | A limit of the battery applies. Connect the power adapter, or change **Lowest charge**. |
| **This Mac can sleep again, because the low power mode is on** | Turn off the low power mode, or turn off **Allow sleep in the low power mode**. |
| **This Mac can sleep again, because the power adapter is not connected** | Connect the power adapter, or turn off **Stay awake only with a power adapter**. |
| **Another app uses the shortcut …. Set another one in the settings** | Yoake cannot use the shortcut. [Set another one](#set-the-shortcut), or remove the shortcut in the other app and start Yoake again. |

### Messages about the start at login

The page **General** shows the following texts below **Start at login**:

| Text | Cause and solution |
| --- | --- |
| **macOS blocks the start. Turn this on, and allow Yoake in the System Settings.** | You turned off the login item in the System Settings. Turn on the switch. The System Settings open, and you can allow Yoake. |
| **The login item did not change. Try again, or add Yoake to the login items in the System Settings. macOS reports: …** | macOS rejected the change. The end of the text contains the reason of macOS. The login items are in **System Settings** > **General** > **Login Items & Extensions**. |

### Messages about an address

A wrong [address](#control-yoake-from-a-script) shows a message, and Yoake changes nothing.
The table contains the first sentence of each message:

| Message | Solution |
| --- | --- |
| **Yoake does not know the command …** | Use `yoake://start` or `yoake://stop`. |
| **The option … is not possible here** | Use only the options in the tables. `yoake://stop` has no options. |
| **The value … of the option … is not valid** | Correct the format of the value. The message contains an example. |
| **The option … appears more than once** | Remove the repeated option. |
| **A session has only one end** | Use only one of `for`, `until`, `pid`, `app`, and `quiet`. |
| **You have no process with the number …** | The process has ended, or the process belongs to another account. Use the number of a running process of your account. |
| **The app … does not run** | Open the app first. |
| **The time … does not exist** | Use another time. |

## Keyboard shortcuts

The shortcut to start or stop a session works in every app. You [set the shortcut](#set-the-shortcut) in the settings.

The following shortcuts work in the panel and in the settings:

| Keys | Action |
| --- | --- |
| <kbd>Tab</kbd> <kbd>⇧Tab</kbd> | Select the next or the previous control. |
| <kbd>Return</kbd> <kbd>Space</kbd> | Click the selected control. |
| <kbd>↑</kbd> <kbd>↓</kbd> | Change the selected hour or the selected minute by one. |
| <kbd>←</kbd> <kbd>→</kbd> | Select the hour or the minute of a time. |
| <kbd>0</kbd> to <kbd>9</kbd> | Enter the selected hour or the selected minute. |
| <kbd>⌫</kbd> | Set the selected hour or the selected minute to 00. |
| <kbd>⌘,</kbd> | Show the settings. |
| <kbd>⌘W</kbd> <kbd>Esc</kbd> | Close the panel or the window. While you edit a rule, <kbd>Esc</kbd> discards the changes. |
| <kbd>⌘Q</kbd> | Quit Yoake. The current session ends, and you can [continue the session](#continue-the-last-session) after the next start. |

The following shortcuts work only in the settings:

| Keys | Action |
| --- | --- |
| <kbd>←</kbd> <kbd>→</kbd> | Go to another page, or to another day of a rule. <kbd>Space</kbd> selects the page or the day. |
| <kbd>←</kbd> <kbd>→</kbd> <kbd>↑</kbd> <kbd>↓</kbd> | Select another option, such as another condition of a rule. |
| <kbd>Return</kbd> | Save the rule while the cursor is in the name of the command. |
| <kbd>⌘Z</kbd> <kbd>⇧⌘Z</kbd> | Undo or repeat a change of the name of the command. |
| <kbd>⌘M</kbd> | Move the window to the Dock. |
| <kbd>⌘H</kbd> <kbd>⌥⌘H</kbd> | Hide Yoake, or hide all other apps. |
