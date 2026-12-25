use std::process::Command;

fn run(code: &str) -> (i32, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_kyu"))
        .arg("-e")
        .arg(code)
        .output()
        .expect("failed to run kyu");
    (
        output.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&output.stdout).replace("\r\n", "\n"),
        String::from_utf8_lossy(&output.stderr).replace("\r\n", "\n"),
    )
}

fn stdout(code: &str) -> String {
    let (status, out, err) = run(code);
    assert_eq!(status, 0, "unexpected failure, stderr: {err}");
    out
}

#[test]
fn arithmetic_and_precedence() {
    assert_eq!(
        stdout("print(1 + 2 * 3, (1 + 2) * 3, 7 % 3, -4 + 1, 10 / 4);"),
        "7 9 1 -3 2.5\n"
    );
}

#[test]
fn blocks_shadow_and_assignment_updates() {
    let code = r#"
        let x = 1;
        {
            let x = 2;
            print(x);
        }
        x = x + 10;
        print(x);
    "#;
    assert_eq!(stdout(code), "2\n11\n");
}

#[test]
fn while_loop_with_assignment() {
    let code = r#"
        let i = 0;
        let sum = 0;
        while i < 5 {
            i = i + 1;
            sum = sum + i;
        }
        print(sum);
    "#;
    assert_eq!(stdout(code), "15\n");
}

#[test]
fn recursion() {
    let code = r#"
        fn fib(n) {
            if n < 2 { return n; }
            return fib(n - 1) + fib(n - 2);
        }
        print(fib(15));
    "#;
    assert_eq!(stdout(code), "610\n");
}

#[test]
fn locals_in_loop_bodies_are_recreated_each_iteration() {
    let code = r#"
        let i = 0;
        let sum = 0;
        while i < 5 {
            let doubled = i * 2;
            sum = sum + doubled;
            i = i + 1;
        }
        print(sum);
    "#;
    assert_eq!(stdout(code), "20\n");

    let code = r#"
        fn f() {
            let i = 0;
            let total = 0;
            while i < 3 {
                let a = i;
                {
                    let b = a + 10;
                    total = total + b;
                }
                i = i + 1;
            }
            return total;
        }
        print(f());
    "#;
    assert_eq!(stdout(code), "33\n");
}

#[test]
fn strings_and_comparisons() {
    assert_eq!(
        stdout(
            r#"print("a" + "b", "a" < "b", "a" == "a", "x" != "y", "abc" <= "abd", "a" + "b" == "ab");"#
        ),
        "ab true true true true true\n"
    );
}

#[test]
fn logical_operators_short_circuit_and_return_values() {
    let code = r#"
        fn boom() {
            print("boom");
            return true;
        }
        print(false && boom());
        print(true || boom());
        print(nil || "fallback");
        print(1 && 2);
        print(0 || false);
        print(!nil, !0, !"");
    "#;
    assert_eq!(
        stdout(code),
        "false\ntrue\nfallback\n2\n0\ntrue false false\n"
    );
}

#[test]
fn locals_params_and_nested_blocks() {
    let code = r#"
        fn f(a) {
            let b = a * 2;
            {
                let c = 3;
                b = b + c;
            }
            return b;
        }
        print(f(5));
    "#;
    assert_eq!(stdout(code), "13\n");
}

#[test]
fn early_return_and_else_if() {
    let code = r#"
        fn classify(n) {
            if n < 0 {
                return "neg";
            } else if n == 0 {
                return "zero";
            } else {
                return "pos";
            }
        }
        print(classify(-5), classify(0), classify(7));
    "#;
    assert_eq!(stdout(code), "neg zero pos\n");
}

#[test]
fn prints_all_value_types() {
    assert_eq!(
        stdout(r#"print(nil, true, false, 42, 1.5, "text");"#),
        "nil true false 42 1.5 text\n"
    );
    assert_eq!(stdout("print(clock() > 0);"), "true\n");
}

#[test]
fn comments_are_ignored() {
    let code = r#"
        // line comment
        let x = 1; /* inline
        block comment */ let y = 2;
        print(x + y); // trailing
    "#;
    assert_eq!(stdout(code), "3\n");
}

#[test]
fn compile_errors_exit_nonzero() {
    let (status, _, err) = run("let = 1;");
    assert_ne!(status, 0);
    assert!(err.contains("line 1:"), "stderr was: {err}");
}

#[test]
fn hex_literals_and_math_builtins() {
    assert_eq!(
        stdout(
            "print(0xFF, 0x10 + 0x10, 0xFF0000 == 16711680, sqrt(16), floor(2.9), floor(-2.1), abs(-5), min(3, 7), max(3, 7), sin(0), cos(0));"
        ),
        "255 32 true 4 2 -3 5 3 7 0 1\n"
    );
}

#[test]
fn offscreen_window_draws_pixels() {
    let code = r#"
        window("test", 8, 4, 0);
        clear(0x102030);
        pixel(1, 1, 0xFF0000);
        rect(2, 0, 3, 2, 0x00FF00);
        vline(7, 0, 3, 0x0000FF);
        hline(0, 7, 2, 0xFFFFFF);
        print(
            pixel_at(0, 0),
            pixel_at(1, 1),
            pixel_at(2, 0),
            pixel_at(4, 1),
            pixel_at(5, 0),
            pixel_at(7, 3),
            pixel_at(0, 2),
            pixel_at(100, 0)
        );
        print(present(), present());
    "#;
    assert_eq!(
        stdout(code),
        "1056816 16711680 65280 65280 1056816 255 16777215 0\ntrue true\n"
    );
}

#[test]
fn keyboard_constants_and_headless_keys() {
    assert_eq!(
        stdout(
            "print(KEY_UP, KEY_DOWN, KEY_LEFT, KEY_RIGHT, KEY_W, KEY_SPACE, KEY_ESC); print(key_down(KEY_W), key_pressed(KEY_SPACE));"
        ),
        "1 2 3 4 5 14 16\nfalse false\n"
    );
}

#[test]
fn graphics_builtins_report_errors() {
    let (status, _, err) = run("pixel(0, 0, 0);");
    assert_ne!(status, 0);
    assert!(err.contains("no window is open"), "stderr was: {err}");

    let (status, _, err) = run("window(\"t\", 0, 10, 0);");
    assert_ne!(status, 0);
    assert!(
        err.contains("width and height must be positive"),
        "stderr was: {err}"
    );

    let (status, _, err) = run("window(\"t\", 10, 10, 0); key_down(999);");
    assert_ne!(status, 0);
    assert!(err.contains("unknown key code 999"), "stderr was: {err}");

    let (status, _, err) = run("window(\"t\", 10, 10, 0); pixel(\"a\", 0, 0);");
    assert_ne!(status, 0);
    assert!(err.contains("must be a number"), "stderr was: {err}");

    let (status, _, err) = run("print(sqrt(-1));");
    assert_ne!(status, 0);
    assert!(err.contains("sqrt()"), "stderr was: {err}");

    let (status, _, err) = run("window(\"t\", 10, 10, 0); pixel(0, 0);");
    assert_ne!(status, 0);
    assert!(
        err.contains("pixel() expects 3 argument(s), got 2"),
        "stderr was: {err}"
    );
}

#[test]
fn arrays_literals_indexing_and_mutation() {
    let code = r#"
        let a = [1, 2, 3];
        a[1] = 20;
        print(a, len(a), a[0], a[2]);
        let nested = [[1, 2], [3, 4]];
        nested[1][0] = 30;
        print(nested, nested[1][0], len(nested[0]));
        let shared = a;
        shared[0] = 100;
        print(a[0], a == shared, a == [1, 2, 3]);
        let empty = [];
        print(len(empty), push(empty, "x"), push(empty, "y"), empty);
        print(pop(empty), pop(empty), pop(empty), len(empty));
        print([1, 2, 3,]);
    "#;
    assert_eq!(
        stdout(code),
        "[1, 20, 3] 3 1 3\n[[1, 2], [30, 4]] 30 2\n100 true false\n0 1 2 [x, y]\ny x nil 0\n[1, 2, 3]\n"
    );
}

#[test]
fn arrays_are_passed_by_reference() {
    let code = r#"
        fn bump(items) {
            items[0] = items[0] + 1;
        }
        let counter = [0];
        bump(counter);
        bump(counter);
        print(counter[0]);
    "#;
    assert_eq!(stdout(code), "2\n");
}

#[test]
fn strings_are_indexable_and_measurable() {
    let code = r#"
        let s = "kyu!";
        print(len(s), s[0], s[3], len(""), len("привет"), "привет"[1]);
        print(len([]));
    "#;
    assert_eq!(stdout(code), "4 k ! 0 6 р\n0\n");
}

#[test]
fn array_and_string_errors() {
    for (code, expected) in [
        ("let a = [1]; print(a[1]);", "out of bounds"),
        ("let a = [1]; print(a[-1]);", "non-negative integer"),
        ("let a = [1]; print(a[0.5]);", "non-negative integer"),
        ("let a = [1]; print(a[\"x\"]);", "Index must be a number"),
        (
            "let a = 5; print(a[0]);",
            "Cannot index a value of type number",
        ),
        ("let a = [1]; a[3] = 2;", "out of bounds"),
        (
            "let s = \"abc\"; s[0] = \"z\";",
            "only arrays can be modified",
        ),
        ("print(len(1));", "len()"),
        ("push(1, 2);", "push()"),
        ("pop(\"abc\");", "pop()"),
    ] {
        let (status, _, err) = run(code);
        assert_ne!(status, 0, "code should fail: {code}");
        assert!(err.contains(expected), "code: {code}, stderr: {err}");
    }
}

#[test]
fn break_and_continue() {
    let code = r#"
        let i = 0;
        let sum = 0;
        while i < 10 {
            i = i + 1;
            if i % 2 == 0 {
                continue;
            }
            if i > 7 {
                break;
            }
            sum = sum + i;
        }
        print(i, sum);
    "#;
    assert_eq!(stdout(code), "9 16\n");

    let code = r#"
        let found = 0;
        let y = 0;
        while y < 5 {
            let x = 0;
            while x < 5 {
                let product = x * y;
                if product == 6 {
                    found = 100 + x * 10 + y;
                    break;
                }
                x = x + 1;
            }
            if found != 0 {
                break;
            }
            y = y + 1;
        }
        print(found);
    "#;
    assert_eq!(stdout(code), "132\n");
}

#[test]
fn continue_and_break_clean_up_loop_locals() {
    let code = r#"
        fn count_odds() {
            let i = 0;
            let count = 0;
            while i < 6 {
                let current = i;
                i = i + 1;
                if current % 2 == 0 {
                    continue;
                }
                let marker = current * 10;
                count = count + 1;
                if marker > 30 {
                    break;
                }
            }
            return count;
        }
        print(count_odds());
    "#;
    assert_eq!(stdout(code), "3\n");
}

#[test]
fn break_and_continue_require_a_loop() {
    let (status, _, err) = run("break;");
    assert_ne!(status, 0);
    assert!(
        err.contains("'break' outside of a loop"),
        "stderr was: {err}"
    );

    let (status, _, err) = run("if true { continue; }");
    assert_ne!(status, 0);
    assert!(
        err.contains("'continue' outside of a loop"),
        "stderr was: {err}"
    );
}

#[test]
fn text_builtin_draws_glyphs_headless() {
    let code = r#"
        window("text", 32, 16, 0);
        clear(0);
        text(0, 0, "A", 0xFFFFFF);
        print(pixel_at(2, 0), pixel_at(0, 0), pixel_at(0, 4));
        clear(0);
        text(1, 1, "A", 0x00FF00, 2);
        print(pixel_at(5, 1), pixel_at(3, 1));
    "#;
    assert_eq!(stdout(code), "16777215 0 16777215\n65280 0\n");

    let (status, _, err) = run("window(\"t\", 8, 8, 0); text(0, 0, \"x\", 0, 9);");
    assert_ne!(status, 0);
    assert!(
        err.contains("scale must be between 1 and 8"),
        "stderr was: {err}"
    );

    let (status, _, err) = run("text(0, 0, \"x\", 0);");
    assert_ne!(status, 0);
    assert!(err.contains("no window is open"), "stderr was: {err}");
}

#[test]
fn vtex_draws_textured_columns_and_str_converts_values() {
    let code = r#"
        window("t", 4, 4, 0);
        clear(0);
        let tex = [0, 0x111111, 0x222222, 0x333333];
        vtex(0, 0, 4, tex, 0, 2, 1, 0, 0.5);
        print(pixel_at(0, 0), pixel_at(0, 1), pixel_at(0, 2), pixel_at(0, 3));
        print(str(42), str(true), str(1.5), str([1, "a"]));
    "#;
    assert_eq!(
        stdout(code),
        "1118481 1118481 3355443 3355443\n42 true 1.5 [1, a]\n"
    );

    let (status, _, err) = run("window(\"t\", 4, 4, 0); vtex(0, 0, 1, [0], 0, 2, 5, 0, 1);");
    assert_ne!(status, 0);
    assert!(err.contains("vtex()"), "stderr was: {err}");

    let (status, _, err) = run("window(\"t\", 4, 4, 0); vtex(0, 0, 1, 5, 0, 2, 0, 0, 1);");
    assert_ne!(status, 0);
    assert!(err.contains("must be an array"), "stderr was: {err}");
}

#[test]
fn save_ppm_writes_a_headless_screenshot() {
    let path = std::env::temp_dir().join(format!("kyu_lang_test_{}.ppm", std::process::id()));
    let path_str = path.to_string_lossy().replace('\\', "/");
    let code = format!(
        "window(\"t\", 2, 1, 0); pixel(0, 0, 0x112233); pixel(1, 0, 0xAABBCC); save_ppm(\"{path_str}\");"
    );
    assert_eq!(stdout(&code), "");
    let bytes = std::fs::read(&path).unwrap();
    let _ = std::fs::remove_file(&path);
    assert_eq!(&bytes[..11], b"P6\n2 1\n255\n");
    assert_eq!(&bytes[11..], &[0x11, 0x22, 0x33, 0xAA, 0xBB, 0xCC]);

    let (status, _, err) = run("save_ppm(\"x.ppm\");");
    assert_ne!(status, 0);
    assert!(err.contains("no window is open"), "stderr was: {err}");
}

#[test]
fn runtime_errors_exit_nonzero() {
    let (status, _, err) = run("print(missing);");
    assert_ne!(status, 0);
    assert!(
        err.contains("Undefined variable 'missing'"),
        "stderr was: {err}"
    );

    let (status, _, err) = run("fn f(a) { return a; } f();");
    assert_ne!(status, 0);
    assert!(err.contains("expects 1 argument"), "stderr was: {err}");
}

#[test]
fn compound_assignment_updates_numbers_strings_arrays_and_fields() {
    let code = r#"
        let x = 10;
        x += 5;
        x -= 3;
        x *= 2;
        x /= 4;
        x %= 4;
        let s = "ky";
        s += "u";
        let a = [1, 2, 3];
        a[1] += 10;
        a[1] *= 2;
        let p = { hp: 100 };
        p.hp -= 25;
        p.hp /= 3;
        print(x, s, a, p.hp);
    "#;
    assert_eq!(stdout(code), "2 kyu [1, 24, 3] 25\n");

    let (status, _, err) = run("let s = \"a\"; s -= 1;");
    assert_ne!(status, 0);
    assert!(
        err.contains("Operator '-' expects numbers, got string and number"),
        "stderr was: {err}"
    );
}

#[test]
fn compound_assignment_evaluates_targets_once_and_nests() {
    let code = r#"
        let calls = 0;
        fn idx() {
            calls += 1;
            return 1;
        }
        let grid = [[1, 2], [3, 4]];
        grid[idx()][0] += 10;
        print(grid, calls);
        let p = { x: 1, inner: { y: 2 } };
        p.inner.y *= 5;
        p.inner.y -= 1;
        print(p.inner.y, p);
        let foes = [{ hp: 10 }, { hp: 20 }];
        foes[idx()].hp /= 2;
        print(foes, calls);
    "#;
    assert_eq!(
        stdout(code),
        "[[1, 2], [13, 4]] 1\n9 { x: 1, inner: { y: 9 } }\n[{ hp: 10 }, { hp: 10 }] 2\n"
    );
}

#[test]
fn records_store_fields_by_reference_and_compare_by_identity() {
    let code = r#"
        let p = { x: 1, y: 2 };
        let q = p;
        q.x += 4;
        q.z = "new";
        print(p, p.x, p.y, p.z, p == q, p == { x: 5, y: 2 });
        let list = [{ name: "imp", hp: 60 }, { name: "brute", hp: 140 }];
        for e in list {
            e.hp -= 10;
        }
        print(list, list[1].name);
        let empty = {};
        empty.field = 1;
        print(empty, len([empty, empty]), str(p) == "{ x: 5, y: 2, z: new }");
        if { flag: true }.flag {
            print("record condition");
        }
    "#;
    assert_eq!(
        stdout(code),
        "{ x: 5, y: 2, z: new } 5 2 new true false\n\
         [{ name: imp, hp: 50 }, { name: brute, hp: 130 }] brute\n\
         { field: 1 } 2 true\n\
         record condition\n"
    );
}

#[test]
fn record_errors_are_reported() {
    for (code, expected) in [
        ("let p = { x: 1 }; print(p.y);", "Record has no field 'y'"),
        (
            "let n = 5; print(n.x);",
            "Cannot read field 'x' of a value of type number",
        ),
        (
            "let s = \"abc\"; print(s.len);",
            "Cannot read field 'len' of a value of type string",
        ),
        (
            "let n = 5; n.x = 1;",
            "Cannot set field 'x' on a value of type number",
        ),
        (
            "let a = [1]; a.x = 2;",
            "Cannot set field 'x' on a value of type array",
        ),
        ("let p = { x: 1, x: 2 };", "Duplicate field 'x'"),
        ("let p = { x 1 };", "':' after field name"),
        (
            "let p = { x: 1 }; p.missing += 1;",
            "Record has no field 'missing'",
        ),
    ] {
        let (status, _, err) = run(code);
        assert_ne!(status, 0, "code should fail: {code}");
        assert!(err.contains(expected), "code: {code}, stderr: {err}");
    }
}

#[test]
fn for_range_loops_iterate_and_honor_bounds() {
    let code = r#"
        let sum = 0;
        for i in 0..5 {
            sum += i;
        }
        let inc = 0;
        for i in 1..=4 {
            inc += i;
        }
        let none = 0;
        for i in 5..2 {
            none += 1;
        }
        for i in 3..3 {
            none += 1;
        }
        let one = 0;
        for i in 3..=3 {
            one += i;
        }
        let floats = 0;
        for f in 0.5..2.5 {
            floats += f;
        }
        let digits = "";
        for i in -1..2 {
            digits = digits + str(i);
        }
        print(sum, inc, none, one, floats, digits);
    "#;
    assert_eq!(stdout(code), "10 10 0 3 2 -101\n");

    let (status, _, err) = run("for i in \"a\"..5 {}");
    assert_ne!(status, 0);
    assert!(
        err.contains("for loop range bounds must be numbers, got string and number"),
        "stderr was: {err}"
    );

    let (status, _, err) = run("for i in 0..true {}");
    assert_ne!(status, 0);
    assert!(
        err.contains("for loop range bounds must be numbers, got number and bool"),
        "stderr was: {err}"
    );
}

#[test]
fn for_each_loops_iterate_arrays_and_strings() {
    let code = r#"
        let total = 0;
        let names = "";
        for v in [3, 4, 5] {
            total += v;
            names = names + str(v) + " ";
        }
        let rev = "";
        for c in "kyu" {
            rev = c + rev;
        }
        let empty_runs = 0;
        for x in [] {
            empty_runs += 1;
        }
        let nested = 0;
        for row in [[1, 2], [3, 4]] {
            for cell in row {
                nested += cell;
            }
        }
        for c in "" {
            print("never");
        }
        print(total, names, rev, empty_runs, nested);
    "#;
    assert_eq!(stdout(code), "12 3 4 5  uyk 0 10\n");

    let (status, _, err) = run("for x in 5 {}");
    assert_ne!(status, 0);
    assert!(err.contains("len()"), "stderr was: {err}");

    let (status, _, err) = run("for x in nil {}");
    assert_ne!(status, 0);
    assert!(err.contains("len()"), "stderr was: {err}");
}

#[test]
fn for_loops_break_continue_and_clean_up_locals() {
    let code = r#"
        fn scan() {
            let hits = "";
            for i in 0..5 {
                let outer = i * 10;
                for j in 0..5 {
                    let inner = j * 2;
                    if j == 1 {
                        continue;
                    }
                    if j == 4 {
                        break;
                    }
                    if i == 2 {
                        break;
                    }
                    hits = hits + str(outer + inner) + " ";
                    if i == 1 && j == 2 {
                        break;
                    }
                }
                hits = hits + "|";
            }
            return hits;
        }
        print(scan());
        let fires = 0;
        for i in 0..6 {
            let marker = i * 10;
            if marker == 20 {
                continue;
            }
            fires += 1;
        }
        print(fires);
        let empty_ok = 0;
        for i in 0..0 {
            empty_ok = 99;
        }
        for i in 2..=0 {
            empty_ok = 99;
        }
        let kept = 0;
        for v in [1, 2, 3, 4, 5] {
            if v % 2 == 0 {
                continue;
            }
            if v == 5 {
                break;
            }
            kept += v;
        }
        fn first_odd(n) {
            for i in 0..n {
                if i % 2 == 1 {
                    return i;
                }
            }
            return -1;
        }
        print(kept, first_odd(8), first_odd(0));
        let i = 77;
        for i in 0..3 {
            let copy = i;
        }
        print(i);
    "#;
    assert_eq!(
        stdout(code),
        "0 4 6 |10 14 ||30 34 36 |40 44 46 |\n5\n4 1 -1\n77\n"
    );
}

#[test]
fn atan2_builtin_computes_angles() {
    let code = r#"
        print(
            atan2(0, 1),
            atan2(1, 0) > 1.5707,
            atan2(1, 0) < 1.5708,
            atan2(-1, 0) < -1.5707,
            atan2(0, -1) > 3.1415,
            atan2(1, 1) > 0.7853
        );
    "#;
    assert_eq!(stdout(code), "0 true true true true true\n");

    let (status, _, err) = run("print(atan2(\"a\", 1));");
    assert_ne!(status, 0);
    assert!(
        err.contains("atan2(): argument 1 must be a number"),
        "stderr was: {err}"
    );

    let (status, _, err) = run("print(atan2(1));");
    assert_ne!(status, 0);
    assert!(
        err.contains("atan2() expects 2 argument(s), got 1"),
        "stderr was: {err}"
    );
}
