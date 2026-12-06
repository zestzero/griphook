//! Local Unix-socket broker: ping + request_run with UI approval (P1b).
//! Responses never include secret values.

use std::collections::BTreeMap;
use std::fs::OpenOptions;
use std::hash::{Hash, Hasher};
use std::io::{Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::io::AsRawFd;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use uuid::Uuid;
use zeroize::Zeroizing;

use crate::clients::{parse_field_ref, ClientRegistry};
use crate::model::Profile;
use crate::store::ProfileStore;

const SOCK_NAME: &str = "broker.sock";
const AUDIT_NAME: &str = "audit.log";
const MAX_MSG: usize = 256 * 1024;
const APPROVAL_WAIT: Duration = Duration::from_secs(300);
const DEFAULT_TIMEOUT_MS: u64 = 600_000;
const MAX_TIMEOUT_MS: u64 = 600_000;
const MAX_BINDINGS: usize = 32;
const MAX_ARGV: usize = 64;
const MAX_PENDING_TOTAL: usize = 8;
const MAX_PENDING_PER_CLIENT: usize = 2;
const MAX_RUNS_PER_CLIENT_PER_MIN: usize = 30;
const SIG_MAX_SKEW_SECS: u64 = 300;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Deny,
    AllowOnce,
    AllowTtl(Duration),
}

#[derive(Debug, Clone)]
pub struct BindingView {
    pub env: String,
    pub ref_str: String,
    pub item_title: String,
    pub field_label: String,
}

#[derive(Debug, Clone)]
pub struct PendingApproval {
    pub request_id: Uuid,
    pub client_id: Uuid,
    pub client_name: String,
    pub bindings: Vec<BindingView>,
    pub command: Vec<String>,
    pub cwd: String,
    pub enqueued_at: Instant,
}

struct Waiter {
    request_id: Uuid,
    tx: Sender<Decision>,
}

#[derive(Clone)]
struct Grant {
    grant_id: Uuid,
    client_id: Uuid,
    bindings_fp: u64,
    argv0: String,
    cwd_prefix: String,
    expires_at: Option<Instant>, // None = allow-once consumed after one use; set expires for TTL
    once: bool,
}

pub struct BrokerState {
    unlocked: bool,
    profile: Option<Profile>,
    clients: ClientRegistry,
    grants: Vec<Grant>,
    pending: Vec<PendingApproval>,
    waiters: Vec<Waiter>,
    owner_uid: u32,
    profile_dir: PathBuf,
    /// Recent request_run accept times for rate limiting (client_id, mono).
    recent_requests: Vec<(Uuid, Instant)>,
    /// When true, deny if peer process cwd is outside client root (macOS).
    enforce_peer_cwd: bool,
}

impl BrokerState {
    fn new(profile_dir: PathBuf, clients: ClientRegistry) -> Self {
        Self {
            unlocked: false,
            profile: None,
            clients,
            grants: Vec::new(),
            pending: Vec::new(),
            waiters: Vec::new(),
            owner_uid: unsafe { libc::geteuid() },
            profile_dir,
            recent_requests: Vec::new(),
            enforce_peer_cwd: true,
        }
    }

    fn rate_limit_ok(&mut self, client_id: Uuid, now: Instant) -> bool {
        self.recent_requests
            .retain(|(_, t)| now.duration_since(*t) < Duration::from_secs(60));
        let count = self
            .recent_requests
            .iter()
            .filter(|(c, _)| *c == client_id)
            .count();
        if count >= MAX_RUNS_PER_CLIENT_PER_MIN {
            return false;
        }
        self.recent_requests.push((client_id, now));
        true
    }

    fn pending_limit_ok(&self, client_id: Uuid) -> bool {
        if self.pending.len() >= MAX_PENDING_TOTAL {
            return false;
        }
        let per = self
            .pending
            .iter()
            .filter(|p| p.client_id == client_id)
            .count();
        per < MAX_PENDING_PER_CLIENT
    }

    fn purge_expired_grants(&mut self, now: Instant) {
        self.grants.retain(|g| match g.expires_at {
            Some(exp) => exp > now,
            None => true, // once-grants live until consumed
        });
    }

    fn find_grant(
        &mut self,
        client_id: Uuid,
        fp: u64,
        argv0: &str,
        cwd: &str,
        now: Instant,
    ) -> Option<usize> {
        self.purge_expired_grants(now);
        self.grants.iter().position(|g| {
            g.client_id == client_id
                && g.bindings_fp == fp
                && g.argv0 == argv0
                && path_under_prefix(cwd, &g.cwd_prefix)
                && match g.expires_at {
                    Some(exp) => exp > now,
                    None => true,
                }
        })
    }
}

/// Shared broker handle used by UI and socket thread.
pub struct Broker {
    pub state: Arc<Mutex<BrokerState>>,
    stop: Arc<AtomicBool>,
    join: Mutex<Option<JoinHandle<()>>>,
}

impl Broker {
    pub fn start(store: &ProfileStore, clients: ClientRegistry) -> Result<Self, String> {
        let profile_dir = store.path_display().to_path_buf();
        let sock_path = profile_dir.join(SOCK_NAME);
        let _ = std::fs::remove_file(&sock_path);

        let listener = bind_unix_socket(&sock_path)?;
        let state = Arc::new(Mutex::new(BrokerState::new(profile_dir, clients)));
        let stop = Arc::new(AtomicBool::new(false));
        let state_t = Arc::clone(&state);
        let stop_t = Arc::clone(&stop);

        let join = thread::Builder::new()
            .name("griphook-broker".into())
            .spawn(move || broker_accept_loop(listener, state_t, stop_t))
            .map_err(|_| "Could not start broker thread".to_string())?;

        Ok(Self {
            state,
            stop,
            join: Mutex::new(Some(join)),
        })
    }

    pub fn set_clients(&self, clients: ClientRegistry) {
        if let Ok(mut g) = self.state.lock() {
            g.clients = clients;
            // Drop grants for missing/disabled clients
            let enabled: std::collections::HashSet<Uuid> = g
                .clients
                .clients
                .iter()
                .filter(|c| c.enabled)
                .map(|c| c.client_id)
                .collect();
            g.grants.retain(|gr| enabled.contains(&gr.client_id));
        }
    }

    pub fn set_unlocked_profile(&self, profile: Profile) {
        if let Ok(mut g) = self.state.lock() {
            g.unlocked = true;
            g.profile = Some(profile);
        }
    }

    pub fn refresh_profile(&self, profile: Profile) {
        if let Ok(mut g) = self.state.lock() {
            if g.unlocked {
                g.profile = Some(profile);
            }
        }
    }

    pub fn lock_down(&self) {
        if let Ok(mut g) = self.state.lock() {
            let n = g.grants.len();
            let dir = g.profile_dir.clone();
            g.unlocked = false;
            g.profile = None;
            g.grants.clear();
            // Deny all waiters
            for w in g.waiters.drain(..) {
                let _ = w.tx.send(Decision::Deny);
            }
            g.pending.clear();
            drop(g);
            audit_append(
                &dir,
                "lock",
                &[("grants_cleared", n.to_string())],
            );
        }
    }

    pub fn pending_approvals(&self) -> Vec<PendingApproval> {
        self.state
            .lock()
            .map(|g| g.pending.clone())
            .unwrap_or_default()
    }

    pub fn decide(&self, request_id: Uuid, decision: Decision) {
        let mut g = match self.state.lock() {
            Ok(g) => g,
            Err(_) => return,
        };
        g.pending.retain(|p| p.request_id != request_id);
        if let Some(idx) = g.waiters.iter().position(|w| w.request_id == request_id) {
            let w = g.waiters.remove(idx);
            let _ = w.tx.send(decision);
        }
    }

    pub fn revoke_all_grants(&self) {
        if let Ok(mut g) = self.state.lock() {
            g.grants.clear();
        }
    }

    pub fn grant_count(&self) -> usize {
        self.state.lock().map(|g| g.grants.len()).unwrap_or(0)
    }

    pub fn set_enforce_peer_cwd(&self, enforce: bool) {
        if let Ok(mut g) = self.state.lock() {
            g.enforce_peer_cwd = enforce;
        }
    }

    pub fn socket_path_hint(store: &ProfileStore) -> PathBuf {
        store.path_display().join(SOCK_NAME)
    }
}

impl Drop for Broker {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        self.lock_down();
        // Connect to unblock accept
        if let Ok(g) = self.state.lock() {
            let path = g.profile_dir.join(SOCK_NAME);
            let _ = UnixStream::connect(&path);
        }
        if let Ok(mut j) = self.join.lock() {
            if let Some(h) = j.take() {
                let _ = h.join();
            }
        }
    }
}

fn bind_unix_socket(path: &Path) -> Result<UnixListener, String> {
    let listener = UnixListener::bind(path).map_err(|_| "Could not bind broker socket".to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }
    listener
        .set_nonblocking(true)
        .map_err(|_| "Could not configure broker socket".to_string())?;
    Ok(listener)
}

fn broker_accept_loop(listener: UnixListener, state: Arc<Mutex<BrokerState>>, stop: Arc<AtomicBool>) {
    while !stop.load(Ordering::SeqCst) {
        match listener.accept() {
            Ok((stream, _)) => {
                let st = Arc::clone(&state);
                thread::spawn(move || {
                    let _ = handle_client(stream, st);
                });
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(50));
            }
            Err(_) => thread::sleep(Duration::from_millis(100)),
        }
    }
    // cleanup socket file
    if let Ok(g) = state.lock() {
        let _ = std::fs::remove_file(g.profile_dir.join(SOCK_NAME));
    }
}


fn peer_pid(stream: &UnixStream) -> Option<u32> {
    #[cfg(target_os = "macos")]
    {
        // LOCAL_PEERPID = 0x002  (sys/socket.h SOL_LOCAL=0)
        const SOL_LOCAL: libc::c_int = 0;
        const LOCAL_PEERPID: libc::c_int = 2;
        let mut pid: libc::pid_t = 0;
        let mut len: libc::socklen_t = std::mem::size_of::<libc::pid_t>() as libc::socklen_t;
        let rc = unsafe {
            libc::getsockopt(
                stream.as_raw_fd(),
                SOL_LOCAL,
                LOCAL_PEERPID,
                &mut pid as *mut _ as *mut libc::c_void,
                &mut len,
            )
        };
        if rc == 0 && pid > 0 {
            return Some(pid as u32);
        }
    }
    let _ = stream;
    None
}

/// Best-effort peer cwd via libproc (macOS).
fn peer_cwd_path(pid: u32) -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        // PROC_PIDVNODEPATHINFO
        #[repr(C)]
        struct VnodePathInfo {
            // simplified: we only need pvi_cdir.vip_path
            // Use proc_pidpath style - actually for cwd use proc_pidinfo
        }
        unsafe extern "C" {
            fn proc_pidinfo(
                pid: libc::c_int,
                flavor: libc::c_int,
                arg: u64,
                buffer: *mut libc::c_void,
                buffersize: libc::c_int,
            ) -> libc::c_int;
        }
        const PROC_PIDVNODEPATHINFO: libc::c_int = 9;
        // struct proc_vnodepathinfo is large; allocate 3000 bytes
        let mut buf = vec![0u8; 4096];
        let n = unsafe {
            proc_pidinfo(
                pid as libc::c_int,
                PROC_PIDVNODEPATHINFO,
                0,
                buf.as_mut_ptr() as *mut _,
                buf.len() as libc::c_int,
            )
        };
        if n <= 0 {
            return None;
        }
        // Layout: two vnode_info_path; each vip starts with vnode_info then path[MAXPATHLEN=1024]
        // offsetof cdir path: after first vnode_info (~ 152?) - use known layout:
        // proc_vnodepathinfo { pvi_cdir: vnode_info_path, pvi_rdir: vnode_info_path }
        // vnode_info_path { vip_vi: vnode_info, vip_path: [u8; 1024] }
        // vnode_info size on arm64 macOS is typically 152 bytes (vi_stat + vi_type + ...)
        // Safer approach: scan for absolute path string after first 128 bytes of cdir section.
        // Official: vip_path is at offset of vnode_info within vnode_info_path.
        // From Apple libproc.h: vnode_info is 152? Let's use PROC_PIDPATHINFO for exe only
        // and skip cwd if layout uncertain — use open_np...
        // Actually use `libproc` crate free approach: read via `proc_pidinfo` with correct struct.

        #[repr(C)]
        #[derive(Clone, Copy)]
        struct Timespec {
            tv_sec: i64,
            tv_nsec: i64,
        }
        #[repr(C)]
        struct VinfoStat {
            vst_dev: u32,
            vst_mode: u16,
            vst_nlink: u16,
            vst_ino: u64,
            vst_uid: u32,
            vst_gid: u32,
            vst_atime: i64,
            vst_atimensec: i64,
            vst_mtime: i64,
            vst_mtimensec: i64,
            vst_ctime: i64,
            vst_ctimensec: i64,
            vst_birthtime: i64,
            vst_birthtimensec: i64,
            vst_size: i64,
            vst_blocks: i64,
            vst_blksize: i32,
            vst_flags: u32,
            vst_gen: u32,
            vst_rdev: u32,
            vst_qspare: [i64; 2],
        }
        #[repr(C)]
        struct VnodeInfo {
            vi_stat: VinfoStat,
            vi_type: i32,
            vi_pad: i32,
            vi_fsid: [i32; 2],
        }
        #[repr(C)]
        struct VnodeInfoPath {
            vip_vi: VnodeInfo,
            vip_path: [u8; 1024],
        }
        #[repr(C)]
        struct ProcVnodePathInfo {
            pvi_cdir: VnodeInfoPath,
            pvi_rdir: VnodeInfoPath,
        }
        assert!(std::mem::size_of::<ProcVnodePathInfo>() <= 4096);
        let mut info = std::mem::MaybeUninit::<ProcVnodePathInfo>::zeroed();
        let n = unsafe {
            proc_pidinfo(
                pid as libc::c_int,
                PROC_PIDVNODEPATHINFO,
                0,
                info.as_mut_ptr() as *mut _,
                std::mem::size_of::<ProcVnodePathInfo>() as libc::c_int,
            )
        };
        if n as usize != std::mem::size_of::<ProcVnodePathInfo>() {
            return None;
        }
        let info = unsafe { info.assume_init() };
        let path_bytes = info.pvi_cdir.vip_path;
        let end = path_bytes.iter().position(|&b| b == 0).unwrap_or(path_bytes.len());
        if end == 0 {
            return None;
        }
        let s = std::str::from_utf8(&path_bytes[..end]).ok()?;
        return Some(PathBuf::from(s));
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = pid;
        None
    }
}


fn peer_uid(stream: &UnixStream) -> Option<u32> {
    let mut uid: libc::uid_t = 0;
    let mut gid: libc::gid_t = 0;
    let rc = unsafe { libc::getpeereid(stream.as_raw_fd(), &mut uid, &mut gid) };
    if rc == 0 {
        Some(uid)
    } else {
        None
    }
}

fn handle_client(mut stream: UnixStream, state: Arc<Mutex<BrokerState>>) -> Result<(), ()> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));

    let peer = peer_uid(&stream);
    let mut buf = Vec::new();
    let mut tmp = [0u8; 4096];
    loop {
        match stream.read(&mut tmp) {
            Ok(0) => break,
            Ok(n) => {
                if buf.len() + n > MAX_MSG {
                    let _ = write_json(
                        &mut stream,
                        &error_resp(None, "message_too_large"),
                    );
                    return Err(());
                }
                buf.extend_from_slice(&tmp[..n]);
                if buf.contains(&b'\n') || buf.ends_with(b"}") {
                    break;
                }
            }
            Err(_) => return Err(()),
        }
    }
    while buf.last() == Some(&b'\n') || buf.last() == Some(&b'\r') {
        buf.pop();
    }
    if buf.is_empty() {
        return Err(());
    }

    let req: ClientRequest = match serde_json::from_slice(&buf) {
        Ok(r) => r,
        Err(_) => {
            let _ = write_json(&mut stream, &error_resp(None, "invalid_json"));
            return Err(());
        }
    };

    let owner_uid = state.lock().map(|s| s.owner_uid).unwrap_or(u32::MAX);
    if peer != Some(owner_uid) {
        let rid = req.request_id();
        let _ = write_json(&mut stream, &error_resp(rid, "forbidden"));
        return Err(());
    }

    let peer_pid = peer_pid(&stream);
    let response = dispatch(req, state, peer_pid);
    let _ = write_json(&mut stream, &response);
    Ok(())
}

fn write_json(stream: &mut UnixStream, v: &impl Serialize) -> Result<(), ()> {
    let mut bytes = serde_json::to_vec(v).map_err(|_| ())?;
    bytes.push(b'\n');
    stream.write_all(&bytes).map_err(|_| ())?;
    Ok(())
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum ClientRequest {
    Ping {
        v: u32,
    },
    RequestRun {
        v: u32,
        client_id: Uuid,
        request_id: Uuid,
        bindings: Vec<BindingIn>,
        command: Vec<String>,
        cwd: String,
        #[serde(default)]
        timeout_ms: Option<u64>,
        /// Unix seconds (required when client has a secret).
        #[serde(default)]
        ts: Option<u64>,
        #[serde(default)]
        nonce: Option<String>,
        /// HMAC-SHA256 hex of canonical payload.
        #[serde(default)]
        sig: Option<String>,
    },
    RevokeGrant {
        v: u32,
        client_id: Uuid,
        grant_id: Uuid,
    },
}

impl ClientRequest {
    fn request_id(&self) -> Option<Uuid> {
        match self {
            Self::RequestRun { request_id, .. } => Some(*request_id),
            _ => None,
        }
    }
}

#[derive(Debug, Serialize, Deserialize, Clone)]
struct BindingIn {
    env: String,
    #[serde(rename = "ref")]
    ref_str: String,
}

#[derive(Debug, Serialize)]
struct BrokerResponse {
    v: u32,
    #[serde(rename = "type")]
    ty: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    request_id: Option<Uuid>,
    status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    exit_code: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reason: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    grant_id: Option<Uuid>,
    #[serde(skip_serializing_if = "Option::is_none")]
    run_log_id: Option<String>,
}

fn error_resp(request_id: Option<Uuid>, reason: &'static str) -> BrokerResponse {
    BrokerResponse {
        v: 1,
        ty: "run_result",
        request_id,
        status: "error".into(),
        exit_code: None,
        reason: Some(reason),
        grant_id: None,
        run_log_id: None,
    }
}

fn dispatch(req: ClientRequest, state: Arc<Mutex<BrokerState>>, peer_pid: Option<u32>) -> BrokerResponse {
    match req {
        ClientRequest::Ping { v } => {
            if v != 1 {
                return BrokerResponse {
                    v: 1,
                    ty: "pong",
                    request_id: None,
                    status: "error".into(),
                    exit_code: None,
                    reason: Some("unsupported_version"),
                    grant_id: None,
                    run_log_id: None,
                };
            }
            BrokerResponse {
                v: 1,
                ty: "pong",
                request_id: None,
                status: "ok".into(),
                exit_code: None,
                reason: None,
                grant_id: None,
                run_log_id: None,
            }
        }
        ClientRequest::RevokeGrant {
            v,
            client_id,
            grant_id,
        } => {
            if v != 1 {
                return error_resp(None, "unsupported_version");
            }
            if let Ok(mut g) = state.lock() {
                g.grants
                    .retain(|gr| !(gr.client_id == client_id && gr.grant_id == grant_id));
            }
            BrokerResponse {
                v: 1,
                ty: "revoke_result",
                request_id: None,
                status: "ok".into(),
                exit_code: None,
                reason: None,
                grant_id: Some(grant_id),
                run_log_id: None,
            }
        }
        ClientRequest::RequestRun {
            v,
            client_id,
            request_id,
            bindings,
            command,
            cwd,
            timeout_ms,
            ts,
            nonce,
            sig,
        } => {
            if v != 1 {
                return error_resp(Some(request_id), "unsupported_version");
            }
            handle_request_run(
                state,
                client_id,
                request_id,
                bindings,
                command,
                cwd,
                timeout_ms.unwrap_or(DEFAULT_TIMEOUT_MS),
                ts,
                nonce,
                sig,
                peer_pid,
            )
        }
    }
}

fn handle_request_run(
    state: Arc<Mutex<BrokerState>>,
    client_id: Uuid,
    request_id: Uuid,
    bindings: Vec<BindingIn>,
    command: Vec<String>,
    cwd: String,
    timeout_ms: u64,
    ts: Option<u64>,
    nonce: Option<String>,
    sig: Option<String>,
    peer_pid: Option<u32>,
) -> BrokerResponse {
    let timeout_ms = timeout_ms.min(MAX_TIMEOUT_MS).max(1);

    // Validate shape without secrets
    if command.is_empty() || command.len() > MAX_ARGV {
        return error_resp(Some(request_id), "invalid_command");
    }
    if !Path::new(&command[0]).is_absolute() {
        return error_resp(Some(request_id), "argv0_must_be_absolute");
    }
    if bindings.len() > MAX_BINDINGS {
        return error_resp(Some(request_id), "too_many_bindings");
    }
    for b in &bindings {
        if !valid_env_name(&b.env) {
            return error_resp(Some(request_id), "invalid_env_name");
        }
        if parse_field_ref(&b.ref_str).is_err() {
            return error_resp(Some(request_id), "invalid_ref");
        }
    }

    let (client_name, root_path, client_secret, profile_dir) = {
        let mut g = match state.lock() {
            Ok(g) => g,
            Err(_) => return error_resp(Some(request_id), "internal"),
        };
        let Some(client) = g.clients.get(client_id).filter(|c| c.enabled) else {
            return error_resp(Some(request_id), "unregistered_client");
        };
        let name = client.name.clone();
        let root = client.root_path.clone();
        let secret = client.client_secret_hex.clone();
        if !g.unlocked {
            return BrokerResponse {
                v: 1,
                ty: "run_result",
                request_id: Some(request_id),
                status: "locked".into(),
                exit_code: None,
                reason: Some("locked"),
                grant_id: None,
                run_log_id: None,
            };
        }
        let now = Instant::now();
        if !g.rate_limit_ok(client_id, now) {
            return error_resp(Some(request_id), "rate_limited");
        }
        (name, root, secret, g.profile_dir.clone())
    };

    // HMAC when client has a secret (P2)
    if !client_secret.is_empty() {
        let Some(ts_v) = ts else {
            return error_resp(Some(request_id), "missing_ts");
        };
        let Some(nonce_v) = nonce.as_ref().filter(|n| !n.is_empty() && n.len() <= 64) else {
            return error_resp(Some(request_id), "missing_nonce");
        };
        let Some(sig_v) = sig.as_ref() else {
            return error_resp(Some(request_id), "missing_sig");
        };
        let now_secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        if now_secs.abs_diff(ts_v) > SIG_MAX_SKEW_SECS {
            return error_resp(Some(request_id), "ts_skew");
        }
        let bindings_json = serde_json::to_string(&bindings).unwrap_or_else(|_| "[]".into());
        let command_json = serde_json::to_string(&command).unwrap_or_else(|_| "[]".into());
        let canon = crate::clients::canonical_request_run(
            &client_id,
            &request_id,
            &bindings_json,
            &command_json,
            &cwd,
            timeout_ms,
            ts_v,
            nonce_v,
        );
        if crate::clients::verify_request_signature(&client_secret, &canon, sig_v).is_err() {
            audit_append(
                &profile_dir,
                "bad_signature",
                &[
                    ("client_id", client_id.to_string()),
                    ("request_id", request_id.to_string()),
                ],
            );
            return error_resp(Some(request_id), "bad_signature");
        }
    }

    // Peer cwd under client root (macOS); optional enforce
    let enforce_peer = state
        .lock()
        .map(|g| g.enforce_peer_cwd)
        .unwrap_or(true);
    if enforce_peer {
        if let Some(pid) = peer_pid {
            if let Some(peer_cwd) = peer_cwd_path(pid) {
                if !path_under_prefix_path(&peer_cwd, Path::new(&root_path)) {
                    audit_append(
                        &profile_dir,
                        "peer_cwd_denied",
                        &[
                            ("client_id", client_id.to_string()),
                            ("request_id", request_id.to_string()),
                            ("pid", pid.to_string()),
                        ],
                    );
                    return error_resp(Some(request_id), "peer_cwd_outside_root");
                }
            }
        }
    }

    let cwd_canon = match canonicalize_under_root(&cwd, &root_path) {
        Ok(p) => p,
        Err(_) => return error_resp(Some(request_id), "cwd_outside_root"),
    };
    let cwd_s = cwd_canon.to_string_lossy().into_owned();
    let argv0 = command[0].clone();
    let fp = bindings_fingerprint(&bindings);

    // Binding display labels from profile
    let binding_views = {
        let g = state.lock().ok();
        let profile = g.as_ref().and_then(|s| s.profile.as_ref());
        match build_binding_views(profile, &bindings) {
            Ok(v) => v,
            Err(reason) => return error_resp(Some(request_id), reason),
        }
    };

    let now = Instant::now();
    let need_approval = {
        let mut g = match state.lock() {
            Ok(g) => g,
            Err(_) => return error_resp(Some(request_id), "internal"),
        };
        g.find_grant(client_id, fp, &argv0, &cwd_s, now).is_none()
    };

    let mut used_grant_id = None;
    if need_approval {
        let (tx, rx) = mpsc::channel::<Decision>();
        {
            let mut g = match state.lock() {
                Ok(g) => g,
                Err(_) => return error_resp(Some(request_id), "internal"),
            };
            if !g.pending_limit_ok(client_id) {
                return error_resp(Some(request_id), "too_many_pending");
            }
            g.pending.push(PendingApproval {
                request_id,
                client_id,
                client_name: client_name.clone(),
                bindings: binding_views.clone(),
                command: command.clone(),
                cwd: cwd_s.clone(),
                enqueued_at: Instant::now(),
            });
            g.waiters.push(Waiter { request_id, tx });
        }

        let decision = match rx.recv_timeout(APPROVAL_WAIT) {
            Ok(d) => d,
            Err(_) => {
                // timeout
                if let Ok(mut g) = state.lock() {
                    g.pending.retain(|p| p.request_id != request_id);
                    g.waiters.retain(|w| w.request_id != request_id);
                }
                audit_append(
                    &profile_dir,
                    "denied",
                    &[
                        ("request_id", request_id.to_string()),
                        ("client_id", client_id.to_string()),
                        ("reason", "approval_timeout".into()),
                    ],
                );
                return BrokerResponse {
                    v: 1,
                    ty: "run_result",
                    request_id: Some(request_id),
                    status: "denied".into(),
                    exit_code: None,
                    reason: Some("approval_timeout"),
                    grant_id: None,
                    run_log_id: None,
                };
            }
        };

        match decision {
            Decision::Deny => {
                audit_append(
                    &profile_dir,
                    "denied",
                    &[
                        ("request_id", request_id.to_string()),
                        ("client_id", client_id.to_string()),
                        ("reason", "user_denied".into()),
                    ],
                );
                return BrokerResponse {
                    v: 1,
                    ty: "run_result",
                    request_id: Some(request_id),
                    status: "denied".into(),
                    exit_code: None,
                    reason: Some("user_denied"),
                    grant_id: None,
                    run_log_id: None,
                };
            }
            Decision::AllowOnce => {
                let gid = Uuid::from_bytes(random_u128_bytes());
                used_grant_id = Some(gid);
                // once grant not stored; run proceeds
            }
            Decision::AllowTtl(ttl) => {
                let gid = Uuid::from_bytes(random_u128_bytes());
                used_grant_id = Some(gid);
                if let Ok(mut g) = state.lock() {
                    g.grants.push(Grant {
                        grant_id: gid,
                        client_id,
                        bindings_fp: fp,
                        argv0: argv0.clone(),
                        cwd_prefix: cwd_s.clone(),
                        expires_at: Some(Instant::now() + ttl),
                        once: false,
                    });
                }
            }
        }
    } else {
        // consume once-grants
        if let Ok(mut g) = state.lock() {
            if let Some(idx) = g.find_grant(client_id, fp, &argv0, &cwd_s, Instant::now()) {
                used_grant_id = Some(g.grants[idx].grant_id);
                if g.grants[idx].once {
                    g.grants.remove(idx);
                }
            }
        }
    }

    // Resolve secrets and run
    let secret_env = {
        let g = match state.lock() {
            Ok(g) => g,
            Err(_) => return error_resp(Some(request_id), "internal"),
        };
        if !g.unlocked {
            return BrokerResponse {
                v: 1,
                ty: "run_result",
                request_id: Some(request_id),
                status: "locked".into(),
                exit_code: None,
                reason: Some("locked"),
                grant_id: used_grant_id,
                run_log_id: None,
            };
        }
        let Some(profile) = g.profile.as_ref() else {
            return error_resp(Some(request_id), "locked");
        };
        match resolve_bindings(profile, &bindings) {
            Ok(m) => m,
            Err(reason) => return error_resp(Some(request_id), reason),
        }
    };

    let log_id = request_id.to_string();
    let log_path = profile_dir.join("runs").join(format!("{log_id}.log"));
    let run_result = run_command(
        &command,
        &cwd_s,
        &secret_env,
        Duration::from_millis(timeout_ms),
        &log_path,
    );
    drop(secret_env); // zeroizing map drops

    let env_names = bindings
        .iter()
        .map(|b| b.env.as_str())
        .collect::<Vec<_>>()
        .join(",");
    let resp = match run_result {
        Ok(code) => {
            audit_append(
                &profile_dir,
                "run_ok",
                &[
                    ("request_id", request_id.to_string()),
                    ("client_id", client_id.to_string()),
                    ("argv0", argv0.clone()),
                    ("cwd", cwd_s.clone()),
                    ("exit_code", code.to_string()),
                    ("envs", env_names),
                    (
                        "grant_id",
                        used_grant_id
                            .map(|g| g.to_string())
                            .unwrap_or_default(),
                    ),
                ],
            );
            BrokerResponse {
                v: 1,
                ty: "run_result",
                request_id: Some(request_id),
                status: "ok".into(),
                exit_code: Some(code),
                reason: None,
                grant_id: used_grant_id,
                run_log_id: Some(log_id),
            }
        }
        Err(reason) => {
            audit_append(
                &profile_dir,
                "run_error",
                &[
                    ("request_id", request_id.to_string()),
                    ("client_id", client_id.to_string()),
                    ("argv0", argv0.clone()),
                    ("reason", reason.to_string()),
                ],
            );
            BrokerResponse {
                v: 1,
                ty: "run_result",
                request_id: Some(request_id),
                status: "error".into(),
                exit_code: None,
                reason: Some(reason),
                grant_id: used_grant_id,
                run_log_id: Some(log_id),
            }
        }
    };
    resp
}

fn valid_env_name(s: &str) -> bool {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) if c == '_' || c.is_ascii_uppercase() => {}
        _ => return false,
    }
    chars.all(|c| c == '_' || c.is_ascii_uppercase() || c.is_ascii_digit()) && s.len() <= 128
}

fn bindings_fingerprint(bindings: &[BindingIn]) -> u64 {
    let mut pairs: Vec<(&str, &str)> = bindings
        .iter()
        .map(|b| (b.env.as_str(), b.ref_str.as_str()))
        .collect();
    pairs.sort_unstable();
    let mut h = std::collections::hash_map::DefaultHasher::new();
    pairs.hash(&mut h);
    h.finish()
}

fn build_binding_views(
    profile: Option<&Profile>,
    bindings: &[BindingIn],
) -> Result<Vec<BindingView>, &'static str> {
    let Some(profile) = profile else {
        return Err("locked");
    };
    let mut out = Vec::with_capacity(bindings.len());
    for b in bindings {
        let (item_id, field_id) = parse_field_ref(&b.ref_str).map_err(|_| "invalid_ref")?;
        let (vi, ii) = profile.find_item(item_id).map_err(|_| "invalid_ref")?;
        let item = &profile.vaults[vi].items[ii];
        let field = item
            .fields
            .iter()
            .find(|f| f.id == field_id)
            .ok_or("invalid_ref")?;
        out.push(BindingView {
            env: b.env.clone(),
            ref_str: b.ref_str.clone(),
            item_title: item.title.clone(),
            field_label: field.label.clone(),
        });
    }
    Ok(out)
}

fn resolve_bindings(
    profile: &Profile,
    bindings: &[BindingIn],
) -> Result<BTreeMap<String, Zeroizing<String>>, &'static str> {
    let mut map = BTreeMap::new();
    for b in bindings {
        let (item_id, field_id) = parse_field_ref(&b.ref_str).map_err(|_| "invalid_ref")?;
        let (vi, ii) = profile.find_item(item_id).map_err(|_| "invalid_ref")?;
        let item = &profile.vaults[vi].items[ii];
        let field = item
            .fields
            .iter()
            .find(|f| f.id == field_id)
            .ok_or("invalid_ref")?;
        map.insert(
            b.env.clone(),
            Zeroizing::new(field.value.as_str().to_string()),
        );
    }
    Ok(map)
}

fn canonicalize_under_root(cwd: &str, root: &str) -> Result<PathBuf, ()> {
    let cwd_path = PathBuf::from(cwd);
    if !cwd_path.is_absolute() {
        return Err(());
    }
    if cwd_path
        .components()
        .any(|c| matches!(c, Component::ParentDir))
    {
        return Err(());
    }
    let root_c = std::fs::canonicalize(root).unwrap_or_else(|_| PathBuf::from(root));
    let cwd_c = std::fs::canonicalize(&cwd_path).unwrap_or(cwd_path);
    if !path_under_prefix_path(&cwd_c, &root_c) {
        return Err(());
    }
    Ok(cwd_c)
}

fn path_under_prefix(path: &str, prefix: &str) -> bool {
    path_under_prefix_path(Path::new(path), Path::new(prefix))
}

fn path_under_prefix_path(path: &Path, prefix: &Path) -> bool {
    let mut pi = path.components();
    for pc in prefix.components() {
        match pi.next() {
            Some(c) if c == pc => {}
            _ => return false,
        }
    }
    true
}

fn run_command(
    command: &[String],
    cwd: &str,
    secret_env: &BTreeMap<String, Zeroizing<String>>,
    timeout: Duration,
    log_path: &Path,
) -> Result<i32, &'static str> {
    if let Some(parent) = log_path.parent() {
        let _ = std::fs::create_dir_all(parent);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700));
        }
    }
    let log = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .mode(0o600)
        .open(log_path)
        .map_err(|_| "log_open_failed")?;
    let log_err = log
        .try_clone()
        .map_err(|_| "log_open_failed")?;

    let mut cmd = Command::new(&command[0]);
    cmd.args(&command[1..])
        .current_dir(cwd)
        .env_clear()
        .env("PATH", "/usr/bin:/bin:/usr/sbin:/sbin")
        .env("HOME", cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::from(log))
        .stderr(Stdio::from(log_err));
    for (k, v) in secret_env {
        cmd.env(k, v.as_str());
    }

    let mut child = cmd.spawn().map_err(|_| "spawn_failed")?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                return Ok(status.code().unwrap_or(-1));
            }
            Ok(None) => {
                if start.elapsed() > timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err("timeout");
                }
                thread::sleep(Duration::from_millis(20));
            }
            Err(_) => return Err("wait_failed"),
        }
    }
}


fn audit_append(profile_dir: &Path, event: &str, fields: &[(&str, String)]) {
    let path = profile_dir.join(AUDIT_NAME);
    let mut map = serde_json::Map::new();
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    map.insert("ts".into(), serde_json::json!(ts));
    map.insert("event".into(), serde_json::json!(event));
    for (k, v) in fields {
        // Never log values that look like secrets — callers must only pass metadata.
        map.insert((*k).into(), serde_json::json!(v));
    }
    let line = match serde_json::to_string(&serde_json::Value::Object(map)) {
        Ok(s) => s,
        Err(_) => return,
    };
    let mut opts = OpenOptions::new();
    opts.create(true).append(true).mode(0o600);
    if let Ok(mut f) = opts.open(&path) {
        let _ = writeln!(f, "{line}");
    }
}

fn random_u128_bytes() -> [u8; 16] {
    let mut b = [0u8; 16];
    let _ = getrandom::fill(&mut b);
    // set UUID v4 bits
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    b
}

/// Test helpers and pure logic tests.
#[cfg(test)]
mod vault_broker_tests {
    use super::*;
    use crate::clients::ClientRegistry;
    use crate::store::ProfileStore;
    use std::os::unix::fs::PermissionsExt;

    fn private_temp() -> tempfile::TempDir {
        let home = tempfile::TempDir::new().unwrap();
        let mut perms = std::fs::metadata(home.path()).unwrap().permissions();
        perms.set_mode(0o700);
        std::fs::set_permissions(home.path(), perms).unwrap();
        home
    }

    #[test]
    fn vault_broker_env_and_fp() {
        assert!(valid_env_name("GH_TOKEN"));
        assert!(!valid_env_name("gh_token"));
        assert!(!valid_env_name("1X"));
        let a = vec![BindingIn {
            env: "B".into(),
            ref_str: "griphook:v1/item/00000000-0000-4000-8000-000000000001/field/00000000-0000-4000-8000-000000000002".into(),
        }, BindingIn {
            env: "A".into(),
            ref_str: "griphook:v1/item/00000000-0000-4000-8000-000000000001/field/00000000-0000-4000-8000-000000000003".into(),
        }];
        let b = vec![a[1].clone(), a[0].clone()];
        assert_eq!(bindings_fingerprint(&a), bindings_fingerprint(&b));
    }

    #[test]
    fn vault_broker_cwd_confinement() {
        let home = private_temp();
        let root = home.path().join("proj");
        std::fs::create_dir_all(&root).unwrap();
        let nested = root.join("src");
        std::fs::create_dir_all(&nested).unwrap();
        assert!(canonicalize_under_root(
            nested.to_str().unwrap(),
            root.to_str().unwrap()
        )
        .is_ok());
        let outside = home.path().join("other");
        std::fs::create_dir_all(&outside).unwrap();
        assert!(canonicalize_under_root(
            outside.to_str().unwrap(),
            root.to_str().unwrap()
        )
        .is_err());
        assert!(canonicalize_under_root("/tmp/../etc", root.to_str().unwrap()).is_err());
    }

    #[test]
    fn vault_broker_ping_over_socket() {
        let home = private_temp();
        let store = ProfileStore::open_in_dir(home.path()).unwrap();
        let clients = ClientRegistry::default();
        let broker = Broker::start(&store, clients).unwrap();
        let path = Broker::socket_path_hint(&store);
        // retry connect
        let mut stream = None;
        for _ in 0..50 {
            if let Ok(s) = UnixStream::connect(&path) {
                stream = Some(s);
                break;
            }
            thread::sleep(Duration::from_millis(20));
        }
        let mut stream = stream.expect("connect");
        stream
            .write_all(br#"{"v":1,"type":"ping"}"#)
            .unwrap();
        stream.write_all(b"\n").unwrap();
        let mut buf = String::new();
        use std::io::BufRead;
        let mut r = std::io::BufReader::new(&stream);
        r.read_line(&mut buf).unwrap();
        let v: serde_json::Value = serde_json::from_str(&buf).unwrap();
        assert_eq!(v["status"], "ok");
        assert_eq!(v["type"], "pong");
        drop(broker);
    }

    #[test]
    fn vault_broker_request_run_locked() {
        let home = private_temp();
        let proj = home.path().join("app");
        std::fs::create_dir_all(&proj).unwrap();
        let store = ProfileStore::open_in_dir(home.path()).unwrap();
        let mut clients = ClientRegistry::default();
        let cid = clients
            .register("t", proj.to_str().unwrap())
            .unwrap()
            .0;
        clients.save(&store).unwrap();
        let broker = Broker::start(&store, clients).unwrap();
        let path = Broker::socket_path_hint(&store);
        thread::sleep(Duration::from_millis(80));
        let mut stream = UnixStream::connect(&path).unwrap();
        let body = format!(
            r#"{{"v":1,"type":"request_run","client_id":"{cid}","request_id":"00000000-0000-4000-8000-000000000099","bindings":[],"command":["/bin/echo","hi"],"cwd":"{}"}}"#,
            proj.display()
        );
        stream.write_all(body.as_bytes()).unwrap();
        stream.write_all(b"\n").unwrap();
        let mut buf = String::new();
        use std::io::BufRead;
        let mut r = std::io::BufReader::new(stream);
        r.read_line(&mut buf).unwrap();
        let v: serde_json::Value = serde_json::from_str(&buf).unwrap();
        assert_eq!(v["status"], "locked");
        drop(broker);
    }

    #[test]
    fn vault_broker_lock_clears_grants() {
        let home = private_temp();
        let store = ProfileStore::open_in_dir(home.path()).unwrap();
        let broker = Broker::start(&store, ClientRegistry::default()).unwrap();
        {
            let mut g = broker.state.lock().unwrap();
            g.grants.push(Grant {
                grant_id: Uuid::from_bytes([1; 16]),
                client_id: Uuid::from_bytes([2; 16]),
                bindings_fp: 1,
                argv0: "/bin/echo".into(),
                cwd_prefix: "/tmp".into(),
                expires_at: Some(Instant::now() + Duration::from_secs(600)),
                once: false,
            });
            g.unlocked = true;
        }
        assert_eq!(broker.grant_count(), 1);
        broker.lock_down();
        assert_eq!(broker.grant_count(), 0);
        let audit = std::fs::read_to_string(home.path().join(".griphook").join("audit.log")).unwrap();
        assert!(audit.contains("\"event\":\"lock\""));
        assert!(audit.contains("grants_cleared"));
        drop(broker);
    }

    #[test]
    fn vault_broker_request_run_allow_once_with_token_ref() {
        use crate::clients::field_ref;
        use crate::model::{self, Category, SecretString};
        use crate::session::Session;

        let home = private_temp();
        let proj = home.path().join("demo-app");
        std::fs::create_dir_all(&proj).unwrap();
        // Helper checks GH_TOKEN length without embedding the secret in argv.
        let helper = proj.join("check_token.sh");
        std::fs::write(
            &helper,
            "#!/bin/sh\nset -e\ntest -n \"$GH_TOKEN\"\ntest \"${#GH_TOKEN}\" -eq 34\necho ok-token\n",
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = std::fs::metadata(&helper).unwrap().permissions();
            perms.set_mode(0o700);
            std::fs::set_permissions(&helper, perms).unwrap();
        }

        let store = ProfileStore::open_in_dir(home.path()).unwrap();
        let mut session = Session::bootstrap(store);
        session
            .create_profile(b"test-passphrase-15+", b"test-passphrase-15+")
            .unwrap();
        let vault_id = session.unlocked.as_ref().unwrap().profile.vaults[0].id;
        let mut item = model::blank_item(Category::ApiCredential, "GH").unwrap();
        let token_field = item
            .fields
            .iter_mut()
            .find(|f| f.label == "Token")
            .expect("token field");
        let field_id = token_field.id;
        token_field.value = SecretString::new("ghp_demo_secret_value_not_for_prod".into());
        session.save_item(vault_id, item.clone(), None).unwrap();
        let item_id = item.id;
        let ref_s = field_ref(item_id, field_id);

        let mut clients = ClientRegistry::default();
        let (cid, secret) = clients.register("demo", proj.to_str().unwrap()).unwrap();
        let _ = secret; // e2e uses legacy path if we clear secret below
        if let Some(c) = clients.clients.iter_mut().find(|c| c.client_id == cid) {
            c.client_secret_hex.clear(); // test unsigned path
        }
        clients.save(&session.store).unwrap();

        let broker = Broker::start(&session.store, clients).unwrap();
        broker.set_unlocked_profile(session.unlocked.as_ref().unwrap().profile.clone());
        broker.set_enforce_peer_cwd(false);

        let path = Broker::socket_path_hint(&session.store);
        thread::sleep(Duration::from_millis(80));

        let request_id = Uuid::parse_str("00000000-0000-4000-8000-0000000000aa").unwrap();
        let helper_s = helper.to_string_lossy().into_owned();
        let body = serde_json::json!({
            "v": 1,
            "type": "request_run",
            "client_id": cid,
            "request_id": request_id,
            "bindings": [{ "env": "GH_TOKEN", "ref": ref_s }],
            "command": [helper_s],
            "cwd": proj.to_str().unwrap(),
            "timeout_ms": 5000
        });

        let path2 = path.clone();
        let body_s = body.to_string();
        let client_thr = thread::spawn(move || {
            let mut stream = UnixStream::connect(&path2).unwrap();
            stream.write_all(body_s.as_bytes()).unwrap();
            stream.write_all(b"\n").unwrap();
            let mut buf = String::new();
            use std::io::BufRead;
            let mut r = std::io::BufReader::new(stream);
            r.read_line(&mut buf).unwrap();
            buf
        });

        let mut approved = false;
        for _ in 0..200 {
            let pending = broker.pending_approvals();
            if let Some(p) = pending.first() {
                assert_eq!(p.bindings[0].env, "GH_TOKEN");
                let meta = format!("{} {} {}", p.client_name, p.cwd, p.bindings[0].item_title);
                assert!(!meta.contains("ghp_demo_secret"));
                broker.decide(p.request_id, Decision::AllowOnce);
                approved = true;
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        assert!(approved, "expected pending approval");

        let resp_line = client_thr.join().unwrap();
        let v: serde_json::Value = serde_json::from_str(&resp_line).unwrap();
        assert_eq!(v["status"], "ok", "{resp_line}");
        assert_eq!(v["exit_code"], 0);
        assert!(!resp_line.contains("ghp_demo_secret"), "secret leaked in broker JSON");

        let audit = std::fs::read_to_string(session.store.path_display().join("audit.log")).unwrap();
        assert!(audit.contains("run_ok"));
        assert!(!audit.contains("ghp_demo_secret"));

        let run_log = std::fs::read_to_string(
            session
                .store
                .path_display()
                .join("runs")
                .join(format!("{request_id}.log")),
        )
        .unwrap();
        assert!(run_log.contains("ok-token"));
        assert!(!run_log.contains("ghp_demo_secret"));

        broker.lock_down();
        assert_eq!(broker.grant_count(), 0);
        drop(broker);
    }

    #[test]
    fn vault_broker_protocol_fuzz_malformed() {
        let home = private_temp();
        let store = ProfileStore::open_in_dir(home.path()).unwrap();
        let broker = Broker::start(&store, ClientRegistry::default()).unwrap();
        let path = Broker::socket_path_hint(&store);
        thread::sleep(Duration::from_millis(50));
        let big = "x".repeat(300_000);
        let cases = [
            "",
            "{",
            "null",
            "[]",
            r#"{"v":1}"#,
            r#"{"v":1,"type":"nope"}"#,
            r#"{"v":99,"type":"ping"}"#,
            big.as_str(),
        ];
        for case in cases {
            let Ok(mut stream) = UnixStream::connect(&path) else { continue };
            let _ = stream.set_read_timeout(Some(Duration::from_millis(400)));
            let _ = stream.write_all(case.as_bytes());
            let _ = stream.write_all(b"\n");
            let mut buf = String::new();
            use std::io::BufRead;
            let _ = std::io::BufReader::new(stream).read_line(&mut buf);
            if !buf.is_empty() {
                let _ = serde_json::from_str::<serde_json::Value>(&buf);
            }
        }
        drop(broker);
    }

    #[test]
    fn vault_broker_signed_request_and_bad_sig() {
        use crate::clients::{canonical_request_run, sign_request_canonical};
        use crate::session::Session;

        let home = private_temp();
        let proj = home.path().join("app");
        std::fs::create_dir_all(&proj).unwrap();
        let store = ProfileStore::open_in_dir(home.path()).unwrap();
        let mut session = Session::bootstrap(store);
        session
            .create_profile(b"test-passphrase-15+", b"test-passphrase-15+")
            .unwrap();
        let mut clients = ClientRegistry::default();
        let (cid, secret) = clients.register("s", proj.to_str().unwrap()).unwrap();
        clients.save(&session.store).unwrap();
        let broker = Broker::start(&session.store, clients).unwrap();
        broker.set_unlocked_profile(session.unlocked.as_ref().unwrap().profile.clone());
        broker.set_enforce_peer_cwd(false);
        let path = Broker::socket_path_hint(&session.store);
        thread::sleep(Duration::from_millis(50));

        let request_id = Uuid::parse_str("00000000-0000-4000-8000-0000000000bb").unwrap();
        let cmd = vec!["/bin/echo".to_string(), "hi".to_string()];
        let cwd = proj.to_str().unwrap().to_string();
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let bindings_json = "[]";
        let command_json = serde_json::to_string(&cmd).unwrap();

        let body_bad = serde_json::json!({
            "v": 1,
            "type": "request_run",
            "client_id": cid,
            "request_id": request_id,
            "bindings": [],
            "command": cmd,
            "cwd": cwd,
            "timeout_ms": 5000,
            "ts": ts,
            "nonce": "n1",
            "sig": "00".repeat(32),
        });
        let mut stream = UnixStream::connect(&path).unwrap();
        stream.write_all(body_bad.to_string().as_bytes()).unwrap();
        stream.write_all(b"\n").unwrap();
        let mut buf = String::new();
        use std::io::BufRead;
        std::io::BufReader::new(stream).read_line(&mut buf).unwrap();
        let v: serde_json::Value = serde_json::from_str(&buf).unwrap();
        assert_eq!(v["reason"], "bad_signature", "{buf}");

        let request_id2 = Uuid::parse_str("00000000-0000-4000-8000-0000000000bc").unwrap();
        let canon2 = canonical_request_run(
            &cid, &request_id2, bindings_json, &command_json, &cwd, 5000, ts, "n2",
        );
        let good_sig2 = sign_request_canonical(&secret, &canon2).unwrap();
        let body_ok = serde_json::json!({
            "v": 1,
            "type": "request_run",
            "client_id": cid,
            "request_id": request_id2,
            "bindings": [],
            "command": cmd,
            "cwd": cwd,
            "timeout_ms": 5000,
            "ts": ts,
            "nonce": "n2",
            "sig": good_sig2,
        });
        let path2 = path.clone();
        let body_s = body_ok.to_string();
        let thr = thread::spawn(move || {
            let mut stream = UnixStream::connect(&path2).unwrap();
            stream.write_all(body_s.as_bytes()).unwrap();
            stream.write_all(b"\n").unwrap();
            let mut buf = String::new();
            use std::io::BufRead;
            std::io::BufReader::new(stream).read_line(&mut buf).unwrap();
            buf
        });
        let mut ok = false;
        for _ in 0..100 {
            if let Some(pend) = broker.pending_approvals().first() {
                broker.decide(pend.request_id, Decision::Deny);
                ok = true;
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        assert!(ok, "signed request should reach approval");
        let resp = thr.join().unwrap();
        assert!(resp.contains("denied"), "{resp}");
        drop(broker);
    }

    #[test]
    fn vault_broker_rate_limit_pending() {
        use crate::session::Session;
        let home = private_temp();
        let proj = home.path().join("app");
        std::fs::create_dir_all(&proj).unwrap();
        let store = ProfileStore::open_in_dir(home.path()).unwrap();
        let mut session = Session::bootstrap(store);
        session
            .create_profile(b"test-passphrase-15+", b"test-passphrase-15+")
            .unwrap();
        let mut clients = ClientRegistry::default();
        let (cid, _sec) = clients.register("r", proj.to_str().unwrap()).unwrap();
        if let Some(c) = clients.clients.iter_mut().find(|c| c.client_id == cid) {
            c.client_secret_hex.clear();
        }
        clients.save(&session.store).unwrap();
        let broker = Broker::start(&session.store, clients).unwrap();
        broker.set_unlocked_profile(session.unlocked.as_ref().unwrap().profile.clone());
        broker.set_enforce_peer_cwd(false);
        let path = Broker::socket_path_hint(&session.store);
        thread::sleep(Duration::from_millis(50));

        let mut handles = vec![];
        for i in 0..4u8 {
            let path2 = path.clone();
            let proj_s = proj.to_str().unwrap().to_string();
            handles.push(thread::spawn(move || {
                let body = format!(
                    r#"{{"v":1,"type":"request_run","client_id":"{cid}","request_id":"00000000-0000-4000-8000-0000000000{i:02x}","bindings":[],"command":["/bin/echo","x"],"cwd":"{proj_s}","timeout_ms":5000}}"#
                );
                let mut stream = UnixStream::connect(&path2).ok()?;
                stream.write_all(body.as_bytes()).ok()?;
                stream.write_all(b"\n").ok()?;
                let mut buf = String::new();
                use std::io::BufRead;
                std::io::BufReader::new(stream).read_line(&mut buf).ok()?;
                Some(buf)
            }));
        }
        thread::sleep(Duration::from_millis(400));
        let n = broker.pending_approvals().len();
        assert!(n <= MAX_PENDING_PER_CLIENT, "pending={n}");
        // Collect responses after deny
        for pend in broker.pending_approvals() {
            broker.decide(pend.request_id, Decision::Deny);
        }
        for h in handles {
            let _ = h.join();
        }
        drop(broker);
    }

}
