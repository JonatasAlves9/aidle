// SPDX-License-Identifier: AGPL-3.0-or-later

//! Proteção da API local (docs/architecture.md, "Segurança"): token obrigatório, e checagem de
//! `Host` e `Origin` contra DNS rebinding e CSRF.

use std::io::Write;
use std::path::Path;

use anyhow::{Context, Result};
use axum::extract::{Request, State};
use axum::http::{HeaderValue, Method, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

use super::error::ApiError;
use super::{AppState, Scope};

/// Lê o token de `<data_dir>/token`, criando-o na primeira execução (0600 em Unix; no Windows
/// o arquivo herda a ACL da pasta do usuário).
pub fn load_or_create_token(data_dir: &Path) -> Result<String> {
    let path = data_dir.join("token");
    if let Ok(t) = std::fs::read_to_string(&path) {
        let t = t.trim();
        if t.len() >= 32 {
            return Ok(t.to_string());
        }
    }
    std::fs::create_dir_all(data_dir)
        .with_context(|| format!("não foi possível criar {}", data_dir.display()))?;
    // Dois UUID v4: 244 bits aleatórios.
    let token = format!(
        "{}{}",
        uuid::Uuid::new_v4().simple(),
        uuid::Uuid::new_v4().simple()
    );
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut f = opts
        .open(&path)
        .with_context(|| format!("não foi possível gravar {}", path.display()))?;
    // `mode` só vale na criação: um arquivo que já existia mantém as permissões antigas.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        f.set_permissions(std::fs::Permissions::from_mode(0o600))?;
    }
    writeln!(f, "{token}")?;
    Ok(token)
}

/// Comparação em tempo constante (o tamanho do token não é segredo).
pub(crate) fn same(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0u8, |acc, (x, y)| acc | (x ^ y))
            == 0
}

/// `host[:porta]` aponta para a própria máquina.
fn is_loopback_authority(authority: &str) -> bool {
    let host = if let Some(rest) = authority.strip_prefix('[') {
        rest.split(']').next().unwrap_or_default()
    } else {
        authority.split(':').next().unwrap_or_default()
    };
    matches!(host, "127.0.0.1" | "localhost" | "::1")
}

/// A origem é a do próprio endereço chamado (`host` já foi conferido como loopback), ou está na
/// lista configurada. Outra página em `localhost` (um servidor de desenvolvimento qualquer) não
/// entra: a API roda comandos na máquina.
fn origin_allowed(origin: &str, host: &str, extra: &[String]) -> bool {
    is_app_origin(origin, extra)
        || origin
            .strip_prefix("http://")
            .or_else(|| origin.strip_prefix("https://"))
            .is_some_and(|authority| authority == host)
}

/// Origens de uma WebView: a do app desktop (macOS/Linux e Windows) e as configuradas. Elas
/// ficam em outro endereço que o daemon, então precisam de CORS. O token continua obrigatório.
const DESKTOP_ORIGINS: [&str; 3] = [
    "tauri://localhost",
    "http://tauri.localhost",
    "https://tauri.localhost",
];

fn is_app_origin(origin: &str, extra: &[String]) -> bool {
    DESKTOP_ORIGINS.contains(&origin) || extra.iter().any(|o| o == origin)
}

fn with_cors(mut response: Response, origin: HeaderValue) -> Response {
    let headers = response.headers_mut();
    headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, origin);
    headers.insert(header::VARY, HeaderValue::from_static("origin"));
    response
}

/// Resposta ao `OPTIONS` que o navegador manda antes de um pedido entre origens (sem token).
fn preflight() -> Response {
    let mut response = StatusCode::NO_CONTENT.into_response();
    let headers = response.headers_mut();
    for (name, value) in [
        (
            header::ACCESS_CONTROL_ALLOW_METHODS,
            "GET, POST, PUT, PATCH, DELETE",
        ),
        (
            header::ACCESS_CONTROL_ALLOW_HEADERS,
            "authorization, content-type",
        ),
        (header::ACCESS_CONTROL_MAX_AGE, "600"),
    ] {
        headers.insert(name, HeaderValue::from_static(value));
    }
    response
}

/// Quem chamou o `/mcp` com o token restrito de uma sessão do conductor.
#[derive(Debug, Clone)]
pub struct McpCaller(pub String);

/// Só os WebSockets aceitam o token na URL.
fn is_websocket_path(path: &str) -> bool {
    path == "/ws" || (path.starts_with("/terminals/") && path.ends_with("/ws"))
}

/// Token do cabeçalho `Authorization: Bearer` ou, só no WebSocket, de `?token=` (o navegador não
/// deixa enviar cabeçalhos no handshake).
fn presented_token(req: &Request) -> Option<&str> {
    let bearer = req
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "));
    if bearer.is_some() {
        return bearer;
    }
    if !is_websocket_path(req.uri().path()) {
        return None;
    }
    // O token é hexadecimal: não precisa de decodificação percentual.
    req.uri()
        .query()?
        .split('&')
        .find_map(|p| p.strip_prefix("token="))
}

pub async fn guard(State(st): State<AppState>, mut req: Request, next: Next) -> Response {
    let deny = |status, code, msg: &str| ApiError::new(status, code, msg).into_response();

    let host = req
        .headers()
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned)
        .or_else(|| req.uri().authority().map(|a| a.to_string()));
    let remote = st.scope == Scope::Remote;
    // O servidor remoto é alcançado por IP, apelido ou `*.ts.net`: o `Host` não diz nada. O que o
    // protege é o token de dispositivo, que vai em cabeçalho (nenhum navegador o envia sozinho).
    let host = if remote {
        host.unwrap_or_default()
    } else {
        let Some(host) = host.filter(|h| is_loopback_authority(h)) else {
            return deny(StatusCode::FORBIDDEN, "forbidden", "Host not allowed");
        };
        host
    };
    if remote && !st.remote.is_enabled() {
        return deny(StatusCode::FORBIDDEN, "forbidden", "remote access is off");
    }
    let extra = &st.core.config.allowed_origins;
    let mut cors = None;
    if let Some(origin) = req.headers().get(header::ORIGIN) {
        let text = origin.to_str().unwrap_or_default();
        if !origin_allowed(text, &host, extra) {
            return deny(StatusCode::FORBIDDEN, "forbidden", "Origin not allowed");
        }
        if is_app_origin(text, extra) {
            cors = Some(origin.clone());
        }
    }
    if let Some(origin) = &cors
        && req.method() == Method::OPTIONS
    {
        return with_cors(preflight(), origin.clone());
    }
    let path = req.uri().path();
    let mut authorized = if remote {
        path == "/health"
            || (path == "/pair" && req.method() == Method::POST)
            || presented_token(&req).is_some_and(|t| st.remote.authenticate(t).is_some())
    } else {
        path == "/health" || presented_token(&req).is_some_and(|t| same(t, &st.token))
    };
    // O token restrito vale só para `POST /mcp`: o resto da API roda comandos na máquina.
    if !authorized
        && !remote
        && req.method() == Method::POST
        && req.uri().path() == "/mcp"
        && let Some(token) = presented_token(&req).map(str::to_owned)
        && let Some(session_id) = st.core.mcp_caller(&token).await
    {
        req.extensions_mut().insert(McpCaller(session_id));
        authorized = true;
    }
    if !authorized {
        let refused = deny(
            StatusCode::UNAUTHORIZED,
            "unauthorized",
            "missing or invalid token",
        );
        return match cors {
            Some(origin) => with_cors(refused, origin),
            None => refused,
        };
    }
    let response = next.run(req).await;
    match cors {
        Some(origin) => with_cors(response, origin),
        None => response,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_e_origin_de_loopback() {
        for ok in ["127.0.0.1", "127.0.0.1:7433", "localhost:5173", "[::1]:80"] {
            assert!(is_loopback_authority(ok), "{ok}");
        }
        for bad in [
            "evil.com",
            "127.0.0.1.evil.com",
            "localhost.evil.com:80",
            "10.0.0.1",
            "",
        ] {
            assert!(!is_loopback_authority(bad), "{bad}");
        }
        let host = "localhost:5173";
        assert!(origin_allowed("http://localhost:5173", host, &[]));
        // outra porta ou outro nome é outra página
        assert!(!origin_allowed("http://localhost:3000", host, &[]));
        assert!(!origin_allowed("http://127.0.0.1:5173", host, &[]));
        assert!(!origin_allowed("http://evil.com", host, &[]));
        assert!(!origin_allowed("null", host, &[]));
        assert!(origin_allowed("tauri://localhost", host, &[]));
        assert!(!origin_allowed("app://outro", host, &[]));
        assert!(origin_allowed("app://outro", host, &["app://outro".into()]));
    }

    #[test]
    fn token_persiste_e_e_privado() {
        let dir = tempfile::tempdir().unwrap();
        let a = load_or_create_token(dir.path()).unwrap();
        assert_eq!(a.len(), 64);
        assert_eq!(load_or_create_token(dir.path()).unwrap(), a);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(dir.path().join("token"))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        assert!(same(&a, &a) && !same(&a, "x") && !same("ab", "ac"));
    }
}
