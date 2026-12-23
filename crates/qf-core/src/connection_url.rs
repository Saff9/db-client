use crate::DriverKind;

/// Parsed fields from a pasted connection URL.
///
/// The URL is never logged. UI callers store it only in the encrypted URI field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedConnectionUrl {
    pub driver: DriverKind,
    pub host: String,
    pub port: Option<u16>,
    pub username: Option<String>,
    pub password: Option<String>,
    pub database: Option<String>,
    pub ssl: bool,
}

/// Basic percent-decoding for userinfo and database names.
fn pct_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(h) = u8::from_str_radix(&input[i + 1..i + 3], 16) {
                out.push(h);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn strip_scheme<'a>(raw: &'a str, scheme: &str) -> Option<&'a str> {
    let lower = raw.to_ascii_lowercase();
    let prefix = format!("{}://", scheme);
    lower.strip_prefix(&prefix).map(|_| &raw[prefix.len()..])
}

/// Parse a pasted database URL into the connection form fields.
///
/// Supports PostgreSQL, MySQL, MariaDB, MongoDB, Redis and SQLite URLs.
/// Leading/trailing whitespace is ignored. Unknown schemes and malformed
/// authority sections return `None` instead of guessing.
pub fn parse_connection_url(raw: &str) -> Option<ParsedConnectionUrl> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }

    if raw.eq_ignore_ascii_case("sqlite::memory:") || raw.eq_ignore_ascii_case("sqlite::memory") {
        return Some(ParsedConnectionUrl {
            driver: DriverKind::Sqlite,
            host: String::new(),
            port: None,
            username: None,
            password: None,
            database: Some(":memory:".to_string()),
            ssl: false,
        });
    }

    if let Some(rest) = strip_scheme(raw, "sqlite") {
        return Some(ParsedConnectionUrl {
            driver: DriverKind::Sqlite,
            host: String::new(),
            port: None,
            username: None,
            password: None,
            database: Some(rest.to_string()),
            ssl: false,
        });
    }

    let (driver, rest) = if let Some(rest) = strip_scheme(raw, "postgres") {
        (DriverKind::Postgres, rest)
    } else if let Some(rest) = strip_scheme(raw, "postgresql") {
        (DriverKind::Postgres, rest)
    } else if let Some(rest) = strip_scheme(raw, "mysql") {
        (DriverKind::Mysql, rest)
    } else if let Some(rest) = strip_scheme(raw, "mariadb") {
        (DriverKind::Mariadb, rest)
    } else if let Some(rest) = strip_scheme(raw, "mongodb") {
        (DriverKind::Mongodb, rest)
    } else if let Some(rest) = strip_scheme(raw, "mongodb+srv") {
        (DriverKind::Mongodb, rest)
    } else if let Some(rest) = strip_scheme(raw, "redis") {
        (DriverKind::Redis, rest)
    } else if let Some(rest) = strip_scheme(raw, "rediss") {
        (DriverKind::Redis, rest)
    } else {
        return None;
    };

    let ssl = lower_has_prefix(raw, "rediss://")
        || raw.to_ascii_lowercase().contains("sslmode=require")
        || raw.to_ascii_lowercase().contains("tls=true");

    // Strip query/fragment before splitting the path so '?' in a password is
    // not mistaken for a path separator.
    let without_query = rest.split(['?', '#']).next().unwrap_or(rest);
    let (authority, path) = match without_query.find('/') {
        Some(idx) => (&without_query[..idx], &without_query[idx + 1..]),
        None => (without_query, ""),
    };
    if authority.is_empty() {
        return None;
    }

    let (userinfo, hostport) = match authority.rfind('@') {
        Some(idx) => {
            let info = &authority[..idx];
            let host = &authority[idx + 1..];
            (Some(info), host)
        }
        None => (None, authority),
    };
    if hostport.is_empty() {
        return None;
    }

    let (username, password) = match userinfo {
        Some(info) => match info.split_once(':') {
            Some((user, pass)) => (Some(pct_decode(user)), Some(pct_decode(pass))),
            None => (Some(pct_decode(info)), None),
        },
        None => (None, None),
    };

    let (host, port) = if hostport.starts_with('[') {
        let end = hostport.find(']')?;
        let host = &hostport[1..end];
        let tail = &hostport[end + 1..];
        let port = tail.strip_prefix(':').and_then(|p| p.parse::<u16>().ok());
        (host.to_string(), port)
    } else if let Some((h, p)) = hostport.rsplit_once(':') {
        if p.chars().all(|c| c.is_ascii_digit()) {
            (h.to_string(), p.parse::<u16>().ok())
        } else {
            (hostport.to_string(), None)
        }
    } else {
        (hostport.to_string(), None)
    };
    if host.is_empty() {
        return None;
    }

    // MongoDB may contain multiple hosts; keep the first one for the simple
    // form but preserve the complete URI in the encrypted URI field.
    let host = host.split(',').next().unwrap_or(&host).to_string();
    let database = if path.is_empty() {
        None
    } else {
        let db = path.split('/').next().unwrap_or(path);
        if db.is_empty() {
            None
        } else {
            Some(pct_decode(db))
        }
    };

    Some(ParsedConnectionUrl {
        driver,
        host,
        port,
        username,
        password,
        database,
        ssl,
    })
}

fn lower_has_prefix(value: &str, prefix: &str) -> bool {
    value.len() >= prefix.len()
        && value
            .get(..prefix.len())
            .map(|s| s.eq_ignore_ascii_case(prefix))
            .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_postgres_url() {
        let parsed = parse_connection_url("postgres://alice:p%40ss@db.local:5432/app?sslmode=require").unwrap();
        assert_eq!(parsed.driver, DriverKind::Postgres);
        assert_eq!(parsed.host, "db.local");
        assert_eq!(parsed.port, Some(5432));
        assert_eq!(parsed.username.as_deref(), Some("alice"));
        assert_eq!(parsed.password.as_deref(), Some("p@ss"));
        assert_eq!(parsed.database.as_deref(), Some("app"));
        assert!(parsed.ssl);
    }

    #[test]
    fn parses_mongo_srv_url() {
        let parsed = parse_connection_url("mongodb+srv://user:pass@cluster.example.com/mydb").unwrap();
        assert_eq!(parsed.driver, DriverKind::Mongodb);
        assert_eq!(parsed.host, "cluster.example.com");
        assert_eq!(parsed.database.as_deref(), Some("mydb"));
        assert_eq!(parsed.port, None);
    }

    #[test]
    fn parses_redis_and_sqlite() {
        let redis = parse_connection_url("rediss://:secret@cache:6380/2").unwrap();
        assert_eq!(redis.driver, DriverKind::Redis);
        assert_eq!(redis.password.as_deref(), Some("secret"));
        assert_eq!(redis.database.as_deref(), Some("2"));
        assert!(redis.ssl);
        let sqlite = parse_connection_url("sqlite:///tmp/data.db").unwrap();
        assert_eq!(sqlite.driver, DriverKind::Sqlite);
        assert_eq!(sqlite.database.as_deref(), Some("/tmp/data.db"));
    }

    #[test]
    fn rejects_invalid_urls() {
        assert!(parse_connection_url("not-a-url").is_none());
        assert!(parse_connection_url("postgres://").is_none());
        assert!(parse_connection_url("http://user@localhost/db").is_none());
    }
}
