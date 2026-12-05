//! Cuba's CAD side: the lite SolidCraft engine (`solidcraft-cli`) runs as a child process.
//! `cuba mcp` is one MCP server for the agent: every CAD tool from the engine, plus `fea_simulate`.

use serde_json::{json, Value};
use std::collections::HashSet;
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

/// The CAD engine: $CUBA_CAD, else `solidcraft-cli` beside this executable, else on PATH.
pub fn engine() -> Option<String> {
    if let Ok(p) = std::env::var("CUBA_CAD") {
        return Some(p);
    }
    let beside = std::env::current_exe().ok()?.with_file_name("solidcraft-cli");
    if beside.exists() {
        return beside.to_str().map(String::from);
    }
    let on_path = std::env::var_os("PATH")?;
    std::env::split_paths(&on_path).map(|d| d.join("solidcraft-cli")).find(|p| p.exists()).and_then(|p| p.to_str().map(String::from))
}

pub fn sim_tool() -> Value {
    json!({
        "name": "fea_simulate",
        "description": format!("Cuba simulation: FEA on a part (export it first with the CAD tool file.export_stl). Returns JSON results.\n{}", crate::HELP),
        "inputSchema": crate::schema()
    })
}

pub fn call_sim(args: &Value) -> Value {
    match crate::simulate(args) {
        Ok(v) => json!({"content":[{"type":"text","text": v.to_string()}]}),
        Err(e) => json!({"content":[{"type":"text","text": e}], "isError": true}),
    }
}

/// `cuba cad ...` runs the engine with the same arguments.
pub fn passthrough(args: &[String]) -> i32 {
    let Some(bin) = engine() else {
        eprintln!("cuba: CAD engine not found (build solidcraft-cli lite, put it beside cuba or set CUBA_CAD)");
        return 2;
    };
    Command::new(bin).args(args).status().map(|s| s.code().unwrap_or(1)).unwrap_or(2)
}

/// Unified MCP server. Returns false when no engine is available (caller serves simulation only).
pub fn mcp_proxy() -> bool {
    let Some(bin) = engine() else { return false };
    let Ok(mut child) = Command::new(&bin)
        .args(["mcp", "--headless"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
    else {
        return false;
    };
    let (Some(mut to_child), Some(from_child)) = (child.stdin.take(), child.stdout.take()) else { return false };
    let out = Arc::new(Mutex::new(std::io::stdout()));
    let list_ids: Arc<Mutex<HashSet<String>>> = Arc::default();
    let reader = {
        let (out, list_ids) = (out.clone(), list_ids.clone());
        std::thread::spawn(move || {
            for line in BufReader::new(from_child).lines().map_while(Result::ok) {
                let mut line = line;
                if let Ok(mut v) = serde_json::from_str::<Value>(&line) {
                    let id = v.get("id").map(|i| i.to_string()).unwrap_or_default();
                    if list_ids.lock().map(|mut s| s.remove(&id)).unwrap_or(false) {
                        if let Some(tools) = v.pointer_mut("/result/tools").and_then(Value::as_array_mut) {
                            tools.push(sim_tool());
                            line = v.to_string();
                        }
                    }
                }
                if let Ok(mut o) = out.lock() {
                    let _ = writeln!(o, "{line}");
                    let _ = o.flush();
                }
            }
        })
    };
    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        let req: Value = serde_json::from_str(&line).unwrap_or(Value::Null);
        let method = req.get("method").and_then(Value::as_str).unwrap_or("");
        if method == "tools/call" && req.pointer("/params/name").and_then(Value::as_str) == Some("fea_simulate") {
            let args = req.pointer("/params/arguments").cloned().unwrap_or(json!({}));
            let resp = json!({"jsonrpc":"2.0","id":req.get("id").cloned().unwrap_or(Value::Null),"result":call_sim(&args)});
            if let Ok(mut o) = out.lock() {
                let _ = writeln!(o, "{resp}");
                let _ = o.flush();
            }
            continue;
        }
        if method == "tools/list" {
            if let (Some(id), Ok(mut s)) = (req.get("id"), list_ids.lock()) {
                s.insert(id.to_string());
            }
        }
        if writeln!(to_child, "{line}").and_then(|_| to_child.flush()).is_err() {
            break;
        }
    }
    drop(to_child);
    let _ = child.wait();
    let _ = reader.join();
    true
}
