//! Windows Internet Settings specifies the *destination* before "=".
//! An HTTPS destination normally uses CONNECT through a plain HTTP proxy.
use reqwest::Url;

struct Routes {
    http: Option<Url>,
    https: Option<Url>,
    bypass: Vec<String>,
}

fn endpoint(raw: &str) -> Result<Option<Url>, String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Ok(None);
    }
    let origin = if raw.contains("://") {
        raw.to_owned()
    } else {
        format!("http://{raw}")
    };
    Url::parse(&origin)
        .ok()
        .filter(|url| {
            matches!(url.scheme(), "http" | "https")
                && url.host().is_some()
                && url.path() == "/"
                && url.query().is_none()
                && url.fragment().is_none()
        })
        .map(Some)
        .ok_or_else(|| "系统代理地址无效，请检查代理协议、主机和端口".into())
}

impl Routes {
    fn parse(
        server: &str,
        exceptions: &str,
        env: impl Fn(&str) -> Option<String>,
    ) -> Result<Self, String> {
        let (mut http, mut https, mut common) = ("", "", "");
        for entry in server.split(';').map(str::trim).filter(|s| !s.is_empty()) {
            match entry.split_once('=') {
                Some((key, value)) if key.trim().eq_ignore_ascii_case("http") => http = value,
                Some((key, value)) if key.trim().eq_ignore_ascii_case("https") => https = value,
                Some(_) => continue,
                None => common = entry,
            }
        }
        let get = |key: &str| env(key).filter(|v| !v.trim().is_empty());
        let all = get("ALL_PROXY");
        let route = |key, target: &str| {
            let fallback = if target.trim().is_empty() {
                common
            } else {
                target
            };
            endpoint(get(key).as_deref().or(all.as_deref()).unwrap_or(fallback))
        };
        Ok(Self {
            http: route("HTTP_PROXY", http)?,
            https: route("HTTPS_PROXY", https)?,
            bypass: get("NO_PROXY")
                .as_deref()
                .unwrap_or(exceptions)
                .split([',', ';'])
                .map(|s| s.trim().to_ascii_lowercase())
                .filter(|s| !s.is_empty())
                .collect(),
        })
    }

    fn apply(self, builder: reqwest::ClientBuilder) -> reqwest::ClientBuilder {
        let builder = builder.no_proxy();
        if self.http.is_none() && self.https.is_none() {
            return builder;
        }
        builder.proxy(reqwest::Proxy::custom(move |url| self.select(url)))
    }

    #[cfg(windows)]
    fn snapshot(&self, destination: &Url) -> Option<String> {
        // Origin deliberately excludes proxy usernames, passwords and path.
        self.select(destination)
            .map(|url| url.origin().ascii_serialization())
    }

    fn select(&self, url: &Url) -> Option<Url> {
        let host = url.host_str()?.trim_matches(['[', ']']);
        let ip = host.parse::<std::net::IpAddr>().ok();
        for rule in &self.bypass {
            let skip = if rule == "<local>" {
                ip.is_none() && !host.contains('.')
            } else if rule.contains('*') || rule.contains('?') {
                glob::Pattern::new(rule).is_ok_and(|p| p.matches(host))
            } else if let Some(ip) = ip {
                rule.trim_matches(['[', ']']) == host
                    || rule
                        .parse::<ipnet::IpNet>()
                        .is_ok_and(|net| net.contains(&ip))
            } else {
                let domain = rule.trim_start_matches('.');
                host == domain
                    || host
                        .strip_suffix(domain)
                        .is_some_and(|prefix| prefix.ends_with('.'))
            };
            if skip {
                return None;
            }
        }
        match url.scheme() {
            "http" => self.http.clone(),
            "https" => self.https.clone(),
            _ => None,
        }
    }
}

#[cfg(windows)]
fn routes() -> Result<Routes, String> {
    use winreg::{RegKey, enums::HKEY_CURRENT_USER};
    let settings = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Internet Settings")
        .ok()
        .filter(|k| k.get_value::<u32, _>("ProxyEnable").unwrap_or(0) != 0);
    let read = |key: &str| {
        settings
            .as_ref()
            .and_then(|k| k.get_value::<String, _>(key).ok())
            .unwrap_or_default()
    };
    // Environment variable names are case-insensitive on Windows.
    Routes::parse(&read("ProxyServer"), &read("ProxyOverride"), |k| {
        std::env::var(k).ok()
    })
}

#[cfg(windows)]
pub(super) fn system(builder: reqwest::ClientBuilder) -> Result<reqwest::ClientBuilder, String> {
    Ok(routes()?.apply(builder))
}

#[cfg(windows)]
pub(crate) fn snapshot(destination: &Url) -> Result<Option<String>, String> {
    Ok(routes()?.snapshot(destination))
}

#[cfg(windows)]
pub(crate) fn download(
    builder: reqwest::ClientBuilder,
    destination: &Url,
) -> Result<(reqwest::ClientBuilder, Option<String>), String> {
    let routes = routes()?;
    let snapshot = routes.snapshot(destination);
    Ok((routes.apply(builder), snapshot))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn selected(routes: &Routes, url: &str) -> Option<String> {
        routes.select(&Url::parse(url).unwrap()).map(Into::into)
    }
    #[test]
    fn windows_proxy_formats_and_direct() {
        let dst = "https://api.github.com";
        for server in [
            "proxy.example:8080",
            "http://proxy.example:8080",
            "http=other:80; HTTPS = proxy.example:8080",
            "https=http://proxy.example:8080;http=other",
        ] {
            let routes = Routes::parse(server, "", |_| None).unwrap();
            assert_eq!(
                selected(&routes, dst).as_deref(),
                Some("http://proxy.example:8080/")
            );
        }
        for server in ["", " ; ", "http=proxy:80"] {
            assert!(selected(&Routes::parse(server, "", |_| None).unwrap(), dst).is_none());
        }
        assert!(Routes::parse("broken:port", "", |_| None).is_err());
    }

    #[test]
    fn environment_overrides_registry_per_protocol_and_respects_no_proxy() {
        let routes = Routes::parse("http=proxy;https=proxy", "*", |k| match k {
            "HTTPS_PROXY" => Some("https://secure.example".into()),
            "ALL_PROXY" => Some("general.example".into()),
            "NO_PROXY" => Some(".internal.example, 10.0.0.0/8, ::1".into()),
            _ => None,
        })
        .unwrap();
        assert_eq!(
            selected(&routes, "https://github.com").as_deref(),
            Some("https://secure.example/")
        );
        assert_eq!(
            selected(&routes, "http://github.com").as_deref(),
            Some("http://general.example/")
        );
        for url in [
            "https://internal.example",
            "http://a.internal.example",
            "http://10.0.1.2",
            "http://[::1]",
        ] {
            assert!(selected(&routes, url).is_none());
        }
    }

    #[tokio::test]
    async fn bare_https_entry_sends_connect_to_http_proxy_without_disabling_tls() {
        use std::io::{BufRead, BufReader, Write};
        use std::net::TcpListener;
        use std::time::Duration;
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let server = format!("https={}", listener.local_addr().unwrap());
        let routes = Routes::parse(&server, "127.*", |_| None).unwrap();
        let client = routes
            .apply(reqwest::Client::builder())
            .timeout(Duration::from_secs(3))
            .build()
            .unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            let mut request = String::new();
            BufReader::new(&stream).read_line(&mut request).unwrap();
            stream
                .write_all(b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\n\r\n")
                .unwrap();
            tx.send(request).unwrap();
        });
        let result = client.get("https://api.github.invalid/").send().await;
        assert!(result.is_err());
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(3)).unwrap(),
            "CONNECT api.github.invalid:443 HTTP/1.1\r\n"
        );
    }

    #[test]
    fn exceptions_apply_to_destination_and_never_to_proxy_host() {
        let routes = Routes::parse("127.0.0.1", "localhost;127.*;*.lan;<local>", |_| None).unwrap();
        for url in ["http://127.0.0.1", "http://server", "https://host.lan"] {
            assert!(selected(&routes, url).is_none());
        }
        assert!(selected(&routes, "https://github.com").is_some());
    }
}
