//! Every numeric reading path must enforce the same `NbtAccounter` quota.
use hybrid_nbt::{
    Budget, Error, TagType,
    read::{Cursor, read_network, skip_network},
};

fn numeric_cases() -> [(TagType, usize, u64); 6] {
    [
        (TagType::Byte, 1, 9),
        (TagType::Short, 2, 10),
        (TagType::Int, 4, 12),
        (TagType::Long, 8, 16),
        (TagType::Float, 4, 12),
        (TagType::Double, 8, 16),
    ]
}

#[test]
fn numeric_skip_has_the_full_read_quota() {
    for (ty, width, charge) in numeric_cases() {
        let mut bytes = vec![ty.id()];
        bytes.resize(width + 1, 0);
        for quota in [charge - 1, charge] {
            let mut full = Budget::new(quota, 512);
            let mut skip = full.clone();
            let expected = read_network(&mut bytes.as_slice(), &mut full).map(|_| bytes.len());
            assert_eq!(skip_network(&bytes, &mut skip), expected, "{ty:?}");
            assert_eq!(skip.usage(), full.usage(), "{ty:?}");
        }
    }
}

#[test]
fn cursor_numbers_have_the_full_read_quota() {
    for (ty, width, charge) in numeric_cases() {
        let bytes = vec![0; width];
        let mut budget = Budget::new(charge - 1, 512);
        assert_eq!(
            Cursor::new(&bytes, &mut budget).int(ty),
            Err(Error::BudgetExceeded),
            "{ty:?}"
        );
        let mut budget = Budget::new(charge, 512);
        assert_eq!(Cursor::new(&bytes, &mut budget).int(ty), Ok(Some(0)));
        assert_eq!(budget.usage(), charge, "{ty:?}");
    }
}

#[test]
fn absent_network_root_is_charged_even_when_skipping() {
    for quota in [7, 8] {
        let mut full = Budget::new(quota, 512);
        let mut skip = full.clone();
        let expected = read_network(&mut &[0][..], &mut full).map(|_| 1);
        assert_eq!(skip_network(&[0], &mut skip), expected);
        assert_eq!(skip.usage(), full.usage());
    }
}

#[test]
fn numeric_list_and_compound_skip_match_full_budget() {
    // A list containing two ints and a compound containing one long named "n".
    let fixtures: &[(&[u8], u64)] = &[
        (&[9, 3, 0, 0, 0, 2, 0, 0, 0, 1, 0, 0, 0, 2], 68),
        (&[10, 4, 0, 1, b'n', 0, 0, 0, 0, 0, 0, 0, 1, 0], 130),
    ];
    for &(bytes, charge) in fixtures {
        for quota in [charge - 1, charge] {
            let mut full = Budget::new(quota, 512);
            let mut skip = full.clone();
            let expected = read_network(&mut &bytes[..], &mut full).map(|_| bytes.len());
            assert_eq!(skip_network(bytes, &mut skip), expected);
            assert_eq!(skip.usage(), full.usage());
        }
    }
}
