use super::*;

fn tab(name: &str) -> TabState {
    TabState {
        root: Some(PathBuf::from(name)),
        ..Default::default()
    }
}

fn tabs_with(names: &[&str], active: usize, mru: &[usize]) -> Tabs {
    let mut tabs = Vec::new();
    for (i, name) in names.iter().enumerate() {
        if i != active {
            tabs.push(tab(name));
        }
    }
    Tabs {
        tabs,
        active,
        mru: mru.to_vec(),
        last_opened: None,
        closed: VecDeque::new(),
        queue: VecDeque::new(),
        sequence: OpenId::default(),
    }
}

fn bg_names(t: &Tabs) -> Vec<String> {
    (0..t.count())
        .map(|i| match t.get(i) {
            Some(s) => s.root.as_ref().unwrap().to_string_lossy().into_owned(),
            None => "*".into(),
        })
        .collect()
}

#[test]
fn reorder_updates_active_mru_and_order() {
    struct ReorderCase {
        name: &'static str,
        init: &'static [&'static str],
        active: usize,
        mru: &'static [usize],
        from: usize,
        to: usize,
        exp_active: usize,
        exp_mru: &'static [usize],
        exp_order: &'static [&'static str],
    }
    let cases = [
        ReorderCase {
            name: "move active right",
            init: &["a", "b", "c", "d"],
            active: 1,
            mru: &[0, 2, 3],
            from: 1,
            to: 3,
            exp_active: 3,
            exp_mru: &[0, 1, 2],
            exp_order: &["a", "c", "d", "*"],
        },
        ReorderCase {
            name: "move active left",
            init: &["a", "b", "c", "d"],
            active: 2,
            mru: &[0, 1, 3],
            from: 2,
            to: 0,
            exp_active: 0,
            exp_mru: &[1, 2, 3],
            exp_order: &["*", "a", "b", "d"],
        },
        ReorderCase {
            name: "move background across active rightward",
            init: &["a", "b", "c", "d"],
            active: 2,
            mru: &[0, 1, 3],
            from: 0,
            to: 3,
            exp_active: 1,
            exp_mru: &[3, 0, 2],
            exp_order: &["b", "*", "d", "a"],
        },
        ReorderCase {
            name: "move background across active leftward",
            init: &["a", "b", "c", "d"],
            active: 1,
            mru: &[0, 2, 3],
            from: 3,
            to: 0,
            exp_active: 2,
            exp_mru: &[1, 3, 0],
            exp_order: &["d", "a", "*", "c"],
        },
        ReorderCase {
            name: "no-op when from equals to",
            init: &["a", "b", "c"],
            active: 1,
            mru: &[0, 2],
            from: 1,
            to: 1,
            exp_active: 1,
            exp_mru: &[0, 2],
            exp_order: &["a", "*", "c"],
        },
    ];

    for c in cases {
        let mut t = tabs_with(c.init, c.active, c.mru);
        let changed = t.reorder(c.from, c.to);
        assert_eq!(changed, c.from != c.to, "{}: changed", c.name);
        assert_eq!(t.active(), c.exp_active, "{}: active", c.name);
        assert_eq!(t.mru.as_slice(), c.exp_mru, "{}: mru", c.name);
        assert_eq!(bg_names(&t), c.exp_order, "{}: order", c.name);
    }
}

#[test]
fn select_swaps_active_and_updates_mru() {
    struct SelectCase {
        name: &'static str,
        init: &'static [&'static str],
        active: usize,
        mru: &'static [usize],
        target: usize,
        exp_taken: &'static str,
        exp_order: &'static [&'static str],
        exp_mru: &'static [usize],
    }
    let cases = [
        SelectCase {
            name: "select right of active",
            init: &["a", "b", "c"],
            active: 0,
            mru: &[],
            target: 2,
            exp_taken: "c",
            exp_order: &["a", "b", "*"],
            exp_mru: &[0],
        },
        SelectCase {
            name: "select left of active",
            init: &["a", "b", "c"],
            active: 2,
            mru: &[0, 1],
            target: 0,
            exp_taken: "a",
            exp_order: &["*", "b", "c"],
            exp_mru: &[1, 2],
        },
    ];

    for c in cases {
        let mut t = tabs_with(c.init, c.active, c.mru);
        let old = tab(c.init[c.active]);
        let next = t.take_for_select(c.target).expect(c.name);
        assert_eq!(
            next.root.as_ref().unwrap().to_string_lossy(),
            c.exp_taken,
            "{}",
            c.name
        );
        t.put_back(old, c.target);
        assert_eq!(t.active(), c.target, "{}: active", c.name);
        assert_eq!(bg_names(&t), c.exp_order, "{}: order", c.name);
        assert_eq!(t.mru.as_slice(), c.exp_mru, "{}: mru", c.name);
    }
}

#[test]
fn close_handles_background_active_and_last_one() {
    // Background left of active
    let mut t = tabs_with(&["a", "b", "c"], 2, &[0, 1]);
    assert!(matches!(t.close(0), Closed::Background(_)));
    assert_eq!(t.active(), 1);
    assert_eq!(bg_names(&t), vec!["b", "*"]);
    assert_eq!(t.mru, vec![0]);

    // Background right of active
    let mut t = tabs_with(&["a", "b", "c"], 0, &[2, 1]);
    assert!(matches!(t.close(2), Closed::Background(_)));
    assert_eq!(t.active(), 0);
    assert_eq!(bg_names(&t), vec!["*", "b"]);
    assert_eq!(t.mru, vec![1]);

    // Active switches to MRU
    let mut t = tabs_with(&["a", "b", "c"], 1, &[0, 2]);
    match t.close(1) {
        Closed::SwitchTo(next) => {
            assert_eq!(next.root.as_ref().unwrap().to_string_lossy(), "c");
        }
        _ => panic!("expected SwitchTo"),
    }
    assert_eq!(t.active(), 1);
    assert_eq!(bg_names(&t), vec!["a", "*"]);
    assert_eq!(t.mru, vec![0]);

    // Active without MRU falls back to left neighbor
    let mut t = tabs_with(&["a", "b", "c"], 2, &[]);
    match t.close(2) {
        Closed::SwitchTo(next) => {
            assert_eq!(next.root.as_ref().unwrap().to_string_lossy(), "b");
        }
        _ => panic!("expected SwitchTo"),
    }
    assert_eq!(t.active(), 1);

    // Last one
    let mut t = tabs_with(&["a"], 0, &[]);
    assert!(matches!(t.close(0), Closed::LastOne));
    assert!(matches!(t.close(1), Closed::OutOfRange));
}

#[test]
fn insert_beside_shifts_mru() {
    let mut t = tabs_with(&["a", "b", "c"], 0, &[2, 1]);
    let idx = t.insert_beside(tab("x"));
    assert_eq!(idx, 1);
    assert_eq!(t.active(), 0);
    assert_eq!(t.last_opened(), Some(1));
    assert_eq!(bg_names(&t), vec!["*", "x", "b", "c"]);
    assert_eq!(t.mru, vec![3, 2]);
}

#[test]
fn consecutive_insert_beside_appends_after_last_opened() {
    let mut t = tabs_with(&["a", "b", "c"], 0, &[2, 1]);
    assert_eq!(t.insert_beside(tab("x")), 1);
    assert_eq!(t.insert_beside(tab("y")), 2);
    assert_eq!(t.insert_beside(tab("z")), 3);
    assert_eq!(bg_names(&t), vec!["*", "x", "y", "z", "b", "c"]);
    assert_eq!(t.last_opened(), Some(3));
    assert_eq!(t.mru, vec![5, 4]);

    // Closing a tab before last_opened shifts last_opened left.
    assert!(matches!(t.close(1), Closed::Background(_)));
    assert_eq!(t.last_opened(), Some(2));
    assert_eq!(t.insert_beside(tab("w")), 3);
    assert_eq!(bg_names(&t), vec!["*", "y", "z", "w", "b", "c"]);

    // Closing the last_opened tab resets the streak.
    assert!(matches!(t.close(3), Closed::Background(_)));
    assert_eq!(t.last_opened(), None);
    assert_eq!(t.insert_beside(tab("p")), 1);
    assert_eq!(bg_names(&t), vec!["*", "p", "y", "z", "b", "c"]);
}

#[test]
fn streak_resets_on_select_reorder_close_active_and_insert_at_end() {
    let mut t = tabs_with(&["a", "b", "c"], 0, &[]);
    assert_eq!(t.insert_beside(tab("x")), 1);
    assert_eq!(t.last_opened(), Some(1));
    assert!(t.reorder(1, 3));
    assert_eq!(t.last_opened(), None);

    assert_eq!(t.insert_beside(tab("y")), 1);
    assert_eq!(t.last_opened(), Some(1));
    assert_eq!(t.insert_at_end(tab("end")), 5);
    assert_eq!(t.last_opened(), None);

    assert_eq!(t.insert_beside(tab("z")), 1);
    assert_eq!(t.last_opened(), Some(1));
    let next = t.take_for_select(2).unwrap();
    t.put_back(next, 2);
    assert_eq!(t.last_opened(), None);
}

#[test]
fn insert_at_end_keeps_active_and_mru() {
    let mut t = tabs_with(&["a", "b", "c"], 1, &[0, 2]);
    let idx = t.insert_at_end(tab("x"));
    assert_eq!(idx, 3);
    assert_eq!(t.active(), 1);
    assert_eq!(bg_names(&t), vec!["a", "*", "c", "x"]);
    assert_eq!(t.mru, vec![0, 2]);
}

#[test]
fn closed_history_is_capped_and_insert_at_shifts_active_and_mru() {
    let mut t = tabs_with(&["a", "b", "c"], 1, &[0, 2]);
    let idx = t.insert_at(1, tab("x"));
    assert_eq!(idx, 1);
    assert_eq!(t.active(), 2);
    assert_eq!(bg_names(&t), vec!["a", "x", "*", "c"]);
    assert_eq!(t.mru, vec![0, 3]);

    for i in 0..25 {
        t.push_closed(tab(&format!("t{i}")), i, false);
    }
    let mut popped = Vec::new();
    while let Some(c) = t.pop_closed() {
        popped.push(c.tab.root.unwrap().to_string_lossy().into_owned());
    }
    assert_eq!(popped.len(), MAX_CLOSED_TABS);
    assert_eq!(popped.first().map(String::as_str), Some("t24"));
    assert_eq!(popped.last().map(String::as_str), Some("t5"));
}
