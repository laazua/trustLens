use crate::core::{CoreError, TargetAddr};
use crate::identity::{AuthError, Authenticator};
use std::net::SocketAddr;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

const VER_SOCKS5: u8 = 0x05;
const METHOD_USERPASS: u8 = 0x02;
const METHOD_NO_ACCEPTABLE: u8 = 0xFF;
const CMD_CONNECT: u8 = 0x01;
const ATYP_IPV4: u8 = 0x01;
const ATYP_DOMAIN: u8 = 0x03;
const ATYP_IPV6: u8 = 0x04;
const REP_SUCCESS: u8 = 0x00;
pub const REP_GENERAL_FAILURE: u8 = 0x01;
pub const REP_NOT_ALLOWED: u8 = 0x02;
const REP_CMD_NOT_SUPPORTED: u8 = 0x07;
const REP_ADDR_NOT_SUPPORTED: u8 = 0x08;

#[derive(Debug, thiserror::Error)]
pub enum ProxyError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("协议错误: {0}")]
    Protocol(String),
    #[error("认证失败")]
    Auth(#[from] AuthError),
    #[error("目标地址无效: {0}")]
    Target(#[from] CoreError),
    #[error("不支持的命令")]
    UnsupportedCommand,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct ConnectRequest {
    pub subject_username: String,
    pub target: TargetAddr,
}

pub async fn handshake_and_auth(
    stream: &mut TcpStream,
    authenticator: &Authenticator,
) -> Result<String, ProxyError> {
    let mut header = [0_u8; 2];
    stream.read_exact(&mut header).await?;
    if header[0] != VER_SOCKS5 {
        return Err(ProxyError::Protocol("仅支持 SOCKS5".to_string()));
    }
    let nmethods = header[1] as usize;
    if nmethods == 0 {
        return Err(ProxyError::Protocol("nmethods 为空".to_string()));
    }
    let mut methods = vec![0_u8; nmethods];
    stream.read_exact(&mut methods).await?;

    if !methods.contains(&METHOD_USERPASS) {
        stream
            .write_all(&[VER_SOCKS5, METHOD_NO_ACCEPTABLE])
            .await?;
        return Err(ProxyError::Protocol(
            "客户端不支持用户名密码认证".to_string(),
        ));
    }
    stream.write_all(&[VER_SOCKS5, METHOD_USERPASS]).await?;

    let mut ver = [0_u8; 1];
    stream.read_exact(&mut ver).await?;
    if ver[0] != 0x01 {
        return Err(ProxyError::Protocol("subnegotiation 版本错误".to_string()));
    }
    let mut ulen = [0_u8; 1];
    stream.read_exact(&mut ulen).await?;
    let mut uname = vec![0_u8; ulen[0] as usize];
    stream.read_exact(&mut uname).await?;
    let mut plen = [0_u8; 1];
    stream.read_exact(&mut plen).await?;
    let mut passwd = vec![0_u8; plen[0] as usize];
    stream.read_exact(&mut passwd).await?;

    let username = String::from_utf8(uname)
        .map_err(|_| ProxyError::Protocol("用户名不是 UTF-8".to_string()))?;
    let password = String::from_utf8(passwd)
        .map_err(|_| ProxyError::Protocol("密码不是 UTF-8".to_string()))?;

    match authenticator.authenticate(&username, &password) {
        Ok(_) => {
            stream.write_all(&[0x01, 0x00]).await?;
            Ok(username)
        }
        Err(e) => {
            let _ = stream.write_all(&[0x01, 0x01]).await;
            Err(ProxyError::Auth(e))
        }
    }
}

pub async fn read_connect_request(stream: &mut TcpStream) -> Result<TargetAddr, ProxyError> {
    let mut head = [0_u8; 4];
    stream.read_exact(&mut head).await?;
    if head[0] != VER_SOCKS5 {
        return Err(ProxyError::Protocol("请求版本错误".to_string()));
    }
    if head[1] != CMD_CONNECT {
        write_reply(stream, REP_CMD_NOT_SUPPORTED).await?;
        return Err(ProxyError::UnsupportedCommand);
    }
    let atyp = head[3];
    let target = match atyp {
        ATYP_IPV4 => {
            let mut buf = [0_u8; 4];
            stream.read_exact(&mut buf).await?;
            let mut port = [0_u8; 2];
            stream.read_exact(&mut port).await?;
            let addr = SocketAddr::from((buf, u16::from_be_bytes(port)));
            TargetAddr::ip(addr)?
        }
        ATYP_DOMAIN => {
            let mut len = [0_u8; 1];
            stream.read_exact(&mut len).await?;
            let mut host = vec![0_u8; len[0] as usize];
            stream.read_exact(&mut host).await?;
            let mut port = [0_u8; 2];
            stream.read_exact(&mut port).await?;
            let host = String::from_utf8(host)
                .map_err(|_| ProxyError::Protocol("域名不是 UTF-8".to_string()))?;
            TargetAddr::domain(host, u16::from_be_bytes(port))?
        }
        ATYP_IPV6 => {
            let mut buf = [0_u8; 16];
            stream.read_exact(&mut buf).await?;
            let mut port = [0_u8; 2];
            stream.read_exact(&mut port).await?;
            let addr = SocketAddr::from((buf, u16::from_be_bytes(port)));
            TargetAddr::ip(addr)?
        }
        _ => {
            write_reply(stream, REP_ADDR_NOT_SUPPORTED).await?;
            return Err(ProxyError::Protocol("不支持的 ATYP".to_string()));
        }
    };
    Ok(target)
}

pub async fn write_reply(stream: &mut TcpStream, rep: u8) -> Result<(), ProxyError> {
    let resp = [VER_SOCKS5, rep, 0x00, ATYP_IPV4, 0, 0, 0, 0, 0, 0];
    stream.write_all(&resp).await?;
    Ok(())
}

pub async fn write_success(stream: &mut TcpStream) -> Result<(), ProxyError> {
    write_reply(stream, REP_SUCCESS).await
}

pub async fn write_denied(stream: &mut TcpStream) -> Result<(), ProxyError> {
    write_reply(stream, REP_NOT_ALLOWED).await
}

pub async fn write_failure(stream: &mut TcpStream) -> Result<(), ProxyError> {
    write_reply(stream, REP_GENERAL_FAILURE).await
}

pub async fn relay_bidirectional(
    client: &mut TcpStream,
    upstream: &mut TcpStream,
) -> Result<(), std::io::Error> {
    tokio::io::copy_bidirectional(client, upstream).await?;
    Ok(())
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::config::{AuthConfig, UserCredential};
    use tokio::net::TcpListener;

    fn authenticator() -> Authenticator {
        Authenticator::from_config(&AuthConfig {
            users: vec![UserCredential {
                username: "alice".to_string(),
                password: "secret".to_string(),
            }],
        })
    }

    async fn start_server() -> (SocketAddr, tokio::task::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        let handle = tokio::spawn(async move {
            if let Ok((mut stream, _)) = listener.accept().await {
                let auth = authenticator();
                let res = async {
                    let username = handshake_and_auth(&mut stream, &auth).await?;
                    let target = read_connect_request(&mut stream).await?;
                    let _req = ConnectRequest {
                        subject_username: username,
                        target,
                    };
                    write_success(&mut stream).await?;
                    Ok::<(), ProxyError>(())
                }
                .await;
                if res.is_err() {
                    let _ = write_failure(&mut stream).await;
                }
            }
        });
        (addr, handle)
    }

    #[tokio::test]
    async fn socks5_connect_happy_path() {
        let (addr, server) = start_server().await;
        let mut c = TcpStream::connect(addr).await.expect("connect");
        // greeting: ver=5, 1 method, userpass
        c.write_all(&[0x05, 0x01, 0x02]).await.expect("write");
        let mut buf = [0_u8; 2];
        c.read_exact(&mut buf).await.expect("read");
        assert_eq!(buf, [0x05, 0x02]);
        // auth
        let payload = [
            0x01, 5, b'a', b'l', b'i', b'c', b'e', 6, b's', b'e', b'c', b'r', b'e', b't',
        ];
        c.write_all(&payload).await.expect("auth");
        let mut auth_resp = [0_u8; 2];
        c.read_exact(&mut auth_resp).await.expect("auth resp");
        assert_eq!(auth_resp, [0x01, 0x00]);
        // CONNECT example.com:443
        let req = [
            0x05, 0x01, 0x00, 0x03, 11, b'e', b'x', b'a', b'm', b'p', b'l', b'e', b'.', b'c', b'o',
            b'm', 0x01, 0xBB,
        ];
        c.write_all(&req).await.expect("req");
        let mut resp = [0_u8; 10];
        c.read_exact(&mut resp).await.expect("resp");
        assert_eq!(resp[1], 0x00);
        server.await.expect("server");
    }

    #[tokio::test]
    async fn socks5_rejects_udp_associate() {
        let (addr, _server) = start_server().await;
        let mut c = TcpStream::connect(addr).await.expect("connect");
        c.write_all(&[0x05, 0x01, 0x02]).await.expect("write");
        let mut buf = [0_u8; 2];
        c.read_exact(&mut buf).await.expect("read");
        let payload = [
            0x01, 5, b'a', b'l', b'i', b'c', b'e', 6, b's', b'e', b'c', b'r', b'e', b't',
        ];
        c.write_all(&payload).await.expect("auth");
        let mut auth_resp = [0_u8; 2];
        c.read_exact(&mut auth_resp).await.expect("auth resp");
        assert_eq!(auth_resp, [0x01, 0x00]);
        // UDP ASSOCIATE cmd=0x03
        let req = [0x05, 0x03, 0x00, 0x01, 127, 0, 0, 1, 0, 80];
        c.write_all(&req).await.expect("req");
        let mut resp = [0_u8; 10];
        c.read_exact(&mut resp).await.expect("resp");
        assert_eq!(resp[1], REP_CMD_NOT_SUPPORTED);
    }

    #[tokio::test]
    async fn socks5_rejects_unknown_atyp() {
        let (addr, _server) = start_server().await;
        let mut c = TcpStream::connect(addr).await.expect("connect");
        c.write_all(&[0x05, 0x01, 0x02]).await.expect("greet");
        let mut buf = [0_u8; 2];
        c.read_exact(&mut buf).await.expect("method");
        let payload = [
            0x01, 5, b'a', b'l', b'i', b'c', b'e', 6, b's', b'e', b'c', b'r', b'e', b't',
        ];
        c.write_all(&payload).await.expect("auth");
        let mut auth_resp = [0_u8; 2];
        c.read_exact(&mut auth_resp).await.expect("auth resp");
        assert_eq!(auth_resp[1], 0x00);
        // CONNECT with unknown ATYP 0x09
        c.write_all(&[0x05, 0x01, 0x00, 0x09]).await.expect("req");
        let mut resp = [0_u8; 10];
        c.read_exact(&mut resp).await.expect("resp");
        assert_eq!(resp[1], REP_ADDR_NOT_SUPPORTED);
    }

    #[tokio::test]
    async fn socks5_rejects_bad_auth() {
        let (addr, _server) = start_server().await;
        let mut c = TcpStream::connect(addr).await.expect("connect");
        c.write_all(&[0x05, 0x01, 0x02]).await.expect("write");
        let mut buf = [0_u8; 2];
        c.read_exact(&mut buf).await.expect("read");
        let payload = [0x01, 5, b'a', b'l', b'i', b'c', b'e', 3, b'b', b'a', b'd'];
        c.write_all(&payload).await.expect("auth");
        let mut auth_resp = [0_u8; 2];
        c.read_exact(&mut auth_resp).await.expect("auth resp");
        assert_eq!(auth_resp, [0x01, 0x01]); // failure
    }
}
