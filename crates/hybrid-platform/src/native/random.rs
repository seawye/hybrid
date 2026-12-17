use super::Native;
use crate::random::Random;

impl Random for Native {
    type Rng = getrandom::SysRng;
}
