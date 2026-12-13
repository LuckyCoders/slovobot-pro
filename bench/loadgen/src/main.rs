use std::collections::{HashMap, VecDeque};
use std::env;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicI64, AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Mutex, Notify};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Scenario {
    HotChat,
    Distributed,
    Ramp,
    QuoteBurst,
    ProfanityStress,
    FaultsDupes,
}

impl Scenario {
    fn parse(raw: &str) -> Self {
        match raw {
            "hot_chat" => Self::HotChat,
            "distributed" => Self::Distributed,
            "ramp" => Self::Ramp,
            "quote_burst" => Self::QuoteBurst,
            "profanity_stress" => Self::ProfanityStress,
            "faults_dupes" => Self::FaultsDupes,
            other => panic!(
                "unknown --scenario {other:?}; expected one of: hot_chat, distributed, ramp, quote_burst, profanity_stress, faults_dupes"
            ),
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::HotChat => "hot_chat",
            Self::Distributed => "distributed",
            Self::Ramp => "ramp",
            Self::QuoteBurst => "quote_burst",
            Self::ProfanityStress => "profanity_stress",
            Self::FaultsDupes => "faults_dupes",
        }
    }
}

struct CliArgs {
    bind: String,
    metrics_addr: String,
    scenario: Scenario,
    rps: u64,
    duration_secs: u64,
    drain_timeout_secs: u64,
    inject_429_every: u64,
    server_only: bool,
}

impl CliArgs {
    fn parse() -> Self {
        // Skip argv[0]. Local loadgen CLI switches are not used for security decisions.
        // nosemgrep: rust.lang.security.args.args
        let mut args = env::args().skip(1);
        let mut bind = "0.0.0.0:18081".to_owned();
        let mut metrics_addr = "127.0.0.1:19095".to_owned();
        let mut scenario = Scenario::HotChat;
        let mut rps = 50u64;
        let mut duration_secs = 20u64;
        let mut drain_timeout_secs = 30u64;
        let mut inject_429_every = 0u64;
        let mut server_only = false;

        while let Some(flag) = args.next() {
            match flag.as_str() {
                "--bind" => bind = args.next().expect("--bind value"),
                "--metrics-addr" => metrics_addr = args.next().expect("--metrics-addr value"),
                "--scenario" => scenario = Scenario::parse(&args.next().expect("--scenario value")),
                "--rps" => rps = args.next().expect("--rps value").parse().expect("u64"),
                "--duration" => {
                    duration_secs = args.next().expect("--duration value").parse().expect("u64")
                }
                "--drain-timeout" => {
                    drain_timeout_secs = args
                        .next()
                        .expect("--drain-timeout value")
                        .parse()
                        .expect("u64")
                }
                "--inject-429-every" => {
                    inject_429_every = args
                        .next()
                        .expect("--inject-429-every value")
                        .parse()
                        .expect("u64")
                }
                "--server-only" => server_only = true,
                other => panic!("unknown argument: {other}"),
            }
        }

        if scenario == Scenario::FaultsDupes && inject_429_every == 0 {
            inject_429_every = 15;
        }

        Self {
            bind,
            metrics_addr,
            scenario,
            rps,
            duration_secs,
            drain_timeout_secs,
            inject_429_every,
            server_only,
        }
    }
}

struct MockState {
    queue: Mutex<VecDeque<Value>>,
    notify: Notify,
    bot_connected: AtomicBool,
    next_update_id: AtomicI64,
    next_msg_id: AtomicI32,
    next_bot_msg_id: AtomicI32,
    offered_updates: AtomicU64,
    delivered_updates: AtomicU64,
    max_queue_depth: AtomicU64,
    send_message_calls: AtomicU64,
    send_sticker_calls: AtomicU64,
    injected_429s: AtomicU64,
    inject_429_every: AtomicU64,
    /// Map `(chat_id, trigger_message_id)` -> enqueue timestamp for end-to-end reply latency.
    pending_cmd_times: Mutex<HashMap<(i64, i32), Instant>>,
    reply_latencies_ms: Mutex<Vec<u64>>,
}

impl MockState {
    fn new(inject_429_every: u64) -> Self {
        Self {
            queue: Mutex::new(VecDeque::with_capacity(4096)),
            notify: Notify::new(),
            bot_connected: AtomicBool::new(false),
            next_update_id: AtomicI64::new(100_000),
            next_msg_id: AtomicI32::new(1_000),
            next_bot_msg_id: AtomicI32::new(900_000),
            offered_updates: AtomicU64::new(0),
            delivered_updates: AtomicU64::new(0),
            max_queue_depth: AtomicU64::new(0),
            send_message_calls: AtomicU64::new(0),
            send_sticker_calls: AtomicU64::new(0),
            injected_429s: AtomicU64::new(0),
            inject_429_every: AtomicU64::new(inject_429_every),
            pending_cmd_times: Mutex::new(HashMap::new()),
            reply_latencies_ms: Mutex::new(Vec::with_capacity(4096)),
        }
    }

    async fn enqueue(&self, update: Value, track_cmd: Option<(i64, i32)>) {
        if let Some(key) = track_cmd {
            self.pending_cmd_times
                .lock()
                .await
                .insert(key, Instant::now());
        }
        let depth = {
            let mut q = self.queue.lock().await;
            q.push_back(update);
            q.len() as u64
        };
        self.offered_updates.fetch_add(1, Ordering::Relaxed);
        self.max_queue_depth.fetch_max(depth, Ordering::Relaxed);
        self.notify.notify_one();
    }

    async fn queue_len(&self) -> usize {
        self.queue.lock().await.len()
    }
}

#[tokio::main]
async fn main() {
    let args = CliArgs::parse();
    let state = Arc::new(MockState::new(args.inject_429_every));

    let listener = TcpListener::bind(&args.bind)
        .await
        .unwrap_or_else(|e| panic!("failed binding {}: {e}", args.bind));
    eprintln!(
        "[loadgen] mock Telegram/Anekdot server listening on {}",
        args.bind
    );

    let srv_state = Arc::clone(&state);
    tokio::spawn(async move {
        loop {
            let Ok((socket, _)) = listener.accept().await else {
                continue;
            };
            let st = Arc::clone(&srv_state);
            tokio::spawn(async move {
                let _ = handle_http_conn(socket, st).await;
            });
        }
    });

    if args.server_only {
        eprintln!("[loadgen] running in --server-only mode (Ctrl+C to stop)");
        let _ = tokio::signal::ctrl_c().await;
        return;
    }

    // Wait for the bot container to connect to getUpdates.
    eprintln!("[loadgen] waiting for bot to start polling getUpdates...");
    let wait_start = Instant::now();
    while !state.bot_connected.load(Ordering::Acquire) {
        if wait_start.elapsed() > Duration::from_secs(60) {
            panic!("timed out waiting for bot to poll getUpdates");
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    eprintln!(
        "[loadgen] bot connected in {}ms",
        wait_start.elapsed().as_millis()
    );
    tokio::time::sleep(Duration::from_millis(500)).await;

    let metrics_before = scrape_metrics(&args.metrics_addr).await;

    // Seed baseline messages / nofuck challenges depending on scenario.
    seed_scenario(&state, args.scenario).await;
    wait_for_queue_drain(&state, Duration::from_secs(10)).await;
    tokio::time::sleep(Duration::from_millis(300)).await;

    // Reset measurement counters after seeding.
    state.offered_updates.store(0, Ordering::Relaxed);
    state.delivered_updates.store(0, Ordering::Relaxed);
    state.max_queue_depth.store(0, Ordering::Relaxed);
    state.send_message_calls.store(0, Ordering::Relaxed);
    state.send_sticker_calls.store(0, Ordering::Relaxed);
    state.injected_429s.store(0, Ordering::Relaxed);
    state.pending_cmd_times.lock().await.clear();
    state.reply_latencies_ms.lock().await.clear();

    let metrics_run_start = scrape_metrics(&args.metrics_addr).await;
    let run_started = Instant::now();

    match args.scenario {
        Scenario::Ramp => {
            let steps: &[(u64, u64)] = &[
                (10, 8),
                (25, 8),
                (50, 8),
                (100, 8),
                (150, 8),
                (200, 8),
                (20, 8),
            ];
            for &(step_rps, step_secs) in steps {
                let step_start = Instant::now();
                let before_q = state.queue_len().await;
                let before_lat_len = state.reply_latencies_ms.lock().await.len();
                run_constant_rate(&state, Scenario::HotChat, step_rps, step_secs).await;
                let end_q = state.queue_len().await;
                let lats = state.reply_latencies_ms.lock().await;
                let slice = &lats[before_lat_len..];
                let (p50, p95, p99, max) = percentiles(slice);
                eprintln!(
                    "[ramp] target_rps={step_rps} duration={}ms q_start={before_q} q_end={end_q} replies={} p50={p50}ms p95={p95}ms p99={p99}ms max={max}ms",
                    step_start.elapsed().as_millis(),
                    slice.len()
                );
            }
        }
        other => {
            run_constant_rate(&state, other, args.rps, args.duration_secs).await;
        }
    }

    let load_elapsed = run_started.elapsed();
    let drain_started = Instant::now();
    let drained = wait_for_queue_drain(&state, Duration::from_secs(args.drain_timeout_secs)).await;
    // Wait briefly for in-flight handlers & offloaded tasks to finish writing/responding.
    wait_for_in_flight_idle(&args.metrics_addr, Duration::from_secs(15)).await;
    let drain_elapsed = drain_started.elapsed();

    let metrics_after = scrape_metrics(&args.metrics_addr).await;

    let offered = state.offered_updates.load(Ordering::Relaxed);
    let delivered = state.delivered_updates.load(Ordering::Relaxed);
    let max_q = state.max_queue_depth.load(Ordering::Relaxed);
    let send_msgs = state.send_message_calls.load(Ordering::Relaxed);
    let send_stickers = state.send_sticker_calls.load(Ordering::Relaxed);
    let injected_429 = state.injected_429s.load(Ordering::Relaxed);
    let lats = state.reply_latencies_ms.lock().await;
    let (p50, p95, p99, max_lat) = percentiles(&lats);

    let updates_delta = metrics_after
        .counter("slovobot_updates_total")
        .saturating_sub(metrics_run_start.counter("slovobot_updates_total"));
    let handler_errors_delta = metrics_after
        .sum_prefix("slovobot_handler_errors_total{")
        .saturating_sub(metrics_run_start.sum_prefix("slovobot_handler_errors_total{"));
    let tg_429_delta = metrics_after
        .counter("slovobot_telegram_api_429_total")
        .saturating_sub(metrics_run_start.counter("slovobot_telegram_api_429_total"));
    let rss_bytes = metrics_after.counter("slovobot_process_resident_memory_bytes");
    let rss_before = metrics_before.counter("slovobot_process_resident_memory_bytes");
    let db_ingest_p50 = histogram_quantile_delta(
        &metrics_run_start,
        &metrics_after,
        "slovobot_db_ingest_duration_ms_bucket",
        0.50,
    );
    let db_ingest_p95 = histogram_quantile_delta(
        &metrics_run_start,
        &metrics_after,
        "slovobot_db_ingest_duration_ms_bucket",
        0.95,
    );
    let db_ingest_p99 = histogram_quantile_delta(
        &metrics_run_start,
        &metrics_after,
        "slovobot_db_ingest_duration_ms_bucket",
        0.99,
    );
    let cmd_p95 = histogram_quantile_delta(
        &metrics_run_start,
        &metrics_after,
        "slovobot_command_duration_ms_bucket",
        0.95,
    );
    let cmd_p99 = histogram_quantile_delta(
        &metrics_run_start,
        &metrics_after,
        "slovobot_command_duration_ms_bucket",
        0.99,
    );
    let quote_p95 = histogram_quantile_delta(
        &metrics_run_start,
        &metrics_after,
        "slovobot_quote_render_duration_ms_bucket",
        0.95,
    );
    let quote_p99 = histogram_quantile_delta(
        &metrics_run_start,
        &metrics_after,
        "slovobot_quote_render_duration_ms_bucket",
        0.99,
    );
    let achieved_rps = if load_elapsed.as_secs_f64() > 0.0 {
        updates_delta as f64 / load_elapsed.as_secs_f64()
    } else {
        0.0
    };

    let report = json!({
        "scenario": args.scenario.as_str(),
        "target_rps": args.rps,
        "duration_ms": load_elapsed.as_millis(),
        "offered_updates": offered,
        "delivered_updates": delivered,
        "processed_updates_delta": updates_delta,
        "achieved_rps": (achieved_rps * 10.0).round() / 10.0,
        "max_queue_depth": max_q,
        "queue_drained": drained,
        "drain_ms": drain_elapsed.as_millis(),
        "bot_send_message_calls": send_msgs,
        "bot_send_sticker_calls": send_stickers,
        "injected_429s": injected_429,
        "bot_observed_429s": tg_429_delta,
        "handler_errors_delta": handler_errors_delta,
        "e2e_reply_samples": lats.len(),
        "e2e_reply_ms": { "p50": p50, "p95": p95, "p99": p99, "max": max_lat },
        "db_ingest_ms": { "p50": db_ingest_p50, "p95": db_ingest_p95, "p99": db_ingest_p99 },
        "command_ms": { "p95": cmd_p95, "p99": cmd_p99 },
        "quote_render_ms": { "p95": quote_p95, "p99": quote_p99 },
        "bot_rss_mb_before": (rss_before as f64 / 1_048_576.0 * 10.0).round() / 10.0,
        "bot_rss_mb_after": (rss_bytes as f64 / 1_048_576.0 * 10.0).round() / 10.0,
    });
    println!("{}", serde_json::to_string_pretty(&report).unwrap());
}

async fn seed_scenario(state: &MockState, scenario: Scenario) {
    let now = unix_now();
    match scenario {
        Scenario::ProfanityStress => {
            // Enroll 20 users in /nofuck_challenge in the hot chat so every message hits profanity check.
            let chat_id = -100_500_001i64;
            for i in 0..20i64 {
                let uid = state.next_update_id.fetch_add(1, Ordering::Relaxed);
                let mid = state.next_msg_id.fetch_add(1, Ordering::Relaxed);
                state
                    .enqueue(
                        make_message_update(
                            uid,
                            chat_id,
                            mid,
                            50_000 + i,
                            "/nofuck_challenge",
                            now,
                            None,
                        ),
                        None,
                    )
                    .await;
            }
        }
        Scenario::QuoteBurst => {
            let chat_id = -100_500_002i64;
            for i in 0..10i64 {
                let uid = state.next_update_id.fetch_add(1, Ordering::Relaxed);
                let mid = 100 + i as i32;
                state
                    .enqueue(
                        make_message_update(
                            uid,
                            chat_id,
                            mid,
                            60_000 + i,
                            "Исходное сообщение для нагрузочного теста рендера цитат в стиле glass с эмодзи 🔥 и кириллицей.",
                            now,
                            None,
                        ),
                        None,
                    )
                    .await;
            }
        }
        _ => {
            // Seed a handful of base messages in primary chat so replies and quotes always have valid parents.
            let chat_id = -100_500_001i64;
            for i in 0..10i64 {
                let uid = state.next_update_id.fetch_add(1, Ordering::Relaxed);
                let mid = 10 + i as i32;
                state
                    .enqueue(
                        make_message_update(
                            uid,
                            chat_id,
                            mid,
                            10_000 + i,
                            "Базовое сообщение для статистики репутации и цитат компилятор сервер база данных",
                            now,
                            None,
                        ),
                        None,
                    )
                    .await;
            }
        }
    }
}

async fn run_constant_rate(state: &MockState, scenario: Scenario, rps: u64, duration_secs: u64) {
    let total = rps * duration_secs;
    let start = Instant::now();
    let interval_ns = 1_000_000_000u64.checked_div(rps).unwrap_or(1_000_000_000);

    for idx in 0..total {
        let target = start + Duration::from_nanos(idx * interval_ns);
        let now_inst = Instant::now();
        if target > now_inst {
            tokio::time::sleep(target - now_inst).await;
        }
        let now = unix_now();
        let update_id = state.next_update_id.fetch_add(1, Ordering::Relaxed);
        let msg_id = state.next_msg_id.fetch_add(1, Ordering::Relaxed);

        match scenario {
            Scenario::HotChat | Scenario::Ramp => {
                let chat_id = -100_500_001i64;
                let user_id = 10_000 + (idx as i64 % 40);
                enqueue_mixed_event(state, update_id, chat_id, msg_id, user_id, idx, now).await;
            }
            Scenario::Distributed => {
                let chat_id = -100_600_000i64 - (idx as i64 % 50);
                let user_id = 20_000 + (idx as i64 % 500);
                enqueue_mixed_event(state, update_id, chat_id, msg_id, user_id, idx, now).await;
            }
            Scenario::QuoteBurst => {
                let chat_id = -100_500_002i64;
                let user_id = 60_000 + (idx as i64 % 10);
                let reply_to = make_reply_stub(
                    chat_id,
                    100 + (idx as i32 % 10),
                    60_000 + (idx as i64 % 10),
                    "Тестовая цитата для замера рендера WebP в стиле glass с переносами и шрифтами.",
                    now - 10,
                );
                let upd = make_message_update(
                    update_id,
                    chat_id,
                    msg_id,
                    user_id,
                    "/q",
                    now,
                    Some(reply_to),
                );
                state.enqueue(upd, Some((chat_id, msg_id))).await;
            }
            Scenario::ProfanityStress => {
                let chat_id = -100_500_001i64;
                let user_id = 50_000 + (idx as i64 % 20);
                let texts = [
                    "Обычное длинное сообщение без мата про Python 3.14.0 релиз, v3.14drop, 3.14 здесь, 3.14 здания, 3.14 door, оскорблять, скипидар, вебинар, корабли и таблицы в PostgreSQL 19.",
                    "Еще один технический текст с диакритикой Märchen Ärger über café naïve résumé Müller José Björk и версиями base64 sha256 h264 x86_64 utf8 ipv6 1080p.",
                    "Короткое обычное обсуждение деплоя, метрик Prometheus, трасс Tempo и рендера цитат QuotLy на Rust.",
                    "Проверка нормализации: 3.14 метра и 3,14 рубля, 3.14 сдал, 3.14 сделал, 3.14 дороже, 3.14 друга, 3.14 дерева, 3.14 даром, https://3.14zda.example/path @3.14dor_bot.",
                ];
                let text = texts[(idx as usize) % texts.len()];
                let upd = make_message_update(update_id, chat_id, msg_id, user_id, text, now, None);
                state.enqueue(upd, None).await;
            }
            Scenario::FaultsDupes => {
                let chat_id = -100_700_000i64 - (idx as i64 % 10);
                let user_id = 10_000 + (idx as i64 % 40);
                if idx % 5 == 0 {
                    // Send exact duplicate message twice to verify idempotency.
                    let upd1 = make_message_update(
                        update_id,
                        chat_id,
                        msg_id,
                        user_id,
                        "дубликат тест проверка идемпотентности архива",
                        now,
                        None,
                    );
                    let dup_uid = state.next_update_id.fetch_add(1, Ordering::Relaxed);
                    let upd2 = make_message_update(
                        dup_uid,
                        chat_id,
                        msg_id,
                        user_id,
                        "дубликат тест проверка идемпотентности архива",
                        now,
                        None,
                    );
                    state.enqueue(upd1, None).await;
                    state.enqueue(upd2, None).await;
                } else {
                    enqueue_mixed_event(state, update_id, chat_id, msg_id, user_id, idx, now).await;
                }
            }
        }
    }
}

async fn enqueue_mixed_event(
    state: &MockState,
    update_id: i64,
    chat_id: i64,
    msg_id: i32,
    user_id: i64,
    idx: u64,
    now: i64,
) {
    let bucket = idx % 100;
    if bucket < 75 {
        let vocab = [
            "компилятор процессор память база данных сервер запрос",
            "телеметрия метрики трассировка контейнер докер деплой",
            "цитата стикер картинка шрифт палитра рендер",
            "репутация рейтинг статистика лексикон группа форум",
        ];
        let text = format!("{} слово{}", vocab[(idx as usize) % vocab.len()], idx % 200);
        let upd = make_message_update(update_id, chat_id, msg_id, user_id, &text, now, None);
        state.enqueue(upd, None).await;
    } else if bucket < 83 {
        let target_user = 10_000 + ((user_id + 1) % 40);
        let parent = make_reply_stub(
            chat_id,
            10 + (idx as i32 % 10),
            target_user,
            "хороший пост",
            now - 60,
        );
        let trigger = if idx.is_multiple_of(2) { "+" } else { "-" };
        let upd = make_message_update(
            update_id,
            chat_id,
            msg_id,
            user_id,
            trigger,
            now,
            Some(parent),
        );
        state.enqueue(upd, None).await;
    } else if bucket < 89 {
        let upd = make_edited_update(
            update_id,
            chat_id,
            10 + (idx as i32 % 10),
            10_000 + (idx as i64 % 10),
            &format!("обновленный текст правки версия{}", idx % 50),
            now - 120,
            now,
        );
        state.enqueue(upd, None).await;
    } else if bucket < 96 {
        let cmds = ["/me", "/top", "/stat", "/rating", "/anek"];
        let cmd = cmds[(idx as usize) % cmds.len()];
        let upd = make_message_update(update_id, chat_id, msg_id, user_id, cmd, now, None);
        state.enqueue(upd, Some((chat_id, msg_id))).await;
    } else {
        let parent = make_reply_stub(
            chat_id,
            10 + (idx as i32 % 10),
            10_000,
            "цитируемый текст",
            now - 30,
        );
        let upd = make_message_update(update_id, chat_id, msg_id, user_id, "/q", now, Some(parent));
        state.enqueue(upd, Some((chat_id, msg_id))).await;
    }
}

fn make_reply_stub(chat_id: i64, msg_id: i32, user_id: i64, text: &str, date: i64) -> Value {
    json!({
        "message_id": msg_id,
        "date": date,
        "chat": {"id": chat_id, "type": "supergroup", "title": format!("Load Chat {chat_id}")},
        "from": {"id": user_id, "is_bot": false, "first_name": format!("User{user_id}")},
        "text": text
    })
}

fn make_message_update(
    update_id: i64,
    chat_id: i64,
    msg_id: i32,
    user_id: i64,
    text: &str,
    date: i64,
    reply_to: Option<Value>,
) -> Value {
    let mut msg = json!({
        "message_id": msg_id,
        "date": date,
        "chat": {"id": chat_id, "type": "supergroup", "title": format!("Load Chat {chat_id}")},
        "from": {"id": user_id, "is_bot": false, "first_name": format!("User{user_id}")},
        "text": text
    });
    if let Some(r) = reply_to {
        msg["reply_to_message"] = r;
    }
    json!({"update_id": update_id, "message": msg})
}

fn make_edited_update(
    update_id: i64,
    chat_id: i64,
    msg_id: i32,
    user_id: i64,
    text: &str,
    date: i64,
    edit_date: i64,
) -> Value {
    json!({
        "update_id": update_id,
        "edited_message": {
            "message_id": msg_id,
            "date": date,
            "edit_date": edit_date,
            "chat": {"id": chat_id, "type": "supergroup", "title": format!("Load Chat {chat_id}")},
            "from": {"id": user_id, "is_bot": false, "first_name": format!("User{user_id}")},
            "text": text
        }
    })
}

async fn read_chunks(reader: &mut BufReader<TcpStream>) -> std::io::Result<Vec<u8>> {
    let mut body = Vec::new();
    let mut line = String::new();
    loop {
        line.clear();
        if reader.read_line(&mut line).await? == 0 {
            break;
        }
        let size_hex = line.trim().split(';').next().unwrap_or("0");
        let size = usize::from_str_radix(size_hex, 16).unwrap_or(0);
        if size == 0 {
            // Drain trailing CRLF
            line.clear();
            let _ = reader.read_line(&mut line).await;
            break;
        }
        let start = body.len();
        body.resize(start + size, 0);
        reader.read_exact(&mut body[start..]).await?;
        let mut crlf = [0u8; 2];
        reader.read_exact(&mut crlf).await?;
    }
    Ok(body)
}

async fn handle_http_conn(socket: TcpStream, state: Arc<MockState>) -> std::io::Result<()> {
    let mut reader = BufReader::new(socket);
    let mut headers = String::new();
    loop {
        headers.clear();
        loop {
            let start = headers.len();
            if reader.read_line(&mut headers).await? == 0 {
                return Ok(());
            }
            if &headers[start..] == "\r\n" {
                break;
            }
        }
        let req_line = headers.lines().next().unwrap_or("").to_owned();
        let path = req_line.split_whitespace().nth(1).unwrap_or("/");
        let mut content_len = 0usize;
        let mut is_chunked = false;
        for line in headers.lines().skip(1) {
            if let Some((k, v)) = line.split_once(':') {
                if k.eq_ignore_ascii_case("content-length") {
                    content_len = v.trim().parse::<usize>().unwrap_or(0);
                } else if k.eq_ignore_ascii_case("transfer-encoding")
                    && v.to_ascii_lowercase().contains("chunked")
                {
                    is_chunked = true;
                }
            }
        }
        let body = if is_chunked {
            read_chunks(&mut reader).await?
        } else if content_len > 0 {
            let mut b = vec![0u8; content_len];
            reader.read_exact(&mut b).await?;
            b
        } else {
            Vec::new()
        };
        let socket = reader.get_mut();

        // Mock anekdot.ru endpoints
        if path.starts_with("/release/")
            || path.starts_with("/random/")
            || path.starts_with("/search/")
        {
            let html = r#"<html><body><div class="topicbox" data-id="900001"><div class="text">Тестовый анекдот для нагрузочного прогона без внешних запросов.</div></div></body></html>"#;
            write_http(socket, 200, "text/html; charset=utf-8", html.as_bytes()).await?;
            continue;
        }

        let method = path
            .split('?')
            .next()
            .unwrap_or(path)
            .rsplit('/')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        match method.as_str() {
            "getme" => {
                let resp = json!({
                    "ok": true,
                    "result": {
                        "id": 999_999,
                        "is_bot": true,
                        "first_name": "LoadBot",
                        "username": "loadtest_bot",
                        "can_join_groups": true,
                        "can_read_all_group_messages": true,
                        "supports_inline_queries": false,
                        "can_connect_to_business": false,
                        "has_main_web_app": false
                    }
                });
                write_json(socket, 200, &resp).await?;
            }
            "getwebhookinfo" => {
                let resp = json!({
                    "ok": true,
                    "result": {"url": "", "has_custom_certificate": false, "pending_update_count": 0}
                });
                write_json(socket, 200, &resp).await?;
            }
            "getchatmember" => {
                let resp = json!({
                    "ok": true,
                    "result": {"status": "administrator", "user": {"id": 10_000, "is_bot": false, "first_name": "Admin"}, "is_anonymous": false}
                });
                write_json(socket, 200, &resp).await?;
            }
            "getupdates" => {
                state.bot_connected.store(true, Ordering::Release);
                let mut batch = Vec::with_capacity(100);
                {
                    let mut q = state.queue.lock().await;
                    while batch.len() < 100 {
                        if let Some(item) = q.pop_front() {
                            batch.push(item);
                        } else {
                            break;
                        }
                    }
                }
                if batch.is_empty() {
                    let _ =
                        tokio::time::timeout(Duration::from_millis(50), state.notify.notified())
                            .await;
                    let mut q = state.queue.lock().await;
                    while batch.len() < 100 {
                        if let Some(item) = q.pop_front() {
                            batch.push(item);
                        } else {
                            break;
                        }
                    }
                }
                if !batch.is_empty() {
                    state
                        .delivered_updates
                        .fetch_add(batch.len() as u64, Ordering::Relaxed);
                }
                let resp = json!({"ok": true, "result": batch});
                write_json(socket, 200, &resp).await?;
            }
            "sendmessage" | "sendsticker" | "sendphoto" | "sendanimation" | "senddocument" => {
                if method == "sendsticker" {
                    state.send_sticker_calls.fetch_add(1, Ordering::Relaxed);
                } else {
                    state.send_message_calls.fetch_add(1, Ordering::Relaxed);
                }
                let every = state.inject_429_every.load(Ordering::Relaxed);
                if every > 0 && method == "sendmessage" {
                    let c = state.send_message_calls.load(Ordering::Relaxed);
                    if c.is_multiple_of(every) {
                        state.injected_429s.fetch_add(1, Ordering::Relaxed);
                        let err = json!({
                            "ok": false,
                            "error_code": 429,
                            "description": "Too Many Requests: retry after 1",
                            "parameters": {"retry_after": 1}
                        });
                        write_json(socket, 429, &err).await?;
                        continue;
                    }
                }
                let (chat_id, reply_id) = extract_chat_and_reply(&body);
                if let (Some(cid), Some(rid)) = (chat_id, reply_id)
                    && let Some(started) = state.pending_cmd_times.lock().await.remove(&(cid, rid))
                {
                    state
                        .reply_latencies_ms
                        .lock()
                        .await
                        .push(started.elapsed().as_millis() as u64);
                }
                let bot_mid = state.next_bot_msg_id.fetch_add(1, Ordering::Relaxed);
                let resp = json!({
                    "ok": true,
                    "result": {
                        "message_id": bot_mid,
                        "date": unix_now(),
                        "chat": {"id": chat_id.unwrap_or(-100_500_001), "type": "supergroup", "title": "Load Chat"},
                        "from": {"id": 999_999, "is_bot": true, "first_name": "LoadBot"},
                        "text": "ok"
                    }
                });
                write_json(socket, 200, &resp).await?;
            }
            _ => {
                let resp = json!({"ok": true, "result": true});
                write_json(socket, 200, &resp).await?;
            }
        }
    }
}

fn extract_chat_and_reply(body: &[u8]) -> (Option<i64>, Option<i32>) {
    if let Ok(v) = serde_json::from_slice::<Value>(body) {
        let chat_id = v.get("chat_id").and_then(|c| {
            c.as_i64()
                .or_else(|| c.as_str().and_then(|s| s.parse().ok()))
        });
        let reply_id = v
            .get("reply_parameters")
            .and_then(|rp| rp.get("message_id"))
            .and_then(Value::as_i64)
            .or_else(|| v.get("reply_to_message_id").and_then(Value::as_i64))
            .map(|id| id as i32);
        return (chat_id, reply_id);
    }
    // Multipart form-data (e.g. sendSticker WebP upload): scan headers for chat_id and reply_parameters.
    let text = String::from_utf8_lossy(body);
    let chat_id = extract_multipart_field(&text, "chat_id").and_then(|s| s.parse::<i64>().ok());
    let reply_id = extract_multipart_field(&text, "reply_parameters")
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| v.get("message_id").and_then(Value::as_i64))
        .map(|id| id as i32);
    (chat_id, reply_id)
}

fn extract_multipart_field(body: &str, name: &str) -> Option<String> {
    let needle = format!("name=\"{name}\"");
    let idx = body.find(&needle)?;
    let rest = &body[idx + needle.len()..];
    let val_start = rest.find("\r\n\r\n")? + 4;
    let after = &rest[val_start..];
    let val_end = after.find("\r\n--").unwrap_or(after.len());
    Some(after[..val_end].trim().to_owned())
}

async fn write_json(socket: &mut TcpStream, status: u16, value: &Value) -> std::io::Result<()> {
    let payload = serde_json::to_vec(value).unwrap();
    write_http(socket, status, "application/json", &payload).await
}

async fn write_http(
    socket: &mut TcpStream,
    status: u16,
    content_type: &str,
    payload: &[u8],
) -> std::io::Result<()> {
    let reason = match status {
        200 => "OK",
        429 => "Too Many Requests",
        _ => "Error",
    };
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: keep-alive\r\n\r\n",
        payload.len()
    );
    socket.write_all(head.as_bytes()).await?;
    socket.write_all(payload).await
}

async fn wait_for_queue_drain(state: &MockState, timeout: Duration) -> bool {
    let started = Instant::now();
    while started.elapsed() < timeout {
        if state.queue_len().await == 0 {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    state.queue_len().await == 0
}

async fn wait_for_in_flight_idle(metrics_addr: &str, timeout: Duration) {
    let started = Instant::now();
    while started.elapsed() < timeout {
        let m = scrape_metrics(metrics_addr).await;
        if m.counter("slovobot_in_flight_tasks") == 0 {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

#[derive(Default)]
struct MetricSnap {
    lines: Vec<(String, u64)>,
}

impl MetricSnap {
    fn counter(&self, name: &str) -> u64 {
        self.lines
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| *v)
            .unwrap_or(0)
    }

    fn sum_prefix(&self, prefix: &str) -> u64 {
        self.lines
            .iter()
            .filter(|(k, _)| k.starts_with(prefix))
            .map(|(_, v)| *v)
            .sum()
    }

    fn histogram_buckets(&self, metric: &str) -> Vec<(f64, u64)> {
        let prefix = format!("{metric}{{le=\"");
        let mut out = Vec::new();
        for (k, v) in &self.lines {
            if let Some(rest) = k.strip_prefix(&prefix)
                && let Some(le_str) = rest.strip_suffix("\"}")
            {
                let le = if le_str == "+Inf" {
                    f64::INFINITY
                } else if let Ok(f) = le_str.parse::<f64>() {
                    f
                } else {
                    continue;
                };
                out.push((le, *v));
            }
        }
        out.sort_by(|a, b| a.0.total_cmp(&b.0));
        out
    }
}

async fn scrape_metrics(addr: &str) -> MetricSnap {
    let Ok(mut stream) = TcpStream::connect(addr).await else {
        return MetricSnap::default();
    };
    let req = format!("GET /metrics HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n");
    if stream.write_all(req.as_bytes()).await.is_err() {
        return MetricSnap::default();
    }
    let mut raw = Vec::new();
    let _ = stream.read_to_end(&mut raw).await;
    let body = String::from_utf8_lossy(&raw);
    let body = body.split_once("\r\n\r\n").map(|(_, b)| b).unwrap_or(&body);
    let mut snap = MetricSnap::default();
    for line in body.lines() {
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        if let Some((k, v)) = line.rsplit_once(' ')
            && let Ok(parsed) = v.trim().parse::<u64>()
        {
            snap.lines.push((k.trim().to_owned(), parsed));
        }
    }
    snap
}

fn histogram_quantile_delta(
    before: &MetricSnap,
    after: &MetricSnap,
    metric: &str,
    q: f64,
) -> Option<f64> {
    let b_before: HashMap<u64, u64> = before
        .histogram_buckets(metric)
        .into_iter()
        .map(|(le, c)| (le.to_bits(), c))
        .collect();
    let buckets: Vec<(f64, u64)> = after
        .histogram_buckets(metric)
        .into_iter()
        .map(|(le, c)| {
            let prev = b_before.get(&le.to_bits()).copied().unwrap_or(0);
            (le, c.saturating_sub(prev))
        })
        .collect();
    let total = buckets.last().map(|(_, c)| *c).unwrap_or(0);
    if total == 0 {
        return None;
    }
    let target = (total as f64) * q;
    let mut prev_le = 0.0;
    let mut prev_count = 0u64;
    for (le, count) in buckets {
        if (count as f64) >= target {
            if le.is_infinite() {
                return Some(prev_le);
            }
            let bucket_count = count.saturating_sub(prev_count).max(1) as f64;
            let frac = (target - prev_count as f64).clamp(0.0, bucket_count) / bucket_count;
            let est = prev_le + (le - prev_le) * frac;
            return Some((est * 10.0).round() / 10.0);
        }
        prev_le = le;
        prev_count = count;
    }
    None
}

fn percentiles(samples: &[u64]) -> (u64, u64, u64, u64) {
    if samples.is_empty() {
        return (0, 0, 0, 0);
    }
    let mut s = samples.to_vec();
    s.sort_unstable();
    let at = |p: f64| -> u64 {
        let idx = ((s.len() as f64 - 1.0) * p).round() as usize;
        s[idx.min(s.len() - 1)]
    };
    (at(0.50), at(0.95), at(0.99), *s.last().unwrap())
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}
