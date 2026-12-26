use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

const BINDING_REQUEST: [u8; 2] = [0, 1];
const BINDING_RESPONSE: [u8; 2] = [1, 1];
const COOKIE: [u8; 4] = [0x21, 0x12, 0xa4, 0x42];
const XOR_MAPPED_ADDRESS: [u8; 2] = [0, 0x20];
const HEADER: usize = 20;

/// The question the sportsbook's script has the browser ask a server of the site over UDP.
/// The address in the answer is not the visitor's: the server makes it up, with the time in
/// it, and expects it back in the headers. Without an answer they say that none came, as they
/// do for a browser that cannot reach the server.
///
/// ```no_run
/// # use std::net::UdpSocket;
/// # use solver::{Session, StunQuery};
/// # fn run(server: &str, session: &mut Session) -> std::io::Result<()> {
/// // `server` is `PageLoad::stun_server`, taken before `PageLoad::open`.
/// let socket = UdpSocket::bind("0.0.0.0:0")?;
/// let query = StunQuery::new();
/// socket.send_to(query.request(), server)?;
///
/// let mut response = [0; 512];
/// let length = socket.recv(&mut response)?;
/// if let Some(address) = query.read(&response[..length]) {
///     session.stun_answered(address);
/// }
/// # Ok(())
/// # }
/// ```
///
/// Take the same route as the requests, since the server sees where the query comes from.
#[derive(Debug, Clone)]
pub struct StunQuery {
    request: [u8; HEADER],
}

impl StunQuery {
    pub fn new() -> Self {
        let mut request = [0; HEADER];
        request[..2].copy_from_slice(&BINDING_REQUEST);
        request[4..8].copy_from_slice(&COOKIE);
        request[8..].copy_from_slice(&rand::random::<[u8; 12]>());
        Self { request }
    }

    /// The datagram to send to [`PageLoad::stun_server`](crate::PageLoad::stun_server).
    pub fn request(&self) -> &[u8] {
        &self.request
    }

    /// The address in the datagram received, for [`Session::stun_answered`]. `None` when it
    /// does not answer this query.
    ///
    /// [`Session::stun_answered`]: crate::Session::stun_answered
    pub fn read(&self, response: &[u8]) -> Option<IpAddr> {
        let (header, mut attributes) = response.split_at_checked(HEADER)?;
        if header[..2] != BINDING_RESPONSE || header[4..] != self.request[4..] {
            return None;
        }

        while let Some((head, rest)) = attributes.split_at_checked(4) {
            let length = usize::from(u16::from_be_bytes([head[2], head[3]]));
            if head[..2] == XOR_MAPPED_ADDRESS {
                return self.address(rest.get(..length)?);
            }
            attributes = rest.get(length.next_multiple_of(4)..)?;
        }
        None
    }

    /// Follows two bytes for the family and two for the port, masked with the request's own.
    fn address(&self, value: &[u8]) -> Option<IpAddr> {
        let mut bytes = value.get(4..)?.to_vec();
        for (byte, mask) in bytes.iter_mut().zip(&self.request[4..]) {
            *byte ^= mask;
        }
        if let Ok(address) = <[u8; 4]>::try_from(bytes.as_slice()) {
            return Some(Ipv4Addr::from(address).into());
        }
        let address = <[u8; 16]>::try_from(bytes).ok()?;
        Some(Ipv6Addr::from(address).into())
    }
}

impl Default for StunQuery {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_address_of_its_own_answer() {
        let query = StunQuery::new();
        let address: Ipv6Addr = "2001:db8:1:2:3:4:5:6".parse().unwrap();

        let mut response = query.request().to_vec();
        response[..2].copy_from_slice(&BINDING_RESPONSE);
        response.extend([0x80, 0x22, 0, 1, 7, 0, 0, 0]);
        response.extend([0, 0x20, 0, 20, 0, 2, 0, 0]);
        let masked = address.octets().into_iter().zip(&query.request()[4..]);
        response.extend(masked.map(|(byte, mask)| byte ^ mask));

        assert_eq!(query.read(&response), Some(address.into()));
        assert_eq!(StunQuery::new().read(&response), None);
        assert_eq!(query.read(&response[..40]), None);
        assert_eq!(query.read(&[]), None);
    }
}
