// SPDX-License-Identifier: AGPL-3.0-or-later

//! Acesso remoto (celular): um segundo servidor, separado do local, com tokens por dispositivo.
//!
//! - O servidor local (`127.0.0.1:7433`) não muda, e só ele administra o acesso remoto.
//! - O remoto só existe se o usuário ligar, escuta na rede local (`0.0.0.0`) e/ou atrás do
//!   `tailscale serve`, e **não aceita o token principal**: só o de um dispositivo pareado.
//! - Parear: o desktop gera um código de uso único (QR); o celular troca por um token próprio.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use axum::extract::{Path as UrlPath, State};
use axum::http::StatusCode;
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use tokio::task::JoinHandle;

use super::AppState;
use super::error::{ApiError, ApiResult};
use crate::core::Core;

/// Porta do servidor remoto (`AIDLE_REMOTE_PORT` sobrescreve; `0` escolhe uma livre).
pub const DEFAULT_REMOTE_PORT: u16 = 7434;
/// Quanto um código de pareamento vale.
const PAIRING_TTL: Duration = Duration::from_secs(5 * 60);
/// Erros seguidos que queimam o código.
const PAIRING_MAX_FAILURES: u8 = 5;
/// Sem 0/O/1/I/L: o código também pode ser digitado.
const CODE_ALPHABET: &[u8] = b"23456789ABCDEFGHJKMNPQRSTUVWXYZ";

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Settings {
    /// Escutar na rede local.
    pub lan: bool,
    /// Publicar com `tailscale serve` (HTTPS dentro da tailnet).
    pub tailscale: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Device {
    id: String,
    name: String,
    token: String,
    created_at: String,
    last_seen: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct DeviceDto {
    pub id: String,
    pub name: String,
    pub created_at: String,
    pub last_seen: Option<String>,
}

impl From<&Device> for DeviceDto {
    fn from(d: &Device) -> Self {
        Self {
            id: d.id.clone(),
            name: d.name.clone(),
            created_at: d.created_at.clone(),
            last_seen: d.last_seen.clone(),
        }
    }
}

struct Pairing {
    code: String,
    expires: Instant,
    failures: u8,
}

struct Running {
    addr: SocketAddr,
    task: JoinHandle<()>,
}

#[derive(Default)]
struct Inner {
    settings: Settings,
    devices: Vec<Device>,
    pairing: Option<Pairing>,
    running: Option<Running>,
}

/// Estado do acesso remoto: configuração, dispositivos pareados e o servidor em si.
pub struct Remote {
    dir: PathBuf,
    port: u16,
    inner: Mutex<Inner>,
}

impl Remote {
    /// Lê a configuração e os dispositivos de `data_dir`. Arquivo ausente ou ilegível vale vazio.
    pub fn load(data_dir: &Path) -> Arc<Self> {
        let port = std::env::var("AIDLE_REMOTE_PORT")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(DEFAULT_REMOTE_PORT);
        Self::load_on(data_dir, port)
    }

    /// Como [`Remote::load`], numa porta dada (`0` escolhe uma livre).
    pub fn load_on(data_dir: &Path, port: u16) -> Arc<Self> {
        let read = |name: &str| std::fs::read_to_string(data_dir.join(name)).ok();
        let settings = read("remote.json")
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        let devices = read("devices.json")
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        Arc::new(Self {
            dir: data_dir.to_path_buf(),
            port,
            inner: Mutex::new(Inner {
                settings,
                devices,
                ..Default::default()
            }),
        })
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn save(&self, inner: &Inner) {
        std::fs::create_dir_all(&self.dir).ok();
        let settings = serde_json::to_string_pretty(&inner.settings).unwrap_or_default();
        if let Err(e) = std::fs::write(self.dir.join("remote.json"), settings) {
            tracing::warn!("não gravei remote.json: {e}");
        }
        // os tokens dos dispositivos valem tanto quanto o principal
        let devices = serde_json::to_string_pretty(&inner.devices).unwrap_or_default();
        if let Err(e) = write_private(&self.dir.join("devices.json"), &devices) {
            tracing::warn!("não gravei devices.json: {e}");
        }
    }

    /// O servidor remoto está no ar? Pedidos que chegarem depois de desligar são recusados.
    pub(crate) fn is_enabled(&self) -> bool {
        self.lock().running.is_some()
    }

    /// Dono do token, se for de um dispositivo pareado. Anota o último uso.
    pub(crate) fn authenticate(&self, token: &str) -> Option<String> {
        let mut inner = self.lock();
        let device = inner
            .devices
            .iter_mut()
            .find(|d| super::same(&d.token, token))?;
        device.last_seen = Some(chrono::Utc::now().to_rfc3339());
        Some(device.id.clone())
    }

    /// Sobe (ou derruba) o servidor conforme `settings`, grava e publica no Tailscale.
    pub async fn apply(self: &Arc<Self>, core: Core, settings: Settings) -> ApiResult<()> {
        let wanted = settings.lan || settings.tailscale;
        let previous = {
            let mut inner = self.lock();
            inner.settings = settings;
            self.save(&inner);
            inner.running.take()
        };
        if let Some(r) = previous {
            r.task.abort();
        }
        if !wanted {
            tailscale_serve(self.port, false).await.ok();
            return Ok(());
        }
        // só o Tailscale: o servidor fica no loopback e é o `tailscale serve` que o expõe
        let ip = if settings.lan {
            Ipv4Addr::UNSPECIFIED
        } else {
            Ipv4Addr::LOCALHOST
        };
        let listener = tokio::net::TcpListener::bind(SocketAddr::from((ip, self.port)))
            .await
            .map_err(|e| {
                ApiError::new(
                    StatusCode::CONFLICT,
                    "conflict",
                    format!("não consegui escutar na porta {}: {e}", self.port),
                )
            })?;
        let addr = listener.local_addr().map_err(|e| {
            ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "internal", e.to_string())
        })?;
        let app = super::remote_router(core, self.clone());
        let task = tokio::spawn(async move {
            if let Err(e) = axum::serve(listener, app).await {
                tracing::error!("servidor remoto parou: {e}");
            }
        });
        self.lock().running = Some(Running { addr, task });
        tracing::info!("acesso remoto em {addr}");
        // uma falha do Tailscale não derruba a rede local: aparece no status
        if let Err(e) = tailscale_serve(addr.port(), settings.tailscale).await {
            tracing::warn!("tailscale serve: {e}");
        }
        Ok(())
    }

    /// Religa o que estava ligado da última vez.
    pub fn start_saved(self: &Arc<Self>, core: Core) {
        let settings = self.lock().settings;
        if !(settings.lan || settings.tailscale) {
            return;
        }
        let this = self.clone();
        tokio::spawn(async move {
            if let Err(e) = this.apply(core, settings).await {
                tracing::warn!("acesso remoto não subiu: {e:?}");
            }
        });
    }

    fn new_pairing(&self) -> ApiResult<String> {
        let mut inner = self.lock();
        if inner.running.is_none() {
            return Err(ApiError::new(
                StatusCode::CONFLICT,
                "conflict",
                "o acesso remoto está desligado",
            ));
        }
        let code = random_code();
        inner.pairing = Some(Pairing {
            code: code.clone(),
            expires: Instant::now() + PAIRING_TTL,
            failures: 0,
        });
        Ok(code)
    }

    /// Troca um código por um dispositivo novo. O código vale uma vez.
    fn pair(&self, code: &str, name: &str) -> ApiResult<(String, String)> {
        let denied = || ApiError::new(StatusCode::FORBIDDEN, "forbidden", "invalid pairing code");
        let mut inner = self.lock();
        let Some(p) = inner.pairing.as_mut() else {
            return Err(denied());
        };
        if Instant::now() > p.expires {
            inner.pairing = None;
            return Err(denied());
        }
        let given = code.trim().to_ascii_uppercase().replace('-', "");
        if !super::same(&p.code, &given) {
            p.failures += 1;
            if p.failures >= PAIRING_MAX_FAILURES {
                inner.pairing = None;
            }
            return Err(denied());
        }
        inner.pairing = None;
        let token = format!(
            "{}{}",
            uuid::Uuid::new_v4().simple(),
            uuid::Uuid::new_v4().simple()
        );
        let name = name.trim();
        let device = Device {
            id: uuid::Uuid::new_v4().to_string(),
            name: if name.is_empty() { "Celular" } else { name }
                .chars()
                .take(60)
                .collect(),
            token: token.clone(),
            created_at: chrono::Utc::now().to_rfc3339(),
            last_seen: None,
        };
        let id = device.id.clone();
        inner.devices.push(device);
        self.save(&inner);
        Ok((id, token))
    }

    fn revoke(&self, id: &str) -> bool {
        let mut inner = self.lock();
        let before = inner.devices.len();
        inner.devices.retain(|d| d.id != id);
        let removed = inner.devices.len() != before;
        if removed {
            self.save(&inner);
        }
        removed
    }
}

fn random_code() -> String {
    let bytes = *uuid::Uuid::new_v4().as_bytes();
    bytes
        .iter()
        .take(8)
        .map(|b| CODE_ALPHABET[*b as usize % CODE_ALPHABET.len()] as char)
        .collect()
}

fn write_private(path: &Path, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut f = opts.open(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        f.set_permissions(std::fs::Permissions::from_mode(0o600))?;
    }
    f.write_all(text.as_bytes())
}

// ── rede local e Tailscale ──────────────────────────────────────────────────────────────

/// O IP da máquina na rede local: o que o sistema usaria para sair. Não envia nada (UDP sem
/// `send`), só pergunta a rota.
fn lan_ip() -> Option<Ipv4Addr> {
    let socket = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("192.0.2.1:9").ok()?;
    match socket.local_addr().ok()?.ip() {
        IpAddr::V4(ip) if !ip.is_loopback() && !ip.is_unspecified() => Some(ip),
        _ => None,
    }
}

fn tailscale_program() -> Option<PathBuf> {
    which::which("tailscale").ok().or_else(|| {
        let mac = PathBuf::from("/Applications/Tailscale.app/Contents/MacOS/Tailscale");
        mac.exists().then_some(mac)
    })
}

#[derive(Debug, Default, Serialize)]
pub struct TailscaleStatus {
    pub installed: bool,
    /// `https://<máquina>.<tailnet>.ts.net`, quando conectado e publicado.
    pub url: Option<String>,
    pub error: Option<String>,
}

async fn tailscale(args: &[&str]) -> Result<String, String> {
    let program = tailscale_program().ok_or("o Tailscale não está instalado")?;
    let out = tokio::time::timeout(
        Duration::from_secs(15),
        tokio::process::Command::new(program).args(args).output(),
    )
    .await
    .map_err(|_| "o Tailscale não respondeu".to_string())?
    .map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        let err = String::from_utf8_lossy(&out.stderr);
        Err(err.trim().lines().last().unwrap_or("falhou").to_string())
    }
}

/// `tailscale serve` em HTTPS (443) para o servidor remoto, ou desligado.
async fn tailscale_serve(port: u16, on: bool) -> Result<(), String> {
    if tailscale_program().is_none() {
        return if on {
            Err("o Tailscale não está instalado".into())
        } else {
            Ok(())
        };
    }
    if on {
        let target = format!("http://127.0.0.1:{port}");
        tailscale(&["serve", "--bg", "--https=443", &target]).await?;
    } else {
        tailscale(&["serve", "--https=443", "off"]).await.ok();
    }
    Ok(())
}

async fn tailscale_status(enabled: bool) -> TailscaleStatus {
    let mut status = TailscaleStatus {
        installed: tailscale_program().is_some(),
        ..Default::default()
    };
    if !status.installed || !enabled {
        return status;
    }
    match tailscale(&["status", "--json"]).await {
        Ok(json) => {
            let name = serde_json::from_str::<serde_json::Value>(&json)
                .ok()
                .and_then(|v| v["Self"]["DNSName"].as_str().map(str::to_owned));
            match name {
                Some(n) if !n.is_empty() => {
                    status.url = Some(format!("https://{}", n.trim_end_matches('.')));
                }
                _ => status.error = Some("o Tailscale não está conectado".into()),
            }
        }
        Err(e) => status.error = Some(e),
    }
    status
}

// ── rotas ───────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Serialize)]
pub struct RemoteStatus {
    pub settings: Settings,
    pub running: bool,
    pub port: Option<u16>,
    /// `http://<ip>:<porta>` na rede local.
    pub lan_url: Option<String>,
    pub tailscale: TailscaleStatus,
    pub devices: Vec<DeviceDto>,
}

async fn status_of(remote: &Remote) -> RemoteStatus {
    let (settings, addr, devices) = {
        let inner = remote.lock();
        (
            inner.settings,
            inner.running.as_ref().map(|r| r.addr),
            inner.devices.iter().map(DeviceDto::from).collect(),
        )
    };
    RemoteStatus {
        settings,
        running: addr.is_some(),
        port: addr.map(|a| a.port()),
        lan_url: addr
            .filter(|_| settings.lan)
            .and_then(|a| lan_ip().map(|ip| format!("http://{ip}:{}", a.port()))),
        tailscale: tailscale_status(settings.tailscale && addr.is_some()).await,
        devices,
    }
}

async fn get_remote(State(st): State<AppState>) -> Json<RemoteStatus> {
    Json(status_of(&st.remote).await)
}

async fn put_remote(
    State(st): State<AppState>,
    Json(settings): Json<Settings>,
) -> ApiResult<Json<RemoteStatus>> {
    st.remote.apply(st.core.clone(), settings).await?;
    Ok(Json(status_of(&st.remote).await))
}

#[derive(Debug, Serialize)]
pub struct PairingDto {
    /// O que o QR carrega.
    pub payload: String,
    pub code: String,
    pub expires_in_secs: u64,
    pub urls: Vec<String>,
}

async fn create_pairing(State(st): State<AppState>) -> ApiResult<Json<PairingDto>> {
    let code = st.remote.new_pairing()?;
    let status = status_of(&st.remote).await;
    // primeiro a rede local (mais rápida), depois o Tailscale
    let urls: Vec<String> = [status.lan_url, status.tailscale.url]
        .into_iter()
        .flatten()
        .collect();
    let payload = serde_json::json!({ "v": 1, "urls": urls, "code": code }).to_string();
    Ok(Json(PairingDto {
        payload,
        code,
        expires_in_secs: PAIRING_TTL.as_secs(),
        urls,
    }))
}

async fn revoke_device(
    State(st): State<AppState>,
    UrlPath(id): UrlPath<String>,
) -> ApiResult<StatusCode> {
    if st.remote.revoke(&id) {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(ApiError::new(
            StatusCode::NOT_FOUND,
            "not_found",
            "device not found",
        ))
    }
}

/// Rotas só do servidor local (token principal).
pub(super) fn admin_routes() -> Router<AppState> {
    Router::new()
        .route("/remote", get(get_remote).put(put_remote))
        .route("/remote/pairing", post(create_pairing))
        .route("/remote/devices/{id}", delete(revoke_device))
}

#[derive(Debug, Deserialize)]
struct PairBody {
    code: String,
    #[serde(default)]
    name: String,
}

#[derive(Debug, Serialize)]
struct PairResponse {
    device_id: String,
    token: String,
}

async fn pair(
    State(st): State<AppState>,
    Json(body): Json<PairBody>,
) -> ApiResult<Json<PairResponse>> {
    let (device_id, token) = st.remote.pair(&body.code, &body.name)?;
    Ok(Json(PairResponse { device_id, token }))
}

/// Rota pública do servidor remoto (o código de pareamento é a credencial).
pub(super) fn pair_route() -> Router<AppState> {
    Router::new().route("/pair", post(pair))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn remote() -> (tempfile::TempDir, Arc<Remote>) {
        let dir = tempfile::tempdir().unwrap();
        let r = Remote::load(dir.path());
        (dir, r)
    }

    fn arm(r: &Remote) -> String {
        // simula o servidor no ar sem abrir porta
        r.lock().running = Some(Running {
            addr: "127.0.0.1:1".parse().unwrap(),
            task: tokio::runtime::Handle::current().spawn(async {}),
        });
        r.new_pairing().unwrap()
    }

    #[tokio::test]
    async fn o_codigo_vale_uma_vez_e_gera_um_token_que_autentica() {
        let (dir, r) = remote();
        let code = arm(&r);
        assert_eq!(code.len(), 8);
        let (id, token) = r.pair(&code.to_lowercase(), "iPhone").unwrap();
        assert_eq!(r.authenticate(&token), Some(id.clone()));
        assert_eq!(r.authenticate("outro"), None);
        assert!(r.pair(&code, "outro").is_err(), "o código queimou");
        // sobrevive a um reinício
        let again = Remote::load(dir.path());
        assert_eq!(again.authenticate(&token), Some(id.clone()));
        assert!(again.revoke(&id));
        assert_eq!(again.authenticate(&token), None);
        assert!(!again.revoke(&id));
    }

    #[tokio::test]
    async fn erros_seguidos_queimam_o_codigo() {
        let (_dir, r) = remote();
        let code = arm(&r);
        for _ in 0..PAIRING_MAX_FAILURES {
            assert!(r.pair("AAAAAAAA", "x").is_err());
        }
        assert!(r.pair(&code, "x").is_err(), "nem o certo vale depois");
    }

    #[tokio::test]
    async fn sem_servidor_nao_ha_pareamento() {
        let (_dir, r) = remote();
        assert!(r.new_pairing().is_err());
    }

    #[test]
    fn o_alfabeto_nao_tem_caracteres_confusos() {
        for _ in 0..50 {
            let c = random_code();
            assert!(!c.contains(['0', 'O', '1', 'I', 'L']), "{c}");
        }
    }
}
