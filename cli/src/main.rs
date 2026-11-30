mod api;
mod app;
mod config;
mod hub;
mod mpv;

use config::Config;
use std::io::{BufRead, Read, Write};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixListener;
use tokio::sync::{mpsc, oneshot};

const HELP: &str = "\
lazidrome-cli — 터미널에서 Lazidrome 음악 재생 (mpv 사용)

사용법:
  lazidrome-cli login [--server URL] [--name 기기이름]   비밀번호로 로그인
  lazidrome-cli [run]                                    대기 모드로 실행 (웹·폰에서 조종)
  lazidrome-cli take                                     다른 기기에서 듣던 곡을 여기로 가져오기
  lazidrome-cli play <검색어>                            검색해서 여기서 재생
  lazidrome-cli toggle | next | prev                     재생/일시정지 · 다음 · 이전
  lazidrome-cli status                                   지금 재생 중인 곡
  lazidrome-cli logout                                   로그인 정보 삭제

대기 모드에서는 소리를 내지 않습니다. 웹 기기 목록의 '여기로 보내기'나
`lazidrome-cli take`로 재생을 가져오면 그때부터 이 기기에서 소리가 납니다.
waybar·playerctl 연동은 mpv-mpris 플러그인으로 됩니다 (sudo pacman -S mpv-mpris).
";

/// 로그인이 풀렸을 때 — systemd가 계속 재시작하지 않도록 따로 구분한다
const EXIT_UNAUTHORIZED: i32 = 2;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = args.first().map(String::as_str).unwrap_or("run");
    let rest = if args.is_empty() { &[][..] } else { &args[1..] };
    let result = match cmd {
        "login" => login(rest),
        "logout" => logout(),
        "run" => run(),
        "help" | "-h" | "--help" => {
            print!("{HELP}");
            Ok(())
        }
        "-V" | "--version" => {
            println!("lazidrome-cli {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        "status" | "take" | "toggle" | "next" | "prev" => ctl_client(cmd),
        "play" => ctl_client(&format!("play {}", rest.join(" "))),
        other => Err(format!("알 수 없는 명령: {other}\n\n{HELP}")),
    };
    if let Err(e) = result {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

fn prompt(label: &str) -> Result<String, String> {
    print!("{label}");
    std::io::stdout().flush().ok();
    let mut s = String::new();
    std::io::stdin().lock().read_line(&mut s).map_err(|e| e.to_string())?;
    Ok(s.trim().to_string())
}

fn flag(args: &[String], name: &str) -> Option<String> {
    let pos = args.iter().position(|a| a == name)?;
    args.get(pos + 1).cloned()
}

fn login(args: &[String]) -> Result<(), String> {
    let previous = Config::load().ok();
    let default_server = previous.as_ref().map(|c| c.server.clone()).unwrap_or_else(|| config::DEFAULT_SERVER.into());
    let server = match flag(args, "--server") {
        Some(s) => s,
        None => {
            let s = prompt(&format!("서버 주소 [{default_server}]: "))?;
            if s.is_empty() { default_server } else { s }
        }
    };
    let server = api::normalize_server(&server);
    let password = rpassword::prompt_password("비밀번호: ").map_err(|e| e.to_string())?;
    if password.is_empty() {
        return Err("비밀번호를 입력하세요.".into());
    }
    let token = api::login(&server, &password)?;

    // 기기 ID는 다시 로그인해도 유지 — 재생 기록이 같은 기기로 이어지도록
    let device_id = previous.as_ref().map(|c| c.device_id.clone()).unwrap_or_else(config::new_device_id);
    let device_name = flag(args, "--name")
        .or_else(|| previous.as_ref().map(|c| c.device_name.clone()))
        .unwrap_or_else(config::default_device_name);
    let cfg = Config { server, token, device_id, device_name };
    cfg.save()?;
    let days = cfg
        .token_expires_at()
        .map(|exp| exp.saturating_sub(now_secs()) / 86_400)
        .map(|d| format!(" ({d}일 유효)"))
        .unwrap_or_default();
    println!("✓ 로그인 완료{days} — 기기 이름: {}", cfg.device_name);
    println!("  설정 파일: {}", config::config_path().display());
    Ok(())
}

fn logout() -> Result<(), String> {
    match std::fs::remove_file(config::config_path()) {
        Ok(()) => println!("로그인 정보를 지웠습니다."),
        Err(_) => println!("저장된 로그인 정보가 없습니다."),
    }
    Ok(())
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// 실행 중인 데몬에 한 줄 명령을 보내고 답을 출력한다.
fn ctl_client(line: &str) -> Result<(), String> {
    let path = config::ctl_socket_path();
    let mut stream = std::os::unix::net::UnixStream::connect(&path)
        .map_err(|_| "lazidrome-cli가 실행 중이 아닙니다. 먼저 `lazidrome-cli`(또는 systemd 서비스)를 실행하세요.".to_string())?;
    stream.set_read_timeout(Some(Duration::from_secs(30))).ok();
    stream.write_all(format!("{}\n", line.trim()).as_bytes()).map_err(|e| e.to_string())?;
    let mut out = String::new();
    stream.read_to_string(&mut out).map_err(|e| e.to_string())?;
    println!("{}", out.trim_end());
    Ok(())
}

fn run() -> Result<(), String> {
    let cfg = Config::load()?;
    if let Some(exp) = cfg.token_expires_at() {
        if exp <= now_secs() {
            eprintln!("로그인이 만료되었습니다. `lazidrome-cli login`으로 다시 로그인하세요.");
            std::process::exit(EXIT_UNAUTHORIZED);
        }
    }
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    let code = rt.block_on(run_async(cfg))?;
    drop(rt);
    if code != 0 {
        std::process::exit(code);
    }
    Ok(())
}

async fn run_async(cfg: Config) -> Result<i32, String> {
    let ctl_path = config::ctl_socket_path();
    if std::os::unix::net::UnixStream::connect(&ctl_path).is_ok() {
        return Err("lazidrome-cli가 이미 실행 중입니다.".into());
    }
    let _ = std::fs::remove_file(&ctl_path);
    let listener = UnixListener::bind(&ctl_path).map_err(|e| format!("제어 소켓을 만들지 못했습니다: {e}"))?;

    let (mpv_tx, mut mpv_rx) = mpsc::unbounded_channel();
    let mpv = mpv::Mpv::spawn(&config::mpv_socket_path(), mpv_tx).await?;

    let (hub_tx, mut hub_rx) = mpsc::unbounded_channel();
    let (meta_tx, mut meta_rx) = mpsc::unbounded_channel();
    let (ctl_tx, mut ctl_rx) = mpsc::unbounded_channel::<app::CtlRequest>();

    let ws_url = api::Api::new(&cfg.server, &cfg.token).ws_url();
    eprintln!("lazidrome-cli {} — {} 에 '{}'(으)로 연결합니다", env!("CARGO_PKG_VERSION"), cfg.server, cfg.device_name);
    let mut app = app::App::new(cfg, mpv, meta_tx);
    hub::spawn(ws_url, hub_tx);

    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let tx = ctl_tx.clone();
            tokio::spawn(async move {
                let (read, mut write) = stream.into_split();
                let mut line = String::new();
                let mut reader = BufReader::new(read);
                if reader.read_line(&mut line).await.is_err() {
                    return;
                }
                let (reply_tx, reply_rx) = oneshot::channel();
                if tx.send(app::CtlRequest::Line(line, reply_tx)).is_err() {
                    return;
                }
                if let Ok(reply) = reply_rx.await {
                    let _ = write.write_all(reply.as_bytes()).await;
                    let _ = write.write_all(b"\n").await;
                }
            });
        }
    });

    let mut tick = tokio::time::interval(Duration::from_secs(1));
    let mut sigterm = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        .map_err(|e| e.to_string())?;

    let code = loop {
        tokio::select! {
            Some(ev) = mpv_rx.recv() => {
                if matches!(ev, mpv::MpvEvent::Exited) {
                    eprintln!("mpv가 종료되었습니다.");
                    break 1;
                }
                app.on_mpv(ev);
            }
            Some(ev) = hub_rx.recv() => {
                if matches!(ev, hub::HubEvent::Unauthorized) {
                    eprintln!("로그인이 만료되었거나 올바르지 않습니다. `lazidrome-cli login`으로 다시 로그인하세요.");
                    break EXIT_UNAUTHORIZED;
                }
                app.on_hub(ev);
            }
            Some(tracks) = meta_rx.recv() => app.on_meta(tracks),
            Some(app::CtlRequest::Line(line, reply)) = ctl_rx.recv() => {
                let out = app.on_ctl(&line).await;
                let _ = reply.send(out);
            }
            _ = tick.tick() => app.on_tick(),
            _ = tokio::signal::ctrl_c() => break 0,
            _ = sigterm.recv() => break 0,
        }
    };

    app.shutdown().await;
    let _ = std::fs::remove_file(&ctl_path);
    let _ = std::fs::remove_file(config::mpv_socket_path());
    Ok(code)
}
