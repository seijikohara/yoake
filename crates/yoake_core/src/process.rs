//! The programs on the Mac.

use std::{
    cmp::Reverse,
    collections::HashSet,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

/// Identifies a process. macOS uses a number again after the process ends, so
/// the start time is also necessary.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ProcessId {
    /// The number that macOS assigned.
    pub number: i32,
    /// The start time in microseconds since 1970.
    pub started_at: i64,
}

/// A running process.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Process {
    /// The identifier.
    pub id: ProcessId,
    /// The number of the process that started this one.
    pub parent: i32,
    /// The file name of the executable.
    pub name: String,
    /// The arguments, starting with the name of the program as the user entered
    /// it. The list is empty if macOS does not allow to read it. For [`SUDO`], the
    /// second argument is only the name of the command.
    pub arguments: Vec<String>,
    /// The current folder.
    pub folder: Option<PathBuf>,
    /// Whether the process belongs to a terminal.
    pub is_in_terminal: bool,
}

/// An app with a user interface.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct App {
    /// The bundle identifier, such as `com.apple.dt.Xcode`.
    pub identifier: String,
    /// The name for the user.
    pub name: String,
}

/// An app that runs now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunningApp {
    /// The app.
    pub app: App,
    /// Where the user finds the app. An app can hide its icon in the Dock while it
    /// runs, for example after the user closed its last window.
    pub place: Place,
}

/// The place where the user finds a running app.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Place {
    /// The app has an icon in the Dock.
    Dock,
    /// The app has no icon in the Dock, but it can show an icon in the menu bar.
    MenuBar,
    /// The user does not see the app, for example a part of macOS or a helper of
    /// another app.
    Background,
}

/// The largest number of words in a title. Three words are necessary for
/// commands such as `npm run build`.
const TITLE_WORDS: usize = 3;
/// The largest number of characters of an argument in a title. A longer argument
/// is probably a text or a key.
const LONGEST_WORD: usize = 24;
/// The smallest number of characters of an argument that can be a key. A key is a
/// mix of letters and digits without separators.
const SHORTEST_KEY: usize = 16;
/// Words that a password or a token can follow.
const WORDS_BEFORE_SECRETS: [&str; 5] = ["auth", "login", "password", "secret", "token"];

/// A program that runs code from a file, an argument, or a terminal.
struct Interpreter {
    /// The names without the version.
    names: &'static [&'static str],
    is_shell: bool,
    /// The options before code in an argument.
    code_options: &'static [&'static str],
    /// The options before a value that is not the script.
    value_options: &'static [&'static str],
}

const INTERPRETERS: [Interpreter; 5] = [
    Interpreter {
        names: &["bash", "dash", "fish", "ksh", "nu", "sh", "tcsh", "zsh"],
        is_shell: true,
        code_options: &["-c", "--command"],
        value_options: &[
            "-C",
            "-O",
            "-o",
            "--init-command",
            "--init-file",
            "--rcfile",
        ],
    },
    Interpreter {
        names: &["node"],
        is_shell: false,
        code_options: &["-e", "-p", "-pe", "--eval", "--print"],
        value_options: &[
            "-C",
            "-r",
            "--conditions",
            "--env-file",
            "--import",
            "--loader",
            "--require",
        ],
    },
    Interpreter {
        names: &["python"],
        is_shell: false,
        code_options: &["-c"],
        value_options: &["-W", "-X"],
    },
    Interpreter {
        names: &["ruby"],
        is_shell: false,
        code_options: &["-e"],
        value_options: &["-C", "-I", "-r"],
    },
    Interpreter {
        names: &["perl", "php"],
        is_shell: false,
        code_options: &["-E", "-e", "-r"],
        value_options: &["-I"],
    },
];

/// The option of Python before the name of a module.
const MODULE_OPTION: &str = "-m";

/// The file extensions of scripts. A title such as `npm run build` lacks them.
const SCRIPT_EXTENSIONS: [&str; 8] = ["cjs", "js", "mjs", "php", "pl", "py", "rb", "sh"];

/// The folders in which package managers install code. The next part of the path
/// is the name of the package.
const PACKAGE_FOLDERS: [&str; 4] = ["dist-packages", "gems", "node_modules", "site-packages"];
/// The names of scripts that start a package. Only the name of the package
/// identifies the program.
const ENTRY_SCRIPTS: [&str; 4] = ["__main__", "cli", "index", "main"];

/// The program that runs Java code.
const JAVA: &str = "java";
/// The options of Java before a separate value.
const JAVA_VALUE_OPTIONS: [&str; 14] = [
    "-classpath",
    "-cp",
    "-p",
    "--add-exports",
    "--add-modules",
    "--add-opens",
    "--add-reads",
    "--class-path",
    "--enable-native-access",
    "--limit-modules",
    "--module-path",
    "--patch-module",
    "--source",
    "--upgrade-module-path",
];
/// The options of Java before the name of a module with its main class.
const JAVA_MODULE_OPTIONS: [&str; 2] = ["-m", "--module"];
/// The extension of a file with source code. Java also runs such a file.
const JAVA_SOURCE_EXTENSION: &str = ".java";
/// The extensions of the archives that the option `-jar` accepts.
const JAVA_ARCHIVE_EXTENSIONS: [&str; 2] = [".jar", ".war"];
/// The archives and the main classes that belong to a command with another name.
const JAVA_COMMANDS: [(&str, &str); 7] = [
    ("gradle-gradle-cli-main", "gradle"),
    ("gradle-launcher", "gradle"),
    ("gradle-wrapper", "gradle"),
    ("org.gradle.launcher.GradleMain", "gradle"),
    ("org.gradle.wrapper.GradleWrapperMain", "gradle"),
    ("org.apache.maven.wrapper.MavenWrapperMain", "mvn"),
    ("org.codehaus.plexus.classworlds.launcher.Launcher", "mvn"),
];

/// Programs that run until the user quits them.
const ENDLESS_PROGRAMS: &[&str] = &[
    // Terminal multiplexers.
    "screen",
    "tmux",
    "zellij",
    // Pagers.
    "less",
    "man",
    "more",
    "most",
    // Editors.
    "emacs",
    "emacsclient",
    "hx",
    "kak",
    "micro",
    "nano",
    "nvim",
    "pico",
    "vi",
    "view",
    "vim",
    "vimdiff",
    // Monitors.
    "btm",
    "btop",
    "htop",
    "k9s",
    "nettop",
    "tail",
    "top",
    "watch",
    // Selection and navigation.
    "fzf",
    "lazydocker",
    "lazygit",
    "lf",
    "mc",
    "nnn",
    "ranger",
    "tig",
    "yazi",
    // Prompts of interpreters and debuggers.
    "gdb",
    "ipython",
    "irb",
    "lldb",
    // Connections and logins.
    "ftp",
    "login",
    "mosh",
    "mosh-client",
    "sftp",
    "su",
    "telnet",
    // Helpers that work next to another program.
    "caffeinate",
    "cat",
    "tee",
];
/// The program that runs a command with administrator rights. macOS hides the
/// arguments of the command from other users.
pub const SUDO: &str = "sudo";
/// The start of the name of a service that some shells start for their prompt.
const PROMPT_SERVICE: &str = "gitstatusd";

/// The source of the code that an interpreter runs.
enum Input {
    /// The script at this position in the arguments.
    Script(usize),
    /// The Python module at this position in the arguments.
    Module(usize),
    /// Code in an argument.
    Argument,
    /// The input of the user.
    Terminal,
}

impl Interpreter {
    fn named(name: &str) -> Option<&'static Self> {
        // The name can contain a version, for example `python3.14`.
        let name =
            name.trim_end_matches(|character: char| character.is_ascii_digit() || character == '.');
        INTERPRETERS
            .iter()
            .find(|interpreter| interpreter.names.contains(&name))
    }

    fn input(&self, arguments: &[String]) -> Input {
        let mut options = arguments.iter().enumerate().skip(1);
        while let Some((index, option)) = options.next() {
            let option = option.as_str();
            // A shell accepts several letters after one dash, such as `-lc`.
            let is_group_with_code = self.is_shell
                && option.starts_with('-')
                && !option.starts_with("--")
                && option.contains('c');
            if self.code_options.contains(&option) || is_group_with_code {
                return Input::Argument;
            }
            if option == MODULE_OPTION && self.names.contains(&"python") {
                return Input::Module(index + 1);
            }
            if self.value_options.contains(&option) {
                options.next();
            } else if !option.starts_with(['-', '+']) {
                return Input::Script(index);
            }
        }
        Input::Terminal
    }
}

impl Process {
    /// Returns a short name for the user, such as `cargo build`.
    ///
    /// The name contains the program and its first arguments. The path of the
    /// program is left out. The name ends before the first option and before an
    /// argument that can contain a password.
    pub fn title(&self) -> String {
        let (program, arguments) = self.command();
        let mut words = vec![program];
        for argument in arguments.iter().take(TITLE_WORDS - 1) {
            let is_before_secret = words
                .last()
                .is_some_and(|word| WORDS_BEFORE_SECRETS.contains(&word.as_str()));
            match title_word(argument) {
                Some(word) if !is_before_secret => words.push(word),
                _ => break,
            }
        }
        words.join(" ")
    }

    /// Returns the name of the program that the user entered. For a script that
    /// works as a command, this is the name of the script.
    pub(crate) fn program(&self) -> String {
        let (program, _) = self.command();
        match program.strip_suffix(MODULE_OPTION) {
            Some(interpreter) => interpreter.trim_end().to_owned(),
            None => program,
        }
    }

    /// Splits the command as the user probably entered it into the program and the
    /// arguments.
    fn command(&self) -> (String, Vec<&str>) {
        let Some(first) = self.arguments.first().filter(|first| !first.is_empty()) else {
            return (self.name.clone(), Vec::new());
        };
        if let Some((program, arguments)) = first.split_once(' ')
            && !program.contains('/')
        {
            // The program replaced its arguments with one text, as npm does. The
            // other arguments are remains of the original ones.
            let program = program.trim_end_matches(':').to_owned();
            return (program, arguments.split_whitespace().collect());
        }

        let program = program_name(first);
        let texts = |start| self.arguments.iter().skip(start).map(String::as_str);
        if program == JAVA {
            return match java_command(&self.arguments) {
                Some((command, start)) => (command, texts(start).collect()),
                None => (program, Vec::new()),
            };
        }
        match Interpreter::named(&program).map(|interpreter| interpreter.input(&self.arguments)) {
            None => (program, texts(1).collect()),
            Some(Input::Script(index)) => match command_of_script(&self.arguments[index]) {
                Some(command) => (command, texts(index + 1).collect()),
                None => (program, texts(index).collect()),
            },
            Some(Input::Module(index)) => {
                // The title shows the option, because the user entered it.
                (format!("{program} {MODULE_OPTION}"), texts(index).collect())
            }
            Some(Input::Argument | Input::Terminal) => (program, Vec::new()),
        }
    }

    /// Returns whether the process is a shell that waits for input of the user.
    fn is_interactive_shell(&self) -> bool {
        self.interpreter().is_some_and(|interpreter| {
            interpreter.is_shell && matches!(interpreter.input(&self.arguments), Input::Terminal)
        })
    }

    /// Returns whether the process probably ends without an action of the user.
    fn ends_on_its_own(&self) -> bool {
        if self.name == SUDO {
            let command = self.arguments.get(1).map(|name| program_name(name));
            return command.is_some_and(|command| ends_with_sudo(&command));
        }
        let is_prompt = self.interpreter().is_some_and(|interpreter| {
            matches!(interpreter.input(&self.arguments), Input::Terminal)
        });
        let program = self.program();
        !is_prompt
            && !ENDLESS_PROGRAMS.contains(&program.as_str())
            && !program.starts_with(PROMPT_SERVICE)
            && (program != "ssh" || is_ssh_with_command(&self.arguments))
    }

    fn interpreter(&self) -> Option<&'static Interpreter> {
        Interpreter::named(&self.first_name())
    }

    /// Returns the name of the interpreter that runs the program, for example
    /// `python3`. The name of its executable can be different.
    pub(crate) fn interpreter_name(&self) -> Option<String> {
        self.interpreter().map(|_| self.first_name())
    }

    /// Returns the name of the program in the first argument.
    fn first_name(&self) -> String {
        program_name(self.arguments.first().unwrap_or(&self.name))
    }
}

/// Returns whether a command with hidden arguments probably ends without an
/// action of the user.
fn ends_with_sudo(command: &str) -> bool {
    let is_shell = Interpreter::named(command).is_some_and(|interpreter| interpreter.is_shell);
    // A shell and `ssh` can run a script or wait for the user.
    !is_shell && command != "ssh" && !ENDLESS_PROGRAMS.contains(&command)
}

/// Finds the commands that a user probably waits for.
///
/// These are the commands that a shell in a terminal runs now. A shell itself, a
/// terminal multiplexer, an editor, and other programs that never finish on
/// their own are not useful. The newest command is the first.
pub fn suggestions(processes: &[Process]) -> Vec<&Process> {
    let shells: HashSet<_> = processes
        .iter()
        .filter(|process| process.is_in_terminal && process.is_interactive_shell())
        .map(|process| process.id.number)
        .collect();
    let mut commands: Vec<_> = processes
        .iter()
        .filter(|process| {
            process.is_in_terminal && shells.contains(&process.parent) && process.ends_on_its_own()
        })
        .collect();
    commands.sort_by_key(|process| Reverse((process.id.started_at, process.id.number)));
    commands
}

/// Returns the file name of a program. A dash at the start marks a login shell.
fn program_name(path: &str) -> String {
    let name = file_name(path);
    let name = name.strip_prefix('-').unwrap_or(name);
    // The framework build of Python has a capital letter.
    if name == "Python" {
        return "python".to_owned();
    }
    name.to_owned()
}

/// Returns the name of the command that a script implements.
///
/// Returns `None` if the user probably entered the name of the interpreter, for
/// example `python3 train.py`. The result is also `None` if the name in an
/// installed package can contain a password.
fn command_of_script(path: &str) -> Option<String> {
    let script = Path::new(path);
    let package = package_of_script(path);
    let is_in_command_folder = script
        .parent()
        .and_then(Path::file_name)
        .is_some_and(|folder| folder == "bin" || folder == ".bin");
    let is_command = is_in_command_folder
        || package.is_some()
        || (path.contains('/') && script.extension().is_none());
    let name = file_name(path);
    let stem = name
        .rsplit_once('.')
        .filter(|(_, extension)| SCRIPT_EXTENSIONS.contains(extension))
        .map_or(name, |(stem, _)| stem);
    match package {
        Some(package) if ENTRY_SCRIPTS.contains(&stem) => title_word(without_version(package)),
        Some(_) => title_word(without_cli(stem)),
        None => is_command.then(|| without_cli(stem).to_owned()),
    }
}

/// Returns the name of the innermost installed package that contains a script.
fn package_of_script(path: &str) -> Option<&str> {
    let mut inner = [None; 2];
    for part in path.rsplit('/').skip(1) {
        if PACKAGE_FOLDERS.contains(&part) {
            // The first part of a name such as `@biomejs/biome` is the publisher.
            let [first, second] = inner;
            let package = first
                .filter(|name: &&str| !name.starts_with('@'))
                .or(second);
            return package.filter(|name| !name.starts_with('.'));
        }
        inner = [Some(part), inner[0]];
    }
    None
}

/// Returns the command that a Java program implements, and the position of its
/// first argument.
///
/// Returns `None` if the name is not certain or if it can contain a password.
fn java_command(arguments: &[String]) -> Option<(String, usize)> {
    let mut options = arguments.iter().enumerate().skip(1);
    let mut is_archive = false;
    let (index, code) = loop {
        let (index, option) = options.next()?;
        let option = option.as_str();
        if JAVA_MODULE_OPTIONS.contains(&option) {
            let (index, module) = options.next()?;
            break (index, module.as_str());
        }
        if let Some((name, module)) = option.split_once('=')
            && JAVA_MODULE_OPTIONS.contains(&name)
        {
            break (index, module);
        }
        if JAVA_VALUE_OPTIONS.contains(&option) {
            options.next();
        } else if option == "-jar" {
            is_archive = true;
        } else if option.starts_with('@') {
            // The file can contain the name of the program.
            return None;
        } else if !option.starts_with('-') {
            break (index, option);
        }
    };
    if has_password(code) {
        return None;
    }
    if !is_archive && code.ends_with(JAVA_SOURCE_EXTENSION) {
        return Some((JAVA.to_owned(), index));
    }
    let file = file_name(code);
    let (name, short_name) = if is_archive {
        let stem = JAVA_ARCHIVE_EXTENSIONS
            .iter()
            .find_map(|extension| file.strip_suffix(extension))
            .unwrap_or(file);
        let name = without_version(stem);
        (name, without_cli(name))
    } else {
        (file, file.rsplit('.').next().unwrap_or(file))
    };
    let command = JAVA_COMMANDS
        .iter()
        .find(|(code, _)| *code == name)
        .map_or_else(
            || title_word(short_name),
            |(_, command)| Some((*command).to_owned()),
        )?;
    Some((command, index + 1))
}

/// Removes the end of a name such as `npm-cli`.
fn without_cli(name: &str) -> &str {
    name.strip_suffix("-cli").unwrap_or(name)
}

/// Removes the version from a name such as `app-1.4.2-SNAPSHOT`.
fn without_version(name: &str) -> &str {
    let is_version = |text: &str| {
        let number = text.split('-').next().unwrap_or(text);
        number.starts_with(|character: char| character.is_ascii_digit()) && number.contains('.')
    };
    name.match_indices('-')
        .find(|(index, _)| is_version(&name[index + 1..]))
        .map_or(name, |(index, _)| &name[..index])
}

/// Returns an argument for a title. Returns `None` for an option and for an
/// argument that can contain a password.
fn title_word(argument: &str) -> Option<String> {
    if argument.starts_with('-') || argument.contains(char::is_whitespace) || has_password(argument)
    {
        return None;
    }
    let word = file_name(argument);
    let length = word.chars().count();
    let is_like_key = length >= SHORTEST_KEY
        && word.chars().all(char::is_alphanumeric)
        && word.contains(|character: char| character.is_ascii_digit())
        && word.contains(char::is_alphabetic);
    (length > 0 && length <= LONGEST_WORD && !is_like_key).then(|| word.to_owned())
}

/// Returns whether an argument has a form that often contains a password.
fn has_password(argument: &str) -> bool {
    argument.contains('=')
        || argument.contains("://")
        || (argument.contains('@') && argument.contains(':'))
}

/// Returns the last part of a path, or the text if it has no such part.
fn file_name(path: &str) -> &str {
    Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(path)
}

/// Returns whether `ssh` runs one command on the other computer. Without a
/// command, it opens a shell or forwards connections.
fn is_ssh_with_command(arguments: &[String]) -> bool {
    /// The options before a value.
    const VALUE_OPTIONS: &str = "BbcDEeFIiJLlmOopPQRSWw";
    /// The options for a terminal and for a connection without a command.
    const INTERACTIVE_OPTIONS: &str = "Nt";
    let mut arguments = arguments.iter().skip(1);
    let mut has_host = false;
    while let Some(argument) = arguments.next() {
        let Some(options) = argument.strip_prefix('-') else {
            if has_host {
                return true;
            }
            has_host = true;
            continue;
        };
        for (index, option) in options.char_indices() {
            if INTERACTIVE_OPTIONS.contains(option) {
                return false;
            }
            if VALUE_OPTIONS.contains(option) {
                if index + 1 == options.len() {
                    arguments.next();
                }
                break;
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHELL: i32 = 100;

    fn process(number: i32, parent: i32, arguments: &[&str]) -> Process {
        Process {
            id: ProcessId {
                number,
                started_at: i64::from(number),
            },
            parent,
            name: "executable".to_owned(),
            arguments: arguments.iter().map(|text| (*text).to_owned()).collect(),
            folder: None,
            is_in_terminal: true,
        }
    }

    /// Splits a command line at each space.
    fn title(command: &str) -> String {
        process(1, 0, &command.split(' ').collect::<Vec<_>>()).title()
    }

    /// Returns whether a command in an interactive shell is a suggestion.
    fn is_suggested(command: &str) -> bool {
        let processes = [
            process(SHELL, 1, &["-zsh"]),
            process(101, SHELL, &command.split(' ').collect::<Vec<_>>()),
        ];
        !suggestions(&processes).is_empty()
    }

    #[test]
    fn a_title_has_the_program_and_the_first_words() {
        assert_eq!(title("cargo"), "cargo");
        assert_eq!(title("/opt/homebrew/bin/cargo build"), "cargo build");
        assert_eq!(title("cargo test -p core"), "cargo test");
        assert_eq!(title("docker compose up web"), "docker compose up");
        assert_eq!(title("cp /Users/me/a.txt /tmp/"), "cp a.txt tmp");
        assert_eq!(title("-zsh"), "zsh");
    }

    #[test]
    fn a_process_without_arguments_has_the_name_of_the_executable() {
        assert_eq!(process(1, 0, &[]).title(), "executable");
        assert_eq!(process(1, 0, &[""]).title(), "executable");
    }

    #[test]
    fn a_title_looks_like_the_entered_command() {
        for (command, expected) in [
            ("node /opt/homebrew/bin/npm run build", "npm run build"),
            ("node /x/npm/bin/npm-cli.js run build", "npm run build"),
            ("node --max-old-space-size=4096 /x/.bin/tsc -b", "tsc"),
            ("node -r /x/hook.js server.js", "node server.js"),
            ("node /srv/app/server.js 80", "node server.js 80"),
            (
                "/opt/homebrew/bin/python3.14 /x/bin/pytest tests",
                "pytest tests",
            ),
            (
                "/x/Python.app/Contents/MacOS/Python train.py",
                "python train.py",
            ),
            ("python3 -m http.server 80", "python3 -m http.server 80"),
            ("python3 -W ignore train.py", "python3 train.py"),
            ("python3 -c print(1)", "python3"),
            ("/bin/bash ./build", "build"),
            ("/bin/bash ./build.sh all", "bash build.sh all"),
            ("bash -lc secret", "bash"),
            ("ruby /x/bin/rake test", "rake test"),
        ] {
            assert_eq!(title(command), expected, "{command}");
        }
    }

    #[test]
    fn a_program_in_java_has_the_name_of_its_code() {
        for (command, expected) in [
            ("java -jar /opt/tools/plantuml.jar -tsvg", "plantuml"),
            ("java -jar -Xmx1g app-1.4.2-SNAPSHOT.jar serve", "app serve"),
            (
                "java -jar /x/openapi-generator-cli-7.0.1.jar list",
                "openapi-generator list",
            ),
            ("java -jar mp3-2-wav.jar", "mp3-2-wav"),
            (
                "/usr/bin/java -Dx=y -cp /x/a.jar com.example.Main all",
                "Main all",
            ),
            (
                "java --module-path mods -m com.app/com.app.Server 80",
                "Server 80",
            ),
            ("java --module=com.app/com.app.Server", "Server"),
            ("java --source 25 Hello.java Ada", "java Hello.java Ada"),
            (
                "java -Xmx64m -cp /x/gradle-wrapper.jar org.gradle.wrapper.GradleWrapperMain build",
                "gradle build",
            ),
            (
                "java -jar /x/gradle/wrapper/gradle-wrapper.jar build",
                "gradle build",
            ),
            (
                "java -jar /x/lib/gradle-gradle-cli-main-9.2.0.jar test",
                "gradle test",
            ),
            (
                "java -cp /x/boot/plexus-classworlds-2.8.0.jar -Dmaven.home=/x \
                 org.codehaus.plexus.classworlds.launcher.Launcher clean install",
                "mvn clean install",
            ),
            // The daemon of Gradle waits for the next build.
            (
                "java -cp /x org.gradle.launcher.daemon.bootstrap.GradleDaemon 9.2.0",
                "GradleDaemon 9.2.0",
            ),
        ] {
            let command = command.split_whitespace().collect::<Vec<_>>().join(" ");
            assert_eq!(title(&command), expected, "{command}");
        }
    }

    #[test]
    fn a_name_that_is_not_certain_does_not_appear() {
        for command in [
            "java",
            "java -version",
            "java -cp",
            // A file contains the options and possibly the name of the class.
            "java @options hunter2",
            "java -jar AKIAIOSFODNN7EXAMPLE.jar all",
            "java com.example.AKIAIOSFODNN7EXAMPLE all",
            "java user:password@host all",
            "java TOKEN=hunter2 all",
            "java -m TOKEN=hunter2 all",
            "java -jar TOKEN=hunter2 all",
            "java https://user:password@host/a.jar all",
            "java com.example.ANameWithMoreThanTwentyFourCharacters all",
        ] {
            assert_eq!(title(command), "java", "{command}");
        }
        let title = title("node /x/node_modules/AKIAIOSFODNN7EXAMPLE/index.js");
        assert_eq!(title, "node index.js");
    }

    #[test]
    fn a_script_in_a_package_has_the_name_of_its_command() {
        for (command, expected) in [
            ("node /x/node_modules/typescript/lib/tsc.js -b", "tsc"),
            (
                "node /x/node_modules/serve/build/main.js public",
                "serve public",
            ),
            (
                "node /x/node_modules/@biomejs/biome/index.js check",
                "biome check",
            ),
            ("node /x/node_modules/a/node_modules/b/index.js", "b"),
            (
                "python3 /x/site-packages/pytest/__main__.py tests",
                "pytest tests",
            ),
            ("ruby /x/gems/rubocop-1.80.2/lib/main.rb app", "rubocop app"),
            ("node dist/index.js", "node index.js"),
        ] {
            assert_eq!(title(command), expected, "{command}");
        }
    }

    #[test]
    fn a_program_can_set_its_own_title() {
        let title = |first| process(1, 0, &[first, "rest"]).title();
        assert_eq!(title("npm run build"), "npm run build");
        assert_eq!(title("npm run build --token abc"), "npm run build");
        assert_eq!(title("tmux: server"), "tmux server");
        assert_eq!(
            title("/Applications/My App.app/Contents/MacOS/My App"),
            "My App rest"
        );
    }

    #[test]
    fn a_title_has_no_secrets() {
        for (command, expected) in [
            ("mysql -phunter2 shop", "mysql"),
            ("curl -H Authorization:abc https://example.com", "curl"),
            ("curl https://user:password@example.com/file", "curl"),
            ("git clone git@example.com:a/b.git", "git clone"),
            ("make TOKEN=abc all", "make"),
            ("vault login hunter2", "vault login"),
            ("tool AKIAIOSFODNN7EXAMPLE", "tool"),
            ("tool abcdefghijklmnopqrstuvwxy", "tool"),
        ] {
            assert_eq!(title(command), expected, "{command}");
        }
        let prompt = process(1, 0, &["claude", "The password is hunter2"]);
        assert_eq!(prompt.title(), "claude");
    }

    #[test]
    fn suggests_commands_with_an_end() {
        for command in [
            "cargo build",
            "claude",
            "codex",
            "node /opt/homebrew/bin/npm run build",
            "java -jar app.jar",
            "java",
            "/bin/bash ./build.sh",
            "bash -c make",
            "python3 train.py",
            "ssh -p 22 host make",
            "ssh host -v make",
        ] {
            assert!(is_suggested(command), "{command}");
        }
    }

    #[test]
    fn does_not_suggest_endless_programs() {
        for command in [
            "-zsh",
            "/bin/zsh -il",
            "bash --init-file /x/integration.sh",
            "fish -C source",
            "tmux attach",
            "screen",
            "zellij",
            "less file",
            "man ls",
            "vim file",
            "nvim",
            "emacs",
            "nano",
            "top",
            "htop",
            "btop",
            "/usr/bin/login -fp me",
            "python3",
            "node",
            "ssh host",
            "ssh -p 22 host",
            "ssh -i key -N -L 1:b:2 host",
            "ssh -tt host tmux",
            "/x/gitstatusd-darwin-arm64 -G v1",
        ] {
            assert!(!is_suggested(command), "{command}");
        }
    }

    #[test]
    fn suggests_a_command_with_sudo_after_its_start() {
        for (arguments, expected) in [
            (&["sudo", "make"] as &[_], Some("sudo make")),
            // The name of an installer such as npm is not visible.
            (&["sudo", "node"], Some("sudo node")),
            (&["sudo", "AKIAIOSFODNN7EXAM"], Some("sudo")),
            // The user still enters the password.
            (&["sudo"], None),
            (&["sudo", "zsh"], None),
            (&["sudo", "vim"], None),
            (&["sudo", "ssh"], None),
        ] {
            let command = Process {
                name: "sudo".to_owned(),
                ..process(101, SHELL, arguments)
            };
            let processes = [process(SHELL, 1, &["-zsh"]), command];
            let titles: Vec<_> = suggestions(&processes)
                .into_iter()
                .map(Process::title)
                .collect();
            assert_eq!(titles, Vec::from_iter(expected), "{arguments:?}");
        }
    }

    #[test]
    fn suggests_only_direct_commands_of_interactive_shells() {
        let mut outside = process(105, SHELL, &["make"]);
        outside.is_in_terminal = false;
        let processes = [
            process(SHELL, 1, &["-zsh"]),
            process(101, SHELL, &["bash", "build.sh"]),
            process(102, 101, &["cc", "a.c"]),
            process(103, 1, &["agent"]),
            // A subshell has the arguments of its parent.
            process(104, SHELL, &["-zsh"]),
            outside,
            process(106, 104, &["make"]),
        ];
        let numbers: Vec<_> = suggestions(&processes)
            .iter()
            .map(|process| process.id.number)
            .collect();
        assert_eq!(numbers, [106, 101], "the newest command is the first");
    }
}
