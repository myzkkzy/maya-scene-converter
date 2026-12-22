//! Random damage to the fixtures: numbers, names and lines replaced, swapped,
//! removed or repeated, and bytes changed in a binary scene.
//!
//! The damage follows from a seed, so a failure is repeated with
//! `MSC_FUZZ_SEEDS=<seed>..<seed + 1>`. `MSC_FUZZ_SCENES` names a folder of
//! other scenes to damage (docs/testing.md). Failures are
//! grouped by their message; one seed of each kind is shown.

#[path = "common/attack.rs"]
#[allow(dead_code)]
mod attack;
#[path = "common/binary.rs"]
#[allow(dead_code)]
mod binary;
mod common;
#[path = "common/usda.rs"]
#[allow(dead_code)]
mod usda;

use std::collections::BTreeMap;
use std::io::Write;
use std::ops::Range;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use msc::{ConvertOptions, OutputFormat};

#[global_allocator]
static ALLOCATOR: attack::Limited = attack::Limited;

const SEEDS: &str = "MSC_FUZZ_SEEDS";
const SCENES: &str = "MSC_FUZZ_SCENES";
const CHILD: &str = "MSC_FUZZ_CHILD";
/// Most conversions take milliseconds, and a damaged frame range that is baked
/// up to the limit some 10 seconds without optimization.
const HANG: Duration = Duration::from_secs(90);

/// SplitMix64.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }

    fn pick<'a, T: ?Sized>(&mut self, list: &[&'a T]) -> &'a T {
        list[self.below(list.len())]
    }
}

const NUMBERS: [&str; 14] = [
    "0",
    "-1",
    "1",
    "2",
    "-0.5",
    "1e-320",
    "1e39",
    "1e300",
    "nan",
    "inf",
    "255",
    "65536",
    "4294967295",
    "9223372036854775807",
];

/// `text` with one to four pieces of damage.
fn damage(text: &str, random: &mut Random) -> String {
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    for _ in 0..=random.below(4) {
        let i = random.below(lines.len());
        let j = random.below(lines.len());
        match random.below(8) {
            0 => {
                lines.remove(i);
            }
            1 => lines.swap(i, j),
            2 => {
                let line = lines[i].clone();
                lines.insert(j, line);
            }
            3 => {
                let end = lines[i]
                    .char_indices()
                    .map(|(k, _)| k)
                    .nth(random.below(40));
                if let Some(end) = end {
                    lines[i].truncate(end);
                }
            }
            // A word becomes a number, or a word of another line.
            k => {
                let other: Vec<String> = lines[j].split(' ').map(str::to_string).collect();
                let mut words: Vec<String> = lines[i].split(' ').map(str::to_string).collect();
                let w = random.below(words.len());
                words[w] = if k < 6 {
                    random.pick(&NUMBERS).to_string()
                } else {
                    other[random.below(other.len())].clone()
                };
                lines[i] = words.join(" ");
            }
        }
        if lines.is_empty() {
            break;
        }
    }
    lines.join("\n")
}

/// `bytes` of a binary scene with one to six pieces of damage.
fn damage_bytes(bytes: &[u8], random: &mut Random) -> Vec<u8> {
    const WORDS: [u32; 8] = [
        0,
        1,
        0x7fff_ffff,
        0x8000_0000,
        0xffff_ffff,
        0x7ff0_0000,
        0x7fc0_0000,
        255,
    ];
    let mut bytes = bytes.to_vec();
    for _ in 0..=random.below(6) {
        let at = random.below(bytes.len());
        match random.below(8) {
            0 => bytes.truncate(at.max(1)),
            1 => {
                let end = (at + random.below(64)).min(bytes.len());
                bytes.drain(at..end);
            }
            2 => {
                let end = (at + random.below(64)).min(bytes.len());
                let copy = bytes[at..end].to_vec();
                bytes.splice(at..at, copy);
            }
            3 | 4 => {
                // Counts, sizes and numbers are aligned to 4 bytes.
                let at = at / 4 * 4;
                let word = WORDS[random.below(WORDS.len())].to_be_bytes();
                for (b, w) in bytes[at..].iter_mut().zip(word) {
                    *b = w;
                }
            }
            _ => bytes[at] = random.next() as u8,
        }
        if bytes.is_empty() {
            break;
        }
    }
    bytes
}

/// The scenes to damage: file name and content.
fn scenes() -> Vec<(String, Vec<u8>)> {
    let folder = std::env::var(SCENES).map_or_else(|_| common::fixtures_dir(), Into::into);
    let mut scenes: Vec<(String, Vec<u8>)> = common::find_scenes(&folder)
        .unwrap()
        .iter()
        .map(|p| {
            let name = p.file_name().unwrap().to_string_lossy().into_owned();
            (name, std::fs::read(p).unwrap())
        })
        .collect();
    let square = binary::square(&[0, 1, 2, 3 | binary::FACE_END]);
    scenes.push(("mesh.mb".into(), binary::mesh_scene(&square)));
    scenes.push(("skinned.mb".into(), binary::skinned_scene()));
    scenes
}

/// Converts the damaged scenes of `seeds`. A line `SEED n` comes before each
/// one, and `FAIL message` after a panic or a bad output.
#[test]
#[ignore = "run by the other tests in a child process"]
fn child() {
    let Ok(dir) = std::env::var(CHILD) else {
        return;
    };
    let seeds = seeds();
    let dir = Path::new(&dir);
    let scenes = scenes();
    let mut log = std::io::stderr();
    for seed in seeds {
        writeln!(log, "SEED {seed}").unwrap();
        let mut random = Random(seed);
        let (name, bytes) = &scenes[random.below(scenes.len())];
        let (input, bytes) = if name.ends_with(".mb") {
            (dir.join("fuzz.mb"), damage_bytes(bytes, &mut random))
        } else {
            let text = String::from_utf8_lossy(bytes);
            (dir.join("fuzz.ma"), damage(&text, &mut random).into_bytes())
        };
        std::fs::write(&input, bytes).unwrap();
        let usdz = random.below(8) == 0;
        let options = ConvertOptions {
            output: Some(dir.join(if usdz { "fuzz.usdz" } else { "fuzz.usda" })),
            format: if usdz {
                OutputFormat::Usdz
            } else {
                OutputFormat::Usda
            },
            skinning: random.below(8) > 0,
            copy_textures: random.below(4) == 0,
            ..ConvertOptions::default()
        };
        // Only the conversion counts, not the check of its output.
        attack::limit_memory(true);
        let result = catch_unwind(AssertUnwindSafe(|| msc::convert(&input, &options)));
        attack::limit_memory(false);
        // An error is a fine answer to a broken scene.
        if let Ok(Ok(_)) = result {
            writeln!(log, "OK").unwrap();
            if options.format == OutputFormat::Usdz {
                continue;
            }
            let text = std::fs::read_to_string(dir.join("fuzz.usda")).unwrap();
            if let Err(e) = usda::check(&text) {
                writeln!(log, "FAIL {e}").unwrap();
            }
        }
    }
    writeln!(log, "DONE").unwrap();
}

fn seeds() -> Range<u64> {
    let text = std::env::var(SEEDS).unwrap_or_else(|_| "0..600".into());
    let (a, b) = text.split_once("..").expect("MSC_FUZZ_SEEDS=first..end");
    a.parse().unwrap()..b.parse().unwrap()
}

/// Runs `seeds` in child processes, one after the other: a crash ends a
/// child, and the next one goes on after the seed that crashed. Returns the
/// failures by kind, and how many scenes were converted.
fn run(seeds: Range<u64>, dir: &Path) -> (BTreeMap<String, Vec<u64>>, usize) {
    std::fs::create_dir_all(dir).unwrap();
    // Referenced files are found by name.
    for (name, bytes) in scenes() {
        std::fs::write(dir.join(name), bytes).unwrap();
    }
    let mut failures: BTreeMap<String, Vec<u64>> = BTreeMap::new();
    let mut converted = 0;
    let mut next = seeds.start;
    while next < seeds.end {
        let log = dir.join("log.txt");
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "child", "--ignored", "--nocapture"])
            .env(CHILD, dir)
            .env(SEEDS, format!("{next}..{}", seeds.end))
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(&log).unwrap())
            .spawn()
            .unwrap();
        let (mut size, mut changed) = (0, Instant::now());
        let hung = loop {
            if child.try_wait().unwrap().is_some() {
                break false;
            }
            let now = std::fs::metadata(&log).unwrap().len();
            if now != size {
                (size, changed) = (now, Instant::now());
            } else if changed.elapsed() > HANG {
                child.kill().unwrap();
                child.wait().unwrap();
                break true;
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        let text = String::from_utf8_lossy(&std::fs::read(&log).unwrap()).into_owned();
        let mut seed = next;
        let mut done = false;
        for line in text.lines() {
            if let Some(s) = line.strip_prefix("SEED ") {
                seed = s.parse().unwrap();
            } else if line == "OK" {
                converted += 1;
            } else if line == "DONE" {
                done = true;
            } else if let Some(kind) = failure_kind(line) {
                failures.entry(kind).or_default().push(seed);
            }
        }
        if hung {
            failures
                .entry("does not end".into())
                .or_default()
                .push(seed);
        }
        assert!(text.contains("SEED "), "the child did not start: {text}");
        next = if done { seeds.end } else { seed + 1 };
    }
    (failures, converted)
}

/// The message of a failure without the parts that differ by scene.
fn failure_kind(line: &str) -> Option<String> {
    if let Some(e) = line.strip_prefix("FAIL ") {
        let e = e.rsplit_once(": ").map_or(e, |(_, message)| message);
        return Some(format!("bad output: {e}"));
    }
    if let Some((_, at)) = line.split_once(" panicked at ") {
        return Some(format!("panic at {at}"));
    }
    if line.contains("has overflowed its stack") {
        return Some("stack overflow".into());
    }
    line.starts_with("memory allocation of")
        .then(|| "out of memory".into())
}

#[test]
fn damaged_scenes_end_well() {
    let seeds = seeds();
    let jobs = 4;
    let step = (seeds.end - seeds.start).div_ceil(jobs).max(1);
    let threads: Vec<_> = (0..jobs)
        .map(|job| {
            let first = (seeds.start + job * step).min(seeds.end);
            let range = first..(first + step).min(seeds.end);
            let dir = common::out_dir().join("fuzz").join(first.to_string());
            std::thread::spawn(move || run(range, &dir))
        })
        .collect();
    let mut failures: BTreeMap<String, Vec<u64>> = BTreeMap::new();
    let mut converted = 0;
    for thread in threads {
        let (kinds, count) = thread.join().unwrap();
        converted += count;
        for (kind, seeds) in kinds {
            failures.entry(kind).or_default().extend(seeds);
        }
    }
    let report: Vec<String> = failures
        .iter()
        .map(|(kind, seeds)| format!("{} x {kind} (seed {})", seeds.len(), seeds[0]))
        .collect();
    let total = seeds.end - seeds.start;
    println!("{converted} of {total} damaged scenes were converted");
    assert!(report.is_empty(), "\n{}", report.join("\n"));
}
