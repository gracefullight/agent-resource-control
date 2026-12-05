//! Test-database claims (TRF-017 item 2): a connection URL reduced to
//! `scheme://host:port/database`. Hand-parsed; the user, password, query
//! (`?password=`, `?sslmode=`) and fragment are dropped before the key is
//! built, and a URL with an `@` after its first `/` (a password holding an
//! unencoded `/`, `?` or `#`) yields no claim, so no credential can reach
//! the key.

/// The well-known default port of a database scheme.
fn default_port(scheme: &str) -> Option<u16> {
    Some(match scheme {
        "postgres" => 5432,
        "mysql" | "mariadb" => 3306,
        "redis" | "rediss" => 6379,
        "mongodb" => 27017,
        "sqlserver" => 1433,
        _ => return None,
    })
}

/// One spelling per server family: `postgresql` is `postgres`, `mysql2`
/// is `mysql`, `mssql` is `sqlserver`.
fn canonical(scheme: &str) -> &str {
    match scheme {
        "postgresql" | "pgsql" => "postgres",
        "mysql2" => "mysql",
        "mssql" => "sqlserver",
        other => other,
    }
}

fn host_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_')
}

/// The normalized key of a database URL, or `None` when it names no
/// single host and database exactly (a socket, file, DNS-SRV or multi-host
/// URL, a malformed port).
pub(super) fn normalize(url: &str) -> Option<String> {
    let url = url.trim();
    let url = url.strip_prefix("jdbc:").unwrap_or(url);
    let (scheme, rest) = url.split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    // A driver suffix (`postgresql+asyncpg`) names a client, not a server;
    // `+srv` resolves hosts through DNS, which is not a single host:port.
    let (base, driver) = scheme.split_once('+').unwrap_or((&scheme, ""));
    if driver == "srv"
        || base.is_empty()
        || !base.starts_with(|c: char| c.is_ascii_lowercase())
        || !base
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return None;
    }
    let scheme = canonical(base);
    let full = rest;
    let rest = rest.split(['?', '#']).next()?;
    let (authority, path) = rest.split_once('/')?;
    // A password may hold an unencoded `/`, `?` or `#`, so an `@` anywhere
    // after the first `/` means the authority boundary is ambiguous and part
    // of the userinfo could be read as host, port or database: no claim.
    if full[authority.len()..].contains('@') {
        return None;
    }
    let hostport = authority
        .rsplit_once('@')
        .map_or(authority, |(_, after)| after);
    let (host, port) = if let Some(bracketed) = hostport.strip_prefix('[') {
        let (inner, after) = bracketed.split_once(']')?;
        if inner.is_empty() || !inner.bytes().all(|b| b.is_ascii_hexdigit() || b == b':') {
            return None;
        }
        let port = match after {
            "" => None,
            _ => Some(after.strip_prefix(':')?),
        };
        (format!("[{}]", inner.to_ascii_lowercase()), port)
    } else {
        let (host, port) = match hostport.rsplit_once(':') {
            Some((host, port)) => (host, Some(port)),
            None => (hostport, None),
        };
        if host.is_empty() || !host.bytes().all(host_char) {
            return None;
        }
        (host.to_ascii_lowercase(), port)
    };
    let port = match port {
        Some(port) => {
            let value: u16 = port.parse().ok()?;
            (value >= 1 && value.to_string() == port).then_some(value)?
        }
        None => default_port(scheme)?,
    };
    let database = path.split('/').next()?;
    if database.is_empty() || !database.bytes().all(|b| b.is_ascii_graphic() && b != b'@') {
        return None;
    }
    Some(format!("{scheme}://{host}:{port}/{database}"))
}
