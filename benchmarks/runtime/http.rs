use std::io::{Read, Write};
use std::net::TcpListener;
fn main() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    println!("{}", listener.local_addr().unwrap());
    for stream in listener.incoming() {
        let mut stream = stream.unwrap();
        let mut buf = [0u8; 8192];
        let n = stream.read(&mut buf).unwrap();
        let request = String::from_utf8_lossy(&buf[..n]);
        let stop = request.starts_with("POST /shutdown ");
        let body = if stop { "{\"stopping\":true}" } else { "{\"ok\":true}" };
        write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nx-service: verum\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", body.len(), body).unwrap();
        if stop { break; }
    }
}
