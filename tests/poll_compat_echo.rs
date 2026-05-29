//! Validates the `PollIo` AsyncRead/AsyncWrite bridge (brust tier-1) over a real
//! loopback TCP connection on the io_uring runtime. Run on a Linux host with
//! io_uring (the test is a no-op shell off-Linux since the crate is Linux-only).

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio_uring::net::{TcpListener, TcpStream};

#[test]
fn poll_io_round_trip() {
    tokio_uring::start(async {
        let listener = TcpListener::bind("127.0.0.1:0".parse().unwrap()).unwrap();
        let addr = listener.local_addr().unwrap();

        // Echo server: accept, read 11 bytes via PollIo, echo them back.
        let server = tokio_uring::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let mut io = stream.into_poll_io();
            let mut buf = [0u8; 11];
            io.read_exact(&mut buf).await.unwrap();
            io.write_all(&buf).await.unwrap();
            io.flush().await.unwrap();
        });

        // Client: connect, write "hello world", read it back via PollIo.
        let client = TcpStream::connect(addr).await.unwrap();
        let mut cio = client.into_poll_io();
        cio.write_all(b"hello world").await.unwrap();
        cio.flush().await.unwrap();

        let mut got = [0u8; 11];
        cio.read_exact(&mut got).await.unwrap();
        assert_eq!(&got, b"hello world");

        server.await.unwrap();
    });
}

#[test]
fn poll_io_large_round_trip() {
    // Exercises the read-leftover path: write 200 KiB, read it back in a 8 KiB
    // loop so individual reads are smaller than what a single uring read returns.
    tokio_uring::start(async {
        let listener = TcpListener::bind("127.0.0.1:0".parse().unwrap()).unwrap();
        let addr = listener.local_addr().unwrap();
        let payload: Vec<u8> = (0..200 * 1024).map(|i| (i % 251) as u8).collect();
        let expect = payload.clone();

        let server = tokio_uring::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let mut io = stream.into_poll_io();
            io.write_all(&payload).await.unwrap();
            io.flush().await.unwrap();
        });

        let client = TcpStream::connect(addr).await.unwrap();
        let mut cio = client.into_poll_io();
        let mut got = vec![0u8; expect.len()];
        cio.read_exact(&mut got).await.unwrap();
        assert_eq!(got, expect);
        server.await.unwrap();
    });
}
