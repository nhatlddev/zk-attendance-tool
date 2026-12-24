//! Diagnostic dump for one ZKTeco device: connect directly, print what
//! the `zkteco` crate actually returns, and simulate the directory
//! resolution zk-core applies to attendance records.
//!
//! Use it when a device produces unexpected employee codes (e.g. the
//! ABS880 3-digit codes) and you need evidence of whether the user
//! directory, the attendance records, or the resolution step is at
//! fault. Output is plain text, designed to be pasted into a bug
//! report. User passwords are never printed.
//!
//! ```text
//! cargo run -p zk-core --example dump_device -- 172.16.18.11
//! cargo run -p zk-core --example dump_device -- 172.16.18.11 --port 4370 --password 0 --limit 20
//! cargo run -p zk-core --example dump_device -- 172.16.18.11 --udp --verbose
//! ```

use std::collections::{BTreeMap, BTreeSet};
use std::process::ExitCode;
use std::time::Duration;

use zk_core::UserDirectory;
use zkteco::Zk;

struct Args {
    ip: String,
    port: u16,
    password: u32,
    force_udp: bool,
    limit: usize,
    verbose: bool,
}

fn parse_args() -> Result<Args, String> {
    let mut args = Args {
        ip: String::new(),
        port: 4370,
        password: 0,
        force_udp: false,
        limit: 20,
        verbose: false,
    };
    let mut iter = std::env::args().skip(1);
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--port" => {
                let value = iter.next().ok_or("--port needs a value")?;
                args.port = value.parse().map_err(|_| format!("bad --port: {value}"))?;
            }
            "--password" => {
                let value = iter.next().ok_or("--password needs a value")?;
                args.password = value
                    .parse()
                    .map_err(|_| format!("bad --password: {value}"))?;
            }
            "--limit" => {
                let value = iter.next().ok_or("--limit needs a value")?;
                args.limit = value.parse().map_err(|_| format!("bad --limit: {value}"))?;
            }
            "--udp" => args.force_udp = true,
            "--verbose" => args.verbose = true,
            "-h" | "--help" => {
                return Err(
                    "usage: dump_device <ip> [--port N] [--password N] [--limit N] [--udp] [--verbose]"
                        .to_string(),
                );
            }
            other if args.ip.is_empty() && !other.starts_with('-') => {
                args.ip = other.to_string();
            }
            other => return Err(format!("unexpected argument: {other}")),
        }
    }
    if args.ip.is_empty() {
        return Err(
            "usage: dump_device <ip> [--port N] [--password N] [--limit N] [--udp] [--verbose]"
                .to_string(),
        );
    }
    Ok(args)
}

/// Length histogram plus the code-shape buckets that matter for the
/// employee-code rules (numeric <6 = anomaly, 6-7 = pad candidates,
/// 8 = full code, anything else).
fn print_id_histogram(label: &str, ids: impl Iterator<Item = String>) {
    let mut by_len: BTreeMap<usize, usize> = BTreeMap::new();
    let (mut numeric_short, mut numeric_6_7, mut numeric_8, mut other) = (0, 0, 0, 0);
    let mut total = 0usize;
    for id in ids {
        total += 1;
        *by_len.entry(id.chars().count()).or_default() += 1;
        let numeric = !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit());
        match (numeric, id.len()) {
            (true, 0..=5) => numeric_short += 1,
            (true, 6..=7) => numeric_6_7 += 1,
            (true, 8) => numeric_8 += 1,
            _ => other += 1,
        }
    }
    println!("{label}: {total} ids");
    for (len, count) in &by_len {
        println!("  length {len}: {count}");
    }
    println!(
        "  numeric <6 digits: {numeric_short}, numeric 6-7: {numeric_6_7}, \
         numeric 8: {numeric_8}, other/alphanumeric: {other}"
    );
}

fn show<T: std::fmt::Display>(label: &str, result: zkteco::ZkResult<T>) {
    match result {
        Ok(value) => println!("{label}: {value}"),
        Err(err) => println!("{label}: <error: {err}>"),
    }
}

fn run(args: &Args) -> Result<(), Box<dyn std::error::Error>> {
    println!(
        "== dump_device {}:{} (udp={}, limit={}) ==",
        args.ip, args.port, args.force_udp, args.limit
    );
    let mut zk = Zk::builder(args.ip.clone())
        .port(args.port)
        .timeout(Duration::from_secs(10))
        .password(args.password)
        .omit_ping(true)
        .force_udp(args.force_udp)
        .verbose(args.verbose)
        .build();
    zk.connect()?;
    println!("connected");

    println!("\n-- device info --");
    show("device_name", zk.get_device_name());
    show("platform", zk.get_platform());
    show("firmware", zk.get_firmware_version());
    show("serial", zk.get_serialnumber());
    show("mac", zk.get_mac());
    show("pin_width", zk.get_pin_width());
    show("fp_version", zk.get_fp_version());
    match zk.get_face_version() {
        Ok(Some(v)) => println!("face_version: {v}"),
        Ok(None) => println!("face_version: <none>"),
        Err(err) => println!("face_version: <error: {err}>"),
    }
    match zk.get_network_params() {
        Ok(net) => println!(
            "network: ip={} mask={} gateway={}",
            net.ip, net.mask, net.gateway
        ),
        Err(err) => println!("network: <error: {err}>"),
    }
    show("device_time", zk.get_time());

    println!("\n-- sizes --");
    match zk.read_sizes() {
        Ok(s) => {
            println!(
                "users={} records={} fingers={} faces={} cards={}",
                s.users, s.records, s.fingers, s.faces, s.cards
            );
            println!(
                "capacity: users={} records={} fingers={} faces={}",
                s.users_cap, s.rec_cap, s.fingers_cap, s.faces_cap
            );
            println!(
                "available: users={} records={} fingers={}",
                s.users_available, s.records_available, s.fingers_available
            );
        }
        Err(err) => println!("<error: {err}>"),
    }

    println!("\n-- users (get_users) --");
    let users = zk.get_users()?;
    println!("total users returned: {}", users.len());
    for user in users.iter().take(args.limit) {
        // Never print the password itself, only whether one is set.
        println!(
            "uid={} user_id={:?} name={:?} card={} privilege={} group_id={:?} password_set={}",
            user.uid,
            user.user_id,
            user.name,
            user.card,
            user.privilege,
            user.group_id,
            !user.password.is_empty()
        );
    }
    print_id_histogram(
        "user_id histogram (directory)",
        users.iter().map(|u| u.user_id.clone()),
    );
    let uid_min = users.iter().map(|u| u.uid).min();
    let uid_max = users.iter().map(|u| u.uid).max();
    println!("uid range: {uid_min:?}..={uid_max:?}");

    println!("\n-- attendance (get_attendance, raw) --");
    let records = zk.get_attendance()?;
    println!("total records returned: {}", records.len());
    for record in records.iter().take(args.limit) {
        println!(
            "user_id={:?} uid={} timestamp={} status={} punch={}",
            record.user_id,
            record.uid,
            record.timestamp.format("%Y-%m-%d %H:%M:%S"),
            record.status,
            record.punch
        );
    }
    print_id_histogram(
        "user_id histogram (attendance, all records)",
        records.iter().map(|r| r.user_id.clone()),
    );

    println!("\n-- resolution simulation (zk_core::UserDirectory) --");
    let directory = UserDirectory::from_entries(
        users
            .iter()
            .map(|u| (u.uid as u32, u.user_id.as_str(), u.name.as_str())),
    );
    let known_ids: BTreeSet<&str> = users.iter().map(|u| u.user_id.as_str()).collect();
    let (mut exact, mut via_uid, mut unmatched) = (0usize, 0usize, 0usize);
    let mut examples: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for record in &records {
        let (resolved, name) = directory.resolve(&record.user_id);
        let category = if known_ids.contains(record.user_id.as_str()) {
            exact += 1;
            "exact"
        } else if resolved != record.user_id {
            via_uid += 1;
            "uid-mapped"
        } else {
            unmatched += 1;
            "unmatched"
        };
        let bucket = examples.entry(category).or_default();
        if bucket.len() < 10 {
            bucket.push(format!(
                "{:?} -> {:?} (name={:?}, uid_field={}, {})",
                record.user_id,
                resolved,
                name,
                record.uid,
                record.timestamp.format("%Y-%m-%d %H:%M:%S")
            ));
        }
    }
    println!(
        "exact match: {exact}, uid-mapped: {via_uid}, unmatched: {unmatched} (of {})",
        records.len()
    );
    for category in ["exact", "uid-mapped", "unmatched"] {
        if let Some(bucket) = examples.get(category) {
            println!("examples [{category}]:");
            for line in bucket {
                println!("  {line}");
            }
        }
    }

    let _ = zk.disconnect();
    println!("\n== done ==");
    Ok(())
}

fn main() -> ExitCode {
    match parse_args() {
        Ok(args) => match run(&args) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("dump_device failed: {err}");
                ExitCode::FAILURE
            }
        },
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}
