//! Encrypted messages over one TCP connection.
use snow::{Builder, TransportState};
use std::{
    io::{Error, ErrorKind, Read, Result, Write},
    net::TcpStream,
    time::Duration,
};

const PROTOCOL: &str = "Noise_NNpsk0_25519_ChaChaPoly_SHA256";
/// What one Noise message can carry, less its 16 byte seal and our "more follows" byte.
const PART: usize = 65535 - 17;
/// Slips with pictures are the largest thing that is sent.
const LARGEST: usize = 16 << 20;
/// Before the secret was proved, nobody gets more memory than this.
const GREETING: usize = 1024;

pub struct Pipe {
    tcp: TcpStream,
    noise: TransportState,
}

fn bad(e: impl std::fmt::Display) -> Error {
    Error::new(ErrorKind::InvalidData, e.to_string())
}

pub fn write_frame(tcp: &mut TcpStream, data: &[u8]) -> Result<()> {
    let mut all = Vec::with_capacity(data.len() + 4);
    all.extend((data.len() as u32).to_be_bytes());
    all.extend(data);
    tcp.write_all(&all)
}

pub fn read_frame(tcp: &mut TcpStream, most: usize) -> Result<Vec<u8>> {
    let mut len = [0; 4];
    tcp.read_exact(&mut len)?;
    let len = u32::from_be_bytes(len) as usize;
    if len > most {
        return Err(bad("too long"));
    }
    let mut data = vec![0; len];
    tcp.read_exact(&mut data)?;
    Ok(data)
}

impl Pipe {
    /// The device's side. `hello` goes along sealed, and the answer comes back.
    pub fn call(mut tcp: TcpStream, name: &str, key: &[u8; 32], hello: &[u8]) -> Result<(Pipe, Vec<u8>)> {
        let mut noise = Builder::new(PROTOCOL.parse().map_err(bad)?).psk(0, key).map_err(bad)?.prologue(name.as_bytes()).map_err(bad)?.build_initiator().map_err(bad)?;
        write_frame(&mut tcp, name.as_bytes())?;
        let mut buf = vec![0; GREETING];
        let n = noise.write_message(hello, &mut buf).map_err(bad)?;
        write_frame(&mut tcp, &buf[..n])?;
        let answer = read_frame(&mut tcp, GREETING)?;
        let n = noise.read_message(&answer, &mut buf).map_err(bad)?;
        buf.truncate(n);
        Ok((Pipe { tcp, noise: noise.into_transport_mode().map_err(bad)? }, buf))
    }

    /// The billing computer's side, after it read the device's name. `answer` replies to the hello.
    pub fn answer(mut tcp: TcpStream, name: &str, key: &[u8; 32], answer: impl FnOnce(&[u8]) -> Vec<u8>) -> Result<Pipe> {
        let mut noise = Builder::new(PROTOCOL.parse().map_err(bad)?).psk(0, key).map_err(bad)?.prologue(name.as_bytes()).map_err(bad)?.build_responder().map_err(bad)?;
        let first = read_frame(&mut tcp, GREETING)?;
        let mut buf = vec![0; GREETING];
        let n = noise.read_message(&first, &mut buf).map_err(bad)?;
        let reply = answer(&buf[..n]);
        let n = noise.write_message(&reply, &mut buf).map_err(bad)?;
        write_frame(&mut tcp, &buf[..n])?;
        Ok(Pipe { tcp, noise: noise.into_transport_mode().map_err(bad)? })
    }

    pub fn patience(&self, wait: Duration) -> Result<()> {
        self.tcp.set_read_timeout(Some(wait))?;
        self.tcp.set_write_timeout(Some(wait))
    }

    pub fn send(&mut self, data: &[u8]) -> Result<()> {
        let mut buf = vec![0; 65535];
        let last = data.len().saturating_sub(1) / PART;
        for i in 0..=last {
            let mut part = vec![(i < last) as u8];
            part.extend(&data[i * PART..data.len().min((i + 1) * PART)]);
            let n = self.noise.write_message(&part, &mut buf).map_err(bad)?;
            write_frame(&mut self.tcp, &buf[..n])?;
        }
        Ok(())
    }

    pub fn receive(&mut self) -> Result<Vec<u8>> {
        let mut all = Vec::new();
        let mut buf = vec![0; 65535];
        loop {
            let frame = read_frame(&mut self.tcp, 65535)?;
            let n = self.noise.read_message(&frame, &mut buf).map_err(bad)?;
            if n == 0 || all.len() + n > LARGEST {
                return Err(bad("wrong size"));
            }
            all.extend(&buf[1..n]);
            if buf[0] == 0 {
                return Ok(all);
            }
        }
    }
}
