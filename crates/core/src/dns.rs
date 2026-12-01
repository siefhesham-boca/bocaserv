//! A tiny DNS responder: every name under the site TLD (and the TLD itself) resolves to this machine.
//! The OS is pointed at it for that TLD only (macOS: /etc/resolver/<tld>, Linux: systemd-resolved,
//! Windows: an NRPT rule), so no hosts-file edits.

use std::net::UdpSocket;

use anyhow::Result;

/// Windows' NRPT rules name a DNS server but not a port, so there it listens on the standard port 53
/// (no admin needed to bind it on Windows).
pub const PORT: u16 = if cfg!(windows) { 53 } else { 53535 };

/// Serve forever on 127.0.0.1:`port`.
pub fn serve(tld: &str, port: u16) -> Result<()> {
    let socket = UdpSocket::bind(("127.0.0.1", port))?;
    let mut buf = [0u8; 512];
    loop {
        let Ok((n, from)) = socket.recv_from(&mut buf) else {
            continue;
        };
        if let Some(reply) = answer(&buf[..n], tld) {
            let _ = socket.send_to(&reply, from);
        }
    }
}

const TYPE_A: u16 = 1;
const TYPE_AAAA: u16 = 28;

/// The reply to one DNS query, or None if the packet is not a query we can parse.
/// A queries under `tld` get 127.0.0.1, AAAA get ::1; other types get an empty answer; other names NXDOMAIN.
pub fn answer(query: &[u8], tld: &str) -> Option<Vec<u8>> {
    if query.len() < 12 || query[2] & 0x80 != 0 || u16::from_be_bytes([query[4], query[5]]) != 1 {
        return None;
    }
    // Question: labels, then type and class.
    let mut i = 12;
    let mut labels = Vec::new();
    loop {
        let len = *query.get(i)? as usize;
        i += 1;
        if len == 0 {
            break;
        }
        if len > 63 {
            return None; // compression pointers never appear in a question
        }
        labels.push(String::from_utf8_lossy(query.get(i..i + len)?).to_lowercase());
        i += len;
    }
    let qtype = u16::from_be_bytes([*query.get(i)?, *query.get(i + 1)?]);
    let question_end = i + 4;
    query.get(..question_end)?;

    let ours = labels.last().is_some_and(|l| l == tld);
    let rdata: Option<Vec<u8>> = match (ours, qtype) {
        (true, TYPE_A) => Some(vec![127, 0, 0, 1]),
        (true, TYPE_AAAA) => Some([0u8; 15].iter().copied().chain([1]).collect()),
        _ => None,
    };

    let mut out = Vec::with_capacity(question_end + 32);
    out.extend_from_slice(&query[0..2]); // id
    let rd = query[2] & 0x01;
    out.push(0x84 | rd); // QR, AA, RD copied
    out.push(if ours { 0x80 } else { 0x83 }); // RA; NXDOMAIN if not ours
    out.extend_from_slice(&[0, 1, 0, rdata.is_some() as u8, 0, 0, 0, 0]);
    out.extend_from_slice(&query[12..question_end]);
    if let Some(data) = rdata {
        out.extend_from_slice(&[0xc0, 0x0c]); // name: pointer to the question
        out.extend_from_slice(&qtype.to_be_bytes());
        out.extend_from_slice(&[0, 1, 0, 0, 0, 60]); // class IN, TTL 60
        out.extend_from_slice(&(data.len() as u16).to_be_bytes());
        out.extend_from_slice(&data);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn query(name: &str, qtype: u16) -> Vec<u8> {
        let mut q = vec![0x12, 0x34, 0x01, 0x00, 0, 1, 0, 0, 0, 0, 0, 0];
        for label in name.split('.') {
            q.push(label.len() as u8);
            q.extend_from_slice(label.as_bytes());
        }
        q.push(0);
        q.extend_from_slice(&qtype.to_be_bytes());
        q.extend_from_slice(&[0, 1]);
        q
    }

    #[test]
    fn answers_a_and_aaaa_under_the_tld() {
        let r = answer(&query("shop.Test", TYPE_A), "test").unwrap();
        assert_eq!(&r[0..2], &[0x12, 0x34]);
        assert_eq!(r[3] & 0x0f, 0, "NOERROR");
        assert_eq!(u16::from_be_bytes([r[6], r[7]]), 1, "one answer");
        assert_eq!(&r[r.len() - 4..], &[127, 0, 0, 1]);
        let r = answer(&query("a.b.test", TYPE_AAAA), "test").unwrap();
        assert_eq!(r[r.len() - 1], 1);
        assert_eq!(r[r.len() - 2], 0);
    }

    #[test]
    fn other_names_are_nxdomain_and_other_types_empty() {
        let r = answer(&query("example.com", TYPE_A), "test").unwrap();
        assert_eq!(r[3] & 0x0f, 3);
        assert_eq!(u16::from_be_bytes([r[6], r[7]]), 0);
        let r = answer(&query("shop.test", 15), "test").unwrap();
        assert_eq!(r[3] & 0x0f, 0);
        assert_eq!(u16::from_be_bytes([r[6], r[7]]), 0);
        assert!(answer(&[0; 5], "test").is_none());
    }
}
