use specula_engine::fetcher::{is_public_ip, HttpClient};

#[test]
fn blocks_private_and_special_ips() {
    for ip in [
        "127.0.0.1",
        "10.1.2.3",
        "172.16.0.1",
        "192.168.0.1",
        "169.254.169.254", // cloud metadata — classic SSRF target
        "100.64.1.1",
        "0.0.0.0",
        "255.255.255.255",
        "192.0.2.1",
        "198.51.100.1",
        "203.0.113.1",
        "198.18.0.1",
        "240.0.0.1",
        "::1",
        "::",
        "fc00::1",
        "fd00::1",
        "fe80::1",
        "ff02::1",
        "2001:db8::1",
        "::ffff:10.0.0.1", // IPv4-mapped IPv6
        "::ffff:127.0.0.1",
        "::7f00:1",    // IPv4-compatible loopback
        "::a00:1",     // IPv4-compatible 10.0.0.1
        "fec0::1",     // site-local
        "2001:2::1",   // benchmarking
        "192.88.99.1", // 6to4 relay
    ] {
        assert!(!is_public_ip(ip.parse().unwrap()), "{ip} must be blocked");
    }
}

#[test]
fn allows_public_ips() {
    for ip in [
        "8.8.8.8",
        "1.1.1.1",
        "93.184.216.34",
        "151.101.1.69",
        "2606:4700:4700::1111",
        "2001:4860:4860::8888",
    ] {
        assert!(is_public_ip(ip.parse().unwrap()), "{ip} must be allowed");
    }
}

#[test]
fn rejects_non_https_schemes() {
    let http = HttpClient::new(false).unwrap();
    for url in [
        "http://example.com/feed",
        "ftp://example.com/feed",
        "file:///etc/passwd",
        "gopher://example.com/",
    ] {
        let err = http.fetch_feed(url, None, None).unwrap_err();
        assert!(
            matches!(err, specula_engine::error::EngineError::BlockedUrl { .. }),
            "{url} should be blocked, got {err}"
        );
    }
}

#[test]
fn blocks_loopback_at_resolution_time() {
    // https://127.0.0.1 passes the scheme check but must be refused when the
    // resolver sees the private IP — before any TLS handshake.
    let http = HttpClient::new(false).unwrap();
    let err = http
        .fetch_feed("https://127.0.0.1/feed", None, None)
        .unwrap_err();
    let msg = err.to_string();
    assert!(
        msg.contains("not a public") || msg.contains("Blocked"),
        "expected SSRF block, got: {msg}"
    );
}

#[test]
fn blocks_localhost_hostname() {
    let http = HttpClient::new(false).unwrap();
    let err = http
        .fetch_feed("https://localhost/feed", None, None)
        .unwrap_err();
    assert!(err.to_string().contains("non-public") || err.to_string().contains("Blocked"));
}
