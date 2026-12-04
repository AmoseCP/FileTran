use std::{io, net::Ipv4Addr};

use axum::{
    Json, Router,
    body::Body,
    extract::{Path, Query, Request, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    middleware::{self, Next},
    response::{Html, IntoResponse, Response},
    routing::{get, post},
};
use futures_util::TryStreamExt;
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use serde::{Deserialize, Serialize};
use tokio::net::TcpListener;
use tokio_util::io::{ReaderStream, StreamReader};
use uuid::Uuid;

use crate::transfer::{Error, Message, Result, Sender, Shared};

const COOKIE: &str = "filetran_session";
const CONTROL_HEADER: &str = "x-filetran";

pub async fn start(listener: TcpListener, shared: Shared) -> io::Result<()> {
    axum::serve(listener, router(shared)).await
}

fn router(shared: Shared) -> Router {
    Router::new()
        .route(
            "/",
            get(|| async { Html(include_str!("../web/index.html")) }),
        )
        .route(
            "/style.css",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
                    include_str!("../web/style.css"),
                )
            }),
        )
        .route(
            "/app.js",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
                    include_str!("../web/app.js"),
                )
            }),
        )
        .route("/api/pair", post(pair))
        .route("/api/messages", get(messages))
        .route("/api/text", post(send_text))
        .route("/api/file", post(send_file))
        .route("/api/files/{id}", get(download))
        .layer(middleware::from_fn_with_state(
            shared.clone(),
            restrict_request,
        ))
        .with_state(shared)
}

async fn restrict_request(State(shared): State<Shared>, request: Request, next: Next) -> Response {
    let headers = request.headers();
    let valid_host = headers
        .get(header::HOST)
        .and_then(|value| value.to_str().ok())
        .and_then(|host| host.split_once(':'))
        .is_some_and(|(ip, port)| {
            ip.parse::<Ipv4Addr>().is_ok() && port.parse::<u16>() == Ok(shared.port)
        });
    if !valid_host {
        return StatusCode::BAD_REQUEST.into_response();
    }
    if request.method() == axum::http::Method::POST
        && headers.get(CONTROL_HEADER).is_none_or(|value| value != "1")
    {
        return StatusCode::FORBIDDEN.into_response();
    }

    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static(
        "default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; img-src 'self'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'",
    ));
    response
}

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        let status = match self {
            Self::Expired => StatusCode::GONE,
            Self::Disconnected => StatusCode::UNAUTHORIZED,
            Self::Invalid => StatusCode::BAD_REQUEST,
            Self::TooLarge => StatusCode::PAYLOAD_TOO_LARGE,
            Self::Full => StatusCode::INSUFFICIENT_STORAGE,
            Self::Busy => StatusCode::TOO_MANY_REQUESTS,
            Self::Missing => StatusCode::NOT_FOUND,
            Self::Io => StatusCode::INTERNAL_SERVER_ERROR,
        };
        #[derive(Serialize)]
        struct Failure {
            error: &'static str,
        }
        (status, Json(Failure { error: self.code() })).into_response()
    }
}

#[derive(Deserialize)]
struct Pairing {
    token: String,
}

async fn pair(
    State(shared): State<Shared>,
    headers: HeaderMap,
    Json(body): Json<Pairing>,
) -> Result<Response> {
    let token = Uuid::parse_str(&body.token).map_err(|_| Error::Expired)?;
    let phone = shared.pair(token, session(&headers).ok())?;
    let cookie = format!("{COOKIE}={}; HttpOnly; SameSite=Strict; Path=/", phone.key);
    Ok(([(header::SET_COOKIE, cookie)], StatusCode::NO_CONTENT).into_response())
}

fn session(headers: &HeaderMap) -> Result<Uuid> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|header| header.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|part| part.trim().split_once('='))
        .find(|(key, _)| *key == COOKIE)
        .and_then(|(_, value)| Uuid::parse_str(value).ok())
        .ok_or(Error::Disconnected)
}

#[derive(Deserialize)]
struct Cursor {
    #[serde(default)]
    after: u64,
}

#[derive(Serialize)]
struct Inbox {
    phone: u64,
    messages: Vec<Message>,
}

async fn messages(
    State(shared): State<Shared>,
    headers: HeaderMap,
    Query(cursor): Query<Cursor>,
) -> Result<Json<Inbox>> {
    let (phone, messages) = shared.messages(session(&headers)?, cursor.after)?;
    Ok(Json(Inbox {
        phone: phone.number,
        messages,
    }))
}

#[derive(Deserialize)]
struct Text {
    text: String,
}

async fn send_text(
    State(shared): State<Shared>,
    headers: HeaderMap,
    Json(body): Json<Text>,
) -> Result<StatusCode> {
    shared.send_text(session(&headers)?, Sender::Phone, &body.text)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct FileName {
    name: String,
}

async fn send_file(
    State(shared): State<Shared>,
    Query(file): Query<FileName>,
    request: Request,
) -> Result<StatusCode> {
    let peer = session(request.headers())?;
    let length = request
        .headers()
        .get(header::CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse().ok());
    let stream = request
        .into_body()
        .into_data_stream()
        .map_err(io::Error::other);
    let source = StreamReader::new(stream);
    shared
        .send_file(peer, Sender::Phone, &file.name, length, source)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn download(
    State(shared): State<Shared>,
    headers: HeaderMap,
    Path(id): Path<u64>,
) -> Result<Response> {
    let (name, size, path) = shared.attachment(session(&headers)?, id)?;
    let file = tokio::fs::File::open(&*path).await.map_err(|_| Error::Io)?;
    let disposition = format!(
        "attachment; filename=\"file\"; filename*=UTF-8''{}",
        utf8_percent_encode(&name, NON_ALPHANUMERIC),
    );
    Ok((
        [
            (header::CONTENT_TYPE, "application/octet-stream".to_owned()),
            (header::CONTENT_DISPOSITION, disposition),
            (header::CONTENT_LENGTH, size.to_string()),
        ],
        Body::from_stream(ReaderStream::new(file)),
    )
        .into_response())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::to_bytes;
    use tower::ServiceExt;

    const HOST: &str = "192.168.1.2:12345";

    fn request(method: &str, uri: &str) -> axum::http::request::Builder {
        Request::builder()
            .method(method)
            .uri(uri)
            .header(header::HOST, HOST)
    }

    async fn send(
        router: &Router,
        req: axum::http::request::Builder,
        body: impl Into<Body>,
    ) -> Response {
        router
            .clone()
            .oneshot(req.body(body.into()).unwrap())
            .await
            .unwrap()
    }

    async fn scan(router: &Router, token: Uuid) -> Response {
        send(
            router,
            request("POST", "/api/pair")
                .header(header::CONTENT_TYPE, "application/json")
                .header(CONTROL_HEADER, "1"),
            format!(r#"{{"token":"{token}"}}"#),
        )
        .await
    }

    fn session_cookie(response: &Response) -> &str {
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
        response.headers()[header::SET_COOKIE]
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
    }

    #[test]
    fn phones_can_transfer_both_directions_and_old_codes_stop_pairing() {
        tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
            let shared = crate::transfer::Transfer::new(12345).unwrap();
            let router = router(shared.clone());
            let (first, _) = shared.refresh();
            let response = scan(&router, first).await;
            let cookie = session_cookie(&response);
            let phone = shared.phones()[0];

            let (second, _) = shared.refresh();
            assert_eq!(scan(&router, first).await.status(), StatusCode::GONE);
            let second_response = scan(&router, second).await;
            let other_cookie = session_cookie(&second_response);

            let response = send(&router, request("POST", "/api/text")
                .header(header::CONTENT_TYPE, "application/json")
                .header(CONTROL_HEADER, "1")
                .header(header::COOKIE, cookie), r#"{"text":"来自手机 · Hello"}"#).await;
            assert_eq!(response.status(), StatusCode::NO_CONTENT);
            let (_, inbox) = shared.messages(phone.key, 0).unwrap();
            assert!(matches!(&inbox[0].payload, crate::transfer::Payload::Text { text } if &**text == "来自手机 · Hello"));
            shared.send_text(phone.key, Sender::Computer, "来自电脑 · Hello").unwrap();

            let response = send(&router, request("POST", "/api/file?name=%E6%89%8B%E6%9C%BA.bin")
                .header(CONTROL_HEADER, "1")
                .header(header::COOKIE, cookie), Body::from(&[0, 1, 2, 255][..])).await;
            assert_eq!(response.status(), StatusCode::NO_CONTENT);
            let (_, inbox) = shared.messages(phone.key, 0).unwrap();
            let (name, size, path) = shared.attachment(phone.key, inbox[2].id).unwrap();
            assert_eq!((name.as_str(), size), ("手机.bin", 4));
            assert_eq!(std::fs::read(&*path).unwrap(), [0, 1, 2, 255]);

            let temporary = tempfile::tempdir().unwrap();
            let local = temporary.path().join("电脑.bin");
            std::fs::write(&local, [255, 4, 5, 6]).unwrap();
            shared.send_path(phone.key, local).await.unwrap();
            let (_, sent) = shared.messages(phone.key, inbox[2].id).unwrap();
            let file_url = format!("/api/files/{}", sent[0].id);
            let response = send(&router, request("GET", &file_url).header(header::COOKIE, other_cookie), "").await;
            assert_eq!(response.status(), StatusCode::NOT_FOUND);
            let response = send(&router, request("GET", &file_url).header(header::COOKIE, cookie), "").await;
            assert_eq!(response.status(), StatusCode::OK);
            let disposition = response.headers()[header::CONTENT_DISPOSITION].to_str().unwrap();
            assert!(disposition.contains("%E7%94%B5%E8%84%91%2Ebin"));
            assert_eq!(&to_bytes(response.into_body(), 4).await.unwrap()[..], [255, 4, 5, 6]);

            let response = send(&router, request("GET", "/api/messages?after=1").header(header::COOKIE, cookie), "").await;
            let bytes = to_bytes(response.into_body(), 4096).await.unwrap();
            let json = std::str::from_utf8(&bytes).unwrap();
            assert!(json.contains("来自电脑 · Hello"));
            assert!(!json.contains("来自手机 · Hello"));

            shared.disconnect(phone.key);
            let response = send(&router, request("GET", "/api/messages").header(header::COOKIE, cookie), "").await;
            assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        });
    }
}
