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
