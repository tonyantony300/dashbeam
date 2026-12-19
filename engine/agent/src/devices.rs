//! Resolve a user-supplied device query to exactly one paired device.

use engine::PairedDeviceInfo;
use std::fmt;

/// Shortest endpoint-id prefix accepted as a device query.
const MIN_PREFIX_LEN: usize = 4;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolveError {
    NotFound {
        query: String,
    },
    Ambiguous {
        query: String,
        /// `(display name, endpoint id)` of every match.
        candidates: Vec<(String, String)>,
    },
}

impl fmt::Display for ResolveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound { query } => write!(f, "no paired device matches \"{query}\""),
            Self::Ambiguous { query, candidates } => {
                write!(
                    f,
                    "\"{query}\" matches {} paired devices; name one by its verification code:",
                    candidates.len()
                )?;
                for (name, id) in candidates {
                    write!(f, "\n  {name} ({})", id_label(id))?;
                }
                Ok(())
            }
        }
    }
}

impl ResolveError {
    /// The same message for a list of nearby (unpaired) devices.
    pub fn for_nearby(&self) -> String {
        match self {
            Self::NotFound { query } => format!("no nearby device matches \"{query}\""),
            Self::Ambiguous { query, candidates } => {
                let mut msg = format!(
                    "\"{query}\" matches {} nearby devices; name one by its verification code:",
                    candidates.len()
                );
                for (name, id) in candidates {
                    msg.push_str(&format!("\n  {name} ({})", id_label(id)));
                }
                msg
            }
        }
    }
}

impl std::error::Error for ResolveError {}

/// How a person sees a device id: its verification code (`BEFW-7AY2-KH4C`),
/// or the id itself when it isn't a valid endpoint id.
pub fn id_label(endpoint_id: &str) -> String {
    engine::short_fingerprint(endpoint_id).unwrap_or_else(|| endpoint_id.to_string())
}

/// `query` is the device's full endpoint id or verification code: what a
/// person copied from the device, never a name or a short prefix.
pub fn names_identity(query: &str, endpoint_id: &str) -> bool {
    endpoint_id.eq_ignore_ascii_case(query.trim()) || is_code_of(query.trim(), endpoint_id)
}

/// `query` read as a verification code: 12 base32 chars, dashes, spaces and
/// case ignored.
fn is_code_of(query: &str, endpoint_id: &str) -> bool {
    let norm = |s: &str| -> String {
        s.chars()
            .filter(|c| !matches!(c, '-' | ' '))
            .map(|c| c.to_ascii_uppercase())
            .collect()
    };
    let q = norm(query);
    q.len() == 12 && engine::short_fingerprint(endpoint_id).is_some_and(|fp| norm(&fp) == q)
}

/// Exact endpoint id or verification code, then case-insensitive display
/// name, then a unique endpoint-id prefix of at least 4 chars. Never guesses
/// between matches.
pub fn resolve_device(
    devices: &[PairedDeviceInfo],
    query: &str,
) -> Result<PairedDeviceInfo, ResolveError> {
    let entries: Vec<(&str, &str)> = devices
        .iter()
        .map(|d| (d.endpoint_id.as_str(), d.display_name.as_str()))
        .collect();
    resolve_index(&entries, query).map(|i| devices[i].clone())
}

/// The matching rules of `resolve_device` over `(endpoint id, display name)`
/// pairs, returning the index of the single match.
pub fn resolve_index(entries: &[(&str, &str)], query: &str) -> Result<usize, ResolveError> {
    let q = query.trim();
    let not_found = || ResolveError::NotFound {
        query: query.to_string(),
    };
    if q.is_empty() {
        return Err(not_found());
    }
    if let Some(i) = entries
        .iter()
        .position(|(id, _)| id.eq_ignore_ascii_case(q) || is_code_of(q, id))
    {
        return Ok(i);
    }
    let lower = q.to_lowercase();
    let by_name: Vec<usize> = (0..entries.len())
        .filter(|&i| entries[i].1.trim().to_lowercase() == lower)
        .collect();
    if let Some(i) = pick_one(query, entries, &by_name)? {
        return Ok(i);
    }
    if q.len() >= MIN_PREFIX_LEN {
        let by_prefix: Vec<usize> = (0..entries.len())
            .filter(|&i| entries[i].0.to_lowercase().starts_with(&lower))
            .collect();
        if let Some(i) = pick_one(query, entries, &by_prefix)? {
            return Ok(i);
        }
    }
    Err(not_found())
}

fn pick_one(
    query: &str,
    entries: &[(&str, &str)],
    matches: &[usize],
) -> Result<Option<usize>, ResolveError> {
    match matches {
        [] => Ok(None),
        [one] => Ok(Some(*one)),
        many => Err(ResolveError::Ambiguous {
            query: query.to_string(),
            candidates: many
                .iter()
                .map(|&i| (entries[i].1.to_string(), entries[i].0.to_string()))
                .collect(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dev(name: &str, id: &str) -> PairedDeviceInfo {
        PairedDeviceInfo {
            endpoint_id: id.to_string(),
            display_name: name.to_string(),
            device_type: "laptop".to_string(),
            os: "macos".to_string(),
            paired_at: 0,
            last_seen_at: 0,
            relay_url: None,
            pairing_status: Default::default(),
            trusted: false,
            online: false,
        }
    }

    fn fixture() -> Vec<PairedDeviceInfo> {
        vec![
            dev("MacBook", "aaaa1111"),
            dev("Pixel", "bbbb2222"),
            dev("Desk", "aaab3333"),
        ]
    }

    #[test]
    fn resolves_by_exact_id() {
        let d = resolve_device(&fixture(), "bbbb2222").unwrap();
        assert_eq!(d.display_name, "Pixel");
    }

    #[test]
    fn resolves_by_case_insensitive_name() {
        let d = resolve_device(&fixture(), "macbook").unwrap();
        assert_eq!(d.endpoint_id, "aaaa1111");
    }

    #[test]
    fn resolves_by_unique_prefix() {
        let d = resolve_device(&fixture(), "bbbb").unwrap();
        assert_eq!(d.display_name, "Pixel");
    }

    #[test]
    fn ambiguous_prefix_is_rejected() {
        let err = resolve_device(&fixture(), "aaa").unwrap_err();
        // Under 4 chars: never treated as a prefix.
        assert!(matches!(err, ResolveError::NotFound { .. }));
        let mut devices = fixture();
        devices.push(dev("Other", "aaaa9999"));
        let err = resolve_device(&devices, "aaaa").unwrap_err();
        assert!(
            matches!(err, ResolveError::Ambiguous { ref candidates, .. } if candidates.len() == 2)
        );
    }

    #[test]
    fn ambiguous_name_lists_both_candidates() {
        let devices = vec![dev("MacBook", "aaaa1111"), dev("macbook", "cccc4444")];
        let err = resolve_device(&devices, "MacBook").unwrap_err();
        match &err {
            ResolveError::Ambiguous { candidates, .. } => assert_eq!(candidates.len(), 2),
            other => panic!("expected Ambiguous, got {other:?}"),
        }
        let msg = err.to_string();
        assert!(msg.contains("aaaa1111"), "{msg}");
        assert!(msg.contains("cccc4444"), "{msg}");
    }

    #[test]
    fn short_prefix_rejected() {
        let err = resolve_device(&fixture(), "bbb").unwrap_err();
        assert!(matches!(err, ResolveError::NotFound { .. }));
    }

    #[test]
    fn resolves_by_verification_code() {
        let id = "090b6f831a51f8297d32bba1249f80c2d0c92f3664a0ad70adf2a50839f72564";
        let mut devices = fixture();
        devices.push(dev("windows", id));
        let fp = engine::short_fingerprint(id).unwrap();
        assert_eq!(fp, "BEFW-7AY2-KH4C");
        for q in [fp.as_str(), "befw7ay2kh4c", "BEFW 7AY2 KH4C"] {
            assert_eq!(resolve_device(&devices, q).unwrap().endpoint_id, id, "{q}");
        }
        // Part of a code is not a code.
        assert!(resolve_device(&devices, "BEFW-7AY2").is_err());
    }

    #[test]
    fn ambiguous_names_list_verification_codes() {
        let id = "090b6f831a51f8297d32bba1249f80c2d0c92f3664a0ad70adf2a50839f72564";
        let devices = vec![dev("mac", id), dev("mac", "cccc4444")];
        let msg = resolve_device(&devices, "mac").unwrap_err().to_string();
        assert!(msg.contains("mac (BEFW-7AY2-KH4C)"), "{msg}");
        assert!(msg.contains("mac (cccc4444)"), "{msg}");
    }

    #[test]
    fn unknown_is_not_found() {
        let err = resolve_device(&fixture(), "Toaster").unwrap_err();
        assert!(matches!(err, ResolveError::NotFound { ref query } if query == "Toaster"));
        assert!(err.to_string().contains("Toaster"));
    }
}
