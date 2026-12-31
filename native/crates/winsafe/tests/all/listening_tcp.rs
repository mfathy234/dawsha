use dawsha_winsafe::listening_tcp;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, TcpListener};

#[test]
fn this_process_listener_is_listed_with_its_pid() {
    let listener =
        TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("bind an ephemeral loopback port");
    let port = listener.local_addr().expect("local address").port();
    let rows = listening_tcp().expect("the listening table");
    let mine = rows
        .iter()
        .find(|row| row.port == port)
        .expect("the test listener is in the table");
    assert_eq!(mine.pid, std::process::id());
    assert_eq!(mine.address, IpAddr::V4(Ipv4Addr::LOCALHOST));
    drop(listener);
}

#[test]
fn an_ipv6_listener_is_listed_too() {
    let listener = TcpListener::bind((Ipv6Addr::LOCALHOST, 0)).expect("bind an IPv6 port");
    let port = listener.local_addr().expect("local address").port();
    let rows = listening_tcp().expect("the listening table");
    let mine = rows.iter().find(|row| row.port == port).expect("listed");
    assert_eq!(mine.pid, std::process::id());
    assert_eq!(mine.address, IpAddr::V6(Ipv6Addr::LOCALHOST));
}
