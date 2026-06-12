//! Rate-limited HTTP client. A single client instance is shared by the crawl
//! engine, so the minimum gap between any two requests is always enforced.

use std::time::{Duration, Instant};

pub struct PoliteClient {
    client: reqwest::Client,
    user_agent: String,
    last_request: Option<Instant>,
}

impl PoliteClient {
    pub fn new(user_agent: &str) -> Self {
        Self {
            client: build_client(user_agent),
            user_agent: user_agent.to_string(),
            last_request: None,
        }
    }

    fn ensure_agent(&mut self, user_agent: &str) {
        if self.user_agent != user_agent {
            self.client = build_client(user_agent);
            self.user_agent = user_agent.to_string();
        }
    }

    async fn throttle(&mut self, min_gap: Duration) {
        if let Some(last) = self.last_request {
            let elapsed = last.elapsed();
            if elapsed < min_gap {
                tokio::time::sleep(min_gap - elapsed).await;
            }
        }
        self.last_request = Some(Instant::now());
    }

    pub async fn get_text(
        &mut self,
        url: &str,
        user_agent: &str,
        delay_ms: u64,
    ) -> Result<String, String> {
        let resp = self.get(url, user_agent, delay_ms).await?;
        resp.text().await.map_err(|e| format!("Could not read response body: {e}"))
    }

    /// Like [`get_text`] but also returns the final URL after redirects, needed
    /// to page through endpoints that 303-redirect (member search).
    pub async fn get_text_with_url(
        &mut self,
        url: &str,
        user_agent: &str,
        delay_ms: u64,
    ) -> Result<(String, String), String> {
        let resp = self.get(url, user_agent, delay_ms).await?;
        let final_url = resp.url().to_string();
        let body = resp
            .text()
            .await
            .map_err(|e| format!("Could not read response body: {e}"))?;
        Ok((final_url, body))
    }

    pub async fn get_bytes(
        &mut self,
        url: &str,
        user_agent: &str,
        delay_ms: u64,
    ) -> Result<(Vec<u8>, Option<String>), String> {
        let resp = self.get(url, user_agent, delay_ms).await?;
        let content_type = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .map(|s| s.to_string());
        let bytes = resp
            .bytes()
            .await
            .map_err(|e| format!("Could not read response body: {e}"))?;
        Ok((bytes.to_vec(), content_type))
    }

    async fn get(
        &mut self,
        url: &str,
        user_agent: &str,
        delay_ms: u64,
    ) -> Result<reqwest::Response, String> {
        self.ensure_agent(user_agent);
        self.throttle(Duration::from_millis(delay_ms)).await;
        let resp = self
            .client
            .get(url)
            .send()
            .await
            .map_err(|e| format!("Request failed: {e}"))?;
        let status = resp.status();
        if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
            return Err("HTTP 429 (rate limited) — increase the request delay".into());
        }
        if !status.is_success() {
            return Err(format!("HTTP {}", status.as_u16()));
        }
        Ok(resp)
    }
}

fn build_client(user_agent: &str) -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent(user_agent)
        .timeout(Duration::from_secs(60))
        .redirect(reqwest::redirect::Policy::limited(5))
        .build()
        .expect("reqwest client")
}
