//! HTTP 客户端与带超时的文本抓取工具。

use std::sync::OnceLock;
use std::time::Duration;

/// 元数据/JSON 抓取的单次超时（单个镜像）。
pub const META_TIMEOUT: Duration = Duration::from_secs(5);
/// GitHub API 之类稍慢的接口。
pub const API_TIMEOUT: Duration = Duration::from_secs(8);

pub fn client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(4))
            .user_agent(format!("FreshPC/{}", env!("CARGO_PKG_VERSION")))
            .build()
            .expect("build reqwest client")
    })
}

pub async fn get_text(url: &str, timeout: Duration) -> Result<String, String> {
    let fut = async {
        let resp = client().get(url).send().await.map_err(|e| e.to_string())?;
        let status = resp.status();
        if !status.is_success() {
            return Err(format!("HTTP {}", status.as_u16()));
        }
        let text = resp.text().await.map_err(|e| e.to_string())?;
        if text.trim().is_empty() {
            return Err("空响应".to_string());
        }
        Ok(text)
    };
    match tokio::time::timeout(timeout, fut).await {
        Ok(r) => r,
        Err(_) => Err(format!("超时({}ms)", timeout.as_millis())),
    }
}

/// 抓取文本并返回最终 URL（跟完重定向后，用于从 `/releases/latest` 拿 tag）。
pub async fn get_text_final(url: &str, timeout: Duration) -> Result<(String, String), String> {
    let fut = async {
        let resp = client().get(url).send().await.map_err(|e| e.to_string())?;
        let status = resp.status();
        let final_url = resp.url().to_string();
        if !status.is_success() {
            return Err(format!("HTTP {}", status.as_u16()));
        }
        let text = resp.text().await.map_err(|e| e.to_string())?;
        Ok((text, final_url))
    };
    match tokio::time::timeout(timeout, fut).await {
        Ok(r) => r,
        Err(_) => Err(format!("超时({}ms)", timeout.as_millis())),
    }
}
