#![allow(dead_code)]

use std::{
    collections::{BTreeSet, HashSet, VecDeque},
    ffi::OsString,
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, SocketAddrV6},
};

use envstruct::prelude::*;

#[derive(EnvStruct, Debug)]
struct Timeout {
    timeout: std::time::Duration,
}

// catches: a duration grammar slip: a unit dropped, a group read as minutes instead of
// seconds, or a bare number taken as milliseconds
#[test]
fn durations_with_units() {
    for (value, expected) in [
        ("90", std::time::Duration::from_secs(90)),
        ("1.5", std::time::Duration::from_millis(1500)),
        ("30s", std::time::Duration::from_secs(30)),
        ("1h30m", std::time::Duration::from_secs(3_600 + 1_800)),
        ("1h 30m", std::time::Duration::from_secs(3_600 + 1_800)),
        ("1 h 30 m", std::time::Duration::from_secs(3_600 + 1_800)),
        ("250ms", std::time::Duration::from_millis(250)),
        ("1.5h", std::time::Duration::from_secs(5_400)),
        ("2d", std::time::Duration::from_secs(2 * 86_400)),
        ("500us", std::time::Duration::from_micros(500)),
        ("1µs", std::time::Duration::from_micros(1)),
        ("10ns", std::time::Duration::from_nanos(10)),
    ] {
        let config = Timeout::from_vars([("TIMEOUT", value)]).unwrap();
        assert_eq!(config.timeout, expected, "{value}");
    }
}

// catches: the parser reading `1h30` or `-5s` as a duration, or a huge value wrapping
// or panicking instead of an error
#[test]
fn bad_durations_are_refused() {
    for value in [
        "",
        "1x",
        "h",
        "1h30",
        "-5s",
        "999999999999999999999h",
        "1.5.",
        "1..5",
    ] {
        let parsed = Timeout::from_vars([("TIMEOUT", value)]);
        assert!(
            matches!(parsed, Err(EnvStructError::ParseEnvError { .. })),
            "`{value}` parsed"
        );
    }
}

// catches: a declared default taken as the value without running the parser over it,
// so `default = "30s"` would fail at run time
#[test]
fn a_default_duration_with_units() {
    #[derive(EnvStruct, Debug)]
    struct Timeout {
        #[env(default = "30s")]
        timeout: std::time::Duration,
    }

    let config = Timeout::from_vars::<&str, &str>([]).unwrap();
    assert_eq!(config.timeout, std::time::Duration::from_secs(30));
}

#[derive(EnvStruct, Debug)]
struct Tags {
    tags: HashSet<String>,
}

// catches: a set regressing to the `;` split, which leaves `a,b` as one element
#[test]
fn a_set_splits_on_commas() {
    let config = Tags::from_vars([("TAGS", "a, b ,c")]).unwrap();
    assert_eq!(
        config.tags,
        HashSet::from(["a".to_owned(), "b".to_owned(), "c".to_owned()])
    );
}

// catches: `;` creeping back in as a set separator: a set read from `a;b` is one item now
#[test]
fn a_semicolon_is_no_set_separator() {
    let config = Tags::from_vars([("TAGS", "a;b")]).unwrap();
    assert_eq!(config.tags, HashSet::from(["a;b".to_owned()]));
}

// catches: a set that parses its items but keeps them in input order, or drops the split
#[test]
fn a_btree_set_splits_on_commas() {
    #[derive(EnvStruct, Debug)]
    struct Nums {
        nums: BTreeSet<u16>,
    }

    let config = Nums::from_vars([("NUMS", "3,1,2")]).unwrap();
    assert_eq!(config.nums, BTreeSet::from([1, 2, 3]));
}

// catches: a deque sorted like a set or split on `;` instead of `,`, losing the order
#[test]
fn a_vec_deque_splits_on_commas() {
    #[derive(EnvStruct, Debug)]
    struct Nums {
        nums: VecDeque<u16>,
    }

    let config = Nums::from_vars([("NUMS", "3,1,2")]).unwrap();
    assert_eq!(config.nums, VecDeque::from([3, 1, 2]));
}

#[derive(EnvStruct, Debug)]
struct Flag {
    on: bool,
}

// catches: a boolean word or casing the parser forgot, in either direction
#[test]
fn friendly_booleans() {
    for (value, expected) in [
        ("true", true),
        ("TRUE", true),
        ("1", true),
        ("yes", true),
        ("YES", true),
        ("on", true),
        ("On", true),
        ("ON", true),
        ("false", false),
        ("FALSE", false),
        ("0", false),
        ("no", false),
        ("No", false),
        ("off", false),
        ("OFF", false),
    ] {
        let config = Flag::from_vars([("ON", value)]).unwrap();
        assert_eq!(config.on, expected, "{value}");
    }
}

// catches: the parser reading `2` or `maybe` as a boolean
#[test]
fn bad_booleans_are_refused() {
    for value in ["maybe", "2", ""] {
        let parsed = Flag::from_vars([("ON", value)]);
        assert!(
            matches!(parsed, Err(EnvStructError::ParseEnvError { .. })),
            "`{value}` parsed"
        );
    }
}

// catches: a new std type left without an impl, so the derive fails or the value
// comes out trimmed wrong
#[test]
fn new_std_types_parse() {
    #[derive(EnvStruct, Debug)]
    struct Net {
        size: isize,
        ip: IpAddr,
        v4: Ipv4Addr,
        v6: Ipv6Addr,
        socket: SocketAddr,
        socket_v6: SocketAddrV6,
        name: OsString,
    }

    let config = Net::from_vars([
        ("SIZE", "-5"),
        ("IP", "::1"),
        ("V4", "127.0.0.1"),
        ("V6", "::1"),
        ("SOCKET", "127.0.0.1:8080"),
        ("SOCKET_V6", "[::1]:8080"),
        ("NAME", "hello world"),
    ])
    .unwrap();
    assert_eq!(config.size, -5);
    assert_eq!(config.ip, IpAddr::V6(Ipv6Addr::LOCALHOST));
    assert_eq!(config.v4, "127.0.0.1".parse::<Ipv4Addr>().unwrap());
    assert_eq!(config.v6, Ipv6Addr::LOCALHOST);
    assert_eq!(
        config.socket,
        "127.0.0.1:8080".parse::<SocketAddr>().unwrap(),
        "127.0.0.1:8080"
    );
    assert_eq!(
        config.socket_v6,
        "[::1]:8080".parse::<SocketAddrV6>().unwrap()
    );
    assert_eq!(config.name, OsString::from("hello world"));
}
