//! Explicit host I/O for reference applications. SQL templates are trusted code.
use std::{
    io::{self, Write},
    process::{Command, Stdio},
};

pub fn input_line() -> Result<String, String> {
    let mut line = String::new();
    if io::stdin()
        .read_line(&mut line)
        .map_err(|e| e.to_string())?
        == 0
    {
        return Err("end of input".into());
    }
    if line.ends_with('\n') {
        line.pop();
    }
    if line.ends_with('\r') {
        line.pop();
    }
    Ok(line)
}

/// Run a trusted SQL script with up to four string parameters. In SQL, use
/// psql's :'p1' form to quote each parameter as a SQL literal.
pub fn postgres(sql: &str, params: &str) -> Result<String, String> {
    let params: Vec<String> =
        serde_json::from_str(params).map_err(|_| "expected JSON string array")?;
    if params.len() > 4 || sql.len() > 65536 || params.iter().any(|p| p.contains('\0')) {
        return Err("invalid PostgreSQL arguments".into());
    }
    let mut cmd = Command::new("psql");
    cmd.args([
        "-X",
        "-qAt",
        "--no-password",
        "--set=ON_ERROR_STOP=1",
        "-f",
        "-",
    ])
    .env("PGCONNECT_TIMEOUT", "3")
    .env("PGOPTIONS", "-c statement_timeout=5000")
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());
    for (i, value) in params.iter().enumerate() {
        cmd.arg(format!("--set=p{}={value}", i + 1));
    }
    let mut child = cmd.spawn().map_err(|_| "cannot start psql")?;
    let mut stdin = child.stdin.take().ok_or("missing psql stdin")?;
    // Drain output while writing so large scripts or server notices cannot
    // deadlock the two pipes.
    let (write, result) = std::thread::scope(|scope| {
        let writer = scope.spawn(move || stdin.write_all(sql.as_bytes()));
        let result = child.wait_with_output();
        (writer.join(), result)
    });
    let result = result.map_err(|_| "cannot wait for psql")?;
    write
        .map_err(|_| "cannot write SQL")?
        .map_err(|_| "cannot write SQL")?;
    if !result.status.success() {
        return Err("PostgreSQL command failed".into());
    }
    String::from_utf8(result.stdout)
        .map(|s| s.trim_end_matches(['\r', '\n']).to_owned())
        .map_err(|_| "PostgreSQL output is not UTF-8".into())
}

/// Parse one RFC 4180-style record. Embedded newlines are deliberately excluded
/// because the streaming interface consumes one physical line at a time.
pub fn csv_field(record: &str, index: i64) -> Result<String, String> {
    if index < 0 {
        return Err("negative CSV field index".into());
    }
    let mut fields = Vec::new();
    let mut field = String::new();
    let mut chars = record.chars().peekable();
    loop {
        if chars.peek() == Some(&'"') {
            chars.next();
            loop {
                match chars.next() {
                    Some('"') if chars.peek() == Some(&'"') => {
                        chars.next();
                        field.push('"');
                    }
                    Some('"') => break,
                    Some(c) => field.push(c),
                    None => return Err("unterminated CSV quote".into()),
                }
            }
        } else {
            while chars.peek().is_some_and(|c| *c != ',') {
                let c = chars.next().unwrap();
                if c == '"' || c == '\r' || c == '\n' {
                    return Err("invalid CSV field".into());
                }
                field.push(c);
            }
        }
        fields.push(std::mem::take(&mut field));
        match chars.next() {
            None => break,
            Some(',') => {}
            _ => return Err("invalid CSV separator".into()),
        }
    }
    fields
        .get(index as usize)
        .cloned()
        .ok_or_else(|| "missing CSV field".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn csv_quotes_and_errors() {
        assert_eq!(csv_field(r#"a,"b,""c""",d"#, 1).unwrap(), "b,\"c\"");
        assert_eq!(csv_field("a,", 1).unwrap(), "");
        assert!(csv_field("\"bad", 0).is_err());
        assert!(csv_field("\"a\"x", 0).is_err());
        assert!(csv_field("a", 2).is_err());
    }
}
