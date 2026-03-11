use crate::app::DaemonApp;
use crate::log;
use crate::protocol::{socket_path, ClientCommand, DaemonEvent, PlentyAPI, PlentyAPIImpl};
use anyhow::{Context, Result};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::net::{UnixListener, UnixStream};
use tokio::signal::unix::{signal as tokio_unix_signal, SignalKind as TokioSignalKind};
use tokio::sync::{broadcast, mpsc};

#[cfg(feature = "transcriber")]
use crate::protocol::WordDetectorStatus;

pub async fn run_daemon() -> Result<()> {
    let sock_path = socket_path();

    if sock_path.exists() {
        match UnixStream::connect(&sock_path).await {
            Ok(_) => {
                anyhow::bail!(
                    "Another daemon is already running (socket {} is active)",
                    sock_path.display()
                );
            }
            Err(_) => {
                let _ = std::fs::remove_file(&sock_path);
            }
        }
    }

    let listener = UnixListener::bind(&sock_path)
        .with_context(|| format!("Failed to bind socket at {}", sock_path.display()))?;

    let shutdown = Arc::new(AtomicBool::new(false));
    let shutdown_clone = shutdown.clone();

    let mut sigint = tokio_unix_signal(TokioSignalKind::interrupt())
        .context("Failed to setup SIGINT handler")?;
    let mut sigterm = tokio_unix_signal(TokioSignalKind::terminate())
        .context("Failed to setup SIGTERM handler")?;

    let mut sigusr1 = tokio_unix_signal(TokioSignalKind::user_defined1())
        .context("Failed to setup SIGUSR1 handler")?;

    let mut app = DaemonApp::new();
    app.start_pipewire();

    // Broadcast channel for daemon events - each client subscribes
    let (broadcast_tx, _) = broadcast::channel::<DaemonEvent>(100);

    let (cmd_tx, mut cmd_rx) = mpsc::channel::<ClientCommand>(100);

    let tray_now_playing: Arc<std::sync::Mutex<Option<String>>> =
        Arc::new(std::sync::Mutex::new(None));
    crate::tray::spawn_tray(shutdown_clone, tray_now_playing.clone());

    #[cfg(feature = "transcriber")]
    let mut download_spawned = false;

    eprintln!(
        "plentysound daemon started (socket: {})",
        sock_path.display()
    );

    loop {
        tokio::select! {
            result = listener.accept() => {
                match result {
                    Ok((stream, _addr)) => {
                        handle_new_client(
                            stream,
                            &app,
                            cmd_tx.clone(),
                            broadcast_tx.subscribe(),
                        ).await;
                    }
                    Err(e) => {
                        log::log_error(format!("Accept error: {e}"));
                    }
                }
            }

            // Wait for new commands received to be processed here
            // so we dont need to pass app everywhere with an Arc<Mutex<T>>.
            Some(cmd) = cmd_rx.recv() => {
                log::log_info(format!("Processing command: {:?}", cmd));
                let events = app.apply_command(cmd);
                log::log_info(format!(
                    "Command produced {} events, broadcasting",
                    events.len()
                ));

                for (i, event) in events.iter().enumerate() {
                    log::log_info(format!("  Event {}: {:?}", i, event));
                    if matches!(event, DaemonEvent::Shutdown) {
                        shutdown.store(true, Ordering::SeqCst);
                    }
                    update_tray_np(&tray_now_playing, event).await;
                    let _ = broadcast_tx.send(event.clone());
                }
            }

            // Process PipeWire events (non-blocking)
            _ = tokio::time::sleep(Duration::from_millis(10)) => {
                let pw_events = app.process_pw_events();

                // Poll playback progress for UI updates
                let progress_events = app.poll_playback_progress();
                for event in &progress_events {
                    let _ = broadcast_tx.send(event.clone());
                }

                if !pw_events.is_empty() {
                    #[cfg(feature = "transcriber")]
                    let mut autostarted = false;
                    #[cfg(feature = "transcriber")]
                    {
                        let has_sinks_update = pw_events
                            .iter()
                            .any(|e| matches!(e, DaemonEvent::SinksUpdated(_)));
                        if has_sinks_update {
                            let was_running = app.core.word_detector_status == WordDetectorStatus::Running;
                            app.try_autostart_detector();
                            autostarted =
                                !was_running && app.core.word_detector_status == WordDetectorStatus::Running;
                        }
                    }

                    for event in &pw_events {
                        update_tray_np(&tray_now_playing, event).await;
                        let _ = broadcast_tx.send(event.clone());
                    }

                    #[cfg(feature = "transcriber")]
                    if autostarted {
                        let _ = broadcast_tx.send(DaemonEvent::WordDetectorStatusChanged(app.core.word_detector_status.clone()));
                    }
                }

                // Transcriber: spawn download thread if needed, poll detector matches
                #[cfg(feature = "transcriber")]
                {
                    if app.core.word_detector_status == WordDetectorStatus::Downloading && !download_spawned {
                        download_spawned = true;
                        log::log_info("Spawning model download thread".to_string());
                        let dl_cmd_tx = cmd_tx.clone();
                        tokio::task::spawn_blocking(move || {
                            match download_model() {
                                Ok(()) => {
                                    log::log_info("Download thread: sending ModelDownloadComplete".to_string());
                                    let _ = dl_cmd_tx.blocking_send(ClientCommand::ModelDownloadComplete);
                                }
                                Err(e) => {
                                    log::log_error(format!("Download thread failed: {e:#}"));
                                    let _ = dl_cmd_tx.blocking_send(ClientCommand::ModelDownloadFailed(e.to_string()));
                                }
                            }
                        });
                    }
                    if app.core.word_detector_status != WordDetectorStatus::Downloading {
                        download_spawned = false;
                    }

                    let det_events = app.poll_detector_matches();
                    if !det_events.is_empty() {
                        for event in &det_events {
                            update_tray_np(&tray_now_playing, event).await;
                            let _ = broadcast_tx.send(event.clone());
                        }
                    }
                }
            }

            _ = sigint.recv() => {
                log::log_info("Received SIGINT".to_string());
                shutdown.store(true, Ordering::SeqCst);
            }

            _ = sigterm.recv() => {
                log::log_info("Received SIGTERM".to_string());
                shutdown.store(true, Ordering::SeqCst);
            }

            _ = sigusr1.recv() => {
                #[cfg(feature = "jemalloc-prof")]
                jemalloc_dump_profile();
                #[cfg(not(feature = "jemalloc-prof"))]
                log::log_info("SIGUSR1 received but jemalloc-prof feature not enabled".to_string());
            }
        }

        if shutdown.load(Ordering::SeqCst) {
            let _ = broadcast_tx.send(DaemonEvent::Shutdown);
            break;
        }
    }

    tokio::time::sleep(Duration::from_millis(100)).await;

    let _ = std::fs::remove_file(&sock_path);
    eprintln!("plentysound daemon stopped.");

    // Force exit: tray thread (ksni D-Bus loop) and PipeWire playback threads
    // may keep the process alive otherwise.
    std::process::exit(0);
}

async fn handle_new_client(
    stream: UnixStream,
    app: &DaemonApp,
    cmd_tx: mpsc::Sender<ClientCommand>,
    event_rx: broadcast::Receiver<DaemonEvent>,
) {
    use futures::StreamExt;
    use tokio_stream::wrappers::BroadcastStream;

    let snapshot = app.snapshot();
    let api: Arc<dyn PlentyAPI> = Arc::new(PlentyAPIImpl::new(stream));

    // Send initial state
    if let Err(e) = api
        .send_daemon_event(DaemonEvent::State(snapshot))
        .await
    {
        log::log_error(format!("Failed to send initial state: {:?}", e));
        return;
    }

    log::log_info("Client connected, initial state sent".to_string());

    // Spawn reader task - uses ClientCommandStream
    let reader_api = Arc::clone(&api);
    tokio::spawn(async move {
        let mut cmd_stream = crate::event::ClientCommandStream::new(reader_api);
        while let Some(cmd) = cmd_stream.next().await {
            if cmd_tx.send(cmd).await.is_err() {
                log::log_info("Reader task: command channel closed, exiting".to_string());
                break;
            }
        }
    });

    // Spawn writer task - uses BroadcastStream
    let writer_api = Arc::clone(&api);
    tokio::spawn(async move {
        let mut event_stream = BroadcastStream::new(event_rx);

        while let Some(event_result) = event_stream.next().await {
            match event_result {
                Ok(event) => {
                    log::log_info(format!("Writer task: sending event {:?}", event));
                    let is_shutdown = matches!(event, DaemonEvent::Shutdown);

                    match writer_api.send_daemon_event(event).await {
                        Ok(_) => {
                            log::log_info("Writer task: event sent successfully".to_string());
                        }
                        Err(e) => {
                            // BrokenPipe is expected when a client disconnects
                            if let Some(io_err) = e.downcast_ref::<std::io::Error>() {
                                if io_err.kind() == std::io::ErrorKind::BrokenPipe {
                                    log::log_info("Writer task: client disconnected (BrokenPipe)".to_string());
                                    break;
                                }
                            }
                            log::log_error(format!(
                                "Writer task: error broadcasting event: {:?}",
                                e
                            ));
                            break;
                        }
                    }

                    if is_shutdown {
                        break;
                    }
                }
                Err(tokio_stream::wrappers::errors::BroadcastStreamRecvError::Lagged(skipped)) => {
                    log::log_error(format!(
                        "Writer task: lagged behind, skipped {} events",
                        skipped
                    ));
                    // Continue receiving
                }
            }
        }
        log::log_info("Writer task: exiting".to_string());
    });
}

async fn update_tray_np(tray_np: &Arc<std::sync::Mutex<Option<String>>>, event: &DaemonEvent) {
    match event {
        DaemonEvent::NowPlaying(np) => {
            if let Ok(mut guard) = tray_np.lock() {
                *guard = np.clone();
            }
        }
        DaemonEvent::State(state) => {
            if let Ok(mut guard) = tray_np.lock() {
                *guard = state.now_playing.clone();
            }
        }
        DaemonEvent::PlaybackFinished => {
            if let Ok(mut guard) = tray_np.lock() {
                *guard = None;
            }
        }
        _ => {}
    }
}

#[cfg(feature = "transcriber")]
fn download_model() -> anyhow::Result<()> {
    use crate::protocol::{default_model_dir, MODEL_ASSET_NAME, MODEL_REPO};

    log::log_info("Model download started".to_string());

    let model_dir = default_model_dir();
    log::log_info(format!("Model directory: {}", model_dir.display()));
    std::fs::create_dir_all(&model_dir)
        .with_context(|| format!("Failed to create model directory: {}", model_dir.display()))?;

    // Query GitHub API for latest release
    let api_url = format!("https://api.github.com/repos/{MODEL_REPO}/releases/latest");
    log::log_info(format!("Querying GitHub API: {}", api_url));
    let agent = ureq::Agent::new_with_config(
        ureq::config::Config::builder()
            .timeout_global(Some(std::time::Duration::from_secs(120)))
            .build(),
    );
    let body = agent
        .get(&api_url)
        .header("Accept", "application/vnd.github.v3+json")
        .header("User-Agent", "plentysound")
        .call()
        .context("Failed to query GitHub releases API")?
        .body_mut()
        .read_to_string()
        .context("Failed to read GitHub releases response")?;
    log::log_info(format!("GitHub API response length: {} bytes", body.len()));

    let response: serde_json::Value =
        serde_json::from_str(&body).context("Failed to parse GitHub releases response")?;

    // Find the matching asset
    let assets = response["assets"]
        .as_array()
        .context("No assets in release")?;

    log::log_info(format!(
        "Found {} assets, looking for '{}'",
        assets.len(),
        MODEL_ASSET_NAME
    ));

    let asset = assets
        .iter()
        .find(|a| a["name"].as_str().is_some_and(|n| n == MODEL_ASSET_NAME))
        .context(format!(
            "Asset '{}' not found in latest release",
            MODEL_ASSET_NAME
        ))?;

    let download_url = asset["browser_download_url"]
        .as_str()
        .context("No download URL for asset")?;

    log::log_info(format!("Downloading asset from: {}", download_url));

    // Download the asset (5 min timeout for large files)
    let dest_file = model_dir.join(MODEL_ASSET_NAME);
    let dl_agent = ureq::Agent::new_with_config(
        ureq::config::Config::builder()
            .timeout_global(Some(std::time::Duration::from_secs(300)))
            .build(),
    );
    let mut response = dl_agent
        .get(download_url)
        .header("User-Agent", "plentysound")
        .call()
        .context("Failed to download model asset")?;

    let mut file = std::fs::File::create(&dest_file)
        .with_context(|| format!("Failed to create file: {}", dest_file.display()))?;
    let bytes_written = std::io::copy(&mut response.body_mut().as_reader(), &mut file)
        .context("Failed to write downloaded file")?;
    drop(file);
    log::log_info(format!(
        "Downloaded {} bytes to {}",
        bytes_written,
        dest_file.display()
    ));

    // Extract: determine extraction method by file extension
    let asset_name = MODEL_ASSET_NAME;
    log::log_info(format!(
        "Extracting {} into {}",
        asset_name,
        model_dir.display()
    ));
    let extract_result = if asset_name.ends_with(".tar.zst") || asset_name.ends_with(".tar.zstd") {
        std::process::Command::new("tar")
            .args(["--zstd", "-xf"])
            .arg(&dest_file)
            .arg("-C")
            .arg(&model_dir)
            .status()
    } else if asset_name.ends_with(".tar.gz") || asset_name.ends_with(".tgz") {
        std::process::Command::new("tar")
            .args(["-xzf"])
            .arg(&dest_file)
            .arg("-C")
            .arg(&model_dir)
            .status()
    } else if asset_name.ends_with(".zip") {
        std::process::Command::new("unzip")
            .arg("-o")
            .arg(&dest_file)
            .arg("-d")
            .arg(&model_dir)
            .status()
    } else {
        anyhow::bail!("Unsupported archive format: {}", asset_name);
    };

    let status = extract_result.context("Failed to run extraction command")?;
    if !status.success() {
        anyhow::bail!("Extraction failed with status: {}", status);
    }
    log::log_info("Extraction complete".to_string());

    // Clean up the archive file
    let _ = std::fs::remove_file(&dest_file);
    log::log_info("Model download finished successfully".to_string());

    Ok(())
}

#[cfg(feature = "jemalloc-prof")]
fn jemalloc_dump_profile() {
    use std::ffi::CString;
    use tikv_jemalloc_ctl::raw;

    static DUMP_SEQ: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let seq = DUMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let path = format!("/tmp/plentysound-heap-{}.prof\0", seq);

    // prof.dump takes a *const c_char filename
    let name = b"prof.dump\0";
    let cpath = CString::new(&path[..path.len() - 1]).unwrap();
    let ptr = cpath.as_ptr() as *const std::ffi::c_char;

    unsafe {
        match raw::write(name, ptr) {
            Ok(()) => {
                log::log_info(format!("Heap profile dumped to {}", &path[..path.len() - 1]));
                eprintln!("Heap profile dumped to {}", &path[..path.len() - 1]);
            }
            Err(e) => {
                log::log_error(format!("Failed to dump heap profile: {e}"));
                eprintln!("Failed to dump heap profile: {e}");
            }
        }
    }
}
