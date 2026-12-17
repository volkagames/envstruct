#![allow(dead_code)]
use envstruct::prelude::*;
use serial_test::*;
use std::{env, num::NonZeroU64};

#[test]
#[serial]
fn test_non_zero() {
    #[derive(EnvStruct, Debug)]
    pub struct Config {
        pub non_zero_number: NonZeroU64,
    }

    // expect ok
    {
        env::set_var("TEST_NON_ZERO_NUMBER", "42");

        let config = Config::from_env("TEST").unwrap();
        assert_eq!(config.non_zero_number, NonZeroU64::new(42).unwrap());
    }

    // expect error
    {
        env::set_var("TEST_NON_ZERO_NUMBER", "0");

        let Err(report) = Config::from_env("TEST") else {
            panic!("`0` is no non-zero number");
        };
        // source = std's ParseIntError
        assert_eq!(report[0].code(), &Code::Invalid);
    }

    // expect error
    {
        env::set_var("TEST_NON_ZERO_NUMBER", "-1");

        let Err(report) = Config::from_env("TEST") else {
            panic!("`-1` is no non-zero number");
        };
        // source = InvalidDigit
        assert_eq!(report[0].code(), &Code::Invalid);
    }
}

// catches: a non-zero integer parsing the raw text, where every other number is trimmed: a value
// mounted from a file ends in a newline
#[test]
fn a_non_zero_number_is_trimmed_like_any_number() {
    #[derive(EnvStruct, Debug)]
    pub struct Config {
        pub workers: NonZeroU64,
    }

    let config = Config::from_vars("APP", [("APP_WORKERS", " 4\n")]).unwrap();
    assert_eq!(config.workers, NonZeroU64::new(4).unwrap());
}
