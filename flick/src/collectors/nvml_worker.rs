use crate::collectors::gpu_nvml::{NvmlCollector, NvmlSample};
use crate::collectors::job::ChildJob;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

/// Same-executable isolated NVML worker client (`flick.exe --nvml-worker`).
/// Assigned to a kill-on-close Windows Job Object so it can never become orphaned.
pub struct NvmlWorkerClient {
    _job: Option<ChildJob>,
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    line: String,
}

impl NvmlWorkerClient {
    pub fn spawn() -> Result<Self, String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let mut cmd = Command::new(exe);
        cmd.arg("--nvml-worker")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        let job = ChildJob::new_kill_on_close();
        let mut child = cmd.spawn().map_err(|e| format!("spawn worker: {e}"))?;
        if let Some(j) = &job {
            let _ = j.assign(&child);
        }
        let stdin = child.stdin.take().ok_or("missing worker stdin")?;
        let stdout = BufReader::new(child.stdout.take().ok_or("missing worker stdout")?);
        let mut client = Self {
            _job: job,
            child,
            stdin,
            stdout,
            line: String::with_capacity(96),
        };
        // Expect `READY` or `ERR` line.
        client.line.clear();
        let n = client
            .stdout
            .read_line(&mut client.line)
            .map_err(|e| format!("worker handshake: {e}"))?;
        if n == 0 || !client.line.starts_with("READY") {
            return Err(format!("worker init failed: {}", client.line.trim()));
        }
        Ok(client)
    }

    pub fn poll(&mut self) -> Option<NvmlSample> {
        if self.stdin.write_all(b"P\n").is_err() || self.stdin.flush().is_err() {
            return None;
        }
        self.line.clear();
        let n = self.stdout.read_line(&mut self.line).ok()?;
        if n == 0 {
            return None;
        }
        let mut parts = self.line.trim().split(',');
        let gpu_pct = parse_opt_f32(parts.next()?);
        let gpu_temp_c = parse_opt_u32(parts.next()?);
        let gpu_power_w = parse_opt_f32(parts.next()?);
        let gpu_clock_mhz = parse_opt_u32(parts.next()?);
        let vram_used_gb = parse_opt_f32(parts.next()?);
        let vram_total_gb = parse_opt_f32(parts.next()?);
        Some(NvmlSample {
            gpu_pct,
            gpu_temp_c,
            gpu_power_w,
            gpu_clock_mhz,
            vram_used_gb,
            vram_total_gb,
        })
    }
}

impl Drop for NvmlWorkerClient {
    fn drop(&mut self) {
        let _ = self.stdin.write_all(b"Q\n");
        let _ = self.stdin.flush();
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn parse_opt_f32(s: &str) -> Option<f32> {
    if s.is_empty() || s == "-" {
        None
    } else {
        s.parse().ok()
    }
}

fn parse_opt_u32(s: &str) -> Option<u32> {
    if s.is_empty() || s == "-" {
        None
    } else {
        s.parse().ok()
    }
}

/// Entry point when invoked as `flick.exe --nvml-worker`.
/// Exits immediately on `Q` or parent stdin EOF (zero orphan risk).
pub fn run_worker_main() {
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    let collector = match NvmlCollector::try_init() {
        Ok(c) => {
            let _ = writeln!(out, "READY");
            let _ = out.flush();
            c
        }
        Err(e) => {
            let _ = writeln!(out, "ERR:{e}");
            let _ = out.flush();
            return;
        }
    };

    let stdin = std::io::stdin();
    let mut line = String::with_capacity(16);
    loop {
        line.clear();
        match stdin.read_line(&mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) => {
                if line.starts_with('Q') {
                    break;
                }
                let s = collector.poll();
                let _ = writeln!(
                    out,
                    "{},{},{},{},{},{}",
                    s.gpu_pct
                        .map(|v| format!("{v:.1}"))
                        .unwrap_or_else(|| "-".into()),
                    s.gpu_temp_c
                        .map(|v| v.to_string())
                        .unwrap_or_else(|| "-".into()),
                    s.gpu_power_w
                        .map(|v| format!("{v:.1}"))
                        .unwrap_or_else(|| "-".into()),
                    s.gpu_clock_mhz
                        .map(|v| v.to_string())
                        .unwrap_or_else(|| "-".into()),
                    s.vram_used_gb
                        .map(|v| format!("{v:.2}"))
                        .unwrap_or_else(|| "-".into()),
                    s.vram_total_gb
                        .map(|v| format!("{v:.2}"))
                        .unwrap_or_else(|| "-".into()),
                );
                if out.flush().is_err() {
                    break;
                }
            }
        }
    }
}
