//! Bounded HTTP/1 transport. Only owned requests cross the runtime queue.
use crate::standard::Output;
use http_body_util::{BodyExt, Full, Limited};
use hyper::{
    HeaderMap, Request, Response,
    body::{Bytes, Incoming},
    header::{HeaderName, HeaderValue},
    server::conn::http1,
    service::service_fn,
};
use hyper_util::rt::TokioIo;
use std::{
    cell::RefCell, collections::BTreeMap, convert::Infallible, io::Write, sync::Arc, time::Duration,
};
use tokio::{
    net::TcpListener,
    runtime::{Builder, Runtime},
    sync::{Semaphore, mpsc, oneshot},
    task::JoinHandle,
    time::timeout,
};

const LIMIT: u32 = 64;
const DEADLINE: Duration = Duration::from_secs(5);
type Reply = Response<Full<Bytes>>;
struct Pending {
    parts: hyper::http::request::Parts,
    text: String,
    params: BTreeMap<String, String>,
    headers: HeaderMap,
    reply: oneshot::Sender<Reply>,
}
struct Server {
    rt: Runtime,
    accept: JoinHandle<()>,
    permits: Arc<Semaphore>,
    queue: mpsc::Receiver<Pending>,
    current: Option<Pending>,
}
thread_local! { static SERVER:RefCell<Option<Server>>=const{RefCell::new(None)}; }

fn error(status: u16) -> Reply {
    Response::builder()
        .status(status)
        .header("content-type", "application/json")
        .body(Full::new(Bytes::from(format!("{{\"error\":{status}}}"))))
        .unwrap()
}
async fn dispatch(req: Request<Incoming>, tx: mpsc::Sender<Pending>) -> Reply {
    let (parts, body) = req.into_parts();
    let Ok(data) = Limited::new(body, 65536).collect().await else {
        return error(413);
    };
    let Ok(text) = String::from_utf8(data.to_bytes().to_vec()) else {
        return error(400);
    };
    let (reply, wait) = oneshot::channel();
    if tx
        .try_send(Pending {
            parts,
            text,
            params: BTreeMap::new(),
            headers: HeaderMap::new(),
            reply,
        })
        .is_err()
    {
        return error(503);
    }
    wait.await.unwrap_or_else(|_| error(503))
}
async fn serve(req: Request<Incoming>, tx: mpsc::Sender<Pending>) -> Result<Reply, Infallible> {
    let method = req.method().to_string();
    let path = req.uri().path().to_string();
    let response = dispatch(req, tx).await;
    let _ = writeln!(
        std::io::stderr().lock(),
        "{}",
        serde_json::json!({"method":method,"path":path,"status":response.status().as_u16()})
    );
    Ok(response)
}

impl Server {
    fn start(addr: &str) -> Result<(Self, String), String> {
        let rt = Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| e.to_string())?;
        let listener = rt
            .block_on(TcpListener::bind(addr))
            .map_err(|e| e.to_string())?;
        let address = listener
            .local_addr()
            .map_err(|e| e.to_string())?
            .to_string();
        let (tx, queue) = mpsc::channel(LIMIT as usize);
        let permits = Arc::new(Semaphore::new(LIMIT as usize));
        let pool = permits.clone();
        let accept = rt.spawn(async move {
            loop {
                let Ok(permit) = pool.clone().acquire_owned().await else {
                    break;
                };
                let Ok((stream, _)) = listener.accept().await else {
                    break;
                };
                let sender = tx.clone();
                tokio::spawn(async move {
                    let _permit = permit;
                    let service = service_fn(move |r| serve(r, sender.clone()));
                    let conn = http1::Builder::new()
                        .keep_alive(false)
                        .max_buf_size(32768)
                        .serve_connection(TokioIo::new(stream), service);
                    let _ = timeout(DEADLINE, conn).await;
                });
            }
        });
        Ok((
            Self {
                rt,
                accept,
                permits,
                queue,
                current: None,
            },
            address,
        ))
    }

    fn stop(mut self) {
        self.accept.abort();
        self.rt.block_on(async {
            let _ = self.accept.await;
            self.queue.close();
            self.current.take();
            while self.queue.try_recv().is_ok() {}
            let _drained = timeout(DEADLINE, self.permits.acquire_many(LIMIT)).await;
        });
    }
    fn next(&mut self) -> Result<Output, String> {
        if self.current.is_some() {
            return Err("respond before advancing".into());
        }
        loop {
            let p = self
                .rt
                .block_on(self.queue.recv())
                .ok_or("listener stopped")?;
            if !p.reply.is_closed() {
                self.current = Some(p);
                return Ok(Output::Number(1));
            }
        }
    }
}
fn route(path: &str, pattern: &str) -> Option<BTreeMap<String, String>> {
    let mut params = BTreeMap::new();
    let mut pieces = path.split('/');
    for p in pattern.split('/') {
        let value = pieces.next()?;
        if let Some(key) = p.strip_prefix(':') {
            if value.is_empty()
                || key.is_empty()
                || params.insert(key.into(), value.into()).is_some()
            {
                return None;
            }
        } else if p != value {
            return None;
        }
    }
    pieces.next().is_none().then_some(params)
}
pub fn apply(name: &str, a: &str, b: &str, n: i64) -> Result<Output, String> {
    use Output::*;
    SERVER.with_borrow_mut(|slot| {
        if name == "http_listen" {
            if slot.is_some() {
                return Err("already listening".into());
            }
            let (s, addr) = Server::start(a)?;
            *slot = Some(s);
            return Ok(Text(addr));
        }
        if name == "http_stop" {
            slot.take().ok_or("no listener")?.stop();
            return Ok(Number(1));
        }
        let s = slot.as_mut().ok_or("no listener")?;
        if name == "http_next" {
            return s.next();
        }
        let p = s.current.as_mut().ok_or("no request")?;
        Ok(match name {
            "http_route" => {
                let matched = route(p.parts.uri.path(), b).filter(|_| p.parts.method.as_str() == a);
                let ok = matched.is_some();
                p.params = matched.unwrap_or_default();
                Number(i64::from(ok))
            }
            "http_param" => Text(p.params.get(a).ok_or("unknown parameter")?.clone()),
            "http_query" => Text(
                p.parts
                    .uri
                    .query()
                    .unwrap_or_default()
                    .split('&')
                    .filter_map(|v| v.split_once('='))
                    .find(|(key, _)| *key == a)
                    .ok_or("unknown query")?
                    .1
                    .into(),
            ),
            "http_header" => Text(
                p.parts
                    .headers
                    .get(a)
                    .ok_or("missing header")?
                    .to_str()
                    .map_err(|_| "invalid header")?
                    .into(),
            ),
            "http_body" => Text(p.text.clone()),
            "http_set_header" => {
                let key =
                    HeaderName::from_bytes(a.as_bytes()).map_err(|_| "invalid header name")?;
                if matches!(
                    key.as_str(),
                    "content-length" | "transfer-encoding" | "connection" | "upgrade"
                ) {
                    return Err("reserved header".into());
                }
                p.headers.insert(
                    key,
                    HeaderValue::from_str(b).map_err(|_| "invalid header value")?,
                );
                Number(1)
            }
            "http_respond" => {
                if !(200..=599).contains(&n) {
                    return Err("invalid response status".into());
                }
                let p = s.current.take().unwrap();
                let mut response = Response::builder()
                    .status(n as u16)
                    .body(Full::new(Bytes::copy_from_slice(a.as_bytes())))
                    .map_err(|e| e.to_string())?;
                *response.headers_mut() = p.headers;
                p.reply.send(response).map_err(|_| "client disconnected")?;
                Number(1)
            }
            _ => return Err("unknown HTTP operation".into()),
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_route_segments() {
        assert_eq!(route("/users/7", "/users/:id").unwrap()["id"], "7");
        for path in ["/users", "/users/", "/users/1/2", "/other/7"] {
            assert!(route(path, "/users/:id").is_none())
        }
        assert!(route("/x/y", "/:i/:i").is_none());
    }
}
