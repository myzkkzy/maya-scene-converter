//! Runs conversions of hostile scenes in a child process, so that a stack
//! overflow, an endless loop or a huge allocation fails one test instead of
//! the whole run (or the computer).
//!
//! The child is this test binary itself, started again for the single test
//! [`child`]. Its allocator refuses to go over [`MEMORY_LIMIT`].

use std::alloc::{GlobalAlloc, Layout, System};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use msc::ConvertOptions;

const MEMORY_LIMIT: usize = 1 << 30;
/// Far more than any of the scenes needs, also on a slow computer.
const TIME_LIMIT: Duration = Duration::from_secs(120);
const INPUT: &str = "MSC_ATTACK_INPUT";
const OUTPUT: &str = "MSC_ATTACK_OUTPUT";
const FRAMES: &str = "MSC_ATTACK_FRAMES";

/// The system allocator with a limit on the memory in use.
pub struct Limited;

static LIMITED: AtomicBool = AtomicBool::new(false);
static USED: AtomicUsize = AtomicUsize::new(0);

// SAFETY: forwards to `System`; refusing an allocation with null is allowed.
unsafe impl GlobalAlloc for Limited {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let used = USED.fetch_add(layout.size(), Ordering::Relaxed);
        if LIMITED.load(Ordering::Relaxed) && used + layout.size() > MEMORY_LIMIT {
            USED.fetch_sub(layout.size(), Ordering::Relaxed);
            return std::ptr::null_mut();
        }
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        USED.fetch_sub(layout.size(), Ordering::Relaxed);
        unsafe { System.dealloc(ptr, layout) }
    }
}

/// Turns the limit on or off for this process.
pub fn limit_memory(on: bool) {
    LIMITED.store(on, Ordering::Relaxed);
}

/// What a conversion that ended normally gave.
#[derive(Debug)]
pub struct Outcome {
    /// The output text, or the error message.
    pub result: Result<String, String>,
    pub warnings: Vec<String>,
}

impl Outcome {
    pub fn warned(&self, text: &str) -> bool {
        self.warnings.iter().any(|w| w.contains(text))
    }
}

/// `out/adversarial/<name>/`, emptied.
pub fn work_dir(name: &str) -> PathBuf {
    let dir = crate::common::out_dir().join("adversarial").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Converts the scene `input` in a child process. `Err` says how it failed
/// to end normally: a panic, a crash or no end within the time limit.
pub fn run(input: &Path, frames: Option<&str>) -> Result<Outcome, String> {
    let output = input.with_extension("usda");
    let log = input.with_extension("log");
    let mut child = Command::new(std::env::current_exe().unwrap());
    child
        .args(["--exact", "child", "--ignored", "--nocapture"])
        .env(INPUT, input)
        .env(OUTPUT, &output)
        .env_remove(FRAMES)
        .stdout(Stdio::null())
        .stderr(std::fs::File::create(&log).unwrap());
    if let Some(frames) = frames {
        child.env(FRAMES, frames);
    }
    let mut child = child.spawn().unwrap();
    let start = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if start.elapsed() > TIME_LIMIT {
            child.kill().unwrap();
            child.wait().unwrap();
            return Err(format!("no end after {} s", TIME_LIMIT.as_secs()));
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    let stderr = String::from_utf8_lossy(&std::fs::read(&log).unwrap()).into_owned();
    if !status.success() {
        let first: Vec<&str> = stderr.lines().filter(|l| !l.is_empty()).take(3).collect();
        return Err(format!("crash ({status}): {}", first.join(" / ")));
    }
    let lines = |prefix: &str| -> Vec<String> {
        stderr
            .lines()
            .filter_map(|l| l.strip_prefix(prefix))
            .map(str::to_string)
            .collect()
    };
    Ok(Outcome {
        result: match lines("ERROR ").first() {
            Some(e) => Err(e.clone()),
            None => Ok(std::fs::read_to_string(&output).unwrap()),
        },
        warnings: lines("WARN "),
    })
}

/// The body of the child process; does nothing in a normal test run.
pub fn child() {
    let (Some(input), Some(output)) = (std::env::var_os(INPUT), std::env::var_os(OUTPUT)) else {
        return;
    };
    limit_memory(true);
    let options = ConvertOptions {
        output: Some(output.into()),
        frame_range: std::env::var(FRAMES).ok().map(|f| f.parse().unwrap()),
        ..ConvertOptions::default()
    };
    match msc::convert(Path::new(&input), &options) {
        Ok(report) => {
            for w in report.warnings {
                eprintln!("WARN {}", w.escape_debug());
            }
        }
        Err(e) => eprintln!("ERROR {}", e.to_string().escape_debug()),
    }
}
