//! Lets an AI app edit videos. `edithelp mcp` speaks the Model Context Protocol: one JSON message
//! per line on standard input and output. This file is the conversation; `tools` is what can be done.
//!
//! Two kinds of client exist. Since revision 2026-07-28 every request carries its own version;
//! older clients shake hands with `initialize` first. Both are answered.

mod tools;

use serde_json::{Value, json};
use std::collections::HashSet;
use std::io::{BufRead, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::SeqCst};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tools::{Reply, Tools};

const NEW: &str = "2026-07-28";
/// Versions that begin with a handshake, newest first.
const OLD: &[&str] = &["2025-11-25", "2025-06-18", "2024-11-05"];
/// Some AI apps give up on an answer after a minute, so slower work is collected with this tool.
const WAIT: &str = "wait_for_work";

const GUIDE: &str = "Edithelp makes videos for Reels, TikTok, Shorts and YouTube. \
Usual order: find_files and look_at_file to see what there is, create_video, add_media, edit, look to check the result, export_video. \
Times are seconds in the finished video unless a tool says they are in the source file; cutting changes the times of everything after it, and each edit answers with what changed. \
Every edit is saved at once, can be undone with undo, and shows up in the Edithelp app if the person has it open. The original files are never changed. \
You can see the video with look but can't hear it: find_talking says when somebody speaks, not what they say, so ask for the words rather than inventing captions.";

pub fn run() {
    serve(std::io::stdin().lock(), std::io::stdout(), crate::app::data_dir(), Duration::from_secs(45));
}

/// Answer until the input ends. No answer takes much longer than `patience`.
pub fn serve(mut input: impl BufRead, output: impl Write + Send + 'static, data: PathBuf, patience: Duration) {
    let desk = Arc::new(Desk { out: Mutex::new(Box::new(output)), state: Mutex::default(), change: Condvar::new(), progress: Arc::default(), stop: Arc::default(), closing: AtomicBool::new(false), patience });
    let (work, todo) = channel::<Work>();
    let worker = {
        let desk = desk.clone();
        std::thread::spawn(move || {
            let mut tools = Tools::new(data.clone(), desk.progress.clone(), desk.stop.clone());
            for w in todo {
                {
                    // Under the lock, so that a stop or a cancel comes wholly before or after this.
                    let mut s = lock(&desk.state);
                    // Cancelled or stopped before its turn.
                    if !s.tickets.iter().any(|t| t.no == w.no && t.done.is_none()) { continue; }
                    s.running = w.no;
                    desk.progress.store(0, SeqCst);
                    desk.stop.store(desk.closing.load(SeqCst), SeqCst);
                }
                let reply = catch_unwind(AssertUnwindSafe(|| tools.call(&w.name, &w.args))).unwrap_or_else(|_| {
                    tools = Tools::new(data.clone(), desk.progress.clone(), desk.stop.clone());
                    Reply::error("Something went wrong inside Edithelp. Check the video with get_video, then try another way.")
                });
                let mut s = lock(&desk.state);
                s.running = 0;
                if let Some(t) = s.tickets.iter_mut().find(|t| t.no == w.no) { t.done = Some(reply); }
                drop(s);
                desk.change.notify_all();
            }
        })
    };

    let mut answering = Vec::new();
    let mut line = Vec::new();
    loop {
        line.clear();
        if !input.read_until(b'\n', &mut line).is_ok_and(|n| n > 0) { break; }
        if line.trim_ascii().is_empty() { continue; }
        match serde_json::from_slice::<Value>(&line) {
            Ok(m) => answering.extend(desk.hear(&m, &work)),
            Err(_) => desk.send(&problem(&Value::Null, -32700, "That isn't JSON.", None)),
        }
        answering.retain(|a| !a.is_finished());
    }

    // The AI app has gone. Quick things finish, long ones stop and tidy up after themselves.
    {
        let _s = lock(&desk.state);
        desk.closing.store(true, SeqCst);
        desk.stop.store(true, SeqCst);
    }
    drop(work);
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(3) && !(worker.is_finished() && answering.iter().all(|a| a.is_finished())) { std::thread::sleep(Duration::from_millis(5)); }
}

struct Work { no: u64, name: String, args: Value }

/// Something asked for. It stays until its answer has been given.
struct Ticket {
    no: u64,
    name: String,
    done: Option<Reply>,
    /// The request was told "still working", so the answer is waiting to be collected.
    left: bool,
}

#[derive(Default)]
struct State {
    tickets: Vec<Ticket>,
    last: u64,
    /// The ticket being worked on, or 0.
    running: u64,
    /// Requests that still expect an answer. Cancelled ones leave early.
    open: HashSet<String>,
}

struct Desk {
    out: Mutex<Box<dyn Write + Send>>,
    state: Mutex<State>,
    change: Condvar,
    /// Of the work going on now, in thousandths.
    progress: Arc<AtomicU32>,
    stop: Arc<AtomicBool>,
    closing: AtomicBool,
    patience: Duration,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> { m.lock().unwrap_or_else(|e| e.into_inner()) }

fn problem(id: &Value, code: i64, message: &str, data: Option<Value>) -> Value {
    let mut e = json!({"code": code, "message": message});
    if let Some(d) = data { e["data"] = d; }
    json!({"jsonrpc": "2.0", "id": id, "error": e})
}

fn me() -> Value { json!({"name": "edithelp", "title": "Edithelp", "version": crate::update::VERSION}) }

/// A finished answer, with what the newer version adds to each.
fn answer(id: &Value, mut result: Value, new: bool) -> Value {
    if new {
        result["resultType"] = "complete".into();
        result["_meta"] = json!({"io.modelcontextprotocol/serverInfo": me()});
    }
    json!({"jsonrpc": "2.0", "id": id, "result": result})
}

impl Desk {
    fn send(&self, m: &Value) {
        let mut out = lock(&self.out);
        // If nobody is reading any more, the input ends too, and that is where it is noticed.
        let _ = writeln!(out, "{m}").and_then(|()| out.flush());
    }

    /// Deal with one message. Work gets a thread that waits for it, so messages are always read.
    fn hear(self: &Arc<Self>, m: &Value, work: &Sender<Work>) -> Option<std::thread::JoinHandle<()>> {
        let (method, params) = (m["method"].as_str(), &m["params"]);
        let id = match m.get("id") {
            Some(id) if id.is_string() || id.is_number() => id.clone(),
            None if method.is_some() => {
                if method == Some("notifications/cancelled") { self.cancel(&params["requestId"]); }
                return None;
            }
            _ => { self.send(&problem(&Value::Null, -32600, "That isn't a request.", None)); return None; }
        };
        let Some(method) = method else { self.send(&problem(&id, -32600, "That isn't a request.", None)); return None };

        let version = &params["_meta"]["io.modelcontextprotocol/protocolVersion"];
        let new = !version.is_null();
        if new && version != NEW {
            self.send(&problem(&id, -32022, "Unsupported protocol version", Some(json!({"supported": [NEW], "requested": version}))));
            return None;
        }
        if (new && !params["_meta"]["io.modelcontextprotocol/clientCapabilities"].is_object()) || (!new && method == "server/discover") {
            self.send(&problem(&id, -32602, "The request's _meta must have protocolVersion and clientCapabilities.", None));
            return None;
        }

        // Nothing here changes while it runs, so it may be kept for a while.
        let keep = |mut v: Value| { if new { v["ttlMs"] = 3_600_000.into(); v["cacheScope"] = "public".into(); } v };
        let result = match method {
            "initialize" if !new => {
                let asked = params["protocolVersion"].as_str().unwrap_or_default();
                let v = OLD.iter().find(|v| **v == asked).unwrap_or(&OLD[0]);
                json!({"protocolVersion": v, "capabilities": {"tools": {}}, "serverInfo": me(), "instructions": GUIDE})
            }
            "ping" if !new => json!({}),
            "server/discover" => keep(json!({"supportedVersions": [NEW], "capabilities": {"tools": {}}, "instructions": GUIDE})),
            "tools/list" => keep(json!({"tools": tools::list()})),
            "tools/call" => return self.start(id, params, new, work),
            _ => { self.send(&problem(&id, -32601, "Method not found", None)); return None; }
        };
        self.send(&answer(&id, result, new));
        None
    }

    fn cancel(&self, id: &Value) {
        let mut s = lock(&self.state);
        if s.open.remove(&id.to_string()) { drop(s); self.change.notify_all(); }
    }

    fn start(self: &Arc<Self>, id: Value, params: &Value, new: bool, work: &Sender<Work>) -> Option<std::thread::JoinHandle<()>> {
        let name = params["name"].as_str().unwrap_or_default().to_owned();
        if !tools::list().iter().any(|t| t["name"] == *name) {
            self.send(&problem(&id, -32602, &format!("Unknown tool: {name}"), None));
            return None;
        }
        let args = if params["arguments"].is_null() { json!({}) } else { params["arguments"].clone() };
        let token = params["_meta"]["progressToken"].clone();
        let mut s = lock(&self.state);
        s.open.insert(id.to_string());
        // Done here, not on the thread, so work happens in the order it was asked for.
        let no = (name != WAIT).then(|| {
            s.last += 1;
            let no = s.last;
            s.tickets.push(Ticket { no, name: name.clone(), done: None, left: false });
            let _ = work.send(Work { no, name, args: args.clone() });
            no
        });
        drop(s);
        let desk = self.clone();
        Some(std::thread::spawn(move || {
            let reply = match no { Some(no) => desk.await_one(no, &id, &token), None => desk.await_left(&args, &id, &token) };
            // Nothing may be said about a request that was cancelled.
            let wanted = lock(&desk.state).open.remove(&id.to_string());
            if let Some(r) = reply && wanted { desk.send(&answer(&id, r.json(), new)); }
        }))
    }

    /// Wait until `ready` gives something, the time is up (`late`), or the request is cancelled.
    fn wait_for<R>(&self, id: &Value, token: &Value, mut ready: impl FnMut(&mut State) -> Option<R>, late: impl FnOnce(&mut State) -> R, gone: impl FnOnce(&mut State)) -> Option<R> {
        let (began, key) = (Instant::now(), id.to_string());
        let mut told = 0;
        let mut s = lock(&self.state);
        loop {
            if let Some(r) = ready(&mut s) { return Some(r); }
            if !s.open.contains(&key) { gone(&mut s); return None; }
            let left = self.patience.saturating_sub(began.elapsed());
            if left.is_zero() { return Some(late(&mut s)); }
            // Some AI apps wait longer when they hear that something is happening.
            let secs = began.elapsed().as_secs();
            if !token.is_null() && secs >= told + 2 {
                told = secs;
                drop(s);
                self.send(&json!({"jsonrpc": "2.0", "method": "notifications/progress", "params": {"progressToken": token, "progress": secs, "message": self.so_far()}}));
                s = lock(&self.state);
                continue;
            }
            s = self.change.wait_timeout(s, left.min(Duration::from_millis(500))).unwrap_or_else(|e| e.into_inner()).0;
        }
    }

    fn so_far(&self) -> String {
        match self.progress.load(SeqCst) / 10 { 0 => "Working".into(), p => format!("{p}% done") }
    }

    fn await_one(&self, no: u64, id: &Value, token: &Value) -> Option<Reply> {
        self.wait_for(id, token,
            |s| {
                let i = s.tickets.iter().position(|t| t.no == no && t.done.is_some())?;
                s.tickets.remove(i).done
            },
            |s| {
                if let Some(t) = s.tickets.iter_mut().find(|t| t.no == no) { t.left = true; }
                Reply::text(format!("Still working on this ({}). It carries on by itself. Call {WAIT} to get the result; don't ask for the same thing again.", self.so_far()))
            },
            |s| {
                // One further back in the line is simply never begun.
                if s.running == no { self.stop.store(true, SeqCst); }
                s.tickets.retain(|t| t.no != no);
            })
    }

    /// Collect what earlier requests stopped waiting for.
    fn await_left(&self, args: &Value, id: &Value, token: &Value) -> Option<Reply> {
        {
            let mut s = lock(&self.state);
            if !s.tickets.iter().any(|t| t.left) { return Some(Reply::text("Nothing is being worked on.")); }
            if args["stop"] == true {
                // Everything waiting to be collected, and nothing that was asked for since.
                let running = s.running;
                for t in s.tickets.iter_mut().filter(|t| t.left && t.done.is_none()) {
                    if t.no == running { self.stop.store(true, SeqCst); } else { t.done = Some(Reply::error("Stopped.")); }
                }
            }
        }
        self.wait_for(id, token,
            |s| {
                if s.tickets.iter().any(|t| t.left && t.done.is_none()) { return None; }
                let mut all = Reply::text("");
                all.content.clear();
                for t in s.tickets.extract_if(.., |t| t.left) {
                    let r = t.done.expect("checked");
                    all.content.push(json!({"type": "text", "text": format!("{}:", t.name)}));
                    all.content.extend(r.content);
                    all.error |= r.error;
                }
                Some(all)
            },
            |_| Reply::text(format!("Still working ({}). Call {WAIT} again.", self.so_far())),
            |_| {})
    }
}
