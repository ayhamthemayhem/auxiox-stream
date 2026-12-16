//! Setup, login, logout, users and devices (§7).

use auxiox_core::new_id;
use auxiox_core::time::{DAY_MS, now_ms};
use auxiox_db::users::{self, NewUser};
use axum::Json;
use axum::extract::{Path, State};
use axum::http::request::Parts;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};

use crate::auth::{
    Admin, Auth, SESSION_COOKIE, SESSION_DAYS, clear_cookies, client_ip, cookie, device_name_from_ua, hash_password,
    new_token, random_string, session_cookies, token_hash, verify_password,
};
use crate::dto::*;
use crate::error::{ApiError, ApiResult};
use crate::state::AppState;
use crate::util::ts;

const MIN_PASSWORD: usize = 8;

fn me(a: &Auth) -> Me {
    Me {
        id: a.user_id.clone(),
        username: a.username.clone(),
        display_name: a.display_name.clone(),
        role: a.role.clone(),
        device_id: a.device_id.clone(),
        csrf_token: a.csrf_token.clone(),
    }
}

fn validate_username(u: &str) -> ApiResult<String> {
    let u = u.trim();
    if u.is_empty() || u.len() > 64 || !u.chars().all(|c| c.is_alphanumeric() || "._-@".contains(c)) {
        return Err(ApiError::bad_request("username: 1–64 letters, digits or . _ - @"));
    }
    Ok(u.to_string())
}

fn validate_password(p: &str) -> ApiResult<()> {
    if p.chars().count() < MIN_PASSWORD || p.len() > 1024 {
        return Err(ApiError::bad_request(format!("password must have at least {MIN_PASSWORD} characters")));
    }
    Ok(())
}

fn validate_role(r: &str) -> ApiResult<()> {
    if r != "admin" && r != "member" {
        return Err(ApiError::bad_request("role must be admin or member"));
    }
    Ok(())
}

/// Creates a device + token and returns the response with session cookies set.
async fn start_session(
    state: &AppState,
    headers: &HeaderMap,
    ip: String,
    user: &users::UserRow,
    device_name: Option<String>,
    issue_token: bool,
) -> ApiResult<Response> {
    let now = now_ms();
    let ua = headers.get(header::USER_AGENT).and_then(|v| v.to_str().ok());
    let name = device_name
        .map(|n| n.trim().chars().take(100).collect::<String>())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| device_name_from_ua(ua));
    let (token, hash) = new_token();
    let csrf = random_string();
    let device_id = new_id();
    users::create_session(
        &state.db,
        &user.id,
        &device_id,
        &name,
        ua,
        Some(&ip),
        &new_id(),
        &hash,
        &csrf,
        now,
        now + SESSION_DAYS * DAY_MS,
    )
    .await?;
    let body = LoginResponse {
        user: Me {
            id: user.id.clone(),
            username: user.username.clone(),
            display_name: user.display_name.clone(),
            role: user.role.clone(),
            device_id,
            csrf_token: csrf.clone(),
        },
        token: issue_token.then(|| token.clone()),
    };
    let mut res = Json(body).into_response();
    for c in session_cookies(state, headers, &token, &csrf) {
        res.headers_mut().append(header::SET_COOKIE, c);
    }
    Ok(res)
}

/// Whether first-run setup is needed, and who is signed in.
#[utoipa::path(get, path = "/api/v1/auth/status", tag = "auth",
    responses((status = 200, body = AuthStatus)))]
pub async fn status(State(state): State<AppState>, mut parts: Parts) -> ApiResult<Json<AuthStatus>> {
    let setup_required = users::count(&state.db).await? == 0;
    let user = match <Auth as axum::extract::FromRequestParts<AppState>>::from_request_parts(&mut parts, &state).await {
        Ok(a) => Some(me(&a)),
        Err(_) => None,
    };
    Ok(Json(AuthStatus { setup_required, user, version: auxiox_core::VERSION.to_string() }))
}

/// Creates the first admin account (only while no user exists) and signs it in.
#[utoipa::path(post, path = "/api/v1/auth/setup", tag = "auth", request_body = SetupRequest,
    responses((status = 200, body = LoginResponse), (status = 409, body = crate::error::Problem)))]
pub async fn setup(State(state): State<AppState>, parts: Parts, Json(req): Json<SetupRequest>) -> ApiResult<Response> {
    let username = validate_username(&req.username)?;
    validate_password(&req.password)?;
    if users::count(&state.db).await? > 0 {
        return Err(ApiError::conflict("setup is already complete"));
    }
    let hash = hash_password(req.password).await?;
    let id = new_id();
    let display = req.display_name.filter(|d| !d.trim().is_empty()).unwrap_or_else(|| username.clone());
    let created = users::create_first_admin(
        &state.db,
        NewUser {
            id: &id,
            username: &username,
            display_name: &display,
            password_hash: &hash,
            role: "admin",
            now: now_ms(),
        },
    )
    .await?;
    if !created {
        return Err(ApiError::conflict("setup is already complete"));
    }
    let user = users::by_id(&state.db, &id).await?.ok_or_else(|| ApiError::internal("user vanished"))?;
    let ip = client_ip(&parts).to_string();
    start_session(&state, &parts.headers, ip, &user, None, false).await
}

/// Signs in and creates a device session (AUTH-002). Rate-limited per IP and user (AUTH-005).
#[utoipa::path(post, path = "/api/v1/auth/login", tag = "auth", request_body = LoginRequest,
    responses((status = 200, body = LoginResponse), (status = 401, body = crate::error::Problem),
              (status = 429, body = crate::error::Problem)))]
pub async fn login(State(state): State<AppState>, parts: Parts, Json(req): Json<LoginRequest>) -> ApiResult<Response> {
    let ip = client_ip(&parts);
    let username = req.username.trim().to_lowercase();
    if let Err(not_until) = state.login_by_ip.check_key(&ip) {
        let wait = not_until.wait_time_from(governor::clock::Clock::now(&governor::clock::DefaultClock::default()));
        return Err(ApiError::too_many(wait.as_secs().max(1)));
    }
    if let Err(not_until) = state.login_by_user.check_key(&username) {
        let wait = not_until.wait_time_from(governor::clock::Clock::now(&governor::clock::DefaultClock::default()));
        return Err(ApiError::too_many(wait.as_secs().max(1)));
    }
    let user = users::by_username(&state.db, req.username.trim()).await?;
    // Verify against a dummy hash for unknown users so timing does not reveal usernames.
    let phc = user.as_ref().map(|u| u.password_hash.clone()).unwrap_or_else(|| DUMMY_HASH.to_string());
    let ok = verify_password(req.password, phc).await;
    let Some(user) = user.filter(|_| ok) else {
        return Err(ApiError::new(StatusCode::UNAUTHORIZED, "invalid-credentials", "wrong username or password"));
    };
    start_session(&state, &parts.headers, ip.to_string(), &user, req.device_name, req.issue_token).await
}

const DUMMY_HASH: &str =
    "$argon2id$v=19$m=19456,t=2,p=1$c29tZXNhbHRzb21lc2FsdA$4fGx6gq+NV7Pd2JdBvELQSy3TmMqDtXSyDbfFKG3j0U";

/// Ends the current session and forgets the device.
#[utoipa::path(post, path = "/api/v1/auth/logout", tag = "auth", responses((status = 204)))]
pub async fn logout(State(state): State<AppState>, headers: HeaderMap, _auth: Auth) -> ApiResult<Response> {
    let token = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .or_else(|| cookie(&headers, SESSION_COOKIE));
    if let Some(t) = token {
        users::delete_session(&state.db, &token_hash(t.trim())).await?;
    }
    let mut res = StatusCode::NO_CONTENT.into_response();
    for c in clear_cookies() {
        res.headers_mut().append(header::SET_COOKIE, c);
    }
    Ok(res)
}

#[utoipa::path(get, path = "/api/v1/auth/me", tag = "auth",
    responses((status = 200, body = Me), (status = 401, body = crate::error::Problem)))]
pub async fn get_me(a: Auth) -> Json<Me> {
    Json(me(&a))
}

/// Changes the signed-in user's own password.
#[utoipa::path(post, path = "/api/v1/auth/password", tag = "auth", request_body = ChangePassword,
    responses((status = 204), (status = 403, body = crate::error::Problem)))]
pub async fn change_password(
    State(state): State<AppState>,
    a: Auth,
    Json(req): Json<ChangePassword>,
) -> ApiResult<StatusCode> {
    let user = users::by_id(&state.db, &a.user_id).await?.ok_or_else(|| ApiError::not_found("user"))?;
    if !verify_password(req.current_password, user.password_hash).await {
        return Err(ApiError::forbidden("current password is wrong"));
    }
    validate_password(&req.new_password)?;
    let hash = hash_password(req.new_password).await?;
    users::update(&state.db, &a.user_id, None, None, Some(&hash), now_ms()).await?;
    Ok(StatusCode::NO_CONTENT)
}

// ---------------------------------------------------------------------------------------
// Users (admin)
// ---------------------------------------------------------------------------------------

fn user_dto(u: users::UserRow) -> User {
    User { id: u.id, username: u.username, display_name: u.display_name, role: u.role, created_at: ts(u.created_at) }
}

#[utoipa::path(get, path = "/api/v1/users", tag = "users", responses((status = 200, body = [User])))]
pub async fn list_users(State(state): State<AppState>, _a: Admin) -> ApiResult<Json<Vec<User>>> {
    Ok(Json(users::list(&state.db).await?.into_iter().map(user_dto).collect()))
}

#[utoipa::path(post, path = "/api/v1/users", tag = "users", request_body = CreateUser,
    responses((status = 201, body = User), (status = 409, body = crate::error::Problem)))]
pub async fn create_user(
    State(state): State<AppState>,
    _a: Admin,
    Json(req): Json<CreateUser>,
) -> ApiResult<(StatusCode, Json<User>)> {
    let username = validate_username(&req.username)?;
    validate_password(&req.password)?;
    let role = req.role.unwrap_or_else(|| "member".into());
    validate_role(&role)?;
    let hash = hash_password(req.password).await?;
    let id = new_id();
    let display = req.display_name.filter(|d| !d.trim().is_empty()).unwrap_or_else(|| username.clone());
    users::create(
        &state.db,
        NewUser {
            id: &id,
            username: &username,
            display_name: &display,
            password_hash: &hash,
            role: &role,
            now: now_ms(),
        },
    )
    .await
    .map_err(|e| if e.is_unique_violation() { ApiError::conflict("username taken") } else { e.into() })?;
    let u = users::by_id(&state.db, &id).await?.ok_or_else(|| ApiError::not_found("user"))?;
    Ok((StatusCode::CREATED, Json(user_dto(u))))
}

#[utoipa::path(patch, path = "/api/v1/users/{id}", tag = "users", request_body = UpdateUser,
    params(("id" = String, Path)), responses((status = 200, body = User)))]
pub async fn update_user(
    State(state): State<AppState>,
    Admin(a): Admin,
    Path(id): Path<String>,
    Json(req): Json<UpdateUser>,
) -> ApiResult<Json<User>> {
    if let Some(r) = &req.role {
        validate_role(r)?;
        if r != "admin" && id == a.user_id && users::count_admins(&state.db).await? <= 1 {
            return Err(ApiError::conflict("cannot remove the last admin"));
        }
    }
    let hash = match req.password {
        Some(p) => {
            validate_password(&p)?;
            Some(hash_password(p).await?)
        }
        None => None,
    };
    let display = req.display_name.as_deref().map(str::trim).filter(|d| !d.is_empty());
    if !users::update(&state.db, &id, display, req.role.as_deref(), hash.as_deref(), now_ms()).await? {
        return Err(ApiError::not_found("user"));
    }
    let u = users::by_id(&state.db, &id).await?.ok_or_else(|| ApiError::not_found("user"))?;
    Ok(Json(user_dto(u)))
}

#[utoipa::path(delete, path = "/api/v1/users/{id}", tag = "users", params(("id" = String, Path)),
    responses((status = 204), (status = 409, body = crate::error::Problem)))]
pub async fn delete_user(
    State(state): State<AppState>,
    Admin(a): Admin,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    if id == a.user_id {
        return Err(ApiError::conflict("you cannot delete your own account"));
    }
    if !users::delete(&state.db, &id).await? {
        return Err(ApiError::not_found("user"));
    }
    Ok(StatusCode::NO_CONTENT)
}

// ---------------------------------------------------------------------------------------
// Devices (own)
// ---------------------------------------------------------------------------------------

#[utoipa::path(get, path = "/api/v1/devices", tag = "devices", responses((status = 200, body = [Device])))]
pub async fn list_devices(State(state): State<AppState>, a: Auth) -> ApiResult<Json<Vec<Device>>> {
    let rows = users::list_devices(&state.db, &a.user_id).await?;
    Ok(Json(
        rows.into_iter()
            .map(|d| Device {
                current: d.id == a.device_id,
                id: d.id,
                name: d.name,
                user_agent: d.user_agent,
                last_ip: d.last_ip,
                created_at: ts(d.created_at),
                last_seen_at: ts(d.last_seen_at),
            })
            .collect(),
    ))
}

#[utoipa::path(patch, path = "/api/v1/devices/{id}", tag = "devices", request_body = RenameDevice,
    params(("id" = String, Path)), responses((status = 204)))]
pub async fn rename_device(
    State(state): State<AppState>,
    a: Auth,
    Path(id): Path<String>,
    Json(req): Json<RenameDevice>,
) -> ApiResult<StatusCode> {
    let name: String = req.name.trim().chars().take(100).collect();
    if name.is_empty() {
        return Err(ApiError::bad_request("name is empty"));
    }
    if !users::rename_device(&state.db, &a.user_id, &id, &name).await? {
        return Err(ApiError::not_found("device"));
    }
    Ok(StatusCode::NO_CONTENT)
}

/// Revokes a device: its tokens stop working immediately (AUTH-002).
#[utoipa::path(delete, path = "/api/v1/devices/{id}", tag = "devices", params(("id" = String, Path)),
    responses((status = 204)))]
pub async fn delete_device(State(state): State<AppState>, a: Auth, Path(id): Path<String>) -> ApiResult<StatusCode> {
    if !users::delete_device(&state.db, &a.user_id, &id).await? {
        return Err(ApiError::not_found("device"));
    }
    Ok(StatusCode::NO_CONTENT)
}
