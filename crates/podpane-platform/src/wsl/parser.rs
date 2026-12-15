#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WslState {
    Running,
    Stopped,
    Installing,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct WslDistroInfo {
    pub name: String,
    pub state: WslState,
    pub version: u8,
    pub is_default: bool,
}

pub fn decode_wsl_output(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xFF, 0xFE]) {
        return decode_utf16le(&bytes[2..]);
    }
    // Heuristic for BOM-less UTF-16LE output from wsl.exe.
    if bytes.len() >= 4 && bytes.len() % 2 == 0 && bytes[1] == 0 {
        return decode_utf16le(bytes);
    }
    String::from_utf8_lossy(bytes).into_owned()
}

fn decode_utf16le(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect();
    String::from_utf16_lossy(&units)
}

pub fn parse_wsl_list_verbose(bytes: &[u8]) -> Vec<WslDistroInfo> {
    let text = decode_wsl_output(bytes);
    let mut distros = Vec::new();

    for raw_line in text.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let is_default = trimmed.starts_with('*');
        let line = trimmed.trim_start_matches('*').trim();

        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() < 3 {
            continue;
        }
        // Skip header row ("NAME STATE VERSION").
        if cols[0].eq_ignore_ascii_case("NAME") && cols[1].eq_ignore_ascii_case("STATE") {
            continue;
        }
        let Ok(version) = cols[cols.len() - 1].parse::<u8>() else {
            continue;
        };
        let state_str = cols[cols.len() - 2];
        let name = cols[..cols.len() - 2].join(" ");
        if name.is_empty() {
            continue;
        }

        let state = match state_str.to_ascii_lowercase().as_str() {
            "running" => WslState::Running,
            "stopped" => WslState::Stopped,
            "installing" => WslState::Installing,
            _ => WslState::Unknown,
        };

        distros.push(WslDistroInfo {
            name,
            state,
            version,
            is_default,
        });
    }

    distros
}

/// Checks whether `[boot]` contains `systemd=true` in `/etc/wsl.conf`.
pub fn parse_wsl_conf_systemd(content: &str) -> bool {
    let mut in_boot = false;
    for raw_line in content.lines() {
        let line = raw_line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            in_boot = line[1..line.len() - 1].trim().eq_ignore_ascii_case("boot");
            continue;
        }
        if in_boot
            && let Some((k, v)) = line.split_once('=')
            && k.trim().eq_ignore_ascii_case("systemd")
        {
            return v.trim().eq_ignore_ascii_case("true");
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::{WslState, parse_wsl_conf_systemd, parse_wsl_list_verbose};

    #[test]
    fn parses_utf16le_wsl_list_verbose_output() {
        let sample = "  NAME                   STATE           VERSION\r\n\
                      * Ubuntu-24.04           Running         2\r\n\
                        Fedora-41              Stopped         2\r\n\
                        Legacy-Ubuntu          Stopped         1\r\n";

        let mut utf16le = vec![0xFF, 0xFE];
        for unit in sample.encode_utf16() {
            utf16le.extend_from_slice(&unit.to_le_bytes());
        }

        let distros = parse_wsl_list_verbose(&utf16le);
        assert_eq!(distros.len(), 3);

        assert_eq!(distros[0].name, "Ubuntu-24.04");
        assert_eq!(distros[0].state, WslState::Running);
        assert_eq!(distros[0].version, 2);
        assert!(distros[0].is_default);

        assert_eq!(distros[1].name, "Fedora-41");
        assert_eq!(distros[1].state, WslState::Stopped);
        assert!(!distros[1].is_default);

        assert_eq!(distros[2].version, 1);
    }

    #[test]
    fn detects_systemd_in_wsl_conf() {
        assert!(parse_wsl_conf_systemd("[boot]\nsystemd=true\n"));
        assert!(!parse_wsl_conf_systemd("[boot]\nsystemd=false\n"));
        assert!(!parse_wsl_conf_systemd("[network]\ngenerateHosts=true\n"));
    }
}
