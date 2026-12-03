//! Server configuration from environment variables, read and validated once
//! at startup (see `main`). An invalid value stops the process with a clear
//! error instead of booting half-configured. Leptos' own settings
//! (`LEPTOS_SITE_ADDR`, …) are still read by `leptos::get_configuration`.
//!
//! | Variable               | Default                                  | Meaning |
//! | ---------------------- | ---------------------------------------- | ------- |
//! | `NEXO_ENV`             | `dev`                                    | `dev` or `prod` |
//! | `DATABASE_URL`         | dev: `postgres://nexo:nexo@localhost:5433/nexo`; prod: required | PostgreSQL URL |
//! | `NEXO_DB_POOL_SIZE`    | `8`                                      | max pool connections, 1–1000 |
//! | `NEXO_COOKIE_SECURE`   | dev: `false`; prod: `true`               | `Secure` attribute of the session cookie |
//! | `NEXO_TRUSTED_PROXIES` | empty (trust no proxy)                   | comma-separated IPs/CIDRs whose `X-Forwarded-For` the login limiter trusts |
//!
//! A variable set to an empty (or blank) value counts as unset.

use std::fmt;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;

/// Database used in `dev` when `DATABASE_URL` is unset (docker-compose.yml).
pub const DEV_DATABASE_URL: &str = "postgres://nexo:nexo@localhost:5433/nexo";
/// Default `NEXO_DB_POOL_SIZE`.
pub const DEFAULT_DB_POOL_SIZE: u32 = 8;
/// Largest accepted `NEXO_DB_POOL_SIZE`.
pub const MAX_DB_POOL_SIZE: u32 = 1000;

/// Deployment environment (`NEXO_ENV`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Environment {
    /// Local development: default database, demo seed, plain-HTTP cookies.
    Dev,
    /// Production: `DATABASE_URL` required, no demo seed, `Secure` cookies.
    Prod,
}

/// A configuration error: the message names the variable and what it must be.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigError(String);

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ConfigError {}

/// Per-request HTTP settings, provided to every server function by the
/// router (`crate::router::build_router_with`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HttpSettings {
    /// Whether the session cookie carries the `Secure` attribute (sent by
    /// the browser over HTTPS only).
    pub cookie_secure: bool,
    /// Reverse proxies whose `X-Forwarded-For` the login limiter trusts.
    pub trusted_proxies: TrustedProxies,
}

/// The validated server configuration.
#[derive(Clone, PartialEq, Eq)]
pub struct Config {
    pub environment: Environment,
    /// PostgreSQL URL. May hold a password: `Debug` redacts it.
    pub database_url: String,
    /// Maximum connections of the PostgreSQL pool.
    pub db_pool_size: u32,
    pub http: HttpSettings,
}

impl fmt::Debug for Config {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Config")
            .field("environment", &self.environment)
            .field("database_url", &"<redacted>")
            .field("db_pool_size", &self.db_pool_size)
            .field("http", &self.http)
            .finish()
    }
}

impl Config {
    /// Reads the configuration from the process environment.
    pub fn from_env() -> Result<Config, ConfigError> {
        Config::from_lookup(|name| std::env::var(name).ok())
    }

    /// Reads the configuration through `lookup` (variable name → value).
    pub fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> Result<Config, ConfigError> {
        // Blank values count as unset (e.g. `VAR=` in a compose file).
        let var = |name: &str| {
            lookup(name)
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty())
        };

        let environment = match var("NEXO_ENV").as_deref() {
            None | Some("dev") => Environment::Dev,
            Some("prod") => Environment::Prod,
            Some(other) => {
                return Err(ConfigError(format!(
                    "NEXO_ENV must be \"dev\" or \"prod\", got \"{other}\""
                )))
            }
        };

        // The URL may carry a password: errors never echo it.
        let database_url = match (var("DATABASE_URL"), environment) {
            (Some(url), _) => url,
            (None, Environment::Dev) => DEV_DATABASE_URL.to_string(),
            (None, Environment::Prod) => {
                return Err(ConfigError(
                    "DATABASE_URL is required when NEXO_ENV=prod".to_string(),
                ))
            }
        };
        if !(database_url.starts_with("postgres://") || database_url.starts_with("postgresql://")) {
            return Err(ConfigError(
                "DATABASE_URL must start with postgres:// or postgresql://".to_string(),
            ));
        }

        let db_pool_size = match lookup("NEXO_DB_POOL_SIZE") {
            Some(raw) if !raw.trim().is_empty() => raw
                .trim()
                .parse::<u32>()
                .ok()
                .filter(|size| (1..=MAX_DB_POOL_SIZE).contains(size))
                .ok_or_else(|| {
                    ConfigError(format!(
                        "NEXO_DB_POOL_SIZE must be an integer from 1 to {MAX_DB_POOL_SIZE}, \
                         got \"{raw}\""
                    ))
                })?,
            _ => DEFAULT_DB_POOL_SIZE,
        };

        let cookie_secure = match var("NEXO_COOKIE_SECURE").as_deref() {
            None => environment == Environment::Prod,
            Some("true") => true,
            Some("false") => false,
            Some(other) => {
                return Err(ConfigError(format!(
                    "NEXO_COOKIE_SECURE must be \"true\" or \"false\", got \"{other}\""
                )))
            }
        };

        let trusted_proxies = match var("NEXO_TRUSTED_PROXIES") {
            Some(list) => TrustedProxies::parse(&list)?,
            None => TrustedProxies::default(),
        };

        Ok(Config {
            environment,
            database_url,
            db_pool_size,
            http: HttpSettings {
                cookie_secure,
                trusted_proxies,
            },
        })
    }

    /// Whether the demo seed runs at boot: only in `dev`.
    pub fn seeds_demo(&self) -> bool {
        self.environment == Environment::Dev
    }
}

/// One trusted network: an address and a prefix length.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct IpNet {
    addr: IpAddr,
    prefix: u8,
}

impl IpNet {
    /// Parses `addr` or `addr/prefix`.
    fn parse(entry: &str) -> Option<IpNet> {
        let (addr, prefix) = match entry.split_once('/') {
            Some((addr, prefix)) => (addr, Some(prefix)),
            None => (entry, None),
        };
        let addr: IpAddr = addr.parse().ok()?;
        let max = if addr.is_ipv4() { 32 } else { 128 };
        let prefix = match prefix {
            Some(prefix) => prefix.parse::<u8>().ok().filter(|p| *p <= max)?,
            None => max,
        };
        Some(IpNet { addr, prefix })
    }

    /// Whether `ip` (of the same family) lies inside this network.
    fn contains(&self, ip: IpAddr) -> bool {
        match (self.addr, ip) {
            (IpAddr::V4(net), IpAddr::V4(ip)) => {
                let mask = u32::MAX
                    .checked_shl(32 - u32::from(self.prefix))
                    .unwrap_or(0);
                u32::from(net) & mask == u32::from(ip) & mask
            }
            (IpAddr::V6(net), IpAddr::V6(ip)) => {
                let mask = u128::MAX
                    .checked_shl(128 - u32::from(self.prefix))
                    .unwrap_or(0);
                u128::from(net) & mask == u128::from(ip) & mask
            }
            _ => false,
        }
    }
}

/// The reverse proxies (`NEXO_TRUSTED_PROXIES`) allowed to report the
/// client address in `X-Forwarded-For`. Empty by default: the header is
/// ignored and the TCP peer is the client.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TrustedProxies(Arc<[IpNet]>);

impl TrustedProxies {
    /// Parses a comma-separated list of IPs and CIDRs (`10.0.0.0/8`,
    /// `192.168.1.10`, `fd00::/8`).
    pub fn parse(list: &str) -> Result<TrustedProxies, ConfigError> {
        list.split(',')
            .map(str::trim)
            .filter(|entry| !entry.is_empty())
            .map(|entry| {
                IpNet::parse(entry).ok_or_else(|| {
                    ConfigError(format!(
                        "NEXO_TRUSTED_PROXIES has an invalid IP or CIDR: \"{entry}\""
                    ))
                })
            })
            .collect::<Result<Vec<_>, _>>()
            .map(|nets| TrustedProxies(nets.into()))
    }

    /// Whether `ip` belongs to a trusted proxy (an IPv4-mapped IPv6 address
    /// also matches as its IPv4 address).
    pub fn contains(&self, ip: IpAddr) -> bool {
        let canonical = ip.to_canonical();
        self.0
            .iter()
            .any(|net| net.contains(ip) || net.contains(canonical))
    }

    /// The client address of a request from the TCP `peer`, given its
    /// `X-Forwarded-For` header values (in order).
    ///
    /// An untrusted peer is the client: the header is ignored (anyone can
    /// send it). From a trusted proxy, the entries are walked right to left
    /// (each proxy appends the address it saw) and the first untrusted one
    /// is the client; entries left of it were written by the client and
    /// cannot be trusted. A malformed entry stops the walk at the nearest
    /// trusted hop, so it can never select an address.
    pub fn client_ip<'a>(
        &self,
        peer: IpAddr,
        forwarded_for: impl IntoIterator<Item = &'a str>,
    ) -> IpAddr {
        if !self.contains(peer) {
            return peer;
        }
        let entries: Vec<&str> = forwarded_for
            .into_iter()
            .flat_map(|value| value.split(','))
            .map(str::trim)
            .filter(|entry| !entry.is_empty())
            .collect();
        let mut client = peer;
        for entry in entries.into_iter().rev() {
            let Some(ip) = parse_forwarded_ip(entry) else {
                break;
            };
            client = ip;
            if !self.contains(ip) {
                break;
            }
        }
        client
    }
}

/// One `X-Forwarded-For` entry: an IP, optionally with a port
/// (`1.2.3.4:5`, `[2001:db8::1]:5`).
fn parse_forwarded_ip(entry: &str) -> Option<IpAddr> {
    entry
        .parse::<IpAddr>()
        .or_else(|_| entry.parse::<SocketAddr>().map(|addr| addr.ip()))
        .ok()
        .map(|ip| ip.to_canonical())
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    /// Parses a configuration from exactly these variables.
    fn parse(vars: &[(&str, &str)]) -> Result<Config, ConfigError> {
        Config::from_lookup(|name| {
            vars.iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| value.to_string())
        })
    }

    /// The startup error message for these variables.
    fn error(vars: &[(&str, &str)]) -> String {
        parse(vars)
            .expect_err("the configuration must be rejected")
            .to_string()
    }

    fn ip(text: &str) -> IpAddr {
        text.parse().unwrap()
    }

    fn proxies(list: &str) -> TrustedProxies {
        TrustedProxies::parse(list).unwrap()
    }

    const PROD_URL: &str = "postgres://app:placeholder@db:5432/nexo";

    #[test]
    fn dev_is_the_default_with_the_local_database() {
        for vars in [
            &[][..],
            &[("NEXO_ENV", "dev")][..],
            &[("NEXO_ENV", " ")][..],
        ] {
            let config = parse(vars).unwrap();
            assert_eq!(config.environment, Environment::Dev);
            assert_eq!(config.database_url, DEV_DATABASE_URL);
            assert_eq!(config.db_pool_size, DEFAULT_DB_POOL_SIZE);
            assert_eq!(config.http, HttpSettings::default());
            assert!(!config.http.cookie_secure);
            assert!(config.seeds_demo(), "dev runs the demo seed");
        }
        let config = parse(&[("DATABASE_URL", "postgresql://u@other:5432/db")]).unwrap();
        assert_eq!(config.database_url, "postgresql://u@other:5432/db");
    }

    #[test]
    fn prod_requires_database_url() {
        for vars in [
            &[("NEXO_ENV", "prod")][..],
            &[("NEXO_ENV", "prod"), ("DATABASE_URL", "")][..],
            &[("NEXO_ENV", "prod"), ("DATABASE_URL", "   ")][..],
        ] {
            assert_eq!(error(vars), "DATABASE_URL is required when NEXO_ENV=prod");
        }
    }

    #[test]
    fn prod_has_secure_cookies_and_no_demo_seed() {
        let config = parse(&[("NEXO_ENV", "prod"), ("DATABASE_URL", PROD_URL)]).unwrap();
        assert_eq!(config.environment, Environment::Prod);
        assert_eq!(config.database_url, PROD_URL);
        assert_eq!(config.db_pool_size, DEFAULT_DB_POOL_SIZE);
        assert!(config.http.cookie_secure, "prod cookies are Secure");
        assert_eq!(config.http.trusted_proxies, TrustedProxies::default());
        assert!(!config.seeds_demo(), "prod never runs the demo seed");
    }

    #[test]
    fn unknown_environment_is_rejected() {
        for value in ["staging", "PROD", "production"] {
            assert_eq!(
                error(&[("NEXO_ENV", value)]),
                format!("NEXO_ENV must be \"dev\" or \"prod\", got \"{value}\"")
            );
        }
    }

    #[test]
    fn database_url_must_be_postgres_and_is_never_echoed() {
        let message = error(&[("DATABASE_URL", "mysql://root:hunter2@db/nexo")]);
        assert_eq!(
            message,
            "DATABASE_URL must start with postgres:// or postgresql://"
        );
        assert!(!message.contains("hunter2"));
    }

    #[test]
    fn pool_size_is_configurable_within_bounds() {
        for (value, expected) in [("1", 1), (" 20 ", 20), ("1000", 1000)] {
            let config = parse(&[("NEXO_DB_POOL_SIZE", value)]).unwrap();
            assert_eq!(config.db_pool_size, expected, "{value:?}");
        }
        for value in ["0", "1001", "-3", "ocho", "8.5"] {
            assert_eq!(
                error(&[("NEXO_DB_POOL_SIZE", value)]),
                format!("NEXO_DB_POOL_SIZE must be an integer from 1 to 1000, got \"{value}\"")
            );
        }
    }

    #[test]
    fn cookie_secure_overrides_the_environment_default() {
        let config = parse(&[("NEXO_COOKIE_SECURE", "true")]).unwrap();
        assert!(config.http.cookie_secure, "dev behind HTTPS");
        let config = parse(&[
            ("NEXO_ENV", "prod"),
            ("DATABASE_URL", PROD_URL),
            ("NEXO_COOKIE_SECURE", "false"),
        ])
        .unwrap();
        assert!(!config.http.cookie_secure, "explicit opt-out in prod");
        for value in ["yes", "1", "TRUE"] {
            assert_eq!(
                error(&[("NEXO_COOKIE_SECURE", value)]),
                format!("NEXO_COOKIE_SECURE must be \"true\" or \"false\", got \"{value}\"")
            );
        }
    }

    #[test]
    fn trusted_proxies_accept_ips_and_cidrs() {
        let config = parse(&[(
            "NEXO_TRUSTED_PROXIES",
            " 10.0.0.0/8, 192.168.1.10 ,fd00::/8,, ::1 ",
        )])
        .unwrap();
        let trusted = &config.http.trusted_proxies;
        for (address, expected) in [
            ("10.255.0.1", true),
            ("11.0.0.1", false),
            ("192.168.1.10", true),
            ("192.168.1.11", false),
            ("fd12::1", true),
            ("fe80::1", false),
            ("::1", true),
            // An IPv4-mapped IPv6 peer is its IPv4 address.
            ("::ffff:10.1.2.3", true),
        ] {
            assert_eq!(trusted.contains(ip(address)), expected, "{address}");
        }
        assert!(!TrustedProxies::default().contains(ip("10.0.0.1")));
    }

    #[test]
    fn invalid_trusted_proxy_is_rejected() {
        for entry in [
            "10.0.0.0/33",
            "fd00::/129",
            "proxy.local",
            "10.0.0.0/",
            "/8",
        ] {
            assert_eq!(
                error(&[("NEXO_TRUSTED_PROXIES", &format!("10.0.0.1, {entry}"))]),
                format!("NEXO_TRUSTED_PROXIES has an invalid IP or CIDR: \"{entry}\"")
            );
        }
    }

    #[test]
    fn debug_output_redacts_the_database_url() {
        let config = parse(&[("NEXO_ENV", "prod"), ("DATABASE_URL", PROD_URL)]).unwrap();
        let debug = format!("{config:?}");
        assert!(!debug.contains("placeholder"), "{debug}");
        assert!(debug.contains("<redacted>"), "{debug}");
    }

    #[test]
    fn untrusted_peer_ignores_forwarded_for() {
        let trusted = proxies("10.0.0.0/8");
        let peer = ip("203.0.113.7");
        assert_eq!(trusted.client_ip(peer, ["198.51.100.9"]), peer);
        // No trusted proxy configured: the header is always ignored.
        let proxy = ip("10.0.0.1");
        assert_eq!(
            TrustedProxies::default().client_ip(proxy, ["198.51.100.9"]),
            proxy
        );
    }

    #[test]
    fn trusted_peer_uses_the_rightmost_untrusted_entry() {
        let trusted = proxies("10.0.0.0/8");
        let proxy = ip("10.0.0.1");
        // One proxy.
        assert_eq!(
            trusted.client_ip(proxy, ["198.51.100.9"]),
            ip("198.51.100.9")
        );
        // A chain of trusted proxies, across several header lines.
        assert_eq!(
            trusted.client_ip(proxy, ["198.51.100.9, 10.0.0.7", "10.0.0.8"]),
            ip("198.51.100.9")
        );
        // Ports and IPv6 brackets are tolerated.
        assert_eq!(
            trusted.client_ip(proxy, ["[2001:db8::1]:443"]),
            ip("2001:db8::1")
        );
        assert_eq!(
            trusted.client_ip(proxy, ["198.51.100.9:5000"]),
            ip("198.51.100.9")
        );
        // No header: the proxy itself is the client.
        assert_eq!(trusted.client_ip(proxy, []), proxy);
    }

    #[test]
    fn spoofed_leftmost_entries_are_ignored() {
        let trusted = proxies("10.0.0.0/8");
        let proxy = ip("10.0.0.1");
        // The client sent "1.1.1.1, 10.9.9.9"; the proxy appended the real
        // peer. Only the right-most untrusted entry counts.
        assert_eq!(
            trusted.client_ip(proxy, ["1.1.1.1, 10.9.9.9, 203.0.113.7"]),
            ip("203.0.113.7")
        );
        assert_eq!(
            trusted.client_ip(proxy, ["1.1.1.1", "203.0.113.7"]),
            ip("203.0.113.7")
        );
    }

    #[test]
    fn malformed_entry_stops_at_the_nearest_trusted_hop() {
        let trusted = proxies("10.0.0.0/8");
        let proxy = ip("10.0.0.1");
        assert_eq!(
            trusted.client_ip(proxy, ["198.51.100.9, garbage, 10.0.0.7"]),
            ip("10.0.0.7")
        );
        assert_eq!(trusted.client_ip(proxy, ["unknown"]), proxy);
    }
}
