use super::*;

fn dummy(name: &str) -> Objective {
    Objective {
        name: name.into(),
        criteria: CriteriaKind::Dummy,
        display_name: Component::text(name),
        render_type: RenderType::Integer,
        display_auto_update: false,
        number_format: None,
    }
}

#[test]
fn stale_hints_find_the_same_as_names() {
    // Hints follow scores, holders and objectives that move when others are added or
    // removed; every lookup through a hint gives what the lookup by name gives.
    let mut board = Scoreboard::new();
    for o in ["b", "d", "f"] {
        board.add_objective(dummy(o));
    }
    let hints: Vec<(&str, &str, Hint, Hint)> = ["x", "y", "z"]
        .into_iter()
        .flat_map(|h| ["b", "d", "f"].map(|o| (h, o, Hint::default(), Hint::default())))
        .collect();
    let check = |board: &Scoreboard| {
        for (h, o, at, score) in &hints {
            assert_eq!(
                board.objective_hinted(o, at).map(|o| &o.name),
                board.objective(o).map(|o| &o.name),
                "{o}"
            );
            assert_eq!(
                board.score_hinted(h, o, score).map(|s| s.value),
                board.score(h, o).map(|s| s.value),
                "{h} {o}"
            );
        }
    };
    for (n, (h, o, _, score)) in (1..).zip(&hints) {
        board.change_score((h, o, score), |v| v + n);
        check(&board);
    }
    board.add_objective(dummy("a"));
    board.set_score("y", "a", 5, None);
    board.set_score("w", "c", 1, None);
    check(&board);
    board.reset_all("x");
    check(&board);
    board.remove_objective("b");
    check(&board);
    for (h, o, _, score) in &hints {
        if board.objective(o).is_some() {
            let other = &hints[1];
            board
                .operate((h, o, score), (other.0, other.1, &other.3), |a, b| {
                    Ok::<_, ()>(a.wrapping_add(b))
                })
                .unwrap();
            check(&board);
        }
    }
    board.remove_objective("a");
    board.add_objective(dummy("b"));
    check(&board);
}
