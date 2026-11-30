//! One lifecycle for the version probe and every per-file ExifTool invocation.
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

pub(crate) const VERSION_TIMEOUT: Duration = Duration::from_secs(5);
static TIMEOUT: AtomicU64 = AtomicU64::new(120);
static CANCELLED: AtomicBool = AtomicBool::new(false);
// A publication lease acquired before cancellation may finish its atomic
// rename; all later publications discard their owned TempPath.
static PUBLICATION: Mutex<()> = Mutex::new(());
static PREVIOUS_REPORT: Mutex<Option<PathBuf>> = Mutex::new(None);

pub(crate) fn initialize(seconds: u64) -> Result<(), ctrlc::Error> {
    TIMEOUT.store(seconds, Ordering::Relaxed);
    ctrlc::set_handler(|| {
        // Stop workers immediately, including while another worker is finishing
        // a publication. Do not let a busy output disk delay task cancellation.
        CANCELLED.store(true, Ordering::SeqCst);
        let _publication = PUBLICATION.lock().expect("publication lock");
    })
}

pub(crate) fn file_timeout() -> Duration {
    Duration::from_secs(TIMEOUT.load(Ordering::Relaxed))
}

pub(crate) fn cancelled() -> bool {
    CANCELLED.load(Ordering::SeqCst)
}

fn cancellation() -> io::Error {
    io::Error::new(io::ErrorKind::Interrupted, "ExifTool operation cancelled")
}

pub(crate) fn publication() -> io::Result<MutexGuard<'static, ()>> {
    let guard = PUBLICATION.lock().expect("publication lock");
    if cancelled() {
        return Err(cancellation());
    }
    Ok(guard)
}

pub(crate) fn remember_report(out: Option<&Path>, input: &Path, name: &str, always: bool) {
    let report = if always || input.is_dir() || out.is_some() {
        Some(out.unwrap_or(Path::new("result")).join(name))
    } else {
        None
    };
    *PREVIOUS_REPORT.lock().expect("previous report") = report.filter(|path| path.is_file());
}

pub(crate) fn cancellation_summary() {
    eprintln!(
        "Cancelled: active ExifTool processes stopped; workers joined; unfinished temporary files removed. Published results kept."
    );
    if let Some(path) = &*PREVIOUS_REPORT.lock().expect("previous report") {
        eprintln!(
            "Previous run's report remains unchanged: {}",
            path.display()
        );
    }
}

pub(crate) fn report_published(path: &Path) {
    let mut previous = PREVIOUS_REPORT.lock().expect("previous report");
    if previous
        .as_ref()
        .is_some_and(|previous| previous.canonicalize().ok() == path.canonicalize().ok())
    {
        *previous = None;
    }
}

type Reader = JoinHandle<io::Result<Vec<u8>>>;

struct Process {
    child: Child,
    #[cfg(windows)]
    job: Job,
    stdout: Option<Reader>,
    stderr: Option<Reader>,
    stdin: Option<JoinHandle<io::Result<()>>>,
}

impl Process {
    fn kill(&mut self) {
        #[cfg(unix)]
        // Each invocation owns a process group, including any pipe-inheriting
        // descendants. Kill the group even if the direct child already exited.
        unsafe {
            libc::kill(-(self.child.id() as i32), libc::SIGKILL);
        }
        #[cfg(windows)]
        self.job.kill();
        let _ = self.child.kill();
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        self.kill();
        let _ = self.child.wait();
        // Killing closes the child's pipe endpoints, unblocking all three
        // threads. Joining also happens on setup/poll/read/write errors.
        if let Some(handle) = self.stdin.take() {
            let _ = handle.join();
        }
        if let Some(handle) = self.stdout.take() {
            let _ = handle.join();
        }
        if let Some(handle) = self.stderr.take() {
            let _ = handle.join();
        }
    }
}

fn reader(mut pipe: impl Read + Send + 'static) -> io::Result<Reader> {
    thread::Builder::new().spawn(move || {
        let mut bytes = Vec::new();
        pipe.read_to_end(&mut bytes)?;
        Ok(bytes)
    })
}

fn joined<T>(handle: JoinHandle<io::Result<T>>) -> io::Result<T> {
    handle
        .join()
        .map_err(|_| io::Error::other("ExifTool I/O thread panicked"))?
}

pub(crate) fn output(command: &mut Command, timeout: Duration) -> io::Result<Output> {
    #[cfg(windows)]
    let args = crate::common::exiftool_argfile(command.get_args())?;
    #[cfg(windows)]
    let mut transport = Command::new("exiftool.exe");
    #[cfg(windows)]
    let command = transport.args(["-charset", "filename=UTF8", "-@", "-"]);
    #[cfg(windows)]
    let input = args.into_bytes();
    #[cfg(not(windows))]
    let input = Vec::new();
    managed_output(command, timeout, input)
}

pub(crate) fn managed_output(
    command: &mut Command,
    timeout: Duration,
    input: Vec<u8>,
) -> io::Result<Output> {
    if cancelled() {
        return Err(cancellation());
    }
    let started = Instant::now();
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    let job = Job::new()?;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // ExifTool's Windows launcher can start another process immediately.
        // Assign the suspended child to our job before any of its code runs.
        command.creation_flags(windows_sys::Win32::System::Threading::CREATE_SUSPENDED);
    }
    let child = command.spawn()?;
    let mut process = Process {
        child,
        #[cfg(windows)]
        job,
        stdout: None,
        stderr: None,
        stdin: None,
    };
    #[cfg(windows)]
    {
        process.job.assign(&process.child)?;
        if cancelled() {
            return Err(cancellation());
        }
        resume(&process.child)?;
    }
    process.stdout = Some(reader(process.child.stdout.take().expect("piped stdout"))?);
    process.stderr = Some(reader(process.child.stderr.take().expect("piped stderr"))?);
    let mut stdin = process.child.stdin.take().expect("piped stdin");
    process.stdin = Some(thread::Builder::new().spawn(move || {
        stdin.write_all(&input)?;
        Ok(())
    })?);
    let mut status = None;
    loop {
        // Recheck AFTER spawn: cancellation between the initial check and
        // spawn must terminate this child too. Never wait for I/O first.
        if cancelled() {
            return Err(cancellation());
        }
        if started.elapsed() >= timeout {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                format!("ExifTool timed out after {} seconds", timeout.as_secs_f64()),
            ));
        }
        if status.is_none() {
            status = process.child.try_wait()?;
        }
        if status.is_some()
            && process
                .stdout
                .as_ref()
                .expect("stdout reader")
                .is_finished()
            && process
                .stderr
                .as_ref()
                .expect("stderr reader")
                .is_finished()
            && process.stdin.as_ref().expect("stdin writer").is_finished()
        {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    joined(process.stdin.take().expect("stdin writer"))?;
    let stdout = joined(process.stdout.take().expect("stdout reader"))?;
    let stderr = joined(process.stderr.take().expect("stderr reader"))?;
    Ok(Output {
        status: status.expect("reaped child"),
        stdout,
        stderr,
    })
}

#[cfg(windows)]
struct Job(windows_sys::Win32::Foundation::HANDLE);

#[cfg(windows)]
impl Job {
    fn new() -> io::Result<Self> {
        use windows_sys::Win32::System::JobObjects::*;
        let handle = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        let job = Self(handle);
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        if unsafe {
            SetInformationJobObject(
                handle,
                JobObjectExtendedLimitInformation,
                &info as *const _ as *const _,
                std::mem::size_of_val(&info) as u32,
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(job)
    }

    fn assign(&self, child: &Child) -> io::Result<()> {
        use std::os::windows::io::AsRawHandle;
        if unsafe {
            windows_sys::Win32::System::JobObjects::AssignProcessToJobObject(
                self.0,
                child.as_raw_handle(),
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    fn kill(&self) {
        unsafe {
            windows_sys::Win32::System::JobObjects::TerminateJobObject(self.0, 1);
        }
    }
}

#[cfg(windows)]
impl Drop for Job {
    fn drop(&mut self) {
        unsafe {
            windows_sys::Win32::Foundation::CloseHandle(self.0);
        }
    }
}

#[cfg(windows)]
fn resume(child: &Child) -> io::Result<()> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::*;
    use windows_sys::Win32::System::Threading::{OpenThread, ResumeThread, THREAD_SUSPEND_RESUME};

    // std::process::Child retains only the process handle. Locate the one
    // initial thread of this still-suspended process using documented Win32 APIs.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    let result = (|| {
        let mut entry: THREADENTRY32 = unsafe { std::mem::zeroed() };
        entry.dwSize = std::mem::size_of_val(&entry) as u32;
        let mut found = unsafe { Thread32First(snapshot, &mut entry) };
        while found != 0 {
            if entry.th32OwnerProcessID == child.id() {
                let thread = unsafe { OpenThread(THREAD_SUSPEND_RESUME, 0, entry.th32ThreadID) };
                if thread.is_null() {
                    return Err(io::Error::last_os_error());
                }
                let resumed = unsafe { ResumeThread(thread) };
                let result = if resumed == u32::MAX {
                    Err(io::Error::last_os_error())
                } else {
                    Ok(())
                };
                unsafe {
                    CloseHandle(thread);
                }
                return result;
            }
            found = unsafe { Thread32Next(snapshot, &mut entry) };
        }
        Err(io::Error::other("Cannot locate suspended ExifTool thread"))
    })();
    unsafe {
        CloseHandle(snapshot);
    }
    result
}

#[cfg(all(test, windows))]
mod windows_tests {
    use super::*;
    use windows_sys::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE, TerminateProcess, WaitForSingleObject,
    };

    #[test]
    fn timeout_child() {
        let Some(pidfile) = std::env::var_os("PIXSCRUB_TEST_TIMEOUT_PID") else {
            return;
        };
        std::fs::write(pidfile, std::process::id().to_string()).unwrap();
        // Deliberately never read stdin: the parent's pipe writer must unblock
        // when the process controller terminates this exact child.
        thread::sleep(Duration::from_secs(60));
    }

    #[test]
    fn deadline_covers_blocked_stdin_and_reaps_child_pid() {
        let root = tempfile::tempdir().unwrap();
        let pidfile = root.path().join("pid");
        let observed_pidfile = pidfile.clone();
        // Hold a handle while the child is alive, avoiding PID reuse. The
        // watchdog also bounds a broken controller without killing by name.
        let watchdog = thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(8);
            let pid = loop {
                if let Ok(text) = std::fs::read_to_string(&observed_pidfile)
                    && let Ok(pid) = text.parse::<u32>()
                {
                    break pid;
                }
                assert!(Instant::now() < deadline, "child never recorded its PID");
                thread::sleep(Duration::from_millis(10));
            };
            let handle = unsafe { OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_TERMINATE, 0, pid) };
            assert!(!handle.is_null(), "cannot observe child PID {pid}");
            let status = unsafe { WaitForSingleObject(handle, 6_000) };
            if status != WAIT_OBJECT_0 {
                unsafe {
                    TerminateProcess(handle, 1);
                    WaitForSingleObject(handle, 3_000);
                }
            }
            unsafe { CloseHandle(handle) };
            (pid, status == WAIT_OBJECT_0)
        });
        let mut command = Command::new(std::env::current_exe().unwrap());
        command
            .args([
                "--exact",
                "process::windows_tests::timeout_child",
                "--nocapture",
            ])
            .env("PIXSCRUB_TEST_TIMEOUT_PID", &pidfile);
        let started = Instant::now();
        let output = managed_output(
            &mut command,
            Duration::from_secs(2),
            vec![b'x'; 4 * 1024 * 1024],
        );
        let elapsed = started.elapsed();
        let (pid, terminated) = watchdog.join().unwrap();
        assert_eq!(output.unwrap_err().kind(), io::ErrorKind::TimedOut);
        assert!(elapsed < Duration::from_secs(5), "timeout took {elapsed:?}");
        assert!(terminated, "child PID {pid} required watchdog termination");
        eprintln!("PASS: child PID {pid} terminated by timeout; console Ctrl+C not tested");
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    struct Watchdog {
        stop: Option<std::sync::mpsc::Sender<()>>,
        thread: Option<JoinHandle<()>>,
    }

    impl Watchdog {
        fn new(pidfile: PathBuf) -> Self {
            let (stop, receiver) = std::sync::mpsc::channel();
            let thread = thread::spawn(move || {
                if receiver.recv_timeout(Duration::from_secs(4)).is_err()
                    && let Ok(pid) = std::fs::read_to_string(pidfile)
                    && let Ok(pid) = pid.trim().parse::<i32>()
                {
                    unsafe {
                        libc::kill(-pid, libc::SIGKILL);
                    }
                }
            });
            Self {
                stop: Some(stop),
                thread: Some(thread),
            }
        }
    }

    impl Drop for Watchdog {
        fn drop(&mut self) {
            let _ = self.stop.take().expect("watchdog stop").send(());
            let _ = self.thread.take().expect("watchdog thread").join();
        }
    }

    #[test]
    fn deadline_covers_blocked_stdin_and_reaps_child() {
        let root = tempfile::tempdir().unwrap();
        let pidfile = root.path().join("pid");
        let _watchdog = Watchdog::new(pidfile.clone());
        let mut command = Command::new("/bin/sh");
        command
            .args([
                "-c",
                "echo $$ > \"$1\"; trap '' INT; while :; do :; done",
                "test",
            ])
            .arg(&pidfile);
        // More than a pipe buffer: a synchronous stdin write would deadlock.
        let started = Instant::now();
        let error = managed_output(
            &mut command,
            Duration::from_millis(250),
            vec![b'x'; 4 * 1024 * 1024],
        )
        .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        assert!(started.elapsed() < Duration::from_secs(3));
        let pid: i32 = std::fs::read_to_string(pidfile)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        assert_eq!(unsafe { libc::kill(pid, 0) }, -1);
    }

    #[test]
    fn concurrently_drains_both_streams_while_writing_stdin() {
        let root = tempfile::tempdir().unwrap();
        let pidfile = root.path().join("pid");
        let _watchdog = Watchdog::new(pidfile.clone());
        let mut command = Command::new("/bin/sh");
        // Fill stdout and stderr before reading stdin. All three transports
        // must run concurrently for this command to finish within the limit.
        command.args(["-c", "echo $$ > \"$1\"; dd if=/dev/zero bs=65536 count=4 2>/dev/null; dd if=/dev/zero bs=65536 count=4 >&2 2>/dev/null; cat >/dev/null", "test"]).arg(pidfile);
        let started = Instant::now();
        let result = managed_output(
            &mut command,
            Duration::from_secs(3),
            vec![b'x'; 1024 * 1024],
        )
        .unwrap();
        assert!(result.status.success());
        assert!(started.elapsed() < Duration::from_secs(3));
        assert_eq!(result.stdout.len(), 4 * 65536);
        assert_eq!(result.stderr.len(), 4 * 65536);
    }
}
