//! Finding the system proxy the update checker has to go through.
//!
//! The original's 代理 settings are explicit about the default: the
//! `proxySettingV2` store object (`index.0bd97205c9f6a349.js` module 496411,
//! byte 102,265,640) is
//!
//! ```text
//! {type:"none", system:{authenticate:false, ..., applyProxyEnvVar:false},
//!  custom:{protocol:"http", protocols:["http","https"], host:"", ...}}
//! ```
//!
//! and its 代理模式 selector (renderer byte 97,579,837) offers
//! `system | none | custom` (locale zh-CN 代理模式 @ byte 105,231,938,
//! 使用系统代理 @ 105,231,985, 不使用代理 @ 105,232,036), while the
//! 默认代理配置 tip (byte 105,233,169 / 105,233,232) says the app "uses the
//! system proxy configurations by default to connect to any online service,
//! or to send API requests".
//!
//! electron-updater's downloader uses Node's own `https` module, which does
//! not read the macOS proxy dictionary; that is why the original could show
//! "发现新版本" (the check goes through Electron's net stack) and then fail
//! on 去下载. The rebuild asks the operating system directly and hands the
//! answer to the update client, so checking and downloading take the same
//! route.

/// One proxy the operating system says to use.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SystemProxy {
    /// `host:port`, safe to show in the UI.
    pub label: String,
    /// A URL `reqwest::Proxy` accepts.
    pub url: String,
    /// Where the value came from: `系统代理` or an environment variable name.
    pub source: &'static str,
}

impl SystemProxy {
    /// "系统代理 127.0.0.1:7897" / "HTTPS_PROXY 127.0.0.1:7897".
    pub fn description(&self) -> String {
        format!("{} {}", self.source, self.label)
    }
}

/// The proxy to use for `url`, if any. HTTPS URLs consult the HTTPS proxy
/// (and its environment variables); plain HTTP URLs consult the HTTP one.
pub fn for_url(url: &str) -> Option<SystemProxy> {
    let secure = is_secure(url);
    from_env(secure).or_else(|| from_os(secure))
}

/// A short label for the UI, e.g. `系统代理 127.0.0.1:7897`.
pub fn description_for(url: &str) -> Option<String> {
    for_url(url).map(|proxy| proxy.description())
}

fn is_secure(url: &str) -> bool {
    let url = url.trim().to_ascii_lowercase();
    url.starts_with("https://") || url.starts_with("wss://")
}

// ---------------------------------------------------------------------------
// Environment variables
// ---------------------------------------------------------------------------

fn from_env(secure: bool) -> Option<SystemProxy> {
    // The same precedence hyper-util/reqwest use: the scheme's variable
    // first, then ALL_PROXY.
    let names: &[&str] = if secure {
        &["HTTPS_PROXY", "https_proxy", "ALL_PROXY", "all_proxy"]
    } else {
        &["HTTP_PROXY", "http_proxy", "ALL_PROXY", "all_proxy"]
    };
    for name in names {
        let Ok(value) = std::env::var(name) else {
            continue;
        };
        if let Some(proxy) = parse_env_proxy(&value, name) {
            return Some(proxy);
        }
    }
    None
}

/// Turn `127.0.0.1:7897` or `http://127.0.0.1:7897/` into a proxy. A bare
/// `host:port` means HTTP, the way proxy environment variables are normally
/// written.
pub(crate) fn parse_env_proxy(value: &str, source: &'static str) -> Option<SystemProxy> {
    let value = value.trim();
    if value.is_empty() {
        return None;
    }
    let url = if value.contains("://") {
        value.to_string()
    } else {
        format!("http://{value}")
    };
    let parsed = url::Url::parse(&url).ok()?;
    let host = parsed.host_str()?.trim();
    if host.is_empty() {
        return None;
    }
    let label = match parsed.port() {
        Some(port) => format!("{host}:{port}"),
        None => host.to_string(),
    };
    Some(SystemProxy { label, url, source })
}

// ---------------------------------------------------------------------------
// macOS: `scutil --proxy`
// ---------------------------------------------------------------------------

fn from_os(secure: bool) -> Option<SystemProxy> {
    #[cfg(target_os = "macos")]
    {
        return parse_scutil(&read_scutil(), secure);
    }
    #[cfg(target_os = "windows")]
    {
        return parse_reg_query(&read_windows_proxy(), secure);
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        // Linux desktop proxies are not exposed by reqwest either; the
        // environment is the interface there.
        let _ = secure;
        None
    }
}

#[cfg(target_os = "macos")]
fn read_scutil() -> String {
    // /usr/sbin is not always on PATH for a GUI app, so use the full path.
    match std::process::Command::new("/usr/sbin/scutil")
        .arg("--proxy")
        .output()
    {
        Ok(output) => String::from_utf8_lossy(&output.stdout).to_string(),
        Err(_) => String::new(),
    }
}

/// Parse the dictionary printed by `scutil --proxy`:
///
/// ```text
/// <dictionary> {
///   HTTPEnable : 1
///   HTTPPort : 7897
///   HTTPProxy : 127.0.0.1
///   HTTPSEnable : 1
///   HTTPSPort : 7897
///   HTTPSProxy : 127.0.0.1
///   SOCKSEnable : 1
///   ...
/// }
/// ```
pub(crate) fn parse_scutil(text: &str, secure: bool) -> Option<SystemProxy> {
    let mut entries: Vec<(&str, &str)> = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        entries.push((key.trim(), value.trim()));
    }
    let get = |key: &str| {
        entries
            .iter()
            .find(|(name, _)| *name == key)
            .map(|(_, value)| *value)
    };
    let enabled = |key: &str| get(key) == Some("1");

    // reqwest is built without the SOCKS transport (the app only needs the
    // HTTP/HTTPS proxies the OS reports for its online services), so a
    // SOCKS-only configuration is reported as "no proxy" rather than a URL
    // the client cannot dial.
    let (proxy_key, port_key, scheme) = if secure && enabled("HTTPSEnable") {
        ("HTTPSProxy", "HTTPSPort", "http")
    } else if !secure && enabled("HTTPEnable") {
        ("HTTPProxy", "HTTPPort", "http")
    } else {
        return None;
    };
    let host = get(proxy_key)?.trim();
    if host.is_empty() || host == "<local>" {
        return None;
    }
    let port = get(port_key).unwrap_or("").trim();
    let label = if port.is_empty() {
        host.to_string()
    } else {
        format!("{host}:{port}")
    };
    Some(SystemProxy {
        url: format!("{scheme}://{label}"),
        label,
        source: "系统代理",
    })
}

// ---------------------------------------------------------------------------
// Windows: Internet Settings registry values
// ---------------------------------------------------------------------------

#[cfg(target_os = "windows")]
fn read_windows_proxy() -> String {
    match std::process::Command::new("reg")
        .args([
            "query",
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings",
        ])
        .output()
    {
        Ok(output) => String::from_utf8_lossy(&output.stdout).to_string(),
        Err(_) => String::new(),
    }
}

/// Parse `reg query …\Internet Settings` output:
///
/// ```text
///     ProxyEnable    REG_DWORD    0x1
///     ProxyServer    REG_SZ    127.0.0.1:7890
/// ```
///
/// `ProxyServer` may instead be per-scheme:
/// `http=127.0.0.1:7890;https=127.0.0.1:7890;socks=127.0.0.1:7891`.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) fn parse_reg_query(text: &str, secure: bool) -> Option<SystemProxy> {
    let mut enable = false;
    let mut server = String::new();
    for line in text.lines() {
        let line = line.trim();
        let mut parts = line.split_whitespace();
        let Some(key) = parts.next() else { continue };
        // Skip the key path and type column; the value is the rest.
        let rest: Vec<&str> = parts.collect();
        if rest.len() < 2 {
            continue;
        }
        let value = rest[1..].join(" ");
        match key {
            "ProxyEnable" => {
                enable = value.trim().eq_ignore_ascii_case("0x1") || value.trim() == "1";
            }
            "ProxyServer" => server = value,
            _ => {}
        }
    }
    if !enable || server.trim().is_empty() {
        return None;
    }
    let server = server.trim();
    let (host_port, scheme) = if server.contains('=') {
        let mut chosen: Option<(&str, &str)> = None;
        for entry in server.split(';') {
            let Some((name, value)) = entry.split_once('=') else {
                continue;
            };
            let name = name.trim().to_ascii_lowercase();
            let value = value.trim();
            if value.is_empty() {
                continue;
            }
            if name == "https" && secure {
                chosen = Some((value, "http"));
                break;
            }
            if name == "http" && chosen.is_none() {
                chosen = Some((value, "http"));
            } else if name == "socks" && chosen.is_none() {
                chosen = Some((value, "socks5"));
            }
        }
        chosen?
    } else {
        (server, "http")
    };
    Some(SystemProxy {
        label: host_port.to_string(),
        url: format!("{scheme}://{host_port}"),
        source: "系统代理",
    })
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    const MAC: &str = r#"<dictionary> {
  ExceptionsList : <array> {
    0 : 127.0.0.1
    1 : localhost
  }
  HTTPEnable : 1
  HTTPPort : 7897
  HTTPProxy : 127.0.0.1
  HTTPSEnable : 1
  HTTPSPort : 7897
  HTTPSProxy : 127.0.0.1
  ProxyAutoConfigEnable : 0
  SOCKSEnable : 1
  SOCKSPort : 7897
  SOCKSProxy : 127.0.0.1
}"#;

    #[test]
    fn macos_https_proxy_is_read_from_the_system_dictionary() {
        let proxy = parse_scutil(MAC, true).unwrap();
        assert_eq!(proxy.label, "127.0.0.1:7897");
        assert_eq!(proxy.url, "http://127.0.0.1:7897");
        assert_eq!(proxy.source, "系统代理");
        assert_eq!(proxy.description(), "系统代理 127.0.0.1:7897");
        // A plain HTTP URL uses the HTTP entry.
        assert_eq!(
            parse_scutil(MAC, false).unwrap().url,
            "http://127.0.0.1:7897"
        );
    }

    #[test]
    fn a_disabled_https_proxy_is_not_used_for_https() {
        let text = MAC
            .replace("HTTPSEnable : 1", "HTTPSEnable : 0")
            .replace("SOCKSEnable : 1", "SOCKSEnable : 0");
        assert!(parse_scutil(&text, true).is_none());
        // HTTP is still enabled, and stays available for http URLs.
        assert!(parse_scutil(&text, false).is_some());
    }

    #[test]
    fn a_socks_only_configuration_is_not_mistaken_for_an_http_proxy() {
        let text = MAC
            .replace("HTTPSEnable : 1", "HTTPSEnable : 0")
            .replace("HTTPEnable : 1", "HTTPEnable : 0");
        assert!(parse_scutil(&text, true).is_none());
        assert!(parse_scutil(&text, false).is_none());
    }

    #[test]
    fn the_proxy_auto_config_and_bypass_list_are_not_mistaken_for_a_proxy() {
        let text = r#"<dictionary> {
  ExceptionsList : <array> {
    0 : 127.0.0.1
  }
  HTTPEnable : 0
  HTTPSEnable : 0
  ProxyAutoConfigEnable : 1
}"#;
        assert!(parse_scutil(text, true).is_none());
        assert!(parse_scutil(text, false).is_none());
    }

    #[test]
    fn environment_values_accept_a_bare_host_and_hide_credentials() {
        let proxy = parse_env_proxy("alice:secret@127.0.0.1:7897", "HTTPS_PROXY").unwrap();
        assert_eq!(proxy.url, "http://alice:secret@127.0.0.1:7897");
        assert!(!proxy.description().contains("secret"));
        assert_eq!(proxy.label, "127.0.0.1:7897");
        assert!(parse_env_proxy("   ", "HTTPS_PROXY").is_none());
        let full = parse_env_proxy("http://10.0.0.2:8080/", "HTTP_PROXY").unwrap();
        assert_eq!(full.url, "http://10.0.0.2:8080/");
        assert_eq!(full.label, "10.0.0.2:8080");
    }

    #[test]
    fn windows_registry_uses_the_scheme_entry_or_the_generic_server() {
        let generic = "HKEY_CURRENT_USER\\...\n    ProxyEnable    REG_DWORD    0x1\n    ProxyServer    REG_SZ    127.0.0.1:7890\n";
        assert_eq!(
            parse_reg_query(generic, true).unwrap().url,
            "http://127.0.0.1:7890"
        );
        let per_scheme = "    ProxyEnable    REG_DWORD    0x1\n    ProxyServer    REG_SZ    http=10.0.0.2:8080;https=10.0.0.3:8443\n";
        assert_eq!(
            parse_reg_query(per_scheme, true).unwrap().label,
            "10.0.0.3:8443"
        );
        assert_eq!(
            parse_reg_query(per_scheme, false).unwrap().label,
            "10.0.0.2:8080"
        );
        let off =
            "    ProxyEnable    REG_DWORD    0x0\n    ProxyServer    REG_SZ    127.0.0.1:7890\n";
        assert!(parse_reg_query(off, true).is_none());
    }
}
