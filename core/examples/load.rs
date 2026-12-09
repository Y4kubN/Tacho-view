//! Manual check against real files: cargo run --example load -- <folder> <path-to-dddparser>
use std::io::Write;
use std::process::{Command, Stdio};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (dir, parser) = (&args[1], &args[2]);
    let data = tacho_core::load_folder(std::path::Path::new(dir), |bytes, vu| {
        let mut child = Command::new(parser)
            .arg(if vu { "-vu" } else { "-card" })
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| e.to_string())?;
        child.stdin.take().unwrap().write_all(bytes).map_err(|e| e.to_string())?;
        let out = child.wait_with_output().map_err(|e| e.to_string())?;
        serde_json::from_slice(&out.stdout).map_err(|e| e.to_string())
    });
    // no card numbers in the output: it is personal data
    for (i, d) in data.drivers.iter().enumerate() {
        let driving: u32 = d.days.iter().flat_map(|x| &x.segments).filter(|s| s.activity == "driving").map(|s| (s.end_min - s.start_min) as u32).sum();
        println!(
            "driver #{} files={} days={} first={} last={} vehicles={} driving_h={} violations={:?}",
            i + 1,
            d.files.len(),
            d.days.len(),
            d.days.first().map(|x| x.date.as_str()).unwrap_or(""),
            d.days.last().map(|x| x.date.as_str()).unwrap_or(""),
            d.vehicles.len(),
            driving / 60,
            d.violations
        );
    }
    for v in &data.vehicles {
        println!("vehicle {} files={} days={} events={} calibrations={} sessions={}", v.registration, v.files.len(), v.days.len(), v.events.len(), v.calibrations.len(), v.days.iter().map(|d| d.sessions.len()).sum::<usize>());
    }
    println!("errors: {:?}", data.errors);
    // optional 3rd arg: write the result for browser-only UI work (public/dev-data.json, git-ignored)
    if let Some(out) = args.get(3) {
        std::fs::write(out, serde_json::to_vec(&data).unwrap()).unwrap();
    }
}
