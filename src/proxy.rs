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
//! A custom proxy is more than host and port: `9995.26ac0519.async.js`
//! byte 54,205 offers `{value:"http",label:"http"}` and
//! `{value:"socks5",label:"socks5"}` (the socks5 option at 54,221), and
//! byte 51,962 labels a "Proxy Bypass" textarea (placeholder
//! `app.setting.menu.proxy.byPassAreaPlaceHolder`, zh-CN at
//! `locale.zh-CN.afbdd220bc0b489d.js` 68,786: "以英文逗号分隔的 IP 或域名，
//! 如：127.0.0.1,localhost,*.example.com"; en-US at 69,572), stored as
//! `custom.bypass` in the `proxySettingV2` default object
//! (`index.0bd97205c9f6a349.js` 513,619: `{protocol:"http"`,
//! `protocols:["http","https"]` at 513,647, `bypass:""` after `port`).
//! So SOCKS5 is a proxy the original really speaks, and a SOCKS-only system
//! configuration is a route the rebuild must be able to dial.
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
    /// True for a SOCKS5 proxy (`socks5h://…`), false for an HTTP one.
    pub socks: bool,
    /// Hosts this proxy must not be used for.
    pub bypass: BypassList,
}

impl SystemProxy {
    /// "系统代理 127.0.0.1:7897" / "HTTPS_PROXY 127.0.0.1:7897" /
    /// "系统代理 SOCKS5 127.0.0.1:7890".
    pub fn description(&self) -> String {
        if self.socks {
            format!("{} SOCKS5 {}", self.source, self.label)
        } else {
            format!("{} {}", self.source, self.label)
        }
    }
}

/// Hosts a proxy must not be used for.
///
/// The original writes its custom-proxy exceptions in one textarea, "以英文
/// 逗号分隔的 IP 或域名，如：127.0.0.1,localhost,*.example.com"
/// (`locale.zh-CN.afbdd220bc0b489d.js` 68,786; the field and its
/// placeholder are at `9995.26ac0519.async.js` 51,961 / 52,195, and the
/// stored default is `custom.bypass:""` at `index.0bd97205c9f6a349.js`
/// 513,694). The same syntax is what NO_PROXY, the macOS `ExceptionsList`
/// and the Windows `ProxyOverride` use, so one matcher serves all three.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BypassList {
    pub entries: Vec<String>,
}

impl BypassList {
    /// Split a comma/semicolon/whitespace separated list.
    pub fn from_text(text: &str) -> Self {
        let entries = text
            .split([',', ';', ' ', '\t', '\n', '\r'])
            .map(str::trim)
            .filter(|entry| !entry.is_empty())
            .map(|entry| entry.to_string())
            .collect();
        Self { entries }
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// True when `url`'s host is in the list. An entry may be an exact host,
    /// a domain (which also covers its subdomains), `*.example.com` (the
    /// original's example), `.example.com`, `<local>` (any name without a
    /// dot), optionally followed by `:port`.
    pub fn matches(&self, url: &str) -> bool {
        if self.entries.is_empty() {
            return false;
        }
        let Ok(parsed) = url::Url::parse(url) else {
            return false;
        };
        let Some(host) = parsed.host_str() else {
            return false;
        };
        let host = host.trim_end_matches('.').to_ascii_lowercase();
        let port = parsed.port_or_known_default();
        self.entries
            .iter()
            .any(|entry| entry_matches(entry, &host, port))
    }
}

fn entry_matches(entry: &str, host: &str, port: Option<u16>) -> bool {
    let entry = entry.trim().trim_end_matches('.').to_ascii_lowercase();
    if entry.is_empty() {
        return false;
    }
    if entry == "*" {
        return true;
    }
    // An optional trailing port narrows the entry to that port.
    let (pattern, want_port) = match entry.rsplit_once(':') {
        Some((pattern, port)) if !port.is_empty() && port.chars().all(|c| c.is_ascii_digit()) => {
            (pattern.to_string(), port.parse::<u16>().ok())
        }
        _ => (entry, None),
    };
    if let Some(want) = want_port {
        if port != Some(want) {
            return false;
        }
    }
    if pattern == "<local>" {
        return !host.contains('.');
    }
    let suffix = pattern
        .strip_prefix("*.")
        .or_else(|| pattern.strip_prefix('.'))
        .unwrap_or(&pattern);
    host == suffix || host.ends_with(&format!(".{suffix}"))
}

/// The proxy to use for `url`, if any. HTTPS URLs consult the HTTPS proxy
/// (and its environment variables); plain HTTP URLs consult the HTTP one.
pub fn for_url(url: &str) -> Option<SystemProxy> {
    let secure = is_secure(url);
    let proxy = from_env(secure).or_else(|| from_os(secure))?;
    // `reqwest::Proxy::all` is an explicit proxy: it does not consult
    // NO_PROXY or the OS exception list by itself, so the check happens here.
    if proxy.bypass.matches(url) {
        return None;
    }
    Some(proxy)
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
        if let Some(mut proxy) = parse_env_proxy(&value, name) {
            proxy.bypass = BypassList::from_text(&no_proxy_env());
            return Some(proxy);
        }
    }
    None
}

/// `NO_PROXY` in either case; empty when the variable is unset.
fn no_proxy_env() -> String {
    for name in ["NO_PROXY", "no_proxy"] {
        if let Ok(value) = std::env::var(name) {
            if !value.trim().is_empty() {
                return value;
            }
        }
    }
    String::new()
}

/// Turn `127.0.0.1:7897`, `http://127.0.0.1:7897/` or
/// `socks5h://127.0.0.1:7890` into a proxy. A bare `host:port` means HTTP,
/// the way proxy environment variables are normally written.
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
    let scheme = parsed.scheme().to_ascii_lowercase();
    let socks = scheme.starts_with("socks");
    let label = match parsed.port() {
        Some(port) => format!("{host}:{port}"),
        None => host.to_string(),
    };
    Some(SystemProxy {
        label,
        url,
        source,
        socks,
        bypass: BypassList::default(),
    })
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

/// The `ExceptionsList` array of `scutil --proxy`, the hosts the system
/// proxy is not used for.
fn parse_scutil_exceptions(text: &str) -> BypassList {
    let mut inside = false;
    let mut entries = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with("ExceptionsList") && line.contains("<array>") {
            inside = true;
            continue;
        }
        if !inside {
            continue;
        }
        if line.starts_with('}') {
            break;
        }
        if let Some((_, value)) = line.split_once(':') {
            let value = value.trim();
            if !value.is_empty() {
                entries.push(value.to_string());
            }
        }
    }
    BypassList { entries }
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

    // The entry for the URL's own scheme wins. When only SOCKS is enabled the
    // system proxy is still usable: reqwest is built with its SOCKS transport,
    // so a SOCKS-only configuration is dialled as `socks5h://`, which asks the
    // proxy to resolve the name (the way Chromium's SOCKS5 client passes the
    // hostname instead of resolving it locally).
    let scheme_entry = if secure {
        enabled("HTTPSEnable").then_some(("HTTPSProxy", "HTTPSPort"))
    } else {
        enabled("HTTPEnable").then_some(("HTTPProxy", "HTTPPort"))
    };
    let (proxy_key, port_key, scheme) = match scheme_entry {
        Some((proxy_key, port_key)) => (proxy_key, port_key, "http"),
        None if enabled("SOCKSEnable") => ("SOCKSProxy", "SOCKSPort", "socks5h"),
        None => return None,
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
        socks: scheme.starts_with("socks"),
        bypass: parse_scutil_exceptions(text),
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
    let mut override_text = String::new();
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
            "ProxyOverride" => override_text = value,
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
                // The proxy resolves the name, as Chromium's SOCKS5 client does.
                chosen = Some((value, "socks5h"));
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
        socks: scheme.starts_with("socks"),
        bypass: BypassList::from_text(&override_text),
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
    fn a_socks_only_configuration_is_dialled_as_socks5() {
        let text = MAC
            .replace("HTTPSEnable : 1", "HTTPSEnable : 0")
            .replace("HTTPEnable : 1", "HTTPEnable : 0");
        // The original offers socks5 as a proxy protocol, so a machine whose
        // only system proxy is SOCKS still has a route.
        let proxy = parse_scutil(&text, true).unwrap();
        assert_eq!(proxy.url, "socks5h://127.0.0.1:7897");
        assert!(proxy.socks);
        assert_eq!(proxy.description(), "系统代理 SOCKS5 127.0.0.1:7897");
        // Same for a plain http URL: the HTTP entry is off, SOCKS is on.
        assert_eq!(parse_scutil(&text, false).unwrap().url, proxy.url);
    }

    #[test]
    fn the_scheme_entry_wins_over_a_socks_fallback() {
        // Both HTTP and SOCKS are enabled (the common Clash setup): the
        // scheme's own entry is the one already shipped, so it wins.
        let proxy = parse_scutil(MAC, false).unwrap();
        assert_eq!(proxy.url, "http://127.0.0.1:7897");
        assert!(!proxy.socks);
        // No SOCKS at all: a disabled HTTPS proxy is still "no route".
        let text = MAC
            .replace("HTTPSEnable : 1", "HTTPSEnable : 0")
            .replace("SOCKSEnable : 1", "SOCKSEnable : 0");
        assert!(parse_scutil(&text, true).is_none());
    }

    #[test]
    fn the_macos_exception_list_becomes_the_bypass_list() {
        let proxy = parse_scutil(MAC, true).unwrap();
        assert_eq!(proxy.bypass.entries, vec!["127.0.0.1", "localhost"]);
        assert!(proxy.bypass.matches("https://127.0.0.1:8080/x"));
        assert!(proxy.bypass.matches("http://localhost/x"));
        assert!(!proxy.bypass.matches("https://github.com/x"));
    }

    #[test]
    fn bypass_entries_follow_the_original_placeholder_syntax() {
        // The original's example: "127.0.0.1,localhost,*.example.com".
        let list = BypassList::from_text("127.0.0.1, localhost, *.example.com");
        assert!(list.matches("http://127.0.0.1:4523/"));
        assert!(list.matches("https://api.example.com/v1"));
        assert!(list.matches("https://example.com/"));
        assert!(!list.matches("https://notexample.com/"));
        assert!(!list.matches("https://example.com.evil.test/"));
        // Semicolons, dots and <local> (the Windows / NO_PROXY spellings).
        let mixed = BypassList::from_text("*.corp;.internal;<local>;10.1.2.3:8080");
        assert!(mixed.matches("https://build.corp/"));
        assert!(mixed.matches("https://db.internal/"));
        assert!(mixed.matches("http://intranet/"));
        assert!(!mixed.matches("http://intranet.example/"));
        assert!(mixed.matches("http://10.1.2.3:8080/"));
        assert!(!mixed.matches("http://10.1.2.3:9090/"));
    }

    #[test]
    fn the_windows_override_list_is_read() {
        let text = "    ProxyEnable    REG_DWORD    0x1\n    ProxyServer    REG_SZ    127.0.0.1:7890\n    ProxyOverride    REG_SZ    *.local;<local>\n";
        let proxy = parse_reg_query(text, true).unwrap();
        assert_eq!(proxy.bypass.entries, vec!["*.local", "<local>"]);
        assert!(proxy.bypass.matches("http://printer.local/"));
        assert!(!proxy.bypass.matches("https://api.github.com/"));
    }

    #[test]
    fn a_socks_proxy_in_the_environment_keeps_its_remote_dns_form() {
        let proxy = parse_env_proxy("socks5h://127.0.0.1:7890", "ALL_PROXY").unwrap();
        assert_eq!(proxy.url, "socks5h://127.0.0.1:7890");
        assert!(proxy.socks);
        assert_eq!(proxy.description(), "ALL_PROXY SOCKS5 127.0.0.1:7890");
        let plain = parse_env_proxy("socks5://127.0.0.1:1080", "ALL_PROXY").unwrap();
        assert!(plain.socks);
        assert_eq!(plain.url, "socks5://127.0.0.1:1080");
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
        // A SOCKS-only Windows configuration is a SOCKS5 route, not a direct
        // connection (the name is resolved by the proxy, as Chromium does).
        let socks_only =
            "    ProxyEnable    REG_DWORD    0x1\n    ProxyServer    REG_SZ    socks=127.0.0.1:7891\n";
        let socks = parse_reg_query(socks_only, true).unwrap();
        assert_eq!(socks.url, "socks5h://127.0.0.1:7891");
        assert!(socks.socks);
        assert_eq!(socks.description(), "系统代理 SOCKS5 127.0.0.1:7891");
    }
}
