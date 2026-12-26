// The binary's exit codes and messages for arguments that never start a
// measurement.

use std::process::{Command, Output};

fn memlat(args: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_memlat")).args(args.split_whitespace()).output().expect("run memlat")
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

#[test]
fn help_goes_to_stdout() {
    for args in ["--help", "-h", "help", "benchmark 2 512K 60 --help"] {
        let o = memlat(args);
        assert_eq!(o.status.code(), Some(0), "{args}");
        assert!(stdout(&o).starts_with("usage:"), "{args}");
        assert!(stderr(&o).is_empty(), "{args}");
    }
}

#[test]
fn version() {
    for args in ["--version", "-V", "version"] {
        let o = memlat(args);
        assert_eq!(o.status.code(), Some(0), "{args}");
        assert_eq!(stdout(&o).trim(), format!("memlat {}", env!("CARGO_PKG_VERSION")), "{args}");
    }
}

#[test]
fn usage_goes_to_stderr() {
    for args in ["", "bogus", "benchmark", "benchmark 2 512K", "top 2", "c2c"] {
        let o = memlat(args);
        assert_eq!(o.status.code(), Some(1), "{args:?}");
        assert!(stdout(&o).is_empty(), "{args:?}");
        assert!(stderr(&o).starts_with("usage:"), "{args:?}");
    }
}

#[test]
fn invalid_values_say_why() {
    let cases = [
        ("benchmark 5000 512K 1", "cpu 5000 does not exist"),
        ("benchmark 1023 512K 1", "cpu 1023 does not exist or is offline"),
        ("5000 512K 1", "cpu 5000 does not exist"),
        ("benchmark 0 17179869185G 1", "invalid size"),
        ("benchmark 0 64 1", "size too small"),
        ("benchmark 0 512K 0", "invalid seconds"),
        ("benchmark 0 512K 1 --fifo 99", "fifo priority must be 1-98"),
        ("benchmark 0 512K 1 --bogus 1", "unknown option: --bogus"),
        ("benchmark 0 512K 1 --log", "--log needs a value"),
        ("benchmark 0 1 --pingpong 0", "different partner cpu"),
        ("top 0,1 16M", "top measures one cpu"),
        ("benchmark 0 512K 1 --mem-node 1023", "numa node 1023 does not exist"),
        ("benchmark 0 512K 1 --huge 4K", "invalid --huge"),
        // far more than any machine running the tests has
        ("benchmark 0 1000000G 1", "is available"),
        ("c2c 0", "c2c needs at least two cpus"),
        // preallocated per cpu: far more than any machine has, too
        ("benchmark 0 512K 1 --keep 100000000000000", "the kept outliers (--keep)"),
        ("benchmark 0 512K 1 --keep 18446744073709551615", "invalid keep"),
        ("c2c 0,1 18446744073709551615", "invalid round trips per pair"),
    ];
    for (args, msg) in cases {
        let o = memlat(args);
        assert_eq!(o.status.code(), Some(1), "{args}");
        assert!(stderr(&o).contains(msg), "{args}: {}", stderr(&o));
    }
    // checked after the cpus: with a single one, cpu 1 is what is reported
    if std::thread::available_parallelism().map_or(1, |n| n.get()) < 2 {
        return;
    }
    let two_cpus = [
        ("benchmark 0 1 --pingpong 1 --keep 100000000000000", "the kept outliers (--keep)"),
        ("c2c 0,1 100000000000000", "round trips per pair need"),
    ];
    for (args, msg) in two_cpus {
        let o = memlat(args);
        assert_eq!(o.status.code(), Some(1), "{args}");
        assert!(stderr(&o).contains(msg), "{args}: {}", stderr(&o));
    }
}

// `memlat ... | head`: with the reader gone the process ends on SIGPIPE like
// any filter; it used to panic in println!, which aborts (and dumps core)
#[test]
fn closed_stdout_ends_quietly() {
    use std::os::fd::{FromRawFd, OwnedFd};
    use std::os::unix::process::ExitStatusExt;

    for args in ["--help", "--version"] {
        let mut fds = [0; 2];
        // SAFETY: fds has room for the two descriptors pipe() returns
        assert_eq!(unsafe { libc::pipe(fds.as_mut_ptr()) }, 0);
        // SAFETY: both descriptors were just opened by pipe() and are owned here
        let (read, write) = unsafe { (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])) };
        drop(read);
        let o =
            Command::new(env!("CARGO_BIN_EXE_memlat")).arg(args).stdout(write).output().expect("run memlat");
        assert_eq!(o.status.signal(), Some(libc::SIGPIPE), "{args}: {:?}", o.status);
        assert!(stderr(&o).is_empty(), "{args}: {}", stderr(&o));
    }
}

// `memlat top ... | head` on a terminal: the display thread must outlive the
// reader. Killed by SIGPIPE at its next frame, it left stdin without echo
// (and the kernel threads lifted by --fifo where they were).
#[test]
fn top_outlives_its_reader() {
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
    use std::os::unix::process::ExitStatusExt;
    use std::ptr::null_mut;

    let echo = |fd: &OwnedFd| {
        // SAFETY: termios is plain integers, filled in by tcgetattr
        let mut t: libc::termios = unsafe { std::mem::zeroed() };
        // SAFETY: fd is an open terminal, t is a valid termios
        assert_eq!(unsafe { libc::tcgetattr(fd.as_raw_fd(), &mut t) }, 0);
        t.c_lflag & libc::ECHO != 0
    };
    let (mut pty, mut fds) = ([0; 2], [0; 2]);
    // SAFETY: room for the two descriptors each call returns; null for the
    // name, the settings and the window size
    unsafe {
        assert_eq!(libc::openpty(&mut pty[0], &mut pty[1], null_mut(), null_mut(), null_mut()), 0);
        assert_eq!(libc::pipe(fds.as_mut_ptr()), 0);
    }
    // SAFETY: the four descriptors were just opened and are owned here
    let (_master, tty, read, write) = unsafe {
        (
            OwnedFd::from_raw_fd(pty[0]),
            OwnedFd::from_raw_fd(pty[1]),
            OwnedFd::from_raw_fd(fds[0]),
            OwnedFd::from_raw_fd(fds[1]),
        )
    };
    assert!(echo(&tty));
    drop(read);
    let mut child = Command::new(env!("CARGO_BIN_EXE_memlat"))
        .args(["top", "0", "1M", "--huge", "none"])
        .stdin(tty.try_clone().expect("dup"))
        .stdout(write)
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("run memlat");
    // long enough for the first frames to hit the closed pipe
    std::thread::sleep(std::time::Duration::from_millis(1500));
    // SAFETY: signals the child just spawned, which has not been waited for
    unsafe { libc::kill(child.id() as libc::pid_t, libc::SIGINT) };
    let status = child.wait().expect("wait");
    assert!(echo(&tty), "terminal left without echo");
    // the report, written once everything is restored, ends it quietly
    assert_eq!(status.signal(), Some(libc::SIGPIPE), "{status:?}");
}

// Ctrl-C held down, or pressed twice: the first one ends the measurement,
// the ones after it must not end the process before the display thread has
// put the terminal settings back.
#[test]
fn top_restores_terminal_on_repeated_sigint() {
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
    use std::ptr::null_mut;
    use std::time::{Duration, Instant};

    let echo = |fd: &OwnedFd| {
        // SAFETY: termios is plain integers, filled in by tcgetattr
        let mut t: libc::termios = unsafe { std::mem::zeroed() };
        // SAFETY: fd is an open terminal, t is a valid termios
        assert_eq!(unsafe { libc::tcgetattr(fd.as_raw_fd(), &mut t) }, 0);
        t.c_lflag & libc::ECHO != 0
    };
    let mut pty = [0; 2];
    // SAFETY: room for the two descriptors; null for the name, the settings
    // and the window size
    assert_eq!(unsafe { libc::openpty(&mut pty[0], &mut pty[1], null_mut(), null_mut(), null_mut()) }, 0);
    // SAFETY: the two descriptors were just opened and are owned here
    let (_master, tty) = unsafe { (OwnedFd::from_raw_fd(pty[0]), OwnedFd::from_raw_fd(pty[1])) };
    assert!(echo(&tty));
    let mut child = Command::new(env!("CARGO_BIN_EXE_memlat"))
        .args(["top", "0", "1M", "--huge", "none"])
        .stdin(tty.try_clone().expect("dup"))
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("run memlat");
    // 2 s settle, then the view is up and stdin without echo
    std::thread::sleep(Duration::from_millis(2600));
    assert!(!echo(&tty), "top did not take the terminal");
    let end = Instant::now() + Duration::from_secs(2);
    while child.try_wait().expect("wait").is_none() && Instant::now() < end {
        // SAFETY: signals the child just spawned, which has not been waited for
        unsafe { libc::kill(child.id() as libc::pid_t, libc::SIGINT) };
        std::thread::sleep(Duration::from_millis(2));
    }
    let _ = child.kill();
    let _ = child.wait();
    assert!(echo(&tty), "terminal left without echo");
}

// SIGHUP (the terminal window closed, the ssh session dropped) still ends
// the process, but only after the terminal settings are back.
#[test]
fn top_restores_terminal_on_sighup() {
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
    use std::os::unix::process::ExitStatusExt;
    use std::ptr::null_mut;
    use std::time::{Duration, Instant};

    let echo = |fd: &OwnedFd| {
        // SAFETY: termios is plain integers, filled in by tcgetattr
        let mut t: libc::termios = unsafe { std::mem::zeroed() };
        // SAFETY: fd is an open terminal, t is a valid termios
        assert_eq!(unsafe { libc::tcgetattr(fd.as_raw_fd(), &mut t) }, 0);
        t.c_lflag & libc::ECHO != 0
    };
    let mut pty = [0; 2];
    // SAFETY: room for the two descriptors; null for the name, the settings
    // and the window size
    assert_eq!(unsafe { libc::openpty(&mut pty[0], &mut pty[1], null_mut(), null_mut(), null_mut()) }, 0);
    // SAFETY: the two descriptors were just opened and are owned here
    let (_master, tty) = unsafe { (OwnedFd::from_raw_fd(pty[0]), OwnedFd::from_raw_fd(pty[1])) };
    let mut child = Command::new(env!("CARGO_BIN_EXE_memlat"))
        .args(["top", "0", "1M", "--huge", "none"])
        .stdin(tty.try_clone().expect("dup"))
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("run memlat");
    std::thread::sleep(Duration::from_millis(2600));
    assert!(!echo(&tty), "top did not take the terminal");
    // SAFETY: signals the child just spawned, which has not been waited for
    unsafe { libc::kill(child.id() as libc::pid_t, libc::SIGHUP) };
    let end = Instant::now() + Duration::from_secs(2);
    let mut status = None;
    while status.is_none() && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(20));
        status = child.try_wait().expect("wait");
    }
    let _ = child.kill();
    let _ = child.wait();
    assert!(echo(&tty), "terminal left without echo");
    // no report for a terminal that is gone: the hangup ends the process
    assert_eq!(status.expect("still running").signal(), Some(libc::SIGHUP));
}

// Ctrl-\ (SIGQUIT) still ends the process as a signal death, but like the
// hangup only after the terminal settings are back.
#[test]
fn top_restores_terminal_on_sigquit() {
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
    use std::os::unix::process::{CommandExt, ExitStatusExt};
    use std::ptr::null_mut;
    use std::time::{Duration, Instant};

    let echo = |fd: &OwnedFd| {
        // SAFETY: termios is plain integers, filled in by tcgetattr
        let mut t: libc::termios = unsafe { std::mem::zeroed() };
        // SAFETY: fd is an open terminal, t is a valid termios
        assert_eq!(unsafe { libc::tcgetattr(fd.as_raw_fd(), &mut t) }, 0);
        t.c_lflag & libc::ECHO != 0
    };
    let mut pty = [0; 2];
    // SAFETY: room for the two descriptors; null for the name, the settings
    // and the window size
    assert_eq!(unsafe { libc::openpty(&mut pty[0], &mut pty[1], null_mut(), null_mut(), null_mut()) }, 0);
    // SAFETY: the two descriptors were just opened and are owned here
    let (_master, tty) = unsafe { (OwnedFd::from_raw_fd(pty[0]), OwnedFd::from_raw_fd(pty[1])) };
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_memlat"));
    cmd.args(["top", "0", "1M", "--huge", "none"])
        .stdin(tty.try_clone().expect("dup"))
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    // SAFETY: setrlimit is async-signal-safe; the limit is a plain struct
    unsafe {
        // SIGQUIT dumps core: not into the source tree
        cmd.pre_exec(|| {
            let none = libc::rlimit { rlim_cur: 0, rlim_max: 0 };
            libc::setrlimit(libc::RLIMIT_CORE, &none);
            Ok(())
        });
    }
    let mut child = cmd.spawn().expect("run memlat");
    std::thread::sleep(Duration::from_millis(2600));
    assert!(!echo(&tty), "top did not take the terminal");
    // SAFETY: signals the child just spawned, which has not been waited for
    unsafe { libc::kill(child.id() as libc::pid_t, libc::SIGQUIT) };
    let end = Instant::now() + Duration::from_secs(2);
    let mut status = None;
    while status.is_none() && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(20));
        status = child.try_wait().expect("wait");
    }
    let _ = child.kill();
    let _ = child.wait();
    assert!(echo(&tty), "terminal left without echo");
    assert_eq!(status.expect("still running").signal(), Some(libc::SIGQUIT));
}

// Ctrl-Z (SIGTSTP): the process stops like any other job, but only after
// the view has left the alternate screen and put the terminal settings back
// for the shell. Continued, it takes both again and draws the view anew.
#[test]
fn top_gives_the_terminal_back_while_stopped() {
    use std::io::Read as _;
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
    use std::ptr::null_mut;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    const ENTER: &[u8] = b"\x1b[?1049h";
    const LEAVE: &[u8] = b"\x1b[?1049l";
    let count = |hay: &[u8], needle: &[u8]| hay.windows(needle.len()).filter(|w| w == &needle).count();
    let echo = |fd: &OwnedFd| {
        // SAFETY: termios is plain integers, filled in by tcgetattr
        let mut t: libc::termios = unsafe { std::mem::zeroed() };
        // SAFETY: fd is an open terminal, t is a valid termios
        assert_eq!(unsafe { libc::tcgetattr(fd.as_raw_fd(), &mut t) }, 0);
        t.c_lflag & libc::ECHO != 0
    };
    // whether the process is stopped, from the state field of its stat file
    let stopped = |pid: u32| {
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
        stat.rsplit(')').next().is_some_and(|rest| rest.trim_start().starts_with('T'))
    };
    let wait_for = |what: &mut dyn FnMut() -> bool| {
        let end = Instant::now() + Duration::from_secs(3);
        while !what() && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(10));
        }
        what()
    };

    // A stop signal from the terminal is discarded in an orphaned process
    // group (a test runner started without a shell above it): nothing to
    // test there. Found out with a process that does not handle the signal.
    let mut probe = Command::new("sleep").arg("5").spawn().expect("run sleep");
    // SAFETY: signals the child just spawned, which has not been waited for
    unsafe { libc::kill(probe.id() as libc::pid_t, libc::SIGTSTP) };
    let stops = wait_for(&mut || stopped(probe.id()));
    let _ = probe.kill();
    let _ = probe.wait();
    if !stops {
        eprintln!("SIGTSTP does not stop a process here (orphaned process group): not tested");
        return;
    }

    let mut pty = [0; 2];
    // SAFETY: room for the two descriptors; null for the name, the settings
    // and the window size
    assert_eq!(unsafe { libc::openpty(&mut pty[0], &mut pty[1], null_mut(), null_mut(), null_mut()) }, 0);
    // SAFETY: the two descriptors were just opened and are owned here
    let (_master, tty) = unsafe { (OwnedFd::from_raw_fd(pty[0]), OwnedFd::from_raw_fd(pty[1])) };
    let mut child = Command::new(env!("CARGO_BIN_EXE_memlat"))
        .args(["top", "0", "1M", "--huge", "none"])
        .stdin(tty.try_clone().expect("dup"))
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("run memlat");
    let pid = child.id();
    // everything the view writes, collected as it comes
    let screen = Arc::new(Mutex::new(Vec::new()));
    let mut pipe = child.stdout.take().expect("stdout");
    let reader = std::thread::spawn({
        let screen = screen.clone();
        move || {
            let mut buf = [0u8; 4096];
            while let Ok(n @ 1..) = pipe.read(&mut buf) {
                screen.lock().unwrap().extend_from_slice(&buf[..n]);
            }
        }
    });
    let seen = |needle: &[u8]| count(&screen.lock().unwrap(), needle);
    let signal = |sig| {
        // SAFETY: signals the child spawned above, which has not been waited for
        unsafe { libc::kill(pid as libc::pid_t, sig) };
    };

    // 2 s settle, then the view is up and stdin without echo
    std::thread::sleep(Duration::from_millis(2600));
    let up = !echo(&tty) && seen(ENTER) == 1 && seen(LEAVE) == 0;

    signal(libc::SIGTSTP);
    let did_stop = wait_for(&mut || stopped(pid));
    let (echo_stopped, left) = (echo(&tty), seen(LEAVE));
    let drawn = screen.lock().unwrap().len();

    signal(libc::SIGCONT);
    let resumed = wait_for(&mut || !echo(&tty) && seen(ENTER) == 2);
    // a frame follows the second switch to the alternate screen
    let redrawn = wait_for(&mut || {
        let s = screen.lock().unwrap();
        s[drawn..].windows(3).any(|w| w == b"\x1b[H")
    });

    signal(libc::SIGINT);
    let ended = wait_for(&mut || child.try_wait().expect("wait").is_some());
    let _ = child.kill();
    let _ = child.wait();
    let _ = reader.join();

    assert!(up, "top did not take the terminal");
    assert!(did_stop, "not stopped by SIGTSTP");
    assert!(echo_stopped, "stopped with the terminal still without echo");
    assert_eq!(left, 1, "stopped without leaving the alternate screen");
    assert!(resumed, "continued without taking the terminal again");
    assert!(redrawn, "continued without drawing the view again");
    assert!(ended, "did not end on Ctrl-C after being continued");
    assert!(echo(&tty), "terminal left without echo");
    assert_eq!(seen(LEAVE), 2);
}

// The report can take long (here: forever, its --log is a FIFO nobody
// reads). Once the measurement is over Ctrl-C has to end it, in top too.
#[test]
fn top_report_ends_on_sigint() {
    use std::os::unix::process::ExitStatusExt;
    use std::time::{Duration, Instant};

    let fifo = format!("{}/top-report-{}.fifo", env!("CARGO_TARGET_TMPDIR"), std::process::id());
    let path = std::ffi::CString::new(fifo.as_str()).expect("path");
    let _ = std::fs::remove_file(&fifo);
    // SAFETY: path is a valid C string
    assert_eq!(unsafe { libc::mkfifo(path.as_ptr(), 0o600) }, 0);
    let mut child = Command::new(env!("CARGO_BIN_EXE_memlat"))
        .args(["top", "0", "1M", "--huge", "none", "--log", &fifo])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("run memlat");
    let pid = child.id() as libc::pid_t;
    let signal = |sig| {
        // SAFETY: signals the child spawned above, still running and not reaped
        unsafe { libc::kill(pid, sig) };
    };
    std::thread::sleep(Duration::from_millis(2600));
    // ends the measurement; the report then blocks opening the FIFO
    signal(libc::SIGTERM);
    std::thread::sleep(Duration::from_millis(600));
    assert!(child.try_wait().expect("wait").is_none(), "the report did not wait for the FIFO");
    signal(libc::SIGINT);
    let end = Instant::now() + Duration::from_secs(2);
    let mut status = None;
    while status.is_none() && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(20));
        status = child.try_wait().expect("wait");
    }
    let _ = child.kill();
    let _ = child.wait();
    let _ = std::fs::remove_file(&fifo);
    let status = status.expect("Ctrl-C during the report was ignored");
    assert_eq!(status.signal(), Some(libc::SIGINT), "{status:?}");
}

// without root, ftrace is out of reach: say so before measuring anything
#[test]
fn ftrace_needs_access() {
    // SAFETY: geteuid takes no arguments
    if unsafe { libc::geteuid() } == 0 {
        return;
    }
    for args in ["benchmark 0 512K 1 --tracemark", "top 0 512K --breaktrace 100"] {
        let o = memlat(args);
        assert_eq!(o.status.code(), Some(1), "{args}");
        assert!(stderr(&o).contains("ftrace:"), "{args}: {}", stderr(&o));
    }
}

// A pair that cannot be set up (no right to SCHED_FIFO here) ends c2c with
// the reason and status 1. The error travels back through both threads of
// the pair to main, which restores what it changed before it exits; neither
// thread may be left waiting for the other.
#[test]
fn c2c_setup_failure() {
    let mut rtprio = libc::rlimit { rlim_cur: 0, rlim_max: 0 };
    // SAFETY: geteuid takes no arguments; rtprio is a valid rlimit to fill in
    let may_fifo = unsafe {
        libc::getrlimit(libc::RLIMIT_RTPRIO, &mut rtprio);
        libc::geteuid() == 0 || rtprio.rlim_cur >= 1
    };
    if may_fifo || std::thread::available_parallelism().map_or(1, |n| n.get()) < 2 {
        return;
    }
    let o = memlat("c2c 0,1 100 --fifo 1");
    assert_eq!(o.status.code(), Some(1), "{}", stderr(&o));
    assert!(stderr(&o).contains("sched_setscheduler: "), "{}", stderr(&o));
    assert!(stdout(&o).is_empty(), "{}", stdout(&o));
}

// --json - leaves stdout to the JSON alone (c2c: quick, no settle phase)
#[test]
fn json_on_stdout() {
    if std::thread::available_parallelism().map_or(1, |n| n.get()) < 2 {
        return;
    }
    let o = memlat("c2c 0,1 100 --json -");
    assert_eq!(o.status.code(), Some(0), "{}", stderr(&o));
    let out = stdout(&o);
    assert!(out.starts_with("{\n") && out.ends_with("}\n"), "{out}");
    assert!(out.contains("\"mode\": \"c2c\""), "{out}");
    assert!(out.contains("\"median_ns\": "), "{out}");
    assert!(!out.contains("closest  pair"), "text report mixed in: {out}");
}

// `memlat top ... --json -`: the live view must stay off stdout, or the
// JSON there cannot be parsed (2 s settle, then about 1 s of frames)
#[test]
fn top_json_on_stdout() {
    use std::process::Stdio;

    let child = Command::new(env!("CARGO_BIN_EXE_memlat"))
        .args(["top", "0", "512K", "--huge", "none", "--json", "-"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("run memlat");
    std::thread::sleep(std::time::Duration::from_millis(3200));
    // SAFETY: signals the child just spawned, which has not been waited for
    unsafe { libc::kill(child.id() as libc::pid_t, libc::SIGINT) };
    let o = child.wait_with_output().expect("wait");
    assert_eq!(o.status.code(), Some(0), "{:?}", o.status);
    let out = stdout(&o);
    assert!(
        out.starts_with("{\n") && out.ends_with("}\n"),
        "{:?}",
        out.chars().take(200).collect::<String>()
    );
    assert!(!out.contains('\x1b'), "screen escapes mixed in");
    assert!(out.contains("\"mode\": \"top\""), "{out}");
    // the view is drawn on stderr instead, and the screen is given back
    let err = stderr(&o);
    assert!(err.contains("\x1b[?1049h") && err.contains("memlat top"), "no live view on stderr");
    assert!(err.ends_with("\x1b[?25h\x1b[?1049l"), "screen not restored");
}

// the number after `"key": ` in a JSON text
fn json_num(s: &str, key: &str) -> f64 {
    let pat = format!("\"{key}\": ");
    let i = s.find(&pat).unwrap_or_else(|| panic!("{key} missing")) + pat.len();
    let end = s[i..].find([',', '\n']).map_or(s.len(), |e| i + e);
    s[i..end].parse().unwrap_or_else(|_| panic!("{key}: {}", &s[i..end]))
}

// a real (short) measurement from start to report: 2 s settle + 1 s
#[test]
fn benchmark_end_to_end() {
    let o = memlat("benchmark 0 1M 1 --huge none --json -");
    assert_eq!(o.status.code(), Some(0), "{}", stderr(&o));
    let out = stdout(&o);
    assert!(out.contains("\"mode\": \"benchmark\""), "{out}");
    assert!(out.contains("\"pages\": \"4K pages, THP off\""), "{out}");
    assert!(json_num(&out, "iterations") > 1e5, "{out}");
    let d = json_num(&out, "duration_s");
    assert!((0.9..2.0).contains(&d), "duration {d}");
    assert!(json_num(&out, "lines") == (1 << 20) as f64 / 64.0);
    assert!(json_num(&out, "max_us") > 0.0);
    // the text report stays off stdout
    assert!(!out.contains("time per iteration histogram"), "{out}");
}
