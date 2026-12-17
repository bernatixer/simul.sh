//! Small, bounded subprocesses for login, conversation lookup and plan limits.
use std::io::{self, Read};
use std::os::fd::AsRawFd;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::time::{Duration, Instant};

pub(crate) struct Probe {
    child: Child,
    stdout: ChildStdout,
    deadline: Instant,
}

impl Probe {
    pub(crate) fn start(command: &mut Command, timeout: Duration, piped: bool) -> io::Result<Self> {
        let mut child = command
            .stdin(if piped { Stdio::piped() } else { Stdio::null() })
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let stdout = child.stdout.take().expect("piped stdout");
        Ok(Self {
            child,
            stdout,
            deadline: Instant::now() + timeout,
        })
    }

    pub(crate) fn take_stdin(&mut self) -> Option<ChildStdin> {
        self.child.stdin.take()
    }

    fn remaining(&self) -> io::Result<Duration> {
        self.deadline
            .checked_duration_since(Instant::now())
            .ok_or_else(|| io::ErrorKind::TimedOut.into())
    }

    fn wait_for_exit(&mut self) -> io::Result<()> {
        loop {
            if let Some(status) = self.child.try_wait()? {
                if status.success() {
                    return Ok(());
                }
                return Err(io::Error::other(format!("Command exited with {status}.")));
            }
            std::thread::sleep(self.remaining()?.min(Duration::from_millis(10)));
        }
    }
}

impl Read for Probe {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let mut pipe = libc::pollfd {
            fd: self.stdout.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        loop {
            let millis = self.remaining()?.as_millis().clamp(1, i32::MAX as u128) as i32;
            // SAFETY: One live descriptor, owned by this probe, with no competing reader.
            match unsafe { libc::poll(&mut pipe, 1, millis) } {
                -1 => {
                    let err = io::Error::last_os_error();
                    if err.kind() != io::ErrorKind::Interrupted {
                        return Err(err);
                    }
                }
                0 => return Err(io::ErrorKind::TimedOut.into()),
                _ => return self.stdout.read(buf),
            }
        }
    }
}

impl Drop for Probe {
    fn drop(&mut self) {
        if !matches!(self.child.try_wait(), Ok(Some(_))) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

pub(crate) fn output(cmd: &mut Command, timeout: Duration) -> io::Result<Vec<u8>> {
    const MAX_BYTES: u64 = 2 * 1024 * 1024;
    let mut probe = Probe::start(cmd, timeout, false)?;
    let mut bytes = Vec::new();
    (&mut probe).take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(io::Error::other("Command output exceeded 2 MiB."));
    }
    probe.wait_for_exit()?;
    Ok(bytes)
}
