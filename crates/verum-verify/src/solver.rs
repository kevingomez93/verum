//! External solver adapter. Keep all solver process and protocol details here.
use super::{
    Conditions, Obligation, Outcome, Solver,
    logic::{Sort, Term},
};
use std::{
    io::{Read, Write},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

pub struct Z3 {
    pub timeout_ms: u32,
}

fn unknown(reason: impl ToString) -> Outcome {
    Outcome::Unknown(reason.to_string())
}

impl Z3 {
    fn run(&self, script: String, start: Instant) -> Result<String, Outcome> {
        let mut child = Command::new("z3")
            .args(["-in", "-smt2"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| unknown(format!("cannot start Z3: {e}")))?;
        let mut stdin = child.stdin.take().unwrap();
        let stdout = child.stdout.take().unwrap();
        // Keep the watchdog independent of a blocked pipe in either direction.
        let writer = thread::spawn(move || stdin.write_all(script.as_bytes()));
        let reader = thread::spawn(move || {
            let mut text = String::new();
            stdout
                .take(1_048_576)
                .read_to_string(&mut text)
                .map(|_| text)
        });
        let stderr = child.stderr.take().unwrap();
        let errors =
            thread::spawn(move || std::io::copy(&mut stderr.take(1_048_576), &mut std::io::sink()));
        let deadline = Duration::from_millis(u64::from(self.timeout_ms));
        loop {
            if start.elapsed() >= deadline {
                let _ = child.kill();
                let _ = child.wait();
                return Err(Outcome::Timeout);
            }
            match child.try_wait() {
                Ok(Some(status)) if !status.success() => {
                    return Err(unknown(format!("Z3 exited with {status}")));
                }
                Ok(Some(_))
                    if writer.is_finished() && reader.is_finished() && errors.is_finished() =>
                {
                    break;
                }
                Ok(_) => thread::sleep(Duration::from_millis(1)),
                Err(e) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(unknown(e));
                }
            }
        }
        if !matches!(errors.join(), Ok(Ok(0))) {
            return Err(unknown("Z3 reported a diagnostic"));
        }
        writer
            .join()
            .map_err(|_| unknown("Z3 input failure"))?
            .map_err(unknown)?;
        let text = reader
            .join()
            .map_err(|_| unknown("Z3 output failure"))?
            .map_err(unknown)?;
        if text.len() >= 1_048_576 {
            return Err(unknown("excessive solver output"));
        }
        Ok(text)
    }
}

impl Solver for Z3 {
    fn check(&self, c: &Conditions, vc: &Obligation) -> Outcome {
        let start = Instant::now();
        let query = c.query(vc, self.timeout_ms);
        let answer = match self.run(format!("{query}(get-info :reason-unknown)\n"), start) {
            Ok(s) => s,
            Err(e) => return e,
        };
        let mut lines = answer.trim().lines();
        let status = lines.next();
        let reason = lines.next();
        if lines.next().is_some() {
            return unknown("extra solver output");
        }
        match (status, reason) {
            (Some("unsat"), Some("(:reason-unknown \"\")")) => Outcome::Proven,
            (Some("unknown"), Some(r)) if r.contains("timeout") => Outcome::Timeout,
            (Some("unknown"), Some(r)) => unknown(r),
            (Some("sat"), Some("(:reason-unknown \"\")")) => {
                let values = c.values(vc);
                if values.is_empty() {
                    return Outcome::Disproven("counterexample has no inputs".into());
                }
                let names = values
                    .iter()
                    .map(|(_, t)| format!("t{}", t.id))
                    .collect::<Vec<_>>()
                    .join(" ");
                let model = self
                    .run(format!("{query}(get-value ({names}))\n"), start)
                    .ok()
                    .and_then(|s| decode(&s, &values));
                Outcome::Disproven(model.unwrap_or_else(|| "counterexample unavailable".into()))
            }
            _ => unknown("invalid Z3 response"),
        }
    }
}

fn decode(text: &str, values: &[(&str, Term)]) -> Option<String> {
    let mut words = text
        .split(['(', ')', ' ', '\n', '\r', '\t'])
        .filter(|s| !s.is_empty());
    if words.next()? != "sat" {
        return None;
    }
    let mut assignments = vec![];
    for (name, t) in values {
        if words.next()? != format!("t{}", t.id) {
            return None;
        }
        let raw = words.next()?;
        let value = match t.sort {
            Sort::Bool if matches!(raw, "true" | "false") => raw.to_owned(),
            Sort::Bool => return None,
            Sort::Bits(w, signed) => {
                let mut v = if let Some(hex) = raw.strip_prefix("#x") {
                    i128::from_str_radix(hex, 16).ok()?
                } else {
                    i128::from_str_radix(raw.strip_prefix("#b")?, 2).ok()?
                };
                if v >= 1i128 << w {
                    return None;
                }
                if signed && v >= 1i128 << (w - 1) {
                    v -= 1i128 << w;
                }
                v.to_string()
            }
        };
        assignments.push(format!("{name} = {value}"));
    }
    if words.next().is_some() {
        return None;
    }
    // Loop heads and function summaries range over abstract states. A
    // failing model can expose a weak invariant or an incomplete contract.
    let kind = if values.iter().any(|(name, _)| name.contains('@')) {
        "abstract counterexample"
    } else {
        "counterexample"
    };
    Some(format!("{kind}: {}", assignments.join(", ")))
}
