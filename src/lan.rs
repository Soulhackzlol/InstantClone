//! This PC on the local network: the address other devices reach it at.
//! OBS on a second PC or a server needs it for its Server URL, and the
//! lights scan reads the network's other addresses from it.

use std::net::{Ipv4Addr, SocketAddr, UdpSocket};

/// This PC's address on the network it reaches the internet through.
/// Connecting a UDP socket only picks the route: nothing is sent.
pub fn local_ipv4() -> Option<Ipv4Addr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?;
    match socket.local_addr().ok()? {
        SocketAddr::V4(v4) if !v4.ip().is_loopback() && !v4.ip().is_unspecified() => Some(*v4.ip()),
        _ => None,
    }
}
