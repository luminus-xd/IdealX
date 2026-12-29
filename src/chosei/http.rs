use std::sync::Arc;

use axum::{
    body::Body,
    extract::{DefaultBodyLimit, State},
    http::{header, HeaderName, HeaderValue, Request, StatusCode},
    middleware::{self, Next},
    response::{Html, IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use poise::serenity_prelude as serenity;
use serde::{Deserialize, Serialize};
use tracing::error;

use super::store::{ClaimError, Draft, DraftStore};
use crate::commands::chosei::{japan_today, poll_message};

const PAGE_HTML: &str = include_str!("../../assets/chosei.html");
const PAGE_CSS: &str = include_str!("../../assets/chosei.css");
const PAGE_JS: &str = include_str!("../../assets/chosei.js");
const MAX_BODY_BYTES: usize = 16 * 1024;

const PAGE_CSP: &str = concat!(
    "default-src 'none'; ",
    "script-src 'self'; ",
    "style-src 'self' https://fonts.googleapis.com; ",
    "font-src https://fonts.gstatic.com; ",
    "img-src 'self' data:; ",
    "connect-src 'self'; ",
    "base-uri 'none'; ",
    "form-action 'none'; ",
    "frame-ancestors 'none'"
);

/// できあがった日程調整を投稿し、そのメッセージのURLを返す
#[serenity::async_trait]
pub trait Publisher: Send + Sync {
    async fn publish(
        &self,
        draft: &Draft,
        message: serenity::CreateMessage,
    ) -> Result<String, serenity::Error>;
}

pub struct DiscordPublisher(pub Arc<serenity::Http>);

#[serenity::async_trait]
impl Publisher for DiscordPublisher {
    async fn publish(
        &self,
        draft: &Draft,
        message: serenity::CreateMessage,
    ) -> Result<String, serenity::Error> {
        let posted = serenity::ChannelId::new(draft.channel_id)
            .send_message(&self.0, message)
            .await?;
        Ok(format!(
            "https://discord.com/channels/{}/{}/{}",
            draft.guild_id, draft.channel_id, posted.id
        ))
    }
}

#[derive(Clone)]
struct PageState {
    drafts: Arc<DraftStore>,
    publisher: Arc<dyn Publisher>,
}

#[derive(Deserialize)]
struct SessionRequest {
    token: String,
}

#[derive(Serialize)]
struct SessionResponse {
    title: String,
    start: String,
    today: String,
    time: String,
}

#[derive(Deserialize)]
struct CreateRequest {
    token: String,
    title: String,
    candidates: Vec<String>,
}

pub fn router(drafts: Arc<DraftStore>, publisher: Arc<dyn Publisher>) -> Router {
    Router::new()
        .route("/chosei", get(|| async { Html(PAGE_HTML) }))
        .route(
            "/assets/chosei.css",
            get(|| async { asset("text/css; charset=utf-8", PAGE_CSS) }),
        )
        .route(
            "/assets/chosei.js",
            get(|| async { asset("text/javascript; charset=utf-8", PAGE_JS) }),
        )
        .route("/api/chosei/session", post(session))
        .route("/api/chosei/create", post(create))
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        .layer(middleware::from_fn(security_headers))
        .with_state(PageState { drafts, publisher })
}

fn asset(content_type: &'static str, body: &'static str) -> Response {
    ([(header::CONTENT_TYPE, content_type)], body).into_response()
}

fn failure(status: StatusCode, message: impl Into<String>) -> Response {
    (status, Json(serde_json::json!({ "error": message.into() }))).into_response()
}

fn link_not_found() -> Response {
    failure(
        StatusCode::NOT_FOUND,
        "このリンクは使用済みか、期限切れか、Botの更新で無効になっています。",
    )
}

async fn session(State(state): State<PageState>, Json(request): Json<SessionRequest>) -> Response {
    let Some(draft) = state.drafts.get(&request.token) else {
        return link_not_found();
    };
    Json(SessionResponse {
        title: draft.title,
        start: draft.start.to_string(),
        today: japan_today(chrono::Utc::now()).to_string(),
        time: draft.time,
    })
    .into_response()
}

async fn create(State(state): State<PageState>, Json(request): Json<CreateRequest>) -> Response {
    let draft = match state.drafts.claim(&request.token) {
        Ok(draft) => draft,
        Err(ClaimError::NotFound) => return link_not_found(),
        Err(ClaimError::Busy) => return failure(StatusCode::CONFLICT, "いま投稿しています。"),
    };

    let owner = serenity::UserId::new(draft.owner_id);
    let candidates = request.candidates.join("\n");
    let message = match poll_message(&request.title, &candidates, owner) {
        Ok(message) => message,
        Err(reason) => {
            state.drafts.finish(&request.token, false);
            return failure(StatusCode::UNPROCESSABLE_ENTITY, reason);
        }
    };

    // 途中でページを閉じられても、投稿とリンクの後始末は最後まで進める
    let posting = tokio::spawn(async move {
        let result = state.publisher.publish(&draft, message).await;
        state.drafts.finish(&request.token, result.is_ok());
        result
    });
    match posting.await {
        Ok(Ok(url)) => Json(serde_json::json!({ "url": url })).into_response(),
        Ok(Err(why)) => {
            error!("Error posting chosei poll: {:?}", why);
            failure(
                StatusCode::BAD_GATEWAY,
                "Discordに投稿できませんでした。Botの権限を確認して、もう一度試してください。",
            )
        }
        Err(why) => {
            error!("Chosei posting task failed: {:?}", why);
            failure(
                StatusCode::INTERNAL_SERVER_ERROR,
                "投稿の途中で問題が起きました。",
            )
        }
    }
}

async fn security_headers(request: Request<Body>, next: Next) -> Response {
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    for (name, value) in [
        (header::CONTENT_SECURITY_POLICY, PAGE_CSP),
        (header::CACHE_CONTROL, "no-store, private"),
        (header::REFERRER_POLICY, "no-referrer"),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (HeaderName::from_static("x-robots-tag"), "noindex, nofollow"),
        (
            HeaderName::from_static("cross-origin-opener-policy"),
            "same-origin",
        ),
    ] {
        headers.insert(name, HeaderValue::from_static(value));
    }
    response
}

#[cfg(test)]
mod tests {
    use super::super::store::{
        tests::{draft, token_of},
        DRAFT_TTL,
    };
    use super::*;
    use axum::body::to_bytes;
    use poise::serenity_prelude as serenity;
    use std::sync::Mutex;
    use tower::ServiceExt;

    /// Discordの代わりに、投稿されるはずのJSONを記録する
    #[derive(Default)]
    struct FakePublisher {
        posted: Mutex<Vec<serde_json::Value>>,
        fails: bool,
    }

    #[serenity::async_trait]
    impl Publisher for FakePublisher {
        async fn publish(
            &self,
            _draft: &Draft,
            message: serenity::CreateMessage,
        ) -> Result<String, serenity::Error> {
            if self.fails {
                return Err(serenity::Error::Other("missing permissions"));
            }
            let message = serde_json::to_value(message).unwrap();
            println!("{message:#}");
            self.posted.lock().unwrap().push(message);
            Ok("https://discord.com/channels/2/3/4".to_string())
        }
    }

    struct Fixture {
        app: Router,
        publisher: Arc<FakePublisher>,
        token: String,
    }

    fn fixture(fails: bool) -> Fixture {
        let drafts = Arc::new(DraftStore::new("https://bot.example.com", DRAFT_TTL));
        let token = token_of(&drafts.issue(draft()));
        let publisher = Arc::new(FakePublisher {
            fails,
            ..Default::default()
        });
        Fixture {
            app: router(drafts, publisher.clone()),
            publisher,
            token,
        }
    }

    async fn call(
        app: &Router,
        path: &str,
        body: serde_json::Value,
    ) -> (StatusCode, serde_json::Value) {
        let response = app
            .clone()
            .oneshot(
                Request::post(path)
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(body.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        let status = response.status();
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, serde_json::from_slice(&body).unwrap_or_default())
    }

    #[tokio::test]
    async fn page_allows_only_its_own_scripts() {
        let response = fixture(false)
            .app
            .oneshot(Request::get("/chosei").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let csp = response.headers()[header::CONTENT_SECURITY_POLICY]
            .to_str()
            .unwrap();
        assert!(csp.contains("script-src 'self';"));
        assert!(!csp.contains("unsafe-inline"));
        assert_eq!(response.headers()[header::REFERRER_POLICY], "no-referrer");
    }

    #[tokio::test]
    async fn session_returns_the_values_given_to_the_command() {
        let fixture = fixture(false);
        let (status, body) = call(
            &fixture.app,
            "/api/chosei/session",
            serde_json::json!({ "token": fixture.token }),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["title"], "新年会");
        assert_eq!(body["start"], "2027-01-10");
        assert_eq!(body["time"], "21:00〜");

        let (status, _) = call(
            &fixture.app,
            "/api/chosei/session",
            serde_json::json!({ "token": "unknown" }),
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn creates_a_poll_only_once() {
        let fixture = fixture(false);
        let request = serde_json::json!({
            "token": fixture.token,
            "title": "新年会",
            "candidates": ["1/10(日) 21:00〜", "1/11(月)"],
        });
        let (status, body) = call(&fixture.app, "/api/chosei/create", request.clone()).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["url"], "https://discord.com/channels/2/3/4");

        let (status, _) = call(&fixture.app, "/api/chosei/create", request).await;
        assert_eq!(status, StatusCode::NOT_FOUND);

        let posted = fixture.publisher.posted.lock().unwrap();
        assert_eq!(posted.len(), 1);
        assert_eq!(posted[0]["embeds"][0]["title"], "📅 新年会");
        assert_eq!(
            posted[0]["allowed_mentions"]["parse"],
            serde_json::json!([])
        );
        assert_eq!(
            posted[0]["components"][0]["components"][0]["custom_id"],
            "chosei:answer"
        );
    }

    #[tokio::test]
    async fn rejected_input_and_failed_posts_can_be_retried() {
        let fixture = fixture(true);
        let request = |title: &str, candidates: &[&str]| {
            serde_json::json!({
                "token": fixture.token, "title": title, "candidates": candidates,
            })
        };
        for invalid in [
            request(" ", &["1/10"]),
            request(&"あ".repeat(81), &["1/10"]),
            request("新年会", &[]),
            request("新年会", &[&"あ".repeat(51)]),
        ] {
            let (status, body) = call(&fixture.app, "/api/chosei/create", invalid).await;
            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
            assert!(body["error"].is_string());
        }
        for _ in 0..2 {
            let valid = request("新年会", &["1/10"]);
            let (status, _) = call(&fixture.app, "/api/chosei/create", valid).await;
            assert_eq!(status, StatusCode::BAD_GATEWAY);
        }
    }

    /// Discordなしで作成ページを開くための開発用サーバー。
    /// `cargo test chosei_preview -- --ignored --nocapture`
    #[tokio::test]
    #[ignore = "開発用サーバーを起動したままにする"]
    async fn chosei_preview() {
        let drafts = Arc::new(DraftStore::new("http://localhost:3939", DRAFT_TTL));
        for _ in 0..8 {
            println!("{}", drafts.issue(draft()));
        }
        let listener = tokio::net::TcpListener::bind("127.0.0.1:3939")
            .await
            .unwrap();
        let app = router(drafts, Arc::new(FakePublisher::default()));
        axum::serve(listener, app).await.unwrap();
    }
}
