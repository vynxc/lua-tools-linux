//! CEF DevTools injection for the Steam store page.
//!
//! Uses the same `Runtime.evaluate` bridge as `CefInjectorService.cs`, with a
//! persistent CDP WebSocket per store tab (as the Windows app does). On Linux
//! Steam exposes the same `/json` endpoint once `.cef-enable-remote-debugging`
//! is present.

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

use crate::config;
use crate::plugin::PluginService;

type WsStream = WebSocketStream<MaybeTlsStream<TcpStream>>;

const POLYFILL_JS: &str = r#"
(function(){
var real=window.Millennium;
var pending={},ready={},reqId=0;
function ltCall(p,m,a){
  var i='_ltr_'+(++reqId);
  pending[i]={method:m,args:a,ts:Date.now()};
  return new Promise(function(rv,rj){
    var mx=100;
    function ck(){
      var r=ready[i];
      if(r!==undefined){delete ready[i];if(r.e){rj(new Error(r.e))}else{rv(r.v)}return}
      if(--mx>0){setTimeout(ck,50)}else{delete pending[i];rv({success:true})}
    }
    ck();
  });
}
if(real&&typeof real.callServerMethod==='function'){
  var realCall=real.callServerMethod.bind(real);
  real.callServerMethod=function(p,m,a){return p==='luatools'?ltCall(p,m,a):realCall(p,m,a)};
  real._pending=pending;
  real._readyResponses=ready;
  window.Millennium=real;
}else{
  window.Millennium={_pending:pending,_readyResponses:ready,callServerMethod:function(p,m,a){return ltCall(p,m,a)}};
}
})();
"#;

#[derive(Clone)]
pub struct CefInjector {
    http: reqwest::Client,
    bridge_base: String,
    bridge: Option<crate::bridge::Bridge>,
}

impl CefInjector {
    pub fn new() -> Self {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .build()
            .expect("http client");
        Self {
            http,
            bridge_base: format!("http://127.0.0.1:{}", config::BRIDGE_PORT),
            bridge: None,
        }
    }

    pub fn with_bridge(bridge: crate::bridge::Bridge) -> Self {
        let mut me = Self::new();
        me.bridge = Some(bridge);
        me
    }

    pub fn spawn_loop(&self) {
        let me = self.clone();
        tokio::spawn(async move {
            me.injection_loop().await;
        });
    }

    fn find_luatools_js() -> Option<PathBuf> {
        let dir = PluginService::frontend_dir();
        [dir.join("public/luatools.js"), dir.join("luatools.js")]
            .into_iter()
            .find(|p| p.exists())
    }

    async fn injection_loop(&self) {
        let mut store_tabs: Vec<(String, String)> = Vec::new();
        let mut connections: HashMap<String, WsStream> = HashMap::new();
        let mut cdp_id: u64 = 0;
        let mut tick: u64 = 0;
        let mut last_js: Option<String> = None;
        let mut last_port = crate::freebooter::cef_debug_port();
        loop {
            if tick % 7 == 0 {
                for port in crate::freebooter::cef_debug_ports() {
                    if port != last_port {
                        connections.clear();
                        store_tabs.clear();
                        last_port = port;
                    }
                    let cdp_list_url = format!("http://127.0.0.1:{port}/json");
                    let Ok(res) = self.http.get(&cdp_list_url).send().await else {
                        continue;
                    };
                    let Ok(list) = res.json::<Vec<Value>>().await else {
                        continue;
                    };
                    let current_js =
                        Self::find_luatools_js().and_then(|path| fs::read_to_string(path).ok());
                    let removed = last_js.is_some() && current_js.is_none();
                    let changed = match (&last_js, &current_js) {
                        (Some(a), Some(b)) => a != b,
                        _ => false,
                    } || removed;
                    if let Some(js) = &current_js {
                        last_js = Some(js.clone());
                    } else {
                        last_js = None;
                    }
                    if changed {
                        // Hot-reload updated/removed plugin frontend on open store tabs.
                        for (_id, ws) in &mut connections {
                            let _ = eval_ws(ws, &mut cdp_id, "location.reload()").await;
                        }
                        connections.clear();
                    }
                    let script = current_js.map(|js| format!("{POLYFILL_JS}\n{js}"));
                    let mut live: Vec<(String, String)> = Vec::new();
                    for tab in &list {
                        let url = tab.get("url").and_then(|v| v.as_str()).unwrap_or("");
                        let ws = tab
                            .get("webSocketDebuggerUrl")
                            .and_then(|v| v.as_str())
                            .unwrap_or("");
                        let id = tab.get("id").and_then(|v| v.as_str()).unwrap_or("");
                        if !url.to_ascii_lowercase().contains("store.steampowered.com")
                            || ws.is_empty()
                            || id.is_empty()
                        {
                            continue;
                        }
                        let Some(script) = &script else {
                            continue;
                        };
                        if ensure_ws(&mut connections, id, ws).await {
                            let ready = eval_ws(
                                connections.get_mut(id).unwrap(),
                                &mut cdp_id,
                                "String(window.__LuaToolsReady === true)",
                            )
                            .await;
                            match ready {
                                Ok(v) if v.trim() == "true" || v.trim() == "\"true\"" => {}
                                Ok(_) => {
                                    if let Some(ws) = connections.get_mut(id) {
                                        let _ = eval_ws(ws, &mut cdp_id, script).await;
                                    }
                                }
                                Err(_) => {
                                    connections.remove(id);
                                }
                            }
                            live.push((id.to_string(), ws.to_string()));
                        }
                    }
                    store_tabs = live;
                    let live_ids: std::collections::HashSet<&str> =
                        store_tabs.iter().map(|(id, _)| id.as_str()).collect();
                    connections.retain(|id, _| live_ids.contains(id.as_str()));
                    break;
                }
            }

            let tabs = store_tabs.clone();
            for (tab_id, ws_url) in tabs {
                if !ensure_ws(&mut connections, &tab_id, &ws_url).await {
                    continue;
                }
                let pending_expr = "JSON.stringify(Object.values(window.Millennium&&window.Millennium._pending||{}).map(function(r){return{m:r.method,a:JSON.stringify(r.args)}}))";
                let text = match connections.get_mut(&tab_id) {
                    Some(ws) => eval_ws(ws, &mut cdp_id, pending_expr).await,
                    None => continue,
                };
                let Ok(text) = text else {
                    connections.remove(&tab_id);
                    continue;
                };
                let Some(json_text) = unquote_cdp_value(&text) else {
                    continue;
                };
                let parsed: Value = match serde_json::from_str(&json_text) {
                    Ok(v) => v,
                    Err(_) => continue,
                };
                let Some(items) = parsed.as_array() else {
                    continue;
                };
                if items.is_empty() {
                    continue;
                }
                let mut responses: Vec<Value> = Vec::new();
                for item in items {
                    let method = item.get("m").and_then(|v| v.as_str()).unwrap_or("");
                    let args_raw = item
                        .get("a")
                        .and_then(|v| v.as_str())
                        .unwrap_or("{}")
                        .to_string();
                    match self.call_backend(method, &args_raw).await {
                        Ok(resp_text) => {
                            let v: Value = serde_json::from_str(&resp_text)
                                .unwrap_or(Value::String(resp_text));
                            responses.push(json!({"v": v}));
                        }
                        Err(e) => responses.push(json!({"e": e})),
                    }
                }
                let resp_json = serde_json::to_string(&responses).unwrap_or_else(|_| "[]".into());
                let response_expr = format!(
                    "(function(r){{var ks=Object.keys(window.Millennium._pending);for(var i=0;i<ks.length&&i<r.length;i++){{var id=ks[i];window.Millennium._readyResponses[id]=r[i];delete window.Millennium._pending[id];}}}})({resp_json});"
                );
                if let Some(ws) = connections.get_mut(&tab_id) {
                    if eval_ws(ws, &mut cdp_id, &response_expr).await.is_err() {
                        connections.remove(&tab_id);
                    }
                }
            }
            tick += 1;
            tokio::time::sleep(Duration::from_millis(150)).await;
        }
    }

    async fn call_backend(&self, method: &str, args_raw: &str) -> Result<String, String> {
        let (verb, template) = match method {
            "HasLuaToolsForApp" => ("GET", "/has/{appid}"),
            "CheckApisForApp" => ("POST", "/check-sources/{appid}"),
            "StartAddViaLuaToolsFromUrl" => ("POST", "/download/{appid}"),
            "GetAddViaLuaToolsStatus" => ("GET", "/download-status/{appid}"),
            "CancelAddViaLuaTools" => ("POST", "/cancel/{appid}"),
            "DeleteLuaToolsForApp" => ("POST", "/remove/{appid}"),
            "StartLuaToolsAdd" => ("POST", "/add/{appid}"),
            "GetLuaToolsAddStatus" => ("GET", "/add-status/{appid}"),
            "PickLuaToolsAddSource" => ("POST", "/add-source/{appid}"),
            "OpenSettings" => ("POST", "/open/settings"),
            "OpenFix" => ("POST", "/open/fix/{appid}"),
            "RestartSteam" => ("POST", "/restart-steam"),
            "OpenExternalUrl" => ("POST", "/open-url"),
            "CheckForUpdatesNow" => ("POST", "/check-updates"),
            "ReadLoadedApps" => ("GET", "/loaded-apps"),
            "DismissLoadedApps" => ("POST", "/loaded-apps"),
            "GetApiList" => ("GET", "/api-list"),
            "GetIconDataUrl" => ("GET", "/icon"),
            "Logger" => ("POST", "/log"),
            _ => return Ok("{\"success\":true}".into()),
        };
        let mut path = template.to_string();
        if let Ok(Value::Object(map)) = serde_json::from_str::<Value>(args_raw) {
            for (k, v) in map {
                let text = match v {
                    Value::String(s) => s,
                    other => other.to_string(),
                };
                let encoded: String = percent_encoding::utf8_percent_encode(
                    &text,
                    percent_encoding::NON_ALPHANUMERIC,
                )
                .to_string();
                path = path.replace(&format!("{{{k}}}"), &encoded);
            }
        }
        if let Some(bridge) = &self.bridge {
            let (_, body) = bridge.handle_backend(verb, &path, args_raw).await;
            return Ok(body);
        }
        let url = format!("{}{}", self.bridge_base, path);
        let req = if verb == "GET" {
            self.http.get(url)
        } else {
            self.http
                .post(url)
                .header("Content-Type", "application/json")
                .body(args_raw.to_string())
        };
        let res = req.send().await.map_err(|e| e.to_string())?;
        res.text().await.map_err(|e| e.to_string())
    }
}

impl Default for CefInjector {
    fn default() -> Self {
        Self::new()
    }
}

async fn ensure_ws(
    connections: &mut HashMap<String, WsStream>,
    tab_id: &str,
    ws_url: &str,
) -> bool {
    if connections.contains_key(tab_id) {
        // A dead connection is evicted by the first failed eval_ws call.
        return true;
    }
    let connect = tokio_tungstenite::connect_async(ws_url);
    match tokio::time::timeout(Duration::from_secs(5), connect).await {
        Ok(Ok((ws, _))) => {
            connections.insert(tab_id.to_string(), ws);
            true
        }
        _ => {
            connections.remove(tab_id);
            false
        }
    }
}

async fn eval_ws(ws: &mut WsStream, next_id: &mut u64, expression: &str) -> Result<String, ()> {
    *next_id += 1;
    let id = *next_id;
    let msg = json!({
        "id": id,
        "method": "Runtime.evaluate",
        "params": { "expression": expression, "returnByValue": true }
    });
    ws.send(Message::Text(msg.to_string().into()))
        .await
        .map_err(|_| ())?;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    loop {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            return Err(());
        }
        let next = tokio::time::timeout(remaining, ws.next())
            .await
            .map_err(|_| ())?;
        let text = match next {
            Some(Ok(Message::Text(text))) => text,
            Some(Ok(Message::Close(_))) | Some(Err(_)) | None => return Err(()),
            Some(Ok(_)) => continue,
        };
        let Ok(v) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        if v.get("id").and_then(|n| n.as_u64()) == Some(id) {
            if let Some(value) = v
                .get("result")
                .and_then(|r| r.get("result"))
                .and_then(|r| r.get("value"))
            {
                return Ok(value
                    .as_str()
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| value.to_string()));
            }
            return Ok(text.to_string());
        }
    }
}

/// CDP `Runtime.evaluate` with `returnByValue` returns the string value
/// already parsed as JSON in the outer envelope. If the JS returned a JSON
/// string via JSON.stringify, this gives us that raw string.
fn unquote_cdp_value(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.starts_with('[') || trimmed.starts_with('{') {
        return Some(trimmed.to_string());
    }
    serde_json::from_str::<String>(trimmed).ok()
}
