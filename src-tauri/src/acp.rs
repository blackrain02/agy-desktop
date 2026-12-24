use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin};
use tokio::sync::{mpsc, oneshot, Mutex};

#[derive(Debug, Clone)]
pub enum Incoming {
    Notification { method: String, params: Value },
    Request { id: Value, method: String, params: Value },
}

pub struct AcpClient {
    child: Mutex<Child>,
    stdin: Mutex<ChildStdin>,
    pending: Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value, Value>>>>>,
    next_id: AtomicU64,
}

impl AcpClient {
    pub fn new(mut child: Child, incoming_tx: mpsc::UnboundedSender<Incoming>) -> Result<Arc<Self>, String> {
        let stdin = child.stdin.take().ok_or("acp: no stdin")?;
        let stdout = child.stdout.take().ok_or("acp: no stdout")?;
        let stderr = child.stderr.take();
        let pending: Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value, Value>>>>> =
            Arc::new(Mutex::new(HashMap::new()));
        let pending_reader = pending.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let line = line.trim();
                if line.is_empty() {
                    continue;
                }
                let Ok(msg) = serde_json::from_str::<Value>(line) else {
                    continue;
                };
                if let Some(method) = msg.get("method").and_then(Value::as_str) {
                    let params = msg.get("params").cloned().unwrap_or(Value::Null);
                    if let Some(id) = msg.get("id").cloned() {
                        let _ = incoming_tx.send(Incoming::Request {
                            id,
                            method: method.to_string(),
                            params,
                        });
                    } else {
                        let _ = incoming_tx.send(Incoming::Notification {
                            method: method.to_string(),
                            params,
                        });
                    }
                } else if let Some(id) = msg.get("id").and_then(Value::as_u64) {
                    let waiter = pending_reader.lock().await.remove(&id);
                    if let Some(tx) = waiter {
                        let result = if let Some(err) = msg.get("error") {
                            Err(err.clone())
                        } else {
                            Ok(msg.get("result").cloned().unwrap_or(Value::Null))
                        };
                        let _ = tx.send(result);
                    }
                }
            }
            // connection closed: fail all pending requests
            let mut map = pending_reader.lock().await;
            for (_, tx) in map.drain() {
                let _ = tx.send(Err(json!({"message": "acp server closed"})));
            }
        });
        if let Some(stderr) = stderr {
            tokio::spawn(async move {
                let mut lines = BufReader::new(stderr).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    if std::env::var("AGY_DESKTOP_DEBUG").is_ok() {
                        eprintln!("[agy stderr] {line}");
                    }
                }
            });
        }
        Ok(Arc::new(Self {
            child: Mutex::new(child),
            stdin: Mutex::new(stdin),
            pending,
            next_id: AtomicU64::new(1),
        }))
    }

    async fn write_line(&self, value: &Value) -> Result<(), String> {
        let mut text = serde_json::to_string(value).map_err(|e| e.to_string())?;
        text.push('\n');
        let mut stdin = self.stdin.lock().await;
        stdin
            .write_all(text.as_bytes())
            .await
            .map_err(|e| format!("acp write failed: {e}"))?;
        stdin.flush().await.map_err(|e| format!("acp flush failed: {e}"))
    }

    pub async fn request(&self, method: &str, params: Value) -> Result<Value, String> {
        self.request_timeout(method, params, Some(Duration::from_secs(60)))
            .await
    }

    pub async fn request_timeout(
        &self,
        method: &str,
        params: Value,
        timeout: Option<Duration>,
    ) -> Result<Value, String> {
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        let (tx, rx) = oneshot::channel();
        self.pending.lock().await.insert(id, tx);
        let msg = json!({"jsonrpc":"2.0","id":id,"method":method,"params":params});
        if let Err(e) = self.write_line(&msg).await {
            self.pending.lock().await.remove(&id);
            return Err(e);
        }
        let result = match timeout {
            Some(d) => match tokio::time::timeout(d, rx).await {
                Ok(res) => res,
                Err(_) => {
                    self.pending.lock().await.remove(&id);
                    return Err(format!("timeout waiting for {method}"));
                }
            },
            None => rx.await,
        };
        match result {
            Ok(Ok(v)) => Ok(v),
            Ok(Err(err)) => {
                let msg = err
                    .get("message")
                    .and_then(Value::as_str)
                    .unwrap_or("unknown error")
                    .to_string();
                Err(msg)
            }
            Err(_) => Err("acp connection closed".into()),
        }
    }

    pub async fn notify(&self, method: &str, params: Value) -> Result<(), String> {
        let msg = json!({"jsonrpc":"2.0","method":method,"params":params});
        self.write_line(&msg).await
    }

    pub async fn respond(&self, id: Value, result: Value) {
        let msg = json!({"jsonrpc":"2.0","id":id,"result":result});
        let _ = self.write_line(&msg).await;
    }

    pub async fn respond_error(&self, id: Value, code: i64, message: &str) {
        let msg = json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}});
        let _ = self.write_line(&msg).await;
    }

    pub async fn kill(&self) {
        let mut child = self.child.lock().await;
        let _ = child.kill().await;
    }
}
