//! owner: D7-WP5 — 70 §3.4, S16: from_github, fetch_image

use std::time::Duration;

use sloppy_core::{Error, Result};

const MAX_BYTES: usize = 10 * 1024 * 1024;

/// https + github.com | *.githubusercontent.com
pub fn from_github(src: &str) -> bool {
    reqwest::Url::parse(src).is_ok_and(|u| {
        u.scheme() == "https"
            && u.host_str()
                .is_some_and(|h| h == "github.com" || h.ends_with(".githubusercontent.com"))
    })
}

/// Err unless `from_github`; reqwest GET, 10 MB cap.
pub async fn fetch_image(url: &str) -> Result<Vec<u8>> {
    if !from_github(url) {
        return Err(Error::bad(format!("Not a GitHub image: {url}")));
    }
    // a redirect off GitHub's hosts is not followed
    let policy = reqwest::redirect::Policy::custom(|a| {
        if a.previous().len() < 5 && from_github(a.url().as_str()) {
            a.follow()
        } else {
            a.stop()
        }
    });
    get(url, policy).await
}

async fn get(url: &str, redirect: reqwest::redirect::Policy) -> Result<Vec<u8>> {
    let fail = |e: reqwest::Error| Error::msg(format!("{url}: {e}"));
    let client = reqwest::Client::builder()
        .redirect(redirect)
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(fail)?;
    let mut res = client
        .get(url)
        .send()
        .await
        .map_err(fail)?
        .error_for_status()
        .map_err(fail)?;
    let too_big = || Error::msg(format!("{url} is over 10 MB"));
    if res.content_length().is_some_and(|n| n > MAX_BYTES as u64) {
        return Err(too_big());
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = res.chunk().await.map_err(fail)? {
        if bytes.len() + chunk.len() > MAX_BYTES {
            return Err(too_big());
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    use super::*;

    #[test]
    fn only_https_github_hosts() {
        for ok in [
            "https://github.com/a/b.png",
            "https://avatars.githubusercontent.com/u/1?s=40",
            "https://user-images.githubusercontent.com/x.png",
        ] {
            assert!(from_github(ok), "{ok}");
        }
        for bad in [
            "http://github.com/a.png",
            "https://evil.com/a.png",
            "https://github.com.evil.com/a.png",
            "https://githubusercontent.com/a.png",
            "https://notgithub.com/",
            "https://evil.com/?https://github.com/",
            "https://github.com@evil.com/a.png",
            "//github.com/a.png",
            "data:image/png;base64,AAAA",
            "",
        ] {
            assert!(!from_github(bad), "{bad}");
        }
    }

    #[tokio::test]
    async fn refuses_other_hosts_before_any_request() {
        let e = fetch_image("http://127.0.0.1:1/a.png").await.unwrap_err();
        assert!(e.to_string().starts_with("Not a GitHub image"), "{e}");
    }

    /// Answers one request with `len` bytes of a body.
    async fn serve(len: usize) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/a.png", listener.local_addr().unwrap());
        tokio::spawn(async move {
            let (mut s, _) = listener.accept().await.unwrap();
            let mut buf = [0; 1024];
            let _ = s.read(&mut buf).await;
            let head = format!("HTTP/1.1 200 OK\r\ncontent-length: {len}\r\nconnection: close\r\n\r\n");
            let _ = s.write_all(head.as_bytes()).await;
            let _ = s.write_all(&vec![7u8; len]).await;
        });
        url
    }

    #[tokio::test]
    async fn caps_the_body_at_10_mb() {
        let ok = get(&serve(MAX_BYTES).await, reqwest::redirect::Policy::none())
            .await
            .unwrap();
        assert_eq!(ok.len(), MAX_BYTES);
        let e = get(&serve(MAX_BYTES + 1).await, reqwest::redirect::Policy::none())
            .await
            .unwrap_err();
        assert!(e.to_string().ends_with("is over 10 MB"), "{e}");
    }
}
