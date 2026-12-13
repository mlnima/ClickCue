use crate::{agent_session::Session, operations::Op, state::Shared};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};

pub(super) fn schema(props: Value, required: &[&str]) -> Value {
    json!({"type":"object","properties":props,"required":required,"additionalProperties":false})
}
fn operation() -> Value {
    let num = json!({"type":"integer"});
    let string = json!({"type":"string","maxLength":4096});
    let coord = json!({"type":"integer","minimum":0,"maximum":1000});
    let point = schema(json!({"x":coord,"y":coord}), &["x", "y"]);
    let time = json!({"type":"integer","minimum":0,"maximum":60000});
    let variants = [
        ("click", json!({"point":point})),
        ("move", json!({"point":point})),
        ("hold", json!({"point":point,"ms":time})),
        ("drag", json!({"from":point,"to":point,"ms":time})),
        ("key", json!({"key":string,"ms":time})),
        ("relative", json!({"dx":num,"dy":num})),
        ("scroll", json!({"point":point,"dy":num})),
        ("fill", json!({"point":point,"text":string})),
        ("navigate", json!({"url":string})),
        ("select", json!({"point":point,"value":string})),
        ("read", json!({})),
    ];
    let choices: Vec<_> = variants
        .into_iter()
        .map(|(name, mut props)| {
            props["type"] = json!({"const":name});
            let keys: Vec<_> = props
                .as_object()
                .unwrap()
                .keys()
                .map(String::as_str)
                .collect();
            schema(props.clone(), &keys)
        })
        .collect();
    json!({"oneOf":choices})
}
fn tools() -> Value {
    let mut items = vec![
        (
            "clickcue_observe",
            "Observe the task area selected in ClickCue. Returns a screenshot and metadata.",
            schema(json!({}), &[]),
        ),
        (
            "clickcue_act",
            "Act on the last observation. Points use 0–1000 across the selected area.",
            schema(json!({"action":operation()}), &["action"]),
        ),
        (
            "clickcue_run_agent",
            "Start a scoped decision-model task. Poll clickcue_status for the result.",
            schema(
                json!({"prompt":{"type":"string","minLength":1,"maxLength":16000}}),
                &["prompt"],
            ),
        ),
        (
            "clickcue_status",
            "Read job status, decisions, activity, workflow matches, timings and events.",
            schema(json!({"after":{"type":"integer","minimum":0}}), &[]),
        ),
        (
            "clickcue_decision_details",
            "Read the decision trace or request model questions by run and step number.",
            schema(
                json!({"run":{"type":"integer","minimum":0},
                "step":{"type":"integer","minimum":1},"after":{"type":"integer","minimum":0}}),
                &[],
            ),
        ),
        (
            "clickcue_run_tool",
            "Start a configured tool. Global input requires All displays. Replay uses saved scope.",
            schema(
                json!({"tool":{"enum":["click","key","replay","decisionReplay"]}}),
                &["tool"],
            ),
        ),
        (
            "clickcue_stop",
            "Stop the active operation and release held controls.",
            schema(json!({}), &[]),
        ),
    ];
    items.extend(crate::workflow_protocol::tools());
    json!({"tools":items.into_iter().map(|(n,d,s)|json!({"name":n,"description":d,
        "inputSchema":s})).collect::<Vec<_>>()})
}
fn call(state: &Shared, name: &str, a: &Value) -> Result<Value> {
    if name.starts_with("clickcue_workflow_") {
        return crate::workflow_protocol::call(state, name, a);
    }
    if name == "clickcue_decision_details" {
        let trace = state.trace.lock();
        return Ok(content(if a.get("step").is_some() {
            ensure!(a["run"].is_u64(), "Supply the run ID");
            trace.questions(a)
        } else {
            trace.chat(a)
        }));
    }
    if name == "clickcue_run_tool" {
        let tool = a["tool"].as_str().context("Choose a tool")?;
        state.start_remote_tool(tool)?;
        return Ok(content(json!({"started":tool})));
    }
    let control =
        (name != "clickcue_stop" && name != "clickcue_status").then(|| state.control.lock());
    if control.is_some() {
        ensure!(
            state
                .bindings_ready
                .load(std::sync::atomic::Ordering::SeqCst),
            "Set a working emergency shortcut in ClickCue"
        );
    }
    let s = state.settings.lock().clone();
    let value = match name {
        "clickcue_status" => {
            let after = a["after"].as_u64().unwrap_or(0);
            let decisions = json!(state.trace.lock().after(after));
            let status = state.jobs.status.lock().clone();
            let activity = state.jobs.activity.lock().recent();
            let ready = state
                .bindings_ready
                .load(std::sync::atomic::Ordering::SeqCst);
            json!({"status":status,"decisions":decisions,"target":s.scope,
                "shortcutsReady":ready,"activity":activity,"workflow":*state.workflow.lock()})
        }
        "clickcue_stop" => {
            state.stop();
            json!({"stopping":true})
        }
        "clickcue_run_agent" => {
            let prompt = a["prompt"].as_str().context("Missing prompt")?.to_owned();
            ensure!(
                !prompt.trim().is_empty() && prompt.len() <= 16000,
                "Enter a task of up to 16000 bytes"
            );
            ensure!(s.scope.is_some(), "Select a task area in ClickCue");
            state.work("agent", move |state, t| {
                crate::agent::run(state, s, prompt, Default::default(), t)
            })?;
            json!({"started":true})
        }
        "clickcue_observe" | "clickcue_act" => {
            ensure!(s.scope.is_some(), "Select a task area in ClickCue");
            let token = state.jobs.begin("mcp")?;
            drop(control);
            let result = (|| -> Result<Value> {
                let mut remote = state.remote.lock();
                if name == "clickcue_observe" {
                    if remote.is_none() {
                        *remote = Some(Session::open(state, &s, &token)?);
                    }
                    state.remote_view.lock().take();
                    let mut obs = remote.as_mut().unwrap().observe_manual(&token)?;
                    token.check()?;
                    let out = json!({"content":[{"type":"text","text":obs.data.to_string()},
                        {"type":"image","data":obs.image,"mimeType":"image/jpeg"}]});
                    obs.image = String::new();
                    token.dispatch(|| {
                        *state.remote_view.lock() = Some(obs);
                        Ok(())
                    })?;
                    Ok(out)
                } else {
                    let op: Op = serde_json::from_value(a["action"].clone())?;
                    let view = state
                        .remote_view
                        .lock()
                        .take()
                        .context("Observe the target before each action")?;
                    let session = remote
                        .as_mut()
                        .context("Task area changed. Observe it again")?;
                    if let Some(now) = session.browser_controls()? {
                        ensure!(
                            now["url"] == view.data["url"]
                                && now["targets"] == view.data["targets"],
                            "Browser controls changed. Observe again"
                        );
                    }
                    let result = session.act(&op, &view, &token)?;
                    state
                        .jobs
                        .record_action(&crate::activity::operation_label(&op));
                    Ok(content(result))
                }
            })();
            if result.is_err() || token.check().is_err() {
                state.remote.lock().take();
                state.remote_view.lock().take();
            }
            state.jobs.finish(
                result
                    .as_ref()
                    .map(|_| ())
                    .map_err(|e| anyhow::anyhow!("{e}")),
            );
            return result;
        }
        _ => bail!("Unknown ClickCue tool"),
    };
    Ok(content(value))
}
pub(super) fn content(v: Value) -> Value {
    json!({"content":[{"type":"text","text":v.to_string()}]})
}
pub fn dispatch(state: &Shared, req: Value) -> Option<Value> {
    let id = req.get("id").cloned().unwrap_or(Value::Null);
    let fail =
        |code: i64, msg: &str| json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":msg}});
    if req["jsonrpc"] != "2.0" || !req["method"].is_string() {
        return Some(fail(-32600, "Invalid request"));
    }
    req.get("id")?;
    let result = match req["method"].as_str()? {
        "initialize" => {
            let requested = req["params"]["protocolVersion"].as_str().unwrap_or("");
            let version = match requested {
                "2025-03-26" | "2025-06-18" => requested,
                _ => "2025-11-25",
            };
            json!({"protocolVersion":version,"capabilities":{"tools":{}},
                "serverInfo":{"name":"ClickCue","version":env!("CARGO_PKG_VERSION")}})
        }
        "ping" => json!({}),
        "tools/list" => tools(),
        "tools/call" => {
            let p = &req["params"];
            let Some(name) = p["name"].as_str() else {
                return Some(fail(-32602, "Missing tool name"));
            };
            call(state, name, &p["arguments"]).unwrap_or_else(
                |e| json!({"isError":true,"content":[{"type":"text","text":format!("{e:#}")}]}),
            )
        }
        _ => return Some(fail(-32601, "Method not found")),
    };
    Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
}
