//! Tables and short labels shared by the commands.

use super::*;

pub(super) fn status_str(s: TransferStatus) -> String {
    serde_json::to_value(s)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_else(|| format!("{s:?}"))
}

/// The other side's name as the record has it.
pub(super) fn peer_name(rec: &TransferRecord) -> String {
    rec.peer
        .as_ref()
        .and_then(|p| p.name.clone())
        .unwrap_or_else(|| "the device".into())
}

/// Ids as the tables show them; any unique prefix resolves back.
pub(super) fn short_id(id: &str) -> &str {
    id.get(..8).unwrap_or(id)
}

/// `90` -> "2 min", `3599` -> "1 h" (rounded to the minute).
pub(super) fn format_duration(secs: u64) -> String {
    if secs < 60 {
        return format!("{secs} s");
    }
    let mins = (secs + 30) / 60;
    match (mins / 60, mins % 60) {
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m} min"),
    }
}

/// Rows padded into columns two spaces apart (the last column unpadded).
fn print_table(rows: &[Vec<String>]) {
    let cols = rows.iter().map(Vec::len).max().unwrap_or(0);
    let width = |i: usize| {
        rows.iter()
            .filter_map(|r| r.get(i))
            .map(|c| c.chars().count())
            .max()
            .unwrap_or(0)
    };
    let widths: Vec<usize> = (0..cols).map(width).collect();
    for row in rows {
        let mut line = String::new();
        for (i, cell) in row.iter().enumerate() {
            if i + 1 == row.len() {
                line.push_str(cell);
            } else {
                let pad = widths[i] - cell.chars().count();
                line.push_str(&format!("{cell}{}  ", " ".repeat(pad)));
            }
        }
        println!("{}", line.trim_end());
    }
}

pub(super) fn print_devices(devices: &[PairedDeviceInfo]) {
    if devices.is_empty() {
        println!("no paired devices");
    }
    let rows: Vec<Vec<String>> = devices
        .iter()
        .map(|d| {
            let mut state = vec![
                if d.online { "online" } else { "offline" }.to_string(),
                if d.trusted { "trusted" } else { "untrusted" }.to_string(),
            ];
            if !d.pairing_status.is_active() {
                state.push(format!("({:?})", d.pairing_status));
            }
            vec![
                safe(&d.display_name),
                device_type_label(&d.device_type),
                short_fingerprint(&d.endpoint_id),
                state.join(", "),
            ]
        })
        .collect();
    print_table(&rows);
}

pub(super) fn print_nearby(nearby: &[Value], waiting: &PairRequests, paired: &[&PairedDeviceInfo]) {
    let asked = |id: &str| {
        waiting
            .incoming
            .iter()
            .any(|r| r.endpoint_id.eq_ignore_ascii_case(id))
    };
    // (name, code) of each unpaired device, for the hint below the table.
    let mut new: Vec<(String, String)> = Vec::new();
    let mut rows: Vec<Vec<String>> = Vec::new();
    for d in nearby {
        let id = d["endpointId"].as_str().unwrap_or("");
        let name = d["displayName"].as_str().unwrap_or("(unidentified)");
        let code = safe(d["fingerprint"].as_str().unwrap_or("?"));
        new.push((name.to_string(), code.clone()));
        rows.push(vec![
            safe(name),
            device_type_label(d["deviceType"].as_str().unwrap_or("?")),
            code,
            if asked(id) { "asked to pair" } else { "" }.to_string(),
        ]);
    }
    // Asked from out of sight (another subnet, or gone quiet since).
    for r in &waiting.incoming {
        if !nearby
            .iter()
            .any(|d| d["endpointId"].as_str() == Some(r.endpoint_id.as_str()))
        {
            let code = short_fingerprint(&r.endpoint_id);
            new.push((r.sender_name.clone(), code.clone()));
            rows.push(vec![
                safe(&r.sender_name),
                device_type_label(&r.device_type),
                code,
                "asked to pair".to_string(),
            ]);
        }
    }
    for d in paired {
        rows.push(vec![
            safe(&d.display_name),
            device_type_label(&d.device_type),
            short_fingerprint(&d.endpoint_id),
            "paired".to_string(),
        ]);
    }
    print_table(&rows);
    // What to do next, on stderr so the table alone can be piped.
    match new.as_slice() {
        [] if paired.is_empty() => println!("no nearby devices"),
        [] => eprintln!("no new devices nearby"),
        [(name, code)] => {
            let verb = if waiting.incoming.is_empty() {
                "pair"
            } else {
                "accept"
            };
            eprintln!(
                "to {verb}: dashbeam pair {}",
                crate::prompt::cli_arg(name, code)
            );
        }
        _ if !waiting.incoming.is_empty() => {
            eprintln!("to pair or accept: dashbeam pair <name or code>")
        }
        _ => eprintln!("to pair: dashbeam pair <name or code>"),
    }
}

/// A device type as people read it: `[laptop]`, and `[cli]` for a
/// `dashbeam` node (`agent` on the wire, which the apps already know).
fn device_type_label(t: &str) -> String {
    let t = match t {
        t if agent::service::is_cli_device_type(t) => "cli",
        "" => "?",
        other => other,
    };
    format!("[{}]", safe(t))
}

pub(super) fn print_transfers(list: &[TransferRecord]) {
    if list.is_empty() {
        println!("no transfers");
    }
    for r in list {
        let dir = match r.direction {
            Direction::Outbound => "out",
            Direction::Inbound => "in ",
        };
        let peer = r
            .peer
            .as_ref()
            .and_then(|p| p.name.clone().or(p.endpoint_id.clone()))
            .map(|p| safe(&p))
            .unwrap_or_else(|| "-".into());
        // A message travels as a `.txt` named after its text; `msg list` has the text.
        let what = match r.file_names.as_slice() {
            [name] if r.message => {
                format!(
                    "message: {}",
                    safe(name.strip_suffix(".txt").unwrap_or(name))
                )
            }
            names => safe(&names.join(", ")),
        };
        println!(
            "{}  {dir}  {:<20}  {:<16}  {what}  ({})",
            short_id(&r.id),
            status_str(r.status),
            peer,
            format_bytes(r.total_bytes)
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_types_read_as_people_say_them() {
        assert_eq!(device_type_label("agent"), "[cli]");
        assert_eq!(device_type_label("CLI"), "[cli]");
        assert_eq!(device_type_label("laptop"), "[laptop]");
        assert_eq!(device_type_label(""), "[?]");
    }

    #[test]
    fn durations_read_naturally() {
        assert_eq!(format_duration(45), "45 s");
        assert_eq!(format_duration(90), "2 min");
        assert_eq!(format_duration(3599), "1 h");
        assert_eq!(format_duration(3600), "1 h");
        assert_eq!(format_duration(5400), "1 h 30 min");
    }
}
