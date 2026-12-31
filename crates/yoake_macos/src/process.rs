//! The processes of the user.

use std::{
    collections::HashMap,
    ffi::{CStr, OsStr, c_char, c_int, c_void},
    iter,
    mem::{self, MaybeUninit},
    os::unix::ffi::OsStrExt as _,
    path::{Path, PathBuf},
    ptr,
    sync::{Mutex, PoisonError},
};

use yoake_core::{Process, ProcessId, SUDO};

/// `PROC_UID_ONLY` from `sys/proc_info.h`.
const PROC_UID_ONLY: u32 = 4;
/// `NODEV` from `sys/param.h`. A process without a terminal has this device.
const NO_DEVICE: u32 = u32::MAX;
/// The largest path that `proc_pidpath` returns.
const MAX_PATH_BYTES: usize = 4 * libc::MAXPATHLEN as usize;
/// The kernel fills the space between the executable path and the arguments up
/// to a multiple of the pointer size.
const ARGUMENT_ALIGNMENT: usize = size_of::<u64>();
/// Room for processes that start while the kernel copies the list.
const LIST_HEADROOM: usize = 64;
const MICROSECONDS_PER_SECOND: i64 = 1_000_000;
/// The file extension of an app.
const APP_EXTENSION: &str = ".app";

/// Lists the processes that belong to the current user, and the commands that the
/// user started with `sudo`.
///
/// macOS does not notify an app about new processes, so the app calls this
/// function every few seconds. The function must therefore be fast. It reads the
/// arguments and the folder of a process outside a terminal only once.
///
/// If macOS does not return a list, the result is the list of the last call. An
/// empty list would mean that all processes have ended.
pub fn processes() -> Vec<Process> {
    static KNOWN: Mutex<ProcessList> = Mutex::new(ProcessList {
        processes: Vec::new(),
        sudo_commands: Vec::new(),
        buffer: ArgumentBuffer(Vec::new()),
    });
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    known.update();
    known
        .processes
        .iter()
        .map(|(_, process)| process)
        .chain(&known.sudo_commands)
        .cloned()
        .collect()
}

/// The name that the kernel gives to a command. It changes when the process
/// replaces its executable.
type KernelName = [c_char; libc::MAXCOMLEN];

/// The result of the last call of [`processes`].
struct ProcessList {
    processes: Vec<(KernelName, Process)>,
    sudo_commands: Vec<Process>,
    buffer: ArgumentBuffer,
}

impl ProcessList {
    fn update(&mut self) {
        let numbers = process_numbers();
        if numbers.is_empty() {
            log::warn!("Cannot list the processes");
            return;
        }
        match kernel_processes() {
            Some(all) => self.sudo_commands = sudo_commands(&numbers, &all, &self.sudo_commands),
            None => log::warn!("Cannot list the processes of other users"),
        }
        let mut known: HashMap<_, _> = mem::take(&mut self.processes)
            .into_iter()
            .map(|(name, process)| ((process.id, name), process))
            .collect();
        for info in numbers.into_iter().filter_map(read_basic_info) {
            // A program in a terminal can change its title and its folder at any
            // time, for example a shell.
            let known = known
                .remove(&(id_of(&info), info.pbi_comm))
                .filter(|_| !is_in_terminal(&info));
            let process = match known {
                Some(process) => Process {
                    parent: info.pbi_ppid as i32,
                    is_in_terminal: false,
                    ..process
                },
                None => read_process(&info, &mut self.buffer),
            };
            self.processes.push((info.pbi_comm, process));
        }
    }
}

/// Reads the numbers of the processes of the current user.
fn process_numbers() -> Vec<i32> {
    // SAFETY: The function has no preconditions.
    let user = unsafe { libc::geteuid() };
    let list = |buffer: *mut c_void, bytes: usize| {
        // SAFETY: The caller passes a writable buffer of this size, or null for
        // the size of the list.
        let bytes = unsafe { libc::proc_listpids(PROC_UID_ONLY, user, buffer, bytes as c_int) };
        usize::try_from(bytes).unwrap_or(0) / size_of::<i32>()
    };
    let mut numbers = vec![0_i32; list(ptr::null_mut(), 0) + LIST_HEADROOM];
    let count = list(numbers.as_mut_ptr().cast(), size_of_val(&numbers[..]));
    numbers.truncate(count);
    numbers
}

/// Returns `None` if the process has ended, also if its parent has not collected
/// the result yet.
fn read_basic_info(process: i32) -> Option<libc::proc_bsdinfo> {
    // SAFETY: The flavor returns this structure.
    unsafe { read_info(process, libc::PROC_PIDTBSDINFO) }
}

/// A process of any user in the process list of the kernel.
#[derive(Clone, Debug, PartialEq, Eq)]
struct KernelProcess {
    id: ProcessId,
    parent: i32,
    /// The file name of the executable, with at most 16 bytes.
    name: String,
    is_in_terminal: bool,
}

/// Lists the running processes of all users.
fn kernel_processes() -> Option<Vec<KernelProcess>> {
    let mut name = [libc::CTL_KERN, libc::KERN_PROC, libc::KERN_PROC_ALL];
    let mut read = |buffer: *mut c_void, mut length: usize| {
        // SAFETY: The caller passes a writable buffer of this length, or null for
        // the length of the list.
        let status = unsafe {
            libc::sysctl(
                name.as_mut_ptr(),
                name.len() as u32,
                buffer,
                &raw mut length,
                ptr::null_mut(),
                0,
            )
        };
        (status == 0).then_some(length)
    };
    let length = read(ptr::null_mut(), 0)? + LIST_HEADROOM * kinfo_proc::SIZE;
    let mut buffer = vec![0_u8; length];
    let length = read(buffer.as_mut_ptr().cast(), buffer.len())?;
    let (entries, _) = buffer.get(..length)?.as_chunks();
    Some(entries.iter().filter_map(parse_kernel_process).collect())
}

/// The positions of the fields of `struct kinfo_proc` from `sys/sysctl.h` in
/// bytes. The bindings lack the structure.
mod kinfo_proc {
    /// The size of the structure.
    pub const SIZE: usize = 648;
    /// `kp_proc.p_starttime.tv_sec`
    pub const START_SECONDS: usize = 0;
    /// `kp_proc.p_starttime.tv_usec`
    pub const START_MICROSECONDS: usize = 8;
    /// `kp_proc.p_stat`
    pub const STATE: usize = 36;
    /// `kp_proc.p_pid`
    pub const NUMBER: usize = 40;
    /// `kp_proc.p_comm`
    pub const NAME: usize = 243;
    /// The size of `kp_proc.p_comm`.
    pub const NAME_SIZE: usize = 17;
    /// `kp_eproc.e_ppid`
    pub const PARENT: usize = 560;
    /// `kp_eproc.e_tdev`
    pub const TERMINAL: usize = 572;
}

/// Returns `None` if the process has ended.
fn parse_kernel_process(entry: &[u8; kinfo_proc::SIZE]) -> Option<KernelProcess> {
    let integer = |start: usize| {
        let bytes = entry[start..].first_chunk()?;
        Some(i32::from_ne_bytes(*bytes))
    };
    if u32::from(entry[kinfo_proc::STATE]) == libc::SZOMB {
        return None;
    }
    let seconds = entry[kinfo_proc::START_SECONDS..].first_chunk()?;
    let name = &entry[kinfo_proc::NAME..][..kinfo_proc::NAME_SIZE];
    let name = CStr::from_bytes_until_nul(name).ok()?;
    Some(KernelProcess {
        id: ProcessId {
            number: integer(kinfo_proc::NUMBER)?,
            started_at: i64::from_ne_bytes(*seconds) * MICROSECONDS_PER_SECOND
                + i64::from(integer(kinfo_proc::START_MICROSECONDS)?),
        },
        parent: integer(kinfo_proc::PARENT)?,
        name: name.to_string_lossy().into_owned(),
        is_in_terminal: integer(kinfo_proc::TERMINAL)?.cast_unsigned() != NO_DEVICE,
    })
}

/// Finds the commands that processes of the user started with `sudo` in a
/// terminal.
///
/// `sudo` runs until its command ends, so its identifier shows the end. macOS
/// hides its arguments. The name of the command comes from the process that
/// `sudo` starts, possibly through a second process with its own name.
///
/// `known` is the last result. If the shell ends first, `sudo` gets another parent
/// and loses its terminal. `sudo` can also replace itself with the command. A known
/// process therefore stays in the result until it ends.
fn sudo_commands(own_numbers: &[i32], all: &[KernelProcess], known: &[Process]) -> Vec<Process> {
    let child_of = |parent: &&KernelProcess| {
        all.iter()
            .find(|process| process.parent == parent.id.number)
    };
    all.iter()
        .filter(|process| {
            let is_new = process.name == SUDO
                && process.is_in_terminal
                && own_numbers.contains(&process.parent);
            is_new || known.iter().any(|known| known.id == process.id)
        })
        // A command with the rights of the user is in the list of the user already.
        .filter(|process| !own_numbers.contains(&process.id.number))
        .map(|sudo| {
            let command = iter::successors(Some(sudo), child_of)
                .take(all.len())
                .find(|process| process.name != SUDO)
                .map(|process| process.name.clone());
            Process {
                id: sudo.id,
                parent: sudo.parent,
                name: SUDO.to_owned(),
                arguments: iter::once(SUDO.to_owned()).chain(command).collect(),
                folder: None,
                is_in_terminal: sudo.is_in_terminal,
            }
        })
        .collect()
}

fn read_process(info: &libc::proc_bsdinfo, buffer: &mut ArgumentBuffer) -> Process {
    let id = id_of(info);
    Process {
        id,
        parent: info.pbi_ppid as i32,
        name: executable_name(id.number).unwrap_or_else(|| text(&info.pbi_name)),
        arguments: buffer.read(id.number).unwrap_or_default(),
        folder: read_folder(id.number),
        is_in_terminal: is_in_terminal(info),
    }
}

fn is_in_terminal(info: &libc::proc_bsdinfo) -> bool {
    info.e_tdev != NO_DEVICE
}

fn id_of(info: &libc::proc_bsdinfo) -> ProcessId {
    ProcessId {
        number: info.pbi_pid as i32,
        started_at: info.pbi_start_tvsec as i64 * MICROSECONDS_PER_SECOND
            + info.pbi_start_tvusec as i64,
    }
}

fn read_folder(process: i32) -> Option<PathBuf> {
    // SAFETY: The flavor returns this structure.
    let info =
        unsafe { read_info::<libc::proc_vnodepathinfo>(process, libc::PROC_PIDVNODEPATHINFO) }?;
    // The bindings split the path into 32 parts because of a limit in old
    // versions of Rust.
    let path = text_bytes(info.pvi_cdir.vip_path.as_flattened());
    (!path.is_empty()).then(|| PathBuf::from(OsStr::from_bytes(path)))
}

/// Reads one structure of the kernel.
///
/// # Safety
///
/// `T` must be the structure that `proc_info.h` defines for `flavor`.
unsafe fn read_info<T>(process: i32, flavor: c_int) -> Option<T> {
    let mut info = MaybeUninit::<T>::zeroed();
    let size = size_of::<T>() as c_int;
    // SAFETY: `info` is writable for `size` bytes.
    let filled = unsafe { libc::proc_pidinfo(process, flavor, 0, info.as_mut_ptr().cast(), size) };
    // SAFETY: The kernel filled the structure, which contains only integers.
    (filled == size).then(|| unsafe { info.assume_init() })
}

/// Returns the path of the executable of a process of any user.
fn executable_path(process: i32) -> Option<PathBuf> {
    let mut buffer = [0_u8; MAX_PATH_BYTES];
    // SAFETY: `buffer` is writable for its full length.
    let length =
        unsafe { libc::proc_pidpath(process, buffer.as_mut_ptr().cast(), buffer.len() as u32) };
    let path = buffer.get(..usize::try_from(length).ok()?)?;
    (!path.is_empty()).then(|| PathBuf::from(OsStr::from_bytes(path)))
}

/// Returns the file name of the executable of a process.
pub(crate) fn executable_name(process: i32) -> Option<String> {
    file_name(&executable_path(process)?)
}

/// Returns the path of the app that contains a process.
///
/// Many apps contain helper apps. For a helper, the result is the path of the
/// outer app, because people know the name and the icon of that app.
pub(crate) fn app_path(process: i32) -> Option<PathBuf> {
    outer_app(&executable_path(process)?).map(Path::to_owned)
}

/// Returns the name of the app that contains a process.
pub(crate) fn app_name(process: i32) -> Option<String> {
    let name = file_name(&app_path(process)?)?;
    Some(name.strip_suffix(APP_EXTENSION).unwrap_or(&name).to_owned())
}

/// Returns the best name of a process for the user: the name of its app, the
/// command, or the name of the executable.
///
/// macOS shows the command only for the processes of the current user.
pub(crate) fn display_name(process: i32) -> Option<String> {
    app_name(process)
        .or_else(|| {
            let info = read_basic_info(process)?;
            Some(read_process(&info, &mut ArgumentBuffer::default()).title())
        })
        .or_else(|| executable_name(process))
}

/// Returns the outermost app around a file.
pub(crate) fn outer_app(file: &Path) -> Option<&Path> {
    let is_app = |path: &&Path| {
        path.file_name()
            .is_some_and(|name| name.as_bytes().ends_with(APP_EXTENSION.as_bytes()))
    };
    // The first ancestor is the file itself.
    file.ancestors().skip(1).filter(is_app).last()
}

fn file_name(path: &Path) -> Option<String> {
    Some(path.file_name()?.to_string_lossy().into_owned())
}

fn text(characters: &[c_char]) -> String {
    String::from_utf8_lossy(text_bytes(characters)).into_owned()
}

/// Returns the bytes of a C string without its terminator.
fn text_bytes(characters: &[c_char]) -> &[u8] {
    // SAFETY: Both types are single bytes.
    let bytes =
        unsafe { std::slice::from_raw_parts(characters.as_ptr().cast::<u8>(), characters.len()) };
    CStr::from_bytes_until_nul(bytes).map_or(bytes, CStr::to_bytes)
}

/// A buffer for the arguments of one process. The kernel needs the largest
/// possible size, so the function that lists the processes uses it again.
#[derive(Default)]
struct ArgumentBuffer(Vec<u8>);

impl ArgumentBuffer {
    /// Returns the arguments of a process of the current user.
    fn read(&mut self, process: i32) -> Option<Vec<String>> {
        if self.0.is_empty() {
            self.0 = vec![0; argument_limit()?];
        }
        let mut length = self.0.len();
        let mut name = [libc::CTL_KERN, libc::KERN_PROCARGS2, process];
        // SAFETY: The buffer is writable for `length` bytes.
        let status = unsafe {
            libc::sysctl(
                name.as_mut_ptr(),
                name.len() as u32,
                self.0.as_mut_ptr().cast(),
                &raw mut length,
                ptr::null_mut(),
                0,
            )
        };
        (status == 0).then(|| parse_arguments(&self.0[..length]))?
    }
}

/// Returns the largest size of all arguments of a process in bytes.
fn argument_limit() -> Option<usize> {
    let mut limit: c_int = 0;
    let mut size = size_of::<c_int>();
    // SAFETY: `limit` is writable for `size` bytes.
    let status = unsafe {
        libc::sysctlbyname(
            c"kern.argmax".as_ptr(),
            (&raw mut limit).cast(),
            &raw mut size,
            ptr::null_mut(),
            0,
        )
    };
    (status == 0).then(|| usize::try_from(limit).ok())?
}

/// Parses the `KERN_PROCARGS2` layout: the argument count, the executable
/// path, padding, and then the arguments.
///
/// The environment follows the arguments. It can contain secrets, and the count
/// alone does not separate it: a process that writes a long title over its
/// arguments, as Node.js does, joins several of them. Nothing shows where the
/// environment then starts, so the result ends before the first text that looks
/// like a variable. The result can therefore lack arguments such as `CC=clang`
/// and everything after them.
///
/// An argument can be empty, so only the alignment shows where the padding ends.
fn parse_arguments(bytes: &[u8]) -> Option<Vec<String>> {
    let (count, rest) = bytes.split_first_chunk::<4>()?;
    let count = usize::try_from(i32::from_ne_bytes(*count)).ok()?;
    let path_length = rest.iter().position(|&byte| byte == 0)?;
    let start = (path_length + 1).next_multiple_of(ARGUMENT_ALIGNMENT);
    if rest.get(path_length..start)?.iter().any(|&byte| byte != 0) {
        // Without the expected padding, the count could include the environment.
        return None;
    }
    // The first text is the name of the program or its title.
    Some(
        rest[start..]
            .split(|&byte| byte == 0)
            .take(count)
            .enumerate()
            .take_while(|&(index, argument)| index == 0 || !is_like_variable(argument))
            .map(|(_, argument)| String::from_utf8_lossy(argument).into_owned())
            .collect(),
    )
}

/// Returns whether `argument` has the form `NAME=value`. An option such as
/// `--name=value` does not count.
///
/// A name can contain almost any character. For example, npm uses the address
/// of a server in the name of the variable that holds its access token.
fn is_like_variable(argument: &[u8]) -> bool {
    argument.first() != Some(&b'-') && argument.contains(&b'=')
}

#[cfg(test)]
mod tests {
    use std::{
        io::Read as _,
        os::unix::process::CommandExt as _,
        process::{Child, Command, Stdio, id},
        time::{SystemTime, UNIX_EPOCH},
    };

    use super::*;

    /// A command that the test ends in all cases.
    struct RunningCommand(Child);

    impl Drop for RunningCommand {
        fn drop(&mut self) {
            // The command can have ended already.
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    fn find(number: u32) -> Option<Process> {
        processes()
            .into_iter()
            .find(|process| process.id.number == number as i32)
    }

    fn microseconds_since_1970() -> i64 {
        let time = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        time.as_micros() as i64
    }

    #[test]
    fn describes_this_process() {
        let process = find(id()).unwrap();
        assert_eq!(process.parent as u32, std::os::unix::process::parent_id());
        let executable = std::env::current_exe().unwrap();
        assert_eq!(Some(process.name), file_name(&executable));
        let arguments: Vec<_> = std::env::args().collect();
        assert_eq!(process.arguments, arguments);
        assert_eq!(process.folder, Some(std::env::current_dir().unwrap()));
        assert_eq!(
            find(id()).unwrap().id,
            process.id,
            "the identifier is stable"
        );
    }

    #[test]
    fn follows_a_command_from_start_to_end() {
        let before = microseconds_since_1970();
        let mut command = RunningCommand(
            Command::new("/bin/sleep")
                .arg("20")
                .current_dir("/private/tmp")
                .env("YOAKE_TEST_SECRET", "hunter2")
                .spawn()
                .unwrap(),
        );
        let process = find(command.0.id()).unwrap();
        assert_eq!(process.name, "sleep");
        assert_eq!(process.arguments, ["/bin/sleep", "20"]);
        assert_eq!(process.title(), "sleep 20");
        assert_eq!(process.folder, Some(PathBuf::from("/private/tmp")));
        assert_eq!(process.parent as u32, id());
        // macOS can set the clock while the test runs, so the range is wide.
        const TOLERANCE: i64 = 2_000_000;
        let started_at = process.id.started_at;
        assert!((before - TOLERANCE..microseconds_since_1970() + TOLERANCE).contains(&started_at));

        command.0.kill().unwrap();
        // The process stays in the kernel until `wait` collects its result.
        let has_ended = (0..100).any(|_| {
            std::thread::sleep(std::time::Duration::from_millis(20));
            find(command.0.id()).is_none()
        });
        assert!(has_ended);
    }

    #[test]
    fn notices_that_a_process_replaces_its_executable() {
        let mut command = RunningCommand(
            Command::new("/bin/bash")
                .args(["-c", "echo; read; exec /bin/sleep 20"])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
                .unwrap(),
        );
        let mut line = [0];
        let output = command.0.stdout.as_mut().unwrap();
        output.read_exact(&mut line).unwrap();
        let first = find(command.0.id()).unwrap();
        assert_eq!(first.name, "bash");
        drop(command.0.stdin.take());
        let second = (0..100).find_map(|_| {
            std::thread::sleep(std::time::Duration::from_millis(20));
            find(command.0.id()).filter(|process| process.name == "sleep")
        });
        let second = second.expect("the shell starts the other executable");
        assert_eq!(second.id, first.id);
        assert_eq!(second.arguments, ["/bin/sleep", "20"]);
    }

    #[test]
    fn reads_the_first_argument_that_the_caller_selected() {
        let command = RunningCommand(
            Command::new("/bin/sleep")
                .arg0("another name")
                .arg("20")
                .spawn()
                .unwrap(),
        );
        let process = find(command.0.id()).unwrap();
        assert_eq!(process.name, "sleep");
        assert_eq!(process.arguments, ["another name", "20"]);
    }

    #[test]
    fn lists_only_the_processes_of_the_user() {
        // The first process of macOS belongs to the administrator.
        assert!(processes().iter().all(|process| process.id.number != 1));
        assert_eq!(executable_name(1).as_deref(), Some("launchd"));
        assert_eq!(display_name(1).as_deref(), Some("launchd"));
    }

    #[test]
    fn the_kernel_lists_the_processes_of_all_users() {
        let mut command = RunningCommand(Command::new("/bin/sleep").arg("20").spawn().unwrap());
        let find_in_kernel = |number: u32| {
            kernel_processes()
                .unwrap()
                .into_iter()
                .find(|process| process.id.number == number as i32)
        };
        for (number, name) in [(id(), None), (command.0.id(), Some("sleep"))] {
            let process = find(number).unwrap();
            let in_kernel = find_in_kernel(number).unwrap();
            assert_eq!(in_kernel.id, process.id);
            assert_eq!(in_kernel.parent, process.parent);
            assert_eq!(in_kernel.is_in_terminal, process.is_in_terminal);
            assert!(name.is_none_or(|name| in_kernel.name == name));
        }
        let first = find_in_kernel(1).unwrap();
        assert_eq!((first.name.as_str(), first.parent), ("launchd", 0));
        assert!(!first.is_in_terminal);

        command.0.kill().unwrap();
        // The process stays in the kernel until `wait` collects its result.
        let has_ended = (0..100).any(|_| {
            std::thread::sleep(std::time::Duration::from_millis(20));
            find_in_kernel(command.0.id()).is_none()
        });
        assert!(has_ended);
    }

    /// The number of a shell in the tests of commands with `sudo`.
    const SHELL: i32 = 10;

    fn process(number: i32, parent: i32, name: &str, is_in_terminal: bool) -> KernelProcess {
        KernelProcess {
            id: ProcessId {
                number,
                started_at: i64::from(number),
            },
            parent,
            name: name.to_owned(),
            is_in_terminal,
        }
    }

    #[test]
    fn finds_the_commands_that_the_user_started_with_sudo() {
        let all = [
            process(SHELL, 1, "zsh", true),
            process(20, SHELL, "sudo", true),
            process(21, 20, "make", true),
            process(22, 21, "cc", true),
            // With its own terminal for the command, `sudo` has a second process.
            process(30, SHELL, "sudo", true),
            process(31, 30, "sudo", true),
            process(32, 31, "softwareupdate", true),
            // The user enters the password.
            process(40, SHELL, "sudo", true),
            // Another user, no terminal, and another command with administrator
            // rights.
            process(50, 11, "sudo", true),
            process(51, SHELL, "sudo", false),
            process(52, SHELL, "ping", true),
        ];
        let commands = sudo_commands(&[SHELL], &all, &[]);
        let titles: Vec<_> = commands
            .iter()
            .map(|command| (command.id.number, command.title()))
            .collect();
        assert_eq!(
            titles,
            [
                (20, "sudo make".to_owned()),
                (30, "sudo softwareupdate".to_owned()),
                (40, "sudo".to_owned()),
            ]
        );
        assert_eq!(commands[0].id, all[1].id);
        assert_eq!(commands[0].parent, SHELL);
    }

    #[test]
    fn a_known_command_with_sudo_stays_in_the_list_until_its_end() {
        let before = [
            process(SHELL, 1, "zsh", true),
            process(20, SHELL, "sudo", true),
            process(21, 20, "make", true),
        ];
        let known = sudo_commands(&[SHELL], &before, &[]);
        assert_eq!(known.len(), 1);
        // The shell ended, so `sudo` has another parent and no terminal.
        let after = [
            process(20, 1, "sudo", false),
            process(21, 20, "make", false),
        ];
        let still_known = sudo_commands(&[], &after, &known);
        assert_eq!(still_known.len(), 1);
        assert_eq!(still_known[0].id, known[0].id);
        assert_eq!(still_known[0].title(), "sudo make");
        assert_eq!(sudo_commands(&[], &after, &still_known), still_known);
        // Without an earlier list, nobody knows who started the command.
        assert_eq!(sudo_commands(&[], &after, &[]), []);

        // Another process uses the number again.
        let mut other = after.clone();
        other[0].id.started_at += 1;
        assert_eq!(sudo_commands(&[], &other, &known), []);
        assert_eq!(sudo_commands(&[], &[], &known), []);
    }

    #[test]
    fn a_known_sudo_can_replace_itself_with_the_command() {
        let before = [process(20, SHELL, "sudo", true)];
        let known = sudo_commands(&[SHELL], &before, &[]);
        let after = [process(20, SHELL, "make", true)];
        let commands = sudo_commands(&[SHELL], &after, &known);
        assert_eq!(commands[0].id, known[0].id);
        assert_eq!(commands[0].title(), "sudo make");
        // The command has the rights of the user, so the other list contains it.
        assert_eq!(sudo_commands(&[SHELL, 20], &after, &known), []);
    }

    #[test]
    fn a_helper_belongs_to_the_outer_app() {
        let app = |path: &'static str| outer_app(Path::new(path)).and_then(Path::to_str);
        assert_eq!(
            app("/Applications/A.app/Contents/Frameworks/B.app/Contents/MacOS/B"),
            Some("/Applications/A.app")
        );
        assert_eq!(app("/usr/bin/clang"), None);
        assert_eq!(app("/opt/my.apps/tool"), None);
        assert_eq!(app("/opt/tool.app"), None);
    }

    #[test]
    fn parses_arguments_without_the_environment() {
        let mut bytes = 2_i32.to_ne_bytes().to_vec();
        bytes.extend(b"/bin/echo\0\0\0\0\0\0\0echo\0hello world\0SECRET=1\0");
        assert_eq!(parse_arguments(&bytes).unwrap(), ["echo", "hello world"]);
        assert_eq!(parse_arguments(&[1, 0]), None);
    }

    #[test]
    fn a_long_title_does_not_reveal_the_environment() {
        // The title replaces the arguments "node" and "server.js".
        let mut bytes = 2_i32.to_ne_bytes().to_vec();
        bytes.extend(b"/bin/node\0\0\0\0\0\0\0next-server (v\0SECRET=1\0");
        assert_eq!(parse_arguments(&bytes).unwrap(), ["next-server (v"]);
    }

    #[test]
    fn keeps_an_empty_first_argument() {
        let mut bytes = 2_i32.to_ne_bytes().to_vec();
        bytes.extend(b"/bin/sleep\0\0\0\0\0\0\x005\0SECRET=1\0");
        assert_eq!(parse_arguments(&bytes).unwrap(), ["", "5"]);
    }

    #[test]
    fn rejects_an_unexpected_position_of_the_arguments() {
        let mut bytes = 2_i32.to_ne_bytes().to_vec();
        bytes.extend(b"/bin/sleep\0sleep\x005\0SECRET=1\0");
        assert_eq!(parse_arguments(&bytes), None);
    }
}
