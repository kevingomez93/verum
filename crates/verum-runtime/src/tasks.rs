//! A Verum stack owns nested scopes on a single Tokio executor. Tokio jobs
//! never enter Verum and carry only owned text and integers.
use crate::standard::Output;
use std::{cell::RefCell, collections::BTreeMap, time::Duration};
use tokio::{
    runtime::{Builder, Runtime},
    sync::mpsc,
    task::JoinHandle,
};

thread_local! { static STATE:RefCell<State>=RefCell::new(State::default()); }
tokio::task_local! {static LOCAL:String;}
type Job = JoinHandle<Result<String, String>>;
#[derive(Default)]
struct Scope {
    local: String,
    jobs: BTreeMap<i64, Job>,
    channels: BTreeMap<i64, (mpsc::Sender<String>, mpsc::Receiver<String>)>,
}
#[derive(Default)]
struct State {
    rt: Option<Runtime>,
    scopes: Vec<Scope>,
    serial: i64,
}

#[unsafe(no_mangle)]
pub extern "C" fn vr1_async_enter() {
    STATE.with_borrow_mut(|state| state.scopes.push(Scope::default()));
}
#[unsafe(no_mangle)]
pub extern "C" fn vr1_async_leave() {
    STATE.with_borrow_mut(|state| {
        let Some(scope) = state.scopes.pop() else {
            return;
        };
        for job in scope.jobs.into_values() {
            job.abort();
            if let Some(rt) = &state.rt {
                let _ = rt.block_on(job);
            }
        }
        if state.scopes.is_empty() {
            state.rt = None
        }
    });
}

pub fn apply(name: &str, a: &str, n: i64) -> Result<Output, String> {
    STATE.with_borrow_mut(|s| {
        use Output::*;
        let scope = s.scopes.last_mut().ok_or("no asynchronous scope")?;
        if s.rt.is_none() {
            s.rt = Some(
                Builder::new_current_thread()
                    .enable_time()
                    .build()
                    .map_err(|e| e.to_string())?,
            );
        }
        let rt = s.rt.as_ref().unwrap();
        let mut next = || {
            s.serial = s.serial.checked_add(1).ok_or("task ID limit")?;
            Ok::<_, String>(s.serial)
        };
        let spawn = |future| rt.spawn(LOCAL.scope(scope.local.clone(), future));
        match name {
            "async_set" => {
                scope.local = a.into();
                Ok(Number(1))
            }
            "async_get" => Ok(Text(scope.local.clone())),
            "async_channel" => {
                let id = next()?;
                scope.channels.insert(id, mpsc::channel(32));
                Ok(Number(id))
            }
            "async_send" => {
                let (sender, _) = scope.channels.get(&n).ok_or("unknown channel")?;
                let sender = sender.clone();
                let text = a.to_owned();
                let id = next()?;
                scope.jobs.insert(
                    id,
                    rt.spawn(async move {
                        sender.try_send(text).map_err(|e| e.to_string())?;
                        Ok(String::new())
                    }),
                );
                Ok(Number(id))
            }
            "async_receive" => {
                let (_, receiver) = scope.channels.get_mut(&n).ok_or("unknown channel")?;
                rt.block_on(async {
                    tokio::time::timeout(Duration::from_secs(5), receiver.recv())
                        .await
                        .map_err(|_| "receive timeout")?
                        .map(Text)
                        .ok_or_else(|| "closed channel".into())
                })
            }
            "async_read" => {
                let id = next()?;
                let path = a.to_owned();
                scope.jobs.insert(
                    id,
                    rt.spawn(async move {
                        tokio::fs::read_to_string(path)
                            .await
                            .map_err(|e| e.to_string())
                    }),
                );
                Ok(Number(id))
            }
            "async_after" => {
                if !(0..=86_400_000).contains(&n) {
                    return Err("timer outside 0..86400000 ms".into());
                }
                let id = next()?;
                scope.jobs.insert(
                    id,
                    spawn(async move {
                        tokio::time::sleep(Duration::from_millis(n as u64)).await;
                        Ok(LOCAL.with(Clone::clone))
                    }),
                );
                Ok(Number(id))
            }
            "async_cancel" | "async_join" => {
                let job = scope.jobs.remove(&n).ok_or("unknown task")?;
                if name == "async_cancel" {
                    job.abort();
                    let _ = rt.block_on(job);
                    Ok(Number(1))
                } else {
                    rt.block_on(job).map_err(|e| e.to_string())?.map(Text)
                }
            }
            _ => Err("unknown asynchronous primitive".into()),
        }
    })
}
