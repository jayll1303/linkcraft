//! What a dependency says about the world around a program.

/// Client libraries that are only used to talk to one kind of database or queue.
const RUST: [(&str, &str); 20] = [
    ("rusqlite", "SQLite"),
    ("libsqlite3-sys", "SQLite"),
    ("postgres", "PostgreSQL"),
    ("tokio-postgres", "PostgreSQL"),
    ("mysql", "MySQL"),
    ("mysql_async", "MySQL"),
    ("redis", "Redis"),
    ("fred", "Redis"),
    ("mongodb", "MongoDB"),
    ("rocksdb", "RocksDB"),
    ("scylla", "ScyllaDB"),
    ("elasticsearch", "Elasticsearch"),
    ("clickhouse", "ClickHouse"),
    ("rdkafka", "Kafka"),
    ("kafka", "Kafka"),
    ("lapin", "RabbitMQ"),
    ("async-nats", "NATS"),
    ("nats", "NATS"),
    ("rumqttc", "MQTT"),
    ("aws-sdk-dynamodb", "DynamoDB"),
];

/// The same for JavaScript.
const JAVASCRIPT: [(&str, &str); 22] = [
    ("pg", "PostgreSQL"),
    ("postgres", "PostgreSQL"),
    ("pg-promise", "PostgreSQL"),
    ("mysql", "MySQL"),
    ("mysql2", "MySQL"),
    ("mariadb", "MariaDB"),
    ("mssql", "SQL Server"),
    ("better-sqlite3", "SQLite"),
    ("sqlite3", "SQLite"),
    ("redis", "Redis"),
    ("ioredis", "Redis"),
    ("@redis/client", "Redis"),
    ("mongodb", "MongoDB"),
    ("mongoose", "MongoDB"),
    ("cassandra-driver", "Cassandra"),
    ("@elastic/elasticsearch", "Elasticsearch"),
    ("@clickhouse/client", "ClickHouse"),
    ("@aws-sdk/client-dynamodb", "DynamoDB"),
    ("kafkajs", "Kafka"),
    ("amqplib", "RabbitMQ"),
    ("nats", "NATS"),
    ("mqtt", "MQTT"),
];

fn find(all: &[(&str, &'static str)], package: &str) -> Option<&'static str> {
    let hit = all.iter().find(|(name, _)| *name == package);
    hit.map(|(_, service)| *service)
}

/// The database or queue that a JavaScript dependency connects to.
pub(super) fn javascript(package: &str) -> Option<&'static str> {
    find(&JAVASCRIPT, package)
}

/// Databases and queues that a Rust dependency connects to.
pub(super) fn rust(package: &str, features: &[String]) -> Vec<&'static str> {
    // These speak to several databases and say in their features to which.
    if ["sqlx", "diesel", "diesel-async"].contains(&package) {
        let mut out: Vec<&str> = (features.iter())
            .filter_map(|f| match f.split('-').next()? {
                "sqlite" => Some("SQLite"),
                "postgres" => Some("PostgreSQL"),
                "mysql" => Some("MySQL"),
                _ => None,
            })
            .collect();
        out.sort_unstable();
        out.dedup();
        return out;
    }
    find(&RUST, package).into_iter().collect()
}

/// `owner/name` of a Git address, without anything that could be a password.
pub(super) fn repository(url: &str) -> String {
    let url = url.split(['?', '#']).next().unwrap_or("");
    let (scheme, rest) = url.split_once("://").unwrap_or(("", url));
    // A folder on this computer says something about its owner.
    if scheme.ends_with("file") {
        return "another repository".into();
    }
    // `git@host:owner/name` has no scheme and a colon before the path.
    let path = if scheme.is_empty() {
        rest.rsplit_once(':').map_or(rest, |(_, path)| path)
    } else {
        rest.split_once('/').map_or("", |(_, path)| path)
    };
    let parts: Vec<&str> = (path.split('/'))
        .filter(|p| !p.is_empty() && !p.contains(['@', ':']))
        .collect();
    match parts[..] {
        [.., owner, name] => format!("{owner}/{}", name.trim_end_matches(".git")),
        _ => "another repository".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn git_addresses_lose_everything_private() {
        for (url, want) in [
            ("https://github.com/storytold/egui.git", "storytold/egui"),
            ("https://me:s3cret@host.example/a/b?token=s3cret#x", "a/b"),
            ("https://s3cret@host.example/a/b.git/", "a/b"),
            ("git@github.com:a/b.git", "a/b"),
            ("ssh://git@host:22/team/a/b", "a/b"),
            ("file:///home/s3cret/x/y", "another repository"),
            ("https://s3cret@host", "another repository"),
            ("s3cret", "another repository"),
        ] {
            assert_eq!(repository(url), want, "{url}");
        }
    }

    #[test]
    fn databases() {
        assert_eq!(rust("rusqlite", &[]), ["SQLite"]);
        let features = ["postgres".into(), "sqlite-bundled".into(), "json".into()];
        assert_eq!(rust("sqlx", &features), ["PostgreSQL", "SQLite"]);
        assert!(rust("serde", &[]).is_empty());
    }
}
