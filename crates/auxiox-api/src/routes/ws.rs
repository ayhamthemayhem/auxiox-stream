//! API-005 WebSocket hub: typed events (`job.progress`, `library.changed`, …).
//! Clients receive a `hello` snapshot after every (re)connect.

use axum::extract::State;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::response::Response;
use serde_json::json;
use tokio::sync::broadcast::error::RecvError;

use crate::auth::Auth;
use crate::state::AppState;

#[utoipa::path(get, path = "/api/v1/ws", tag = "events",
    responses((status = 101, description = "WebSocket upgrade; messages are JSON `{type, data}` events")))]
pub async fn ws(State(state): State<AppState>, auth: Auth, up: WebSocketUpgrade) -> Response {
    up.on_upgrade(move |socket| run(socket, state, auth))
}

async fn run(mut socket: WebSocket, state: AppState, auth: Auth) {
    let mut rx = state.events.subscribe();
    let hello = json!({
        "type": "hello",
        "data": { "version": auxiox_core::VERSION, "user_id": auth.user_id, "update": state.control.update_status() }
    });
    if socket.send(Message::Text(hello.to_string().into())).await.is_err() {
        return;
    }
    loop {
        tokio::select! {
            ev = rx.recv() => match ev {
                Ok(ev) => {
                    let Ok(text) = serde_json::to_string(&ev) else { continue };
                    if socket.send(Message::Text(text.into())).await.is_err() {
                        break;
                    }
                }
                // Missed events: tell the client to refresh its state.
                Err(RecvError::Lagged(_)) => {
                    let msg = json!({"type": "resync", "data": null}).to_string();
                    if socket.send(Message::Text(msg.into())).await.is_err() {
                        break;
                    }
                }
                Err(RecvError::Closed) => break,
            },
            msg = socket.recv() => match msg {
                Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                Some(Ok(_)) => {}
            },
        }
    }
}
