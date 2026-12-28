//! Zero-dependency User-Agent classifier for analytics breakdowns.

/// Parsed client agent summary derived from a raw `User-Agent` header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParsedAgent {
    /// Coarse category: `browser`, `bot`, `cli`, `api`, or `unknown`.
    pub kind: &'static str,
    /// Short normalized client name (e.g. `Chrome`, `curl`, `Googlebot`).
    pub name: &'static str,
    /// Coarse operating system family (e.g. `macOS`, `Linux`, `Windows`).
    pub os: &'static str,
}

/// Classify a raw `User-Agent` string without allocations or external crates.
pub fn parse_user_agent(raw: Option<&str>) -> ParsedAgent {
    let Some(ua) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return ParsedAgent {
            kind: "unknown",
            name: "Unknown",
            os: "Unknown",
        };
    };
    let lower = ua.to_ascii_lowercase();
    let os = detect_os(&lower);

    if let Some(name) = detect_bot(&lower) {
        return ParsedAgent {
            kind: "bot",
            name,
            os,
        };
    }
    if let Some(name) = detect_cli(&lower) {
        return ParsedAgent {
            kind: "cli",
            name,
            os,
        };
    }
    if let Some(name) = detect_api_client(&lower) {
        return ParsedAgent {
            kind: "api",
            name,
            os,
        };
    }
    if let Some(name) = detect_browser(&lower) {
        return ParsedAgent {
            kind: "browser",
            name,
            os,
        };
    }

    ParsedAgent {
        kind: "unknown",
        name: "Other",
        os,
    }
}

fn detect_bot(ua: &str) -> Option<&'static str> {
    const BOTS: &[(&str, &str)] = &[
        ("googlebot", "Googlebot"),
        ("bingbot", "Bingbot"),
        ("duckduckbot", "DuckDuckBot"),
        ("baiduspider", "Baiduspider"),
        ("yandexbot", "YandexBot"),
        ("gptbot", "GPTBot"),
        ("claudebot", "ClaudeBot"),
        ("anthropic", "Anthropic"),
        ("perplexitybot", "PerplexityBot"),
        ("uptimerobot", "UptimeRobot"),
        ("kuma", "Uptime Kuma"),
        ("censys", "Censys"),
        ("shodan", "Shodan"),
        ("semrushbot", "SemrushBot"),
        ("ahrefsbot", "AhrefsBot"),
        ("twitterbot", "Twitterbot"),
        ("facebookexternalhit", "Meta Crawler"),
        ("discordbot", "Discordbot"),
        ("telegrambot", "TelegramBot"),
        ("slackbot", "Slackbot"),
        ("bot", "Bot"),
        ("crawler", "Crawler"),
        ("spider", "Spider"),
        ("scraper", "Scraper"),
    ];
    BOTS.iter().find(|(pat, _)| ua.contains(pat)).map(|(_, n)| *n)
}

fn detect_cli(ua: &str) -> Option<&'static str> {
    const CLIS: &[(&str, &str)] = &[
        ("curl/", "curl"),
        ("wget/", "wget"),
        ("httpie", "HTTPie"),
        ("powershell", "PowerShell"),
        ("go-http-client", "Go HTTP"),
        ("python-requests", "Python Requests"),
        ("python-urllib", "Python urllib"),
        ("python-httpx", "Python httpx"),
        ("aiohttp", "Python aiohttp"),
        ("reqwest", "Rust reqwest"),
        ("axios", "Axios"),
        ("undici", "Node undici"),
        ("node-fetch", "Node fetch"),
        ("okhttp", "OkHttp"),
        ("libwww-perl", "Perl"),
    ];
    CLIS.iter().find(|(pat, _)| ua.contains(pat)).map(|(_, n)| *n)
}

fn detect_api_client(ua: &str) -> Option<&'static str> {
    const APIS: &[(&str, &str)] = &[
        ("postman", "Postman"),
        ("insomnia", "Insomnia"),
        ("bruno", "Bruno"),
        ("hoppscotch", "Hoppscotch"),
        ("thunder client", "Thunder Client"),
        ("java/", "Java Client"),
    ];
    APIS.iter().find(|(pat, _)| ua.contains(pat)).map(|(_, n)| *n)
}

fn detect_browser(ua: &str) -> Option<&'static str> {
    if ua.contains("edg/") || ua.contains("edge/") {
        Some("Edge")
    } else if ua.contains("opr/") || ua.contains("opera") {
        Some("Opera")
    } else if ua.contains("brave") {
        Some("Brave")
    } else if ua.contains("vivaldi") {
        Some("Vivaldi")
    } else if ua.contains("chrome/") || ua.contains("crios/") {
        Some("Chrome")
    } else if ua.contains("firefox/") || ua.contains("fxios/") {
        Some("Firefox")
    } else if ua.contains("safari/") && !ua.contains("chrome/") {
        Some("Safari")
    } else {
        None
    }
}

fn detect_os(ua: &str) -> &'static str {
    if ua.contains("iphone") || ua.contains("ipad") || ua.contains("ipod") {
        "iOS"
    } else if ua.contains("android") {
        "Android"
    } else if ua.contains("windows") {
        "Windows"
    } else if ua.contains("mac os x") || ua.contains("macintosh") {
        "macOS"
    } else if ua.contains("cros") {
        "ChromeOS"
    } else if ua.contains("linux") {
        "Linux"
    } else {
        "Unknown"
    }
}
