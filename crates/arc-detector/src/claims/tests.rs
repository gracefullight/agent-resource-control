use super::*;
use crate::{admission_facts::valid_claims, classify_argv};

fn os(words: &[&str]) -> Vec<OsString> {
    words.iter().map(OsString::from).collect()
}

fn env(pairs: &[(&str, &str)]) -> Vec<(OsString, OsString)> {
    pairs
        .iter()
        .map(|(k, v)| (OsString::from(k), OsString::from(v)))
        .collect()
}

/// The claims of `words` under its real classification, as `kind:key`.
fn claims(words: &[&str], vars: &[(&str, &str)]) -> Vec<String> {
    let argv = os(words);
    let found = extract(&argv, &env(vars), &classify_argv(&argv));
    assert!(valid_claims(&found), "{found:?}");
    found
        .iter()
        .map(|c| format!("{}:{}", c.kind.as_str(), c.key))
        .collect()
}

#[test]
fn ports_come_from_long_flags_the_short_flag_allowlist_and_port_for_tests() {
    assert_eq!(
        classify_argv(&os(&["cargo", "test"])).classification,
        JobClass::Test
    );
    assert_eq!(
        claims(&["cargo", "test", "--", "--port", "4000"], &[]),
        ["port:4000"]
    );
    assert_eq!(
        claims(&["cargo", "test", "--", "--port=4001"], &[]),
        ["port:4001"]
    );
    assert_eq!(claims(&["next", "dev", "-p", "3000"], &[]), ["port:3000"]);
    assert_eq!(
        claims(&["npx", "-y", "serve", "-p", "8080"], &[]),
        ["port:8080"]
    );
    assert_eq!(
        claims(&["cargo", "test"], &[("PORT", "5173")]),
        ["port:5173"]
    );
    assert_eq!(
        classify_argv(&os(&["vite"])).classification,
        JobClass::DevServer
    );
    assert_eq!(claims(&["vite"], &[("PORT", "5173")]), ["port:5173"]);
    // `-p` is parallelism for go test, a package for cargo, a plugin for pytest.
    for words in [
        &["go", "test", "-p", "1024", "./..."][..],
        &["cargo", "test", "-p", "1024"],
        &["pytest", "-p", "1024"],
        &["cargo", "build", "-p", "1024"],
    ] {
        let class = classify_argv(&os(words)).classification;
        match words[..2] {
            ["go" | "cargo", "test"] => assert_eq!(class, JobClass::Test, "{words:?}"),
            ["cargo", "build"] => assert_eq!(class, JobClass::Build, "{words:?}"),
            _ => (),
        }
        assert!(claims(words, &[]).is_empty(), "{words:?}");
    }
    // Malformed or out-of-range values claim nothing; PORT never for a Build.
    for value in ["0", "65536", "03000", "+80", "", "http"] {
        assert!(claims(&["cargo", "test", "--", "--port", value], &[]).is_empty());
        assert!(claims(&["cargo", "test"], &[("PORT", value)]).is_empty());
    }
    assert!(claims(&["cargo", "build"], &[("PORT", "3000")]).is_empty());
    assert!(claims(&["cargo", "clippy"], &[("PORT", "3000")]).is_empty());
}

#[test]
fn database_urls_normalize_without_credentials_queries_or_fragments() {
    let db = |url: &str| database::normalize(url);
    assert_eq!(
        db("postgres://arc:s3cret@LOCALHOST:5432/app_test?sslmode=disable#x").as_deref(),
        Some("postgres://localhost:5432/app_test")
    );
    assert_eq!(
        db("postgresql://other:pw2@localhost/app_test").as_deref(),
        Some("postgres://localhost:5432/app_test")
    );
    assert_eq!(
        db("postgres://localhost/app_test?password=hunter2&user=root").as_deref(),
        Some("postgres://localhost:5432/app_test")
    );
    assert_eq!(
        db("postgresql+asyncpg://u:p@db.internal:6543/app/extra").as_deref(),
        Some("postgres://db.internal:6543/app")
    );
    assert_eq!(
        db("mysql2://root:pw@127.0.0.1/shop_test").as_deref(),
        Some("mysql://127.0.0.1:3306/shop_test")
    );
    assert_eq!(
        db("jdbc:postgresql://[::1]:5433/t").as_deref(),
        Some("postgres://[::1]:5433/t")
    );
    assert_eq!(
        db("redis://:token@localhost/0").as_deref(),
        Some("redis://localhost:6379/0")
    );
    assert_eq!(
        db("cockroach://h:26257/d").as_deref(),
        Some("cockroach://h:26257/d")
    );
    // A password containing `@` never reaches the key.
    assert_eq!(
        db("postgres://u:p@ss@localhost:5432/app").as_deref(),
        Some("postgres://localhost:5432/app")
    );
    // A password containing an unencoded `/`, `?` or `#` makes the host
    // boundary ambiguous: no claim, so no part of it reaches a key.
    for leaky in [
        "postgres://admin:1234/xyz/zz@localhost/db",
        "postgres://admin:1234/xyz@localhost/db",
        "postgres://admin:1234/xyz?q@localhost/db",
        "postgres://admin:1234/xyz#f@localhost/db",
        "postgres://admin:12?34/x@localhost/db",
        "mysql://root:p/w@127.0.0.1:3306/shop_test",
    ] {
        assert_eq!(db(leaky), None, "{leaky}");
        let found = claims(&["cargo", "test"], &[("DATABASE_URL", leaky)]);
        assert!(found.is_empty(), "{leaky}: {found:?}");
    }
    for unverifiable in [
        "postgres:///app_test",
        "postgres://localhost",
        "postgres://localhost/",
        "postgres://a,b/app",
        "mongodb+srv://u:p@cluster.example/app",
        "sqlite:///tmp/app.db",
        "cockroach://h/d",
        "postgres://localhost:0/app",
        "postgres://localhost:x/app",
        "host=localhost dbname=app",
        "",
    ] {
        assert_eq!(db(unverifiable), None, "{unverifiable}");
    }
    let secret = "postgres://arc:s3cret@localhost:5432/app_test?password=s3cret";
    for name in ["DATABASE_URL", "TEST_DATABASE_URL"] {
        let found = claims(&["cargo", "test"], &[(name, secret)]);
        assert_eq!(found, ["test_database:postgres://localhost:5432/app_test"]);
        assert!(!found.concat().contains("s3cret") && !found.concat().contains("arc:"));
        // An exported URL never claims for a Build or a Lint.
        assert!(claims(&["cargo", "build"], &[(name, secret)]).is_empty());
        assert!(claims(&["cargo", "clippy"], &[(name, secret)]).is_empty());
    }
}

#[test]
fn devices_come_from_destinations_simctl_adb_flutter_emulator_and_android_serial() {
    let udid = "0f1e2d3c-4b5a-6978-8796-a5b4c3d2e1f0";
    let upper = udid.to_ascii_uppercase();
    let destination = format!("platform=iOS Simulator,id={udid}");
    let xcode = [
        "xcodebuild",
        "test",
        "-scheme",
        "App",
        "-destination",
        &destination,
    ];
    assert_eq!(classify_argv(&os(&xcode)).classification, JobClass::Test);
    assert_eq!(claims(&xcode, &[]), [format!("device:{upper}")]);
    assert_eq!(
        claims(&["xcrun", "simctl", "boot", &upper], &[]),
        [format!("device:{upper}")]
    );
    assert!(claims(&["xcrun", "simctl", "boot", "booted"], &[]).is_empty());
    assert!(claims(&["xcrun", "simctl", "list", "devices"], &[]).is_empty());
    assert_eq!(
        claims(&["adb", "-s", "emulator-5554", "install", "a.apk"], &[]),
        ["device:emulator-5554"]
    );
    assert_eq!(
        claims(&["flutter", "test", "-d", "emulator-5556"], &[]),
        ["device:emulator-5556"]
    );
    assert_eq!(
        claims(&["flutter", "run", "--device-id=R58M"], &[]),
        ["device:R58M"]
    );
    assert!(claims(&["flutter", "run", "-d", "all"], &[]).is_empty());
    assert_eq!(
        claims(&["emulator", "-avd", "Pixel_7"], &[]),
        ["device:Pixel_7"]
    );
    assert_eq!(claims(&["emulator", "@Pixel_8"], &[]), ["device:Pixel_8"]);
    assert_eq!(
        claims(&["cargo", "test"], &[("ANDROID_SERIAL", "emulator-5554")]),
        ["device:emulator-5554"]
    );
    assert!(claims(&["cargo", "build"], &[("ANDROID_SERIAL", "emulator-5554")]).is_empty());
}

#[test]
fn claims_are_distinct_bounded_and_an_unrecognized_or_non_utf8_command_claims_nothing() {
    assert!(claims(&["cargo", "test"], &[]).is_empty());
    assert!(claims(&["make"], &[("PORT", "3000")]).is_empty());
    let mut words = vec!["cargo", "test", "--"];
    let ports: Vec<String> = (1000..1040).map(|p| p.to_string()).collect();
    for port in &ports {
        words.extend(["--port", port.as_str(), "--port", port.as_str()]);
    }
    let found = claims(&words, &[("PORT", "1000")]);
    assert_eq!(found.len(), MAX_CLAIMS);
    assert_eq!(found[0], "port:1000");
    assert_eq!(found[1], "port:1001");
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt;
        let argv = vec![
            OsString::from("cargo"),
            OsString::from_vec(vec![0xff]),
            OsString::from("--port=1"),
        ];
        let class = classify_argv(&os(&["cargo", "test"]));
        assert!(extract(&argv, &[], &class).is_empty());
    }
}
