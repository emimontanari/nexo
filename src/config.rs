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
//! | `NEXO_COOKIE_SECURE`   | dev: `false`; prod: `true`               | `Secure` attribute of the session cookie, and the `Strict-Transport-Security` header |
//! | `NEXO_TRUSTED_PROXIES` | empty (trust no proxy)                   | comma-separated IPs/CIDRs whose `X-Forwarded-For` the login limiter trusts, and whose `X-Forwarded-Proto`/`-Host` the origin check does; `/0` is rejected |
//! | `NEXO_DEMO_PASSWORD`   | `nexo-demo123`                           | password of the demo accounts (the seed only runs in `dev`) |
//! | `NEXO_PUBLIC_URL`      | unset                                    | address of the site (`https://nexo.example.com`), for the whole link `nexo setup` prints; when set, the only origin whose requests may change anything ([`crate::origin`]) |
//!
//! A variable set to an empty (or blank) value counts as unset; a value that
//! is not valid UTF-8 is an error. Numbers (pool size, CIDR prefixes) are
//! plain decimal digits.
//!
//! `NEXO_VERSION` (the release, set by the image from its `GIT_SHA` build
//! arg) is informational and outside that validation: see
//! [`release_version`].

use std::collections::HashMap;
use std::ffi::OsString;
use std::fmt;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;

/// Database used in `dev` when `DATABASE_URL` is unset (docker-compose.yml).
pub const DEV_DATABASE_URL: &str = "postgres://nexo:nexo@localhost:5433/nexo";
/// Default `NEXO_DB_POOL_SIZE`.
pub const DEFAULT_DB_POOL_SIZE: u32 = 8;
/// Largest accepted `NEXO_DB_POOL_SIZE`.
pub const MAX_DB_POOL_SIZE: u32 = 1000;
/// Default `NEXO_DEMO_PASSWORD` (the demo accounts of the README).
pub const DEFAULT_DEMO_PASSWORD: &str = "nexo-demo123";
/// Exit code of a server that refuses to start on an invalid configuration.
pub const INVALID_CONFIG_EXIT_CODE: i32 = 1;
/// Every variable this module reads.
pub const VARIABLES: [&str; 7] = [
    "NEXO_ENV",
    "DATABASE_URL",
    "NEXO_DB_POOL_SIZE",
    "NEXO_COOKIE_SECURE",
    "NEXO_TRUSTED_PROXIES",
    "NEXO_DEMO_PASSWORD",
    "NEXO_PUBLIC_URL",
];

/// The variable holding the release version (see [`release_version`]).
pub const VERSION_VARIABLE: &str = "NEXO_VERSION";
/// The release version of a build without `NEXO_VERSION` (a local build).
pub const DEV_VERSION: &str = "dev";

/// The release version this process reports (`nexo version`, startup log):
/// `NEXO_VERSION` trimmed, or [`DEV_VERSION`] when it is unset, blank or not
/// valid UTF-8. Purely informational, so it never stops startup.
pub fn release_version(lookup: impl Fn(&str) -> Option<OsString>) -> String {
    lookup(VERSION_VARIABLE)
        .and_then(|value| value.into_string().ok())
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| DEV_VERSION.to_string())
}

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

/// Why the server refuses to start: the line `main` prints to stderr and
/// the process exit code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StartupFailure {
    pub message: String,
    pub exit_code: i32,
}

/// Per-request HTTP settings, provided to every server function by the
/// router (`crate::router::build_router_with`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HttpSettings {
    /// Whether the session cookie carries the `Secure` attribute (sent by
    /// the browser over HTTPS only).
    pub cookie_secure: bool,
    /// Reverse proxies whose `X-Forwarded-*` headers are trusted.
    pub trusted_proxies: TrustedProxies,
    /// [`Config::public_url`], for the origin check ([`crate::origin`]).
    pub public_url: Option<String>,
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
    /// Password of the demo accounts written by the `dev` seed. Used
    /// verbatim; `Debug` redacts it.
    pub demo_password: String,
    /// The address people open the site at, without a trailing slash
    /// (`https://nexo.example.com`): `nexo setup` prints whole links with
    /// it, and the origin check compares with it. Pages do not need it:
    /// they use the origin they are served from.
    pub public_url: Option<String>,
}

impl fmt::Debug for Config {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Config")
            .field("environment", &self.environment)
            .field("database_url", &"<redacted>")
            .field("db_pool_size", &self.db_pool_size)
            .field("http", &self.http)
            .field("demo_password", &"<redacted>")
            .field("public_url", &self.public_url)
            .finish()
    }
}

impl Config {
    /// Reads the configuration from the process environment.
    pub fn from_env() -> Result<Config, ConfigError> {
        Config::from_os_lookup(|name| std::env::var_os(name))
    }

    /// The startup step of `main`: the configuration read through `lookup`
    /// (`std::env::var_os` in production), or the stderr line and exit code
    /// that stop the process.
    pub fn for_startup(
        lookup: impl Fn(&str) -> Option<OsString>,
    ) -> Result<Config, StartupFailure> {
        Config::from_os_lookup(lookup).map_err(|e| StartupFailure {
            message: format!("nexo: invalid configuration: {e}"),
            exit_code: INVALID_CONFIG_EXIT_CODE,
        })
    }

    /// Reads the configuration through an OS-string `lookup`: a value that is
    /// not valid UTF-8 is an error (never silently unset, never echoed).
    pub fn from_os_lookup(
        lookup: impl Fn(&str) -> Option<OsString>,
    ) -> Result<Config, ConfigError> {
        let mut values = HashMap::new();
        for name in VARIABLES {
            if let Some(value) = lookup(name) {
                let value = value
                    .into_string()
                    .map_err(|_| ConfigError(format!("{name} must be valid UTF-8")))?;
                values.insert(name, value);
            }
        }
        Config::from_lookup(|name| values.get(name).cloned())
    }

    /// Reads the configuration through `lookup` (variable name → value).
    pub fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> Result<Config, ConfigError> {
        // The one blank-as-unset rule (e.g. `VAR=` in a compose file): a
        // blank value is `None`; any other value is returned verbatim.
        let raw = |name: &str| lookup(name).filter(|value| !value.trim().is_empty());
        // Settings are compared and echoed without surrounding whitespace.
        let var = |name: &str| raw(name).map(|value| value.trim().to_string());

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

        let db_pool_size = match var("NEXO_DB_POOL_SIZE") {
            Some(size) => decimal::<u32>(&size)
                .filter(|size| (1..=MAX_DB_POOL_SIZE).contains(size))
                .ok_or_else(|| {
                    ConfigError(format!(
                        "NEXO_DB_POOL_SIZE must be an integer from 1 to {MAX_DB_POOL_SIZE}, \
                         got \"{size}\""
                    ))
                })?,
            None => DEFAULT_DB_POOL_SIZE,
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

        let demo_password =
            raw("NEXO_DEMO_PASSWORD").unwrap_or_else(|| DEFAULT_DEMO_PASSWORD.to_string());

        // Never echoed: it could carry credentials.
        let public_url = match var("NEXO_PUBLIC_URL") {
            Some(url) => Some(site_address(&url).ok_or_else(|| {
                ConfigError(
                    "NEXO_PUBLIC_URL must be the address of the site, like \
                     https://nexo.example.com (http or https, without a path)"
                        .to_string(),
                )
            })?),
            None => None,
        };

        Ok(Config {
            environment,
            database_url,
            db_pool_size,
            http: HttpSettings {
                cookie_secure,
                trusted_proxies,
                public_url: public_url.clone(),
            },
            demo_password,
            public_url,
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
    /// Parses `addr` or `addr/prefix` (the prefix in plain decimal digits).
    /// An IPv4-mapped IPv6 range (`::ffff:10.0.0.0/104`) becomes the IPv4
    /// range it denotes (`10.0.0.0/8`), so it matches plain IPv4 peers.
    fn parse(entry: &str) -> Option<IpNet> {
        let (addr, prefix) = match entry.split_once('/') {
            Some((addr, prefix)) => (addr, Some(prefix)),
            None => (entry, None),
        };
        let addr: IpAddr = addr.parse().ok()?;
        let max = if addr.is_ipv4() { 32 } else { 128 };
        let prefix = match prefix {
            Some(prefix) => decimal::<u8>(prefix).filter(|p| *p <= max)?,
            None => max,
        };
        if let IpAddr::V6(v6) = addr {
            if let (Some(v4), true) = (v6.to_ipv4_mapped(), prefix >= 96) {
                return Some(IpNet {
                    addr: IpAddr::V4(v4),
                    prefix: prefix - 96,
                });
            }
        }
        Some(IpNet { addr, prefix })
    }

    /// Whether `ip` (of the same family) lies inside this network.
    ///
    /// The mask keeps the top `prefix` bits: `MAX << (bits - prefix)`. A
    /// full-length prefix (`/32`, `/128`) shifts by 0 and keeps every bit
    /// (exact address). A `/0` would shift by the full width, which
    /// `checked_shl` reports as `None`; `unwrap_or(0)` turns it into the
    /// empty mask, so `/0` matches every address of its family (see the
    /// `zero_and_full_length_prefixes` test). `TrustedProxies::parse`
    /// rejects `/0`, so a configured network never has it.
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
    /// Parses a comma-separated list of IPs and CIDRs (`172.18.0.1`,
    /// `10.0.1.0/24`, `fd00:1::/64`). A `/0` range (`0.0.0.0/0`, `::/0`)
    /// is rejected: it would let any client choose its rate-limit address.
    pub fn parse(list: &str) -> Result<TrustedProxies, ConfigError> {
        list.split(',')
            .map(str::trim)
            .filter(|entry| !entry.is_empty())
            .map(|entry| match IpNet::parse(entry) {
                None => Err(ConfigError(format!(
                    "NEXO_TRUSTED_PROXIES has an invalid IP or CIDR: \"{entry}\""
                ))),
                Some(net) if net.prefix == 0 => Err(ConfigError(format!(
                    "NEXO_TRUSTED_PROXIES must not contain a /0 range (it would trust every \
                     address): \"{entry}\""
                ))),
                Some(net) => Ok(net),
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

/// `url` without its trailing slash when it is just the address of a site:
/// `http` or `https` and a host, maybe with a port.
fn site_address(url: &str) -> Option<String> {
    // `Uri` drops a fragment instead of refusing it.
    let uri: axum::http::Uri = url.parse().ok().filter(|_| !url.contains('#'))?;
    let scheme = uri.scheme_str().filter(|s| ["http", "https"].contains(s))?;
    let authority = uri.authority().filter(|a| !a.as_str().contains('@'))?;
    let bare = uri.path_and_query().is_none_or(|rest| rest.as_str() == "/");
    bare.then(|| format!("{scheme}://{authority}"))
}

/// A number written in plain decimal digits only: no sign (`+5`), spaces or
/// other notation; leading zeros are fine.
fn decimal<T: std::str::FromStr>(text: &str) -> Option<T> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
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
    use std::ffi::OsString;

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
    fn pool_size_blank_is_unset_and_errors_echo_the_trimmed_value() {
        for value in ["", "   "] {
            let config = parse(&[("NEXO_DB_POOL_SIZE", value)]).unwrap();
            assert_eq!(config.db_pool_size, DEFAULT_DB_POOL_SIZE, "{value:?}");
        }
        assert_eq!(
            error(&[("NEXO_DB_POOL_SIZE", " 0 ")]),
            "NEXO_DB_POOL_SIZE must be an integer from 1 to 1000, got \"0\""
        );
    }

    #[test]
    fn public_url_is_the_address_of_the_site() {
        for vars in [&[][..], &[("NEXO_PUBLIC_URL", " ")][..]] {
            assert_eq!(parse(vars).unwrap().public_url, None);
        }
        for (value, expected) in [
            ("https://nexo.acme.test", "https://nexo.acme.test"),
            (" https://nexo.acme.test/ ", "https://nexo.acme.test"),
            ("http://127.0.0.1:3050", "http://127.0.0.1:3050"),
        ] {
            let config = parse(&[("NEXO_PUBLIC_URL", value)]).unwrap();
            assert_eq!(config.public_url.as_deref(), Some(expected), "{value}");
            assert_eq!(config.http.public_url, config.public_url, "{value}");
        }
        for value in [
            "nexo.acme.test",
            "ftp://nexo.acme.test",
            "https://",
            "https://nexo.acme.test/rrhh",
            "https://nexo.acme.test/?a=1",
            "https://nexo.acme.test/#a",
            "https://ana:hunter2@nexo.acme.test",
            "https://nexo acme.test",
        ] {
            assert_eq!(
                error(&[("NEXO_PUBLIC_URL", value)]),
                "NEXO_PUBLIC_URL must be the address of the site, like https://nexo.example.com \
                 (http or https, without a path)",
                "{value}"
            );
        }
    }

    #[test]
    fn demo_password_defaults_and_blank_counts_as_unset() {
        assert_eq!(DEFAULT_DEMO_PASSWORD, "nexo-demo123");
        for vars in [
            &[][..],
            &[("NEXO_DEMO_PASSWORD", "")][..],
            &[("NEXO_DEMO_PASSWORD", "   ")][..],
        ] {
            assert_eq!(parse(vars).unwrap().demo_password, DEFAULT_DEMO_PASSWORD);
        }
        // A non-blank password is used verbatim (surrounding spaces included).
        let config = parse(&[("NEXO_DEMO_PASSWORD", " otra clave ")]).unwrap();
        assert_eq!(config.demo_password, " otra clave ");
        let debug = format!("{config:?}");
        assert!(!debug.contains("otra clave"), "{debug}");
    }

    /// `main`'s startup step over exactly these (UTF-8) variables.
    fn startup(vars: &[(&str, &str)]) -> Result<Config, StartupFailure> {
        Config::for_startup(|name| {
            vars.iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| OsString::from(value))
        })
    }

    #[test]
    fn invalid_configuration_stops_startup_with_exit_code_1() {
        let failure = startup(&[("NEXO_ENV", "staging")]).expect_err("startup must stop");
        assert_eq!(
            failure,
            StartupFailure {
                message: "nexo: invalid configuration: NEXO_ENV must be \"dev\" or \"prod\", \
                          got \"staging\""
                    .to_string(),
                exit_code: 1,
            }
        );
        // A rejected URL never reaches stderr.
        let failure = startup(&[("DATABASE_URL", "mysql://root:hunter2@db/nexo")])
            .expect_err("startup must stop");
        assert_eq!(failure.exit_code, 1);
        assert_eq!(
            failure.message,
            "nexo: invalid configuration: DATABASE_URL must start with postgres:// or postgresql://"
        );
        // A valid environment starts with exactly the parsed configuration.
        assert_eq!(startup(&[]).ok(), parse(&[]).ok());
    }

    #[cfg(unix)]
    #[test]
    fn non_utf8_value_is_an_invalid_configuration() {
        use std::os::unix::ffi::OsStringExt;

        for name in VARIABLES {
            let failure = Config::for_startup(|key| {
                if key == name {
                    Some(OsString::from_vec(b"postgres://u:hunter2\xff@h/d".to_vec()))
                } else {
                    None
                }
            })
            .expect_err("a non-UTF-8 value must stop startup");
            assert_eq!(
                failure,
                StartupFailure {
                    message: format!("nexo: invalid configuration: {name} must be valid UTF-8"),
                    exit_code: 1,
                },
                "{name}"
            );
        }
    }

    #[test]
    fn numbers_are_plain_decimal_digits() {
        for (value, echoed) in [("+5", "+5"), (" +5 ", "+5"), ("5 0", "5 0"), ("0x8", "0x8")] {
            assert_eq!(
                error(&[("NEXO_DB_POOL_SIZE", value)]),
                format!("NEXO_DB_POOL_SIZE must be an integer from 1 to 1000, got \"{echoed}\"")
            );
        }
        assert_eq!(
            parse(&[("NEXO_DB_POOL_SIZE", "007")]).unwrap().db_pool_size,
            7
        );
        for entry in ["10.0.0.0/+8", "fd00::/+64"] {
            assert_eq!(
                error(&[("NEXO_TRUSTED_PROXIES", entry)]),
                format!("NEXO_TRUSTED_PROXIES has an invalid IP or CIDR: \"{entry}\"")
            );
        }
    }

    #[test]
    fn trusting_every_address_is_rejected() {
        for entry in ["0.0.0.0/0", "::/0", "10.1.2.3/0", "::ffff:0.0.0.0/96"] {
            assert_eq!(
                error(&[("NEXO_TRUSTED_PROXIES", &format!("10.0.0.1, {entry}"))]),
                format!(
                    "NEXO_TRUSTED_PROXIES must not contain a /0 range (it would trust every \
                     address): \"{entry}\""
                )
            );
        }
        let failure = startup(&[("NEXO_TRUSTED_PROXIES", "0.0.0.0/0")]).unwrap_err();
        assert_eq!(failure.exit_code, 1);
    }

    #[test]
    fn ipv4_mapped_trusted_range_matches_plain_ipv4() {
        let mapped = proxies("::ffff:10.0.0.0/104, ::ffff:192.0.2.7");
        assert_eq!(mapped, proxies("10.0.0.0/8, 192.0.2.7/32"));
        for (address, expected) in [
            ("10.1.2.3", true),
            ("::ffff:10.1.2.3", true),
            ("11.0.0.1", false),
            ("192.0.2.7", true),
            ("192.0.2.8", false),
        ] {
            assert_eq!(mapped.contains(ip(address)), expected, "{address}");
        }
        assert_eq!(
            mapped.client_ip(ip("10.0.0.1"), ["203.0.113.7"]),
            ip("203.0.113.7")
        );
    }

    #[test]
    fn zero_and_full_length_prefixes() {
        // `parse` rejects /0, but the mask itself handles it: /0 matches
        // every address of its family, whatever the host bits.
        let all_v4 = IpNet {
            addr: ip("10.1.2.3"),
            prefix: 0,
        };
        for address in ["0.0.0.0", "192.168.0.1", "255.255.255.255"] {
            assert!(all_v4.contains(ip(address)), "{address}");
        }
        assert!(!all_v4.contains(ip("2001:db8::1")));
        let all_v6 = IpNet {
            addr: ip("::"),
            prefix: 0,
        };
        for address in [
            "::",
            "2001:db8::1",
            "ffff:ffff:ffff:ffff:ffff:ffff:ffff:ffff",
        ] {
            assert!(all_v6.contains(ip(address)), "{address}");
        }
        assert!(!all_v6.contains(ip("10.0.0.1")));
        // /31 boundary.
        let pair = proxies("10.0.0.0/31");
        assert!(pair.contains(ip("10.0.0.1")));
        assert!(!pair.contains(ip("10.0.0.2")));
        // An empty list trusts nothing.
        assert_eq!(
            TrustedProxies::parse(" , ,").unwrap(),
            TrustedProxies::default()
        );
        // A full-length prefix is the exact address.
        let exact = proxies("192.0.2.7/32, 2001:db8::7/128");
        for (address, expected) in [
            ("192.0.2.7", true),
            ("192.0.2.6", false),
            ("192.0.2.8", false),
            ("2001:db8::7", true),
            ("2001:db8::6", false),
            ("2001:db8::8", false),
        ] {
            assert_eq!(exact.contains(ip(address)), expected, "{address}");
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
            "10.0.0.1:80",
            "[::1]",
            "10.0.0.0/8/8",
            "10.0.0.0/-1",
            "fe80::1%en0",
            "10.0.0",
            "10.0.0.0/ 8",
            "::ffff:10.0.0.0/129",
        ] {
            assert_eq!(
                error(&[("NEXO_TRUSTED_PROXIES", &format!("10.0.0.1, {entry}"))]),
                format!("NEXO_TRUSTED_PROXIES has an invalid IP or CIDR: \"{entry}\"")
            );
        }
    }

    #[test]
    fn no_error_or_debug_output_echoes_the_database_password() {
        for vars in [
            &[("DATABASE_URL", "hunter2://x")][..],
            &[("DATABASE_URL", "POSTGRES://u:hunter2@h/d")][..],
            &[
                ("NEXO_ENV", "prod"),
                ("DATABASE_URL", "mysql://u:hunter2@h/d"),
            ][..],
            &[
                ("DATABASE_URL", "postgres://u:hunter2@h/d"),
                ("NEXO_DB_POOL_SIZE", "x"),
            ][..],
            &[
                ("DATABASE_URL", "postgres://u:hunter2@h/d"),
                ("NEXO_COOKIE_SECURE", "x"),
            ][..],
            &[
                ("DATABASE_URL", "postgres://u:hunter2@h/d"),
                ("NEXO_TRUSTED_PROXIES", "x"),
            ][..],
        ] {
            let e = parse(vars).unwrap_err();
            assert!(!format!("{e} {e:?}").contains("hunter2"), "{e:?}");
        }
        let config = parse(&[
            ("DATABASE_URL", "postgres://u:hunter2@h/d"),
            ("NEXO_TRUSTED_PROXIES", "10.0.0.1"),
        ])
        .unwrap();
        assert!(!format!("{config:?} {config:#?}").contains("hunter2"));
    }

    #[test]
    fn settings_are_trimmed_and_checked_in_order() {
        // The first invalid variable (NEXO_ENV) is the one reported.
        assert!(error(&[("NEXO_ENV", "x"), ("NEXO_DB_POOL_SIZE", "0")]).starts_with("NEXO_ENV"));
        let config = parse(&[
            ("NEXO_ENV", " prod "),
            ("DATABASE_URL", " postgres://h/d "),
            ("NEXO_COOKIE_SECURE", " false "),
        ])
        .unwrap();
        assert_eq!(config.environment, Environment::Prod);
        assert_eq!(config.database_url, "postgres://h/d");
        assert!(!config.http.cookie_secure);
        // Blank values fall back to the defaults.
        let config = parse(&[
            ("NEXO_ENV", "prod"),
            ("DATABASE_URL", "postgres://h/d"),
            ("NEXO_COOKIE_SECURE", " "),
            ("NEXO_DB_POOL_SIZE", "  "),
        ])
        .unwrap();
        assert!(config.http.cookie_secure);
        assert_eq!(config.db_pool_size, DEFAULT_DB_POOL_SIZE);
    }

    #[test]
    fn forwarded_for_walk_edge_cases() {
        let trusted = proxies("10.0.0.0/8");
        let proxy = ip("10.0.0.1");
        // IPv4-mapped entries are canonicalised; a mapped trusted hop is skipped.
        assert_eq!(
            trusted.client_ip(proxy, ["::ffff:203.0.113.7"]),
            ip("203.0.113.7")
        );
        assert_eq!(
            trusted.client_ip(proxy, ["203.0.113.7, ::ffff:10.0.0.9"]),
            ip("203.0.113.7")
        );
        // A mapped peer is trusted (or not) as its IPv4 address.
        assert_eq!(
            trusted.client_ip(ip("::ffff:10.0.0.1"), ["203.0.113.7"]),
            ip("203.0.113.7")
        );
        assert_eq!(
            trusted.client_ip(ip("::ffff:11.0.0.1"), ["203.0.113.7"]),
            ip("::ffff:11.0.0.1")
        );
        assert_eq!(trusted.client_ip(proxy, ["2001:db8::5"]), ip("2001:db8::5"));
        // Malformed right-most entries stop at the proxy, never at a spoof.
        for header in [
            "[2001:db8::5]",
            "1.1.1.1, bogus",
            "1.1.1.1, 300.1.1.1",
            "1.1.1.1, \u{fffd}",
            "203.0.113.7:",
        ] {
            assert_eq!(trusted.client_ip(proxy, [header]), proxy, "{header}");
        }
        // Empty entries are ignored.
        assert_eq!(
            trusted.client_ip(proxy, [" , 203.0.113.7 ,"]),
            ip("203.0.113.7")
        );
        // All hops trusted: the left-most trusted hop.
        assert_eq!(
            trusted.client_ip(proxy, ["10.0.0.5, 10.0.0.6"]),
            ip("10.0.0.5")
        );
        // Many spoofed entries on the left, one real client.
        let many = (0..50)
            .map(|i| format!("198.51.100.{i}"))
            .collect::<Vec<_>>()
            .join(", ")
            + ", 203.0.113.7";
        assert_eq!(trusted.client_ip(proxy, [many.as_str()]), ip("203.0.113.7"));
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

    /// The release version read from exactly this `NEXO_VERSION` value.
    fn version_of(value: Option<OsString>) -> String {
        release_version(|name| {
            assert_eq!(name, VERSION_VARIABLE, "reads only NEXO_VERSION");
            value.clone()
        })
    }

    #[test]
    fn release_version_is_nexo_version_or_dev() {
        assert_eq!(VERSION_VARIABLE, "NEXO_VERSION");
        assert_eq!(DEV_VERSION, "dev");
        // The image sets it from the GIT_SHA build arg.
        assert_eq!(version_of(Some("abc1234".into())), "abc1234");
        assert_eq!(version_of(Some("  abc1234\n".into())), "abc1234");
        // Unset or blank: a local, unreleased build.
        for unset in [None, Some("".into()), Some("  ".into())] {
            assert_eq!(version_of(unset.clone()), "dev", "{unset:?}");
        }
        // Not part of the validated configuration: never stops startup.
        assert!(!VARIABLES.contains(&VERSION_VARIABLE));
    }

    #[cfg(unix)]
    #[test]
    fn non_utf8_release_version_is_dev() {
        use std::os::unix::ffi::OsStringExt;

        assert_eq!(
            version_of(Some(OsString::from_vec(b"ab\xff".to_vec()))),
            "dev"
        );
    }
}
