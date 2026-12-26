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
//! cargo run -p zk-core --example dump_device -- 172.16.18.11 --user 08121016 --from 2026-12-01 --to 2026-12-15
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
    user: Option<String>,
    from: Option<String>,
    to: Option<String>,
}

const USAGE: &str = "usage: dump_device <ip> [--port N] [--password N] [--limit N] [--udp] [--verbose] [--user ID] [--from YYYY-MM-DD] [--to YYYY-MM-DD]";

fn normalize_bound(raw: &str, end_of_day: bool) -> String {
    let trimmed = raw.trim();
    if trimmed.len() == 10 {
        let suffix = if end_of_day { " 23:59:59" } else { " 00:00:00" };
        format!("{trimmed}{suffix}")
    } else {
        trimmed.replace('T', " ")
    }
}

fn parse_args() -> Result<Args, String> {
    let mut args = Args {
        ip: String::new(),
        port: 4370,
        password: 0,
        force_udp: false,
        limit: 20,
        verbose: false,
        user: None,
        from: None,
        to: None,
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
            "--user" => {
                let value = iter.next().ok_or("--user needs a value")?;
                args.user = Some(value);
            }
            "--from" => {
                let value = iter.next().ok_or("--from needs a value")?;
                args.from = Some(value);
            }
            "--to" => {
                let value = iter.next().ok_or("--to needs a value")?;
                args.to = Some(value);
            }
            "--udp" => args.force_udp = true,
            "--verbose" => args.verbose = true,
            "-h" | "--help" => {
                return Err(USAGE.to_string());
            }
            other if args.ip.is_empty() && !other.starts_with('-') => {
                args.ip = other.to_string();
            }
            other => return Err(format!("unexpected argument: {other}")),
        }
    }
    if args.ip.is_empty() {
        return Err(USAGE.to_string());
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
    let filtered_mode = args.user.is_some() || args.from.is_some() || args.to.is_some();
    if !filtered_mode {
        println!(
            "== dump_device {}:{} (udp={}, limit={}) ==",
            args.ip, args.port, args.force_udp, args.limit
        );
    }
    let mut zk = Zk::builder(args.ip.clone())
        .port(args.port)
        .timeout(Duration::from_secs(10))
        .password(args.password)
        .omit_ping(true)
        .force_udp(args.force_udp)
        .verbose(args.verbose)
        .build();
    zk.connect()?;

    let (expected_records, users, records) = if filtered_mode {
        let expected_records = zk.read_sizes().ok().map(|s| s.records);
        let users = zk.get_users()?;
        let records = zk.get_attendance()?;
        let expected_label = expected_records
            .map(|n| n.to_string())
            .unwrap_or_else(|| "?".to_string());
        println!(
            "== {}:{} | sizes.records={expected_label} | returned={} ==",
            args.ip,
            args.port,
            records.len()
        );
        if let Some(exp) = expected_records {
            if exp as usize != records.len() {
                println!(
                    "WARNING: sizes.records={exp} != get_attendance.len()={}",
                    records.len()
                );
            }
        }
        (expected_records, users, records)
    } else {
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
        let expected_records = match zk.read_sizes() {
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
                Some(s.records)
            }
            Err(err) => {
                println!("<error: {err}>");
                None
            }
        };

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
        if let Some(exp) = expected_records {
            if exp as usize != records.len() {
                println!(
                    "WARNING: sizes.records={exp} != get_attendance.len()={}",
                    records.len()
                );
            }
        }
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
        (expected_records, users, records)
    };
    let _ = expected_records;

    let directory = UserDirectory::from_entries(
        users
            .iter()
            .map(|u| (u.uid as u32, u.user_id.as_str(), u.name.as_str())),
    );
    if !filtered_mode {
        println!("\n-- resolution simulation (zk_core::UserDirectory) --");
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
    }

    if filtered_mode {
        let from_bound = args.from.as_deref().map(|v| normalize_bound(v, false));
        let to_bound = args.to.as_deref().map(|v| normalize_bound(v, true));
        println!(
            "\n-- filtered attendance (user={}, from={}, to={}) --",
            args.user.as_deref().unwrap_or("*"),
            from_bound.as_deref().unwrap_or("*"),
            to_bound.as_deref().unwrap_or("*")
        );

        let mut matched_uids: BTreeSet<u32> = BTreeSet::new();
        let target_pair = args.user.as_deref().map(|u| {
            let trimmed = u.trim();
            let stripped = trimmed.trim_start_matches('0');
            (trimmed, stripped)
        });
        if let Some((target, target_stripped)) = target_pair {
            let mut found_users = 0usize;
            for u in &users {
                let uid_str = u.user_id.trim();
                let is_match = uid_str == target
                    || (!target_stripped.is_empty()
                        && uid_str.trim_start_matches('0') == target_stripped)
                    || u.uid.to_string() == target;
                if is_match {
                    found_users += 1;
                    matched_uids.insert(u.uid as u32);
                    println!(
                        "directory match: uid={} user_id={:?} name={:?} card={} privilege={} group_id={:?}",
                        u.uid, u.user_id, u.name, u.card, u.privilege, u.group_id
                    );
                }
            }
            if found_users == 0 {
                println!("directory match: <none>");
            }
        }

        let mut matched: Vec<(String, &str, String, String, u32, u8, u8)> = Vec::new();
        for record in &records {
            let ts = record.timestamp.format("%Y-%m-%d %H:%M:%S").to_string();
            if let Some(ref fb) = from_bound {
                if ts.as_str() < fb.as_str() {
                    continue;
                }
            }
            if let Some(ref tb) = to_bound {
                if ts.as_str() > tb.as_str() {
                    continue;
                }
            }
            let (resolved, name) = directory.resolve(&record.user_id);
            if let Some((target, target_stripped)) = target_pair {
                let raw_trimmed = record.user_id.trim();
                let res_trimmed = resolved.trim();
                let user_ok = raw_trimmed == target
                    || res_trimmed == target
                    || (!target_stripped.is_empty()
                        && (raw_trimmed.trim_start_matches('0') == target_stripped
                            || res_trimmed.trim_start_matches('0') == target_stripped))
                    || matched_uids.contains(&record.uid)
                    || raw_trimmed
                        .parse::<u32>()
                        .ok()
                        .is_some_and(|u| matched_uids.contains(&u));
                if !user_ok {
                    continue;
                }
            }
            matched.push((
                ts,
                record.user_id.as_str(),
                resolved,
                name,
                record.uid,
                record.status,
                record.punch,
            ));
        }

        matched.sort_by(|a, b| a.0.cmp(&b.0));
        println!("matched records: {}", matched.len());
        let show_count = if args.user.is_some() {
            matched.len()
        } else {
            matched.len().min(args.limit)
        };
        for (ts, raw_id, resolved, name, uid, status, punch) in matched.iter().take(show_count) {
            println!(
                "  {ts} | raw={raw_id:?} -> resolved={resolved:?} (name={name:?}) | uid={uid} | status={status} punch={punch}"
            );
        }
        if show_count < matched.len() {
            println!(
                "  ... ({} more omitted; pass --limit N to see more)",
                matched.len() - show_count
            );
        }

        if args.user.is_some() && !matched.is_empty() {
            let mut per_day: BTreeMap<&str, (usize, &str, &str)> = BTreeMap::new();
            for (ts, ..) in &matched {
                let day = &ts[..10];
                per_day
                    .entry(day)
                    .and_modify(|(count, first, last)| {
                        *count += 1;
                        if ts.as_str() < *first {
                            *first = ts.as_str();
                        }
                        if ts.as_str() > *last {
                            *last = ts.as_str();
                        }
                    })
                    .or_insert((1, ts.as_str(), ts.as_str()));
            }
            println!("per-day summary ({} days):", per_day.len());
            for (day, (count, first, last)) in per_day {
                println!("  {day}: {count} punches ({first} .. {last})");
            }
        }
    }

    let _ = zk.disconnect();
    if !filtered_mode {
        println!("\n== done ==");
    }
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
