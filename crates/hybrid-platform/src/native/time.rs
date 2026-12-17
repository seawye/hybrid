use std::time::{Instant, SystemTime};

use super::Native;
use crate::time::Clock;

impl Clock for Native {
    #[inline(always)]
    fn now() -> Instant {
        Instant::now()
    }

    #[inline(always)]
    fn wall() -> SystemTime {
        SystemTime::now()
    }
}
