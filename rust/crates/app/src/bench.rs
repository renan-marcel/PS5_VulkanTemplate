// SPDX-License-Identifier: GPL-3.0-or-later
//! Benchmarks: raw times of every frame, in files that other programs read.
//!
//! `benchmarks/NAME.json` has everything, and `benchmarks/NAME.csv` one row per
//! frame. Nothing is written while frames are measured. A value that could not be
//! measured is absent, never zero.
use crate::{
    Context, Error, Result,
    metrics::{Meter, PASSES, Summary, Timing},
    samples,
    settings::Console,
};
use alloc::{
    collections::BTreeMap,
    format,
    string::{String, ToString},
    vec::Vec,
};
use core::fmt::Write;
use serde::{Deserialize, Serialize};

/// Changes when a field changes its name, its unit or its meaning.
pub const SCHEMA: &str = "ps5vk-benchmark-2";

/// How long a benchmark is, in frames.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Protocol {
    /// Drawn first, and marked in the results.
    pub warmup: u32,
    /// Measured after that.
    pub frames: u32,
    /// How many times the sample is created and drawn like that.
    pub repeats: u32,
}

impl Protocol {
    pub const DEFAULT: Self = Self {
        warmup: 120,
        frames: 600,
        repeats: 3,
    };
    /// More would not fit in the memory of a results file.
    const MOST: u64 = 100_000;

    /// Read `WARMUP FRAMES REPEATS`, or nothing for the usual ones.
    pub fn parse(text: &str) -> Option<Self> {
        let mut words = text.split_whitespace();
        let Some(warmup) = words.next() else {
            return Some(Self::DEFAULT);
        };
        let mut next = || words.next()?.parse().ok().filter(|&n: &u32| n > 0);
        let protocol = Self {
            warmup: warmup.parse().ok()?,
            frames: next()?,
            repeats: next()?,
        };
        let total = (u64::from(protocol.warmup) + u64::from(protocol.frames))
            .checked_mul(protocol.repeats.into())?;
        (words.next().is_none() && total <= Self::MOST).then_some(protocol)
    }

    /// Frames each time.
    pub fn length(self) -> u32 {
        self.warmup + self.frames
    }
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct Program {
    version: String,
    /// Commit of the samples, if the build knew it.
    commit: Option<String>,
    /// Commit of the Vulkan layer.
    layer: Option<String>,
    system: String,
}

/// What the driver says about the GPU.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct Gpu {
    name: String,
    vendor: u32,
    device: u32,
    driver: u32,
    vulkan: [u32; 3],
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct PassInfo {
    name: String,
    width: u32,
    height: u32,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct Row {
    frame: u32,
    /// Whether it counts.
    measured: bool,
    /// Since the start of the frame before.
    interval_ns: Option<u64>,
    cpu_ns: u64,
    /// For the GPU and for an image of the display.
    wait_ns: u64,
    /// Handing the picture to the display. It may appear later.
    present_ns: u64,
    gpu_ns: Option<u64>,
    /// In the order of the passes.
    pass_ns: Option<Vec<u64>>,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct Middle {
    p50: u64,
    p95: u64,
    p99: u64,
    max: u64,
}

/// One time that a sample was created and drawn.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct Series {
    repetition: u32,
    /// What really ran, if the sample says so.
    mode: String,
    /// Reading files, uploads and pipelines.
    create_ns: u64,
    passes: Vec<PassInfo>,
    /// What the sample counted, with the unit in each name.
    counters: BTreeMap<String, u64>,
    memory_bytes: u64,
    memory_peak_bytes: u64,
    memory_allocations: u32,
    /// Of the measured frames, in nanoseconds.
    summary: BTreeMap<String, Option<Middle>>,
    frames: Vec<Row>,
}

/// The file about one sample.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct Document {
    schema: String,
    program: Program,
    gpu: Gpu,
    /// Only what the person who started the run said.
    console: Option<Console>,
    /// What the samples can use of the GPU, and what it lacks.
    capabilities: Vec<String>,
    missing: Vec<String>,
    screen: [u32; 2],
    /// The scene moves this much per frame, whatever the clock says.
    step_ns: u64,
    /// Random numbers depend on this, the pixel and the frame. Nothing changes it.
    seed: u32,
    protocol: Protocol,
    sample: String,
    /// What the sample was asked to show. Empty for its usual scene.
    load: String,
    /// Why there are no series.
    omitted: Option<String>,
    /// What ended it. A file is there from the start, so a crash leaves one.
    failure: Option<String>,
    /// Whether nobody ended it before.
    complete: bool,
    pub series: Vec<Series>,
}

/// Commit of the layer, from the workspace.
fn layer() -> Option<String> {
    let manifest = include_str!("../../../Cargo.toml");
    let line = manifest.lines().find(|l| l.starts_with("ps5-vulkan = "))?;
    Some(line.split_once("rev = \"")?.1.split_once('"')?.0.into())
}

/// Where the results of a sample are, below the program's folder.
pub fn path(sample: &str, load: &str, kind: &str) -> String {
    let dot = if load.is_empty() { "" } else { "." };
    format!("benchmarks/{sample}{dot}{load}.{kind}")
}

impl Document {
    pub fn new(
        context: &Context<'_>,
        protocol: Protocol,
        entry: &samples::Entry,
        load: &str,
        console: Option<&Console>,
    ) -> Self {
        let gpu = context.device.properties();
        let version = gpu.api_version;
        Self {
            schema: SCHEMA.into(),
            program: Program {
                version: env!("CARGO_PKG_VERSION").into(),
                commit: option_env!("SAMPLES_COMMIT").map(String::from),
                layer: layer(),
                system: match cfg!(target_os = "freebsd") {
                    true => "PS5",
                    false => "PC",
                }
                .into(),
            },
            gpu: Gpu {
                name: gpu
                    .device_name_as_c_str()
                    .map(|name| name.to_string_lossy().into())
                    .unwrap_or_default(),
                vendor: gpu.vendor_id,
                device: gpu.device_id,
                driver: gpu.driver_version,
                vulkan: [version >> 22 & 0x7f, version >> 12 & 0x3ff, version & 0xfff],
            },
            console: console.cloned(),
            capabilities: context
                .extras
                .present()
                .into_iter()
                .map(String::from)
                .collect(),
            missing: context
                .extras
                .missing()
                .into_iter()
                .map(String::from)
                .collect(),
            screen: [context.extent.width, context.extent.height],
            step_ns: 1_000_000_000 / 60,
            seed: 0,
            protocol,
            sample: entry.name.into(),
            load: load.into(),
            omitted: None,
            failure: None,
            complete: false,
            series: Vec::new(),
        }
    }

    /// Say why the sample did not run.
    pub fn omit(&mut self, reason: &str) {
        self.omitted = Some(reason.into());
    }

    /// Say what ended the measurements, or that nothing did.
    pub fn fail(&mut self, reason: Option<String>) {
        self.failure = reason;
    }

    /// Take the frames of a finished run.
    pub fn add(
        &mut self,
        context: &Context<'_>,
        meter: &Meter,
        create_ns: u64,
        mode: &str,
        counters: Vec<(&'static str, u64)>,
    ) {
        let warmup = self.protocol.warmup;
        let count = meter.passes.len().min(PASSES);
        let row = |timing: &Timing| Row {
            frame: timing.index,
            measured: timing.index >= warmup,
            interval_ns: timing.interval,
            cpu_ns: timing.cpu,
            wait_ns: timing.wait,
            present_ns: timing.present,
            gpu_ns: timing.gpu,
            pass_ns: timing.gpu.map(|_| timing.passes[..count].into()),
        };
        let middle = |s: Summary| Middle {
            p50: s.p50,
            p95: s.p95,
            p99: s.p99,
            max: s.most,
        };
        let memory = context.device.memory();
        self.series.push(Series {
            repetition: self.series.len() as u32,
            mode: mode.into(),
            create_ns,
            passes: (meter.passes[..count].iter())
                .map(|pass| PassInfo {
                    name: pass.name.into(),
                    width: pass.extent.width,
                    height: pass.extent.height,
                })
                .collect(),
            counters: counters
                .into_iter()
                .map(|(name, value)| (name.into(), value))
                .collect(),
            memory_bytes: memory.bytes,
            memory_peak_bytes: memory.peak,
            memory_allocations: memory.allocations,
            summary: (meter.summaries(warmup).into_iter())
                .map(|(name, summary)| (name.into(), summary.map(middle)))
                .collect(),
            frames: meter.series.iter().map(row).collect(),
        });
        self.complete = self.series.len() == self.protocol.repeats as usize;
    }

    fn json(&self) -> Result<Vec<u8>> {
        serde_json::to_vec(self).map_err(|_| Error::Data("benchmark results"))
    }

    /// One row per frame, with an empty cell for what is absent.
    fn csv(&self) -> String {
        let mut names: Vec<&str> = Vec::new();
        for pass in self.series.iter().flat_map(|s| &s.passes) {
            if !names.contains(&pass.name.as_str()) {
                names.push(&pass.name);
            }
        }
        let mut out = String::from(
            "sample,load,mode,repetition,frame,measured,interval_ns,cpu_ns,wait_ns,present_ns,gpu_ns",
        );
        for name in &names {
            // Writing to a string never fails.
            let _ = write!(out, ",{}", quoted(&format!("pass {name}_ns")));
        }
        out.push('\n');
        let cell = |value: Option<u64>| value.map(|v| v.to_string()).unwrap_or_default();
        let (sample, load) = (quoted(&self.sample), quoted(&self.load));
        for series in &self.series {
            let mode = quoted(&series.mode);
            for row in &series.frames {
                let _ = write!(
                    out,
                    "{},{},{},{},{},{},{},{},{},{},{}",
                    sample,
                    load,
                    mode,
                    series.repetition,
                    row.frame,
                    u8::from(row.measured),
                    cell(row.interval_ns),
                    row.cpu_ns,
                    row.wait_ns,
                    row.present_ns,
                    cell(row.gpu_ns),
                );
                for name in &names {
                    let at = series.passes.iter().position(|pass| pass.name == *name);
                    let time = at.and_then(|at| row.pass_ns.as_ref()?.get(at).copied());
                    let _ = write!(out, ",{}", cell(time));
                }
                out.push('\n');
            }
        }
        out
    }

    /// Write both files.
    pub fn save(&self, context: &Context<'_>) -> Result<()> {
        let files = [("json", self.json()?), ("csv", self.csv().into_bytes())];
        for (kind, bytes) in files {
            let path = path(&self.sample, &self.load, kind);
            if !context.platform.write(&path, &bytes) {
                return Err(Error::File(path));
            }
            context.platform.log(format_args!("saved {path}"));
        }
        Ok(())
    }
}

/// Text for one cell. Only what would end the cell needs quotes.
fn quoted(text: &str) -> String {
    match text.contains([',', '"', '\n']) {
        true => format!("\"{}\"", text.replace('"', "\"\"")),
        false => text.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec;

    #[test]
    fn protocols_are_parsed() {
        assert_eq!(Protocol::parse(""), Some(Protocol::DEFAULT));
        let short = Protocol {
            warmup: 0,
            frames: 4,
            repeats: 2,
        };
        assert_eq!(Protocol::parse(" 0 4  2 "), Some(short));
        for wrong in ["1", "1 2", "1 0 1", "1 1 0", "a 1 1", "1 2 3 4", "-1 2 3"] {
            assert_eq!(Protocol::parse(wrong), None, "{wrong}");
        }
        assert_eq!(Protocol::parse("0 4000000000 4000000000"), None);
        assert_eq!(Protocol::parse("1 100000 1"), None);
    }

    fn row(frame: u32, gpu: Option<u64>) -> Row {
        Row {
            frame,
            measured: frame > 0,
            interval_ns: (frame > 0).then_some(16_666_667),
            cpu_ns: 1_000_000 + u64::from(frame),
            wait_ns: 15,
            present_ns: 7,
            gpu_ns: gpu,
            pass_ns: gpu.map(|gpu| vec![gpu - 1, 1]),
        }
    }

    fn sample() -> Document {
        let pass = |name: &str| PassInfo {
            name: name.into(),
            width: 8,
            height: 4,
        };
        let series = |repetition, names: [&str; 2], frames| Series {
            repetition,
            mode: "slow".into(),
            create_ns: 5,
            passes: names.map(pass).into(),
            counters: [("draws".into(), 3)].into(),
            memory_bytes: 9,
            memory_peak_bytes: 10,
            memory_allocations: 1,
            summary: [("GPU".into(), None)].into(),
            frames,
        };
        Document {
            schema: SCHEMA.into(),
            program: Program {
                version: "1".into(),
                commit: None,
                layer: layer(),
                system: "PC".into(),
            },
            gpu: Gpu {
                name: "a \"b\"".into(),
                vendor: 1,
                device: 2,
                driver: 3,
                vulkan: [1, 3, 0],
            },
            console: None,
            capabilities: vec!["ray queries".into()],
            missing: Vec::new(),
            screen: [8, 4],
            step_ns: 16_666_666,
            seed: 0,
            protocol: Protocol::DEFAULT,
            sample: "one".into(),
            load: "low".into(),
            omitted: None,
            failure: Some("stopped".into()),
            complete: false,
            series: vec![
                series(0, ["a", "b"], vec![row(0, None), row(1, Some(50))]),
                series(1, ["b", "c"], vec![row(0, Some(60))]),
            ],
        }
    }

    #[test]
    fn a_comma_in_a_name_adds_no_column() {
        let mut document = sample();
        document.series.truncate(1);
        document.series[0].mode = "fast, \"small\"".into();
        document.series[0].passes[0].name = "a, over time".into();
        let csv = document.csv();
        let mut lines = csv.lines();
        let header = lines.next().unwrap();
        assert!(header.ends_with(",\"pass a, over time_ns\",pass b_ns"));
        assert!(lines.all(|line| line.starts_with("one,low,\"fast, \"\"small\"\"\",0,")));
    }

    #[test]
    fn both_files_come_back() {
        let document = sample();
        let json = document.json().unwrap();
        let back: Document = serde_json::from_slice(&json).unwrap();
        assert_eq!(back, document);
        // The rows of the table are those of the document.
        let csv = document.csv();
        let mut lines = csv.lines().map(|l| l.split(',').collect::<Vec<_>>());
        let header = lines.next().unwrap();
        assert_eq!(header[11..], ["pass a_ns", "pass b_ns", "pass c_ns"]);
        let mut rows = document
            .series
            .iter()
            .flat_map(|s| s.frames.iter().map(move |r| (s, r)));
        for cells in lines {
            let (series, row) = rows.next().unwrap();
            assert_eq!(cells.len(), header.len());
            assert_eq!(cells[..3], ["one", "low", "slow"]);
            let number = |at: usize| cells[at].parse::<u64>().ok();
            assert_eq!(number(3), Some(series.repetition.into()));
            assert_eq!(number(4), Some(row.frame.into()));
            assert_eq!(number(5), Some(row.measured.into()));
            assert_eq!(number(6), row.interval_ns);
            assert_eq!(number(7), Some(row.cpu_ns));
            assert_eq!(number(8), Some(row.wait_ns));
            assert_eq!(number(9), Some(row.present_ns));
            assert_eq!(number(10), row.gpu_ns);
            for (at, name) in ["a", "b", "c"].into_iter().enumerate() {
                let place = series.passes.iter().position(|p| p.name == name);
                let time = place.and_then(|p| Some(row.pass_ns.as_ref()?[p]));
                assert_eq!(number(11 + at), time, "{name}");
            }
        }
        assert!(rows.next().is_none());
    }

    #[test]
    fn the_layer_is_known() {
        assert_eq!(layer().map(|commit| commit.len()), Some(40));
    }
}
