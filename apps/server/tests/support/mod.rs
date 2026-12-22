use serde_json::Value;
use std::error::Error;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::SocketAddr;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub type TestResult<T> = Result<T, Box<dyn Error + Send + Sync>>;

static UNIQUE_COUNTER: AtomicU64 = AtomicU64::new(0);

const LOG_STREAM_COUNT: usize = 2;

#[derive(Default)]
struct LogSignalState {
    closed_streams: usize,
}

type LogBuffer = Arc<Mutex<Vec<String>>>;
type LogSignal = Arc<(Mutex<LogSignalState>, Condvar)>;

pub fn unique(prefix: &str) -> String {
    let counter = UNIQUE_COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or_default();
    format!(
        "{prefix}-{}-{}-{counter}",
        std::process::id(),
        nanos % 1_000_000_000_000
    )
}

const SLUG_MAX_LEN: usize = 64;

fn slugify_prefix(prefix: &str, max_len: usize) -> String {
    if max_len == 0 {
        return String::new();
    }
    let mut output = String::with_capacity(max_len);
    let mut pending_dash = false;
    for character in prefix.chars() {
        if output.len() >= max_len {
            break;
        }
        if character.is_ascii_alphanumeric() {
            if pending_dash && !output.is_empty() && output.len() < max_len {
                output.push('-');
            }
            pending_dash = false;
            if output.len() >= max_len {
                break;
            }
            output.push(character.to_ascii_lowercase());
        } else {
            pending_dash = true;
        }
    }
    while output.ends_with('-') {
        output.pop();
    }
    output
}

pub fn unique_slug_with(prefix: &str, pid: u32, counter: u64, nanos_low: u32) -> String {
    let suffix = format!("-{pid:x}-{:08x}-{counter:x}", nanos_low % 1_000_000_000);
    let max_prefix = SLUG_MAX_LEN.saturating_sub(suffix.len());
    let mut slug_prefix = slugify_prefix(prefix, max_prefix);
    if slug_prefix.is_empty() {
        if SLUG_MAX_LEN > suffix.len() {
            slug_prefix.push('t');
        } else {
            return "t".to_owned();
        }
    }
    format!("{slug_prefix}{suffix}")
}

pub fn unique_slug(prefix: &str) -> String {
    let counter = UNIQUE_COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or_default();
    let nanos_low = (nanos % 1_000_000_000) as u32;
    unique_slug_with(prefix, std::process::id(), counter, nanos_low)
}

pub fn email(prefix: &str) -> String {
    format!("{prefix}-{}@example.com", unique("account"))
}

#[derive(Debug)]
pub struct HttpResponse {
    pub status: u16,
    pub body: Vec<u8>,
}

pub fn send(
    addr: SocketAddr,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: Option<&[u8]>,
) -> TestResult<HttpResponse> {
    let mut stream = std::net::TcpStream::connect(addr)?;
    stream.set_read_timeout(Some(Duration::from_secs(30)))?;
    let mut request = format!("{method} {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n");
    let mut has_content_type = false;
    for (name, value) in headers {
        if name.eq_ignore_ascii_case("content-type") {
            has_content_type = true;
        }
        request.push_str(&format!("{name}: {value}\r\n"));
    }
    if let Some(payload) = body {
        if !has_content_type {
            request.push_str("Content-Type: application/json\r\n");
        }
        request.push_str(&format!("Content-Length: {}\r\n", payload.len()));
    }
    request.push_str("\r\n");
    let mut bytes = request.into_bytes();
    if let Some(payload) = body {
        bytes.extend_from_slice(payload);
    }
    stream.write_all(&bytes)?;
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw)?;
    let split = raw
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .ok_or("malformed HTTP response")?;
    let head = std::str::from_utf8(&raw[..split])?;
    let mut lines = head.split("\r\n");
    let status = lines
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|value| value.parse::<u16>().ok())
        .ok_or("missing HTTP status")?;
    let _ = lines;
    Ok(HttpResponse {
        status,
        body: raw[split + 4..].to_vec(),
    })
}

pub fn post_json(
    addr: SocketAddr,
    path: &str,
    headers: &[(&str, &str)],
    body: &Value,
) -> TestResult<HttpResponse> {
    let payload = serde_json::to_vec(body)?;
    send(addr, "POST", path, headers, Some(&payload))
}

pub struct RunningServer {
    child: Child,
    pub addr: SocketAddr,
    logs: LogBuffer,
    log_signal: LogSignal,
    readers: Vec<JoinHandle<()>>,
}

fn spawn_reader<R: Read + Send + 'static>(
    reader: R,
    logs: LogBuffer,
    log_signal: LogSignal,
    notify: mpsc::Sender<()>,
) -> JoinHandle<()> {
    thread::spawn(move || {
        for line in BufReader::new(reader).lines() {
            let Ok(line) = line else { break };
            if let Ok(mut collected) = logs.lock() {
                collected.push(line);
            }
            let (lock, condvar) = &*log_signal;
            let _guard = match lock.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            condvar.notify_all();
            let _ = notify.send(());
        }
        let (lock, condvar) = &*log_signal;
        let mut state = match lock.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        state.closed_streams += 1;
        condvar.notify_all();
    })
}

fn listening_address(logs: &[String]) -> Option<SocketAddr> {
    logs.iter().find_map(|line| {
        if !line.contains("jixia server listening") {
            return None;
        }
        let value: Value = serde_json::from_str(line).ok()?;
        value
            .get("fields")
            .and_then(|fields| fields.get("address"))
            .and_then(Value::as_str)
            .and_then(|address| address.parse::<SocketAddr>().ok())
    })
}

pub fn spawn_server(
    overrides: &[(&str, &str)],
    remove_bootstrap: bool,
) -> TestResult<RunningServer> {
    let mut command = Command::new(env!("CARGO_BIN_EXE_jixia-server"));
    command
        .env("JIXIA_SERVER_ADDR", "127.0.0.1:0")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if remove_bootstrap {
        for name in [
            "JIXIA_BOOTSTRAP_TENANT_SLUG",
            "JIXIA_BOOTSTRAP_ADMIN_EMAIL",
            "JIXIA_BOOTSTRAP_ADMIN_PASSWORD",
            "JIXIA_BOOTSTRAP_TENANT_NAME",
            "JIXIA_BOOTSTRAP_ADMIN_DISPLAY_NAME",
        ] {
            command.env_remove(name);
        }
    }
    for (name, value) in overrides {
        command.env(name, value);
    }
    let mut child = command.spawn()?;
    let stdout = child.stdout.take().ok_or("missing server stdout pipe")?;
    let stderr = child.stderr.take().ok_or("missing server stderr pipe")?;
    let logs: LogBuffer = Arc::new(Mutex::new(Vec::new()));
    let log_signal: LogSignal = Arc::new((Mutex::new(LogSignalState::default()), Condvar::new()));
    let (notify, receiver) = mpsc::channel();
    let readers = vec![
        spawn_reader(
            stdout,
            Arc::clone(&logs),
            Arc::clone(&log_signal),
            notify.clone(),
        ),
        spawn_reader(stderr, Arc::clone(&logs), log_signal.clone(), notify),
    ];
    let deadline = Instant::now() + Duration::from_secs(20);
    let addr = loop {
        if let Some(address) = logs
            .lock()
            .ok()
            .and_then(|collected| listening_address(&collected))
        {
            break address;
        }
        if let Some(status) = child.try_wait()? {
            for reader in readers {
                let _ = reader.join();
            }
            let text = logs
                .lock()
                .map(|collected| collected.join("\n"))
                .unwrap_or_default();
            return Err(
                format!("server exited before listening with status {status}: {text}").into(),
            );
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            let _ = child.kill();
            let _ = child.wait();
            return Err("timed out waiting for server listening log".into());
        }
        let _ = receiver.recv_timeout(remaining.min(Duration::from_millis(50)));
    };
    Ok(RunningServer {
        child,
        addr,
        logs,
        log_signal,
        readers,
    })
}

impl Drop for RunningServer {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn wait_for_matching_log_line<F>(
    logs: &LogBuffer,
    log_signal: &LogSignal,
    predicate: F,
    timeout: Duration,
) -> TestResult<String>
where
    F: Fn(&str) -> bool,
{
    let deadline = Instant::now() + timeout;
    let (lock, condvar) = &**log_signal;
    let mut signal = lock
        .lock()
        .map_err(|poisoned| format!("log signal lock poisoned: {poisoned}"))?;
    loop {
        {
            let collected = logs
                .lock()
                .map_err(|poisoned| format!("log buffer lock poisoned: {poisoned}"))?;
            if let Some(line) = collected.iter().find(|line| predicate(line)) {
                return Ok(line.clone());
            }
            if signal.closed_streams >= LOG_STREAM_COUNT {
                return Err(format!(
                    "server log streams closed at EOF before a matching line appeared; logs:\n{}",
                    collected.join("\n")
                )
                .into());
            }
        }
        let now = Instant::now();
        if now >= deadline {
            let collected = logs
                .lock()
                .map_err(|poisoned| format!("log buffer lock poisoned: {poisoned}"))?;
            return Err(format!(
                "timed out waiting for server log line; logs:\n{}",
                collected.join("\n")
            )
            .into());
        }
        let (new_signal, _) = condvar
            .wait_timeout(signal, deadline.saturating_duration_since(now))
            .map_err(|poisoned| format!("log signal wait poisoned: {poisoned}"))?;
        signal = new_signal;
    }
}

pub struct GracefulStop {
    pub logs: String,
    pub success: bool,
    pub code: Option<i32>,
}

impl RunningServer {
    pub fn logs_snapshot(&self) -> String {
        self.logs
            .lock()
            .map(|collected| collected.join("\n"))
            .unwrap_or_default()
    }

    pub fn wait_for_log_line<F>(&self, predicate: F, timeout: Duration) -> TestResult<String>
    where
        F: Fn(&str) -> bool,
    {
        wait_for_matching_log_line(&self.logs, &self.log_signal, predicate, timeout)
    }

    #[cfg(unix)]
    pub fn stop_graceful(mut self) -> TestResult<GracefulStop> {
        let pid = self.child.id().to_string();
        let kill_status = Command::new("kill").args(["-TERM", &pid]).status()?;
        if !kill_status.success() {
            let _ = self.child.kill();
            let _ = self.child.wait();
            for reader in std::mem::take(&mut self.readers) {
                let _ = reader.join();
            }
            return Err(format!("kill -TERM {pid} failed with status {kill_status}").into());
        }
        let deadline = Instant::now() + Duration::from_secs(20);
        let exit_status: ExitStatus = loop {
            if let Some(status) = self.child.try_wait()? {
                break status;
            }
            if Instant::now() >= deadline {
                let _ = self.child.kill();
                let _ = self.child.wait();
                for reader in std::mem::take(&mut self.readers) {
                    let _ = reader.join();
                }
                let text = self
                    .logs
                    .lock()
                    .map(|collected| collected.join("\n"))
                    .unwrap_or_default();
                return Err(format!("server did not exit after SIGTERM: {text}").into());
            }
            thread::sleep(Duration::from_millis(20));
        };
        for reader in std::mem::take(&mut self.readers) {
            let _ = reader.join();
        }
        let logs = self
            .logs
            .lock()
            .map(|collected| collected.join("\n"))
            .unwrap_or_default();
        Ok(GracefulStop {
            logs,
            success: exit_status.success(),
            code: exit_status.code(),
        })
    }

    #[cfg(not(unix))]
    pub fn stop_graceful(mut self) -> TestResult<GracefulStop> {
        let _ = self.child.kill();
        let exit_status = self.child.wait()?;
        for reader in std::mem::take(&mut self.readers) {
            let _ = reader.join();
        }
        let logs = self
            .logs
            .lock()
            .map(|collected| collected.join("\n"))
            .unwrap_or_default();
        Ok(GracefulStop {
            logs,
            success: exit_status.success(),
            code: exit_status.code(),
        })
    }

    pub fn stop(mut self) -> TestResult<String> {
        let _ = self.child.kill();
        let _ = self.child.wait();
        for reader in std::mem::take(&mut self.readers) {
            let _ = reader.join();
        }
        let text = self
            .logs
            .lock()
            .map(|collected| collected.join("\n"))
            .unwrap_or_default();
        Ok(text)
    }
}

#[cfg(test)]
mod tests {
    use super::{
        spawn_reader, unique_slug, unique_slug_with, wait_for_matching_log_line, LogBuffer,
        LogSignal, LogSignalState,
    };
    use std::io::Cursor;
    use std::sync::{mpsc, Arc, Condvar, Mutex};
    use std::thread::JoinHandle;
    use std::time::{Duration, Instant};

    fn spawn_cursor_readers(
        stdout: &[u8],
        stderr: &[u8],
    ) -> (LogBuffer, LogSignal, Vec<JoinHandle<()>>) {
        let logs: LogBuffer = Arc::new(Mutex::new(Vec::new()));
        let log_signal: LogSignal =
            Arc::new((Mutex::new(LogSignalState::default()), Condvar::new()));
        let (notify, _receiver) = mpsc::channel();
        let readers = vec![
            spawn_reader(
                Cursor::new(stdout.to_vec()),
                Arc::clone(&logs),
                Arc::clone(&log_signal),
                notify.clone(),
            ),
            spawn_reader(
                Cursor::new(stderr.to_vec()),
                Arc::clone(&logs),
                log_signal.clone(),
                notify,
            ),
        ];
        (logs, log_signal, readers)
    }

    fn join_readers(readers: Vec<JoinHandle<()>>) {
        for reader in readers {
            let _ = reader.join();
        }
    }

    #[test]
    fn wait_for_log_line_fails_fast_at_eof_without_match() {
        let (logs, log_signal, readers) = spawn_cursor_readers(b"", b"");
        let started = Instant::now();
        let result = wait_for_matching_log_line(
            &logs,
            &log_signal,
            |line| line.contains("never emitted"),
            Duration::from_secs(15),
        );
        let elapsed = started.elapsed();
        join_readers(readers);
        match result {
            Ok(line) => panic!("wait unexpectedly matched {line:?} at EOF"),
            Err(error) => {
                let message = error.to_string();
                assert!(
                    message.contains("closed") && message.contains("EOF"),
                    "EOF error must identify the closed streams: {message}"
                );
            }
        }
        assert!(
            elapsed < Duration::from_secs(2),
            "EOF must fail fast, waited {elapsed:?}"
        );
    }

    #[test]
    fn wait_for_log_line_returns_line_observed_before_eof() {
        let (logs, log_signal, readers) = spawn_cursor_readers(b"target line\n", b"");
        let result = wait_for_matching_log_line(
            &logs,
            &log_signal,
            |line| line == "target line",
            Duration::from_secs(15),
        );
        join_readers(readers);
        match result {
            Ok(line) => assert_eq!(line, "target line"),
            Err(error) => panic!("line observed before EOF must be returned: {error}"),
        }
    }

    #[test]
    fn wait_for_log_line_fails_fast_after_partial_output_at_eof() {
        let (logs, log_signal, readers) =
            spawn_cursor_readers(b"partial output without newline", b"");
        let started = Instant::now();
        let result = wait_for_matching_log_line(
            &logs,
            &log_signal,
            |line| line == "target line",
            Duration::from_secs(15),
        );
        let elapsed = started.elapsed();
        join_readers(readers);
        match result {
            Ok(line) => panic!("wait unexpectedly matched {line:?} after partial output"),
            Err(error) => {
                let message = error.to_string();
                assert!(
                    message.contains("closed") && message.contains("EOF"),
                    "EOF error must identify the closed streams: {message}"
                );
                assert!(
                    message.contains("partial output without newline"),
                    "EOF error must include collected partial output: {message}"
                );
            }
        }
        assert!(
            elapsed < Duration::from_secs(2),
            "EOF after partial output must fail fast, waited {elapsed:?}"
        );
    }

    fn assert_valid_slug(slug: &str) {
        assert!(!slug.is_empty(), "slug must not be empty");
        assert!(
            slug.len() <= 64,
            "slug must be at most 64 characters: {slug}"
        );
        for segment in slug.split('-') {
            assert!(
                !segment.is_empty(),
                "slug must not contain empty segments: {slug}"
            );
            assert!(
                segment
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit()),
                "slug segment must be lowercase alphanumeric: {slug}"
            );
        }
    }

    #[test]
    fn unique_slug_handles_seven_digit_pid_counter_and_long_prefix() {
        let prefix = "a".repeat(80);
        let slug = unique_slug_with(&prefix, 4_194_304, 99_999, 0x1234_5678);
        assert_valid_slug(&slug);
        assert_eq!(slug.len(), 64);
        assert!(slug.starts_with("aaaaaaaaaa"));
        assert_eq!(slug.matches('-').count(), 3);
        assert!(slug.ends_with("-400000-12345678-1869f"));

        let nested = unique_slug(&unique_slug(&prefix));
        assert_valid_slug(&nested);
        let empty = unique_slug_with("!!!", 4_194_304, 99_999, 0);
        assert_valid_slug(&empty);
        assert!(empty.starts_with("t-400000-00000000-1869f"));
        let uppercase = unique_slug_with("Mixed CASE__prefix", 16, 0, 1);
        assert_valid_slug(&uppercase);
        assert!(uppercase.starts_with("mixed-case-prefix-"));
    }
}
