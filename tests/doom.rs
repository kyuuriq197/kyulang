use std::path::PathBuf;
use std::process::Command;

const DOOM: &str = include_str!("../examples/doom.kyu");
const MARKER: &str = "// ==== MAIN ====";

fn doom_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("examples")
        .join("doom.kyu")
}

#[test]
fn doom_example_parses_and_compiles_with_its_main_loop() {
    let source = std::fs::read_to_string(doom_path()).expect("examples/doom.kyu should exist");
    assert!(source.contains(MARKER), "the main-loop marker is missing");
    assert!(
        source.contains("window(\"kyu DOOM\", W, H, 3);"),
        "the window setup is missing"
    );

    let tokens = kyulang::lexer::lex(&source).expect("doom.kyu should lex");
    let program = kyulang::parser::parse(&tokens).expect("doom.kyu should parse");
    kyulang::compiler::compile(&program).expect("doom.kyu should compile");
}

#[test]
fn doom_headless_gameplay() {
    let prefix = DOOM
        .split(MARKER)
        .next()
        .expect("marker should split doom.kyu");
    let driver = r#"
window("doom test", W, H, 0);
set_fps(0);

fn frame_sum() {
    let s = 0;
    let yy = 4;
    while yy < VIEW_H {
        let xx = 4;
        while xx < W {
            s += pixel_at(xx, yy);
            xx += 17;
        }
        yy += 13;
    }
    return s;
}

// Texture / shading tables built at startup.
print("tables", len(WALL_TEX), len(ENEMY_TEX), len(PICKUP_TEX), len(FIRE_TEX), len(PORTAL_TEX), len(FLOOR_COL), len(ZBUF));

// Start of level 1.
new_game();
print("start", LEVEL, len(enemies), foes, len(pickups), exit_active, hp, ammo, has_shotgun, weapon, exit_x, exit_y);

// Rendering changes with the view direction and actually draws pixels.
clear(0);
render();
let fs1 = frame_sum();
ang = 1.5708;
render();
let fs2 = frame_sum();
print("render differs", fs1 != fs2, fs1 > 0);
print("pixels", pixel_at(10, 20) != 0, pixel_at(10, 175) != 0);

// Movement and wall collision.
new_game();
pos_x = 1.5;
pos_y = 1.5;
move_player(-5.0, 0.0);
let bx = pos_x;
move_player(0.5, 0.0);
print("collision", blocked(0.5, 0.5), bx, pos_x);

// Pistol damage, cooldown and a kill.
new_game();
pos_x = 10.5;
pos_y = 10.5;
ang = 0.0;
enemies[0] = { x: 12.5, y: 10.5, kind: 0, hp: 60, state: 0, awake: 0, atk_cd: 99.0, hurt_t: 0, die_t: 0, phase: 0.0 };
let hp0 = enemies[0].hp;
try_fire();
let hp1 = enemies[0].hp;
print("pistol", hp0 - hp1 >= 17, hp0 - hp1 <= 23, foes, fire_cd > 0, muzzle_t > 0);
let guard = 0;
while enemies[0].state == 0 && guard < 10 {
    update(0.31);
    try_fire();
    guard += 1;
}
print("killed", enemies[0].state, enemies[0].hp, foes, exit_active);

// Shotgun spread damage and empty-shell handling.
new_game();
notice_t = 0;
pos_x = 10.5;
pos_y = 10.5;
ang = 0.0;
has_shotgun = true;
weapon = 1;
ammo = 10;
enemies = [{ x: 12.0, y: 10.5, kind: 2, hp: 140, state: 0, awake: 0, atk_cd: 99.0, hurt_t: 0, die_t: 0, phase: 0.0 }];
foes = 1;
try_fire();
let brute_hp = enemies[0].hp;
print("shotgun", ammo, fire_cd, muzzle_kind, brute_hp >= 40, brute_hp <= 70);
weapon = 1;
ammo = 0;
fire_cd = 0.0;
try_fire();
print("empty", ammo, fire_cd, notice);

// Pickups: shotgun, shells, medkit, and medkit left alone at full health.
new_game();
pos_x = 12.5;
pos_y = 8.5;
update(0.016);
print("shotgun pickup", has_shotgun, weapon, ammo, len(pickups), notice);
pos_x = 3.5;
pos_y = 16.5;
update(0.016);
print("shells pickup", ammo, len(pickups));
hp = 40;
pos_x = 21.5;
pos_y = 5.5;
update(0.016);
print("medkit pickup", hp, len(pickups));
pickups = [{ x: 21.5, y: 5.5, kind: 0 }];
hp = 100;
update(0.016);
print("full hp medkit", hp, len(pickups));

// Enemies: fireballs, melee, brute volley.
new_game();
pos_x = 10.5;
pos_y = 10.5;
ang = 0.0;
hp = 100;
enemies = [{ x: 12.5, y: 10.5, kind: 0, hp: 60, state: 0, awake: 1, atk_cd: 0.0, hurt_t: 0, die_t: 0, phase: 0.0 }];
foes = 1;
game_time = 0.0;
update(0.05);
let fb = len(fireballs);
let gi = 0;
while gi < 40 && hp == 100 {
    update(0.016);
    gi += 1;
}
print("imp", fb, hp, hurt_t > 0, len(fireballs));

new_game();
pos_x = 10.5;
pos_y = 10.5;
hp = 100;
enemies = [{ x: 11.5, y: 10.5, kind: 1, hp: 40, state: 0, awake: 1, atk_cd: 0.0, hurt_t: 0, die_t: 0, phase: 0.0 }];
update(0.016);
print("zombie melee", hp, hurt_t > 0);

new_game();
pos_x = 10.5;
pos_y = 10.5;
hp = 100;
enemies = [{ x: 13.5, y: 10.5, kind: 2, hp: 140, state: 0, awake: 1, atk_cd: 0.0, hurt_t: 0, die_t: 0, phase: 0.0 }];
update(0.016);
print("brute volley", len(fireballs), hp);

// Closed exit does nothing; clearing every foe opens it and advances levels.
new_game();
pos_x = exit_x;
pos_y = exit_y;
update(0.016);
print("closed exit stays", LEVEL, len(enemies));
pos_x = 11.5;
pos_y = 10.5;
for k in 0..len(enemies) {
    damage_enemy(k, 1000, 0, 0);
}
print("cleared", foes, exit_active, notice);
hp = 50;
pos_x = exit_x;
pos_y = exit_y;
update(0.016);
print("level2", LEVEL, len(enemies), foes, hp, exit_x, exit_y, exit_active, notice, pos_x, pos_y);

pos_x = exit_x;
pos_y = exit_y;
update(0.016);
print("l2 exit closed", LEVEL, len(enemies));
pos_x = spawn_x(1);
pos_y = spawn_y(1);
for k in 0..len(enemies) {
    damage_enemy(k, 1000, 0, 0);
}
pos_x = exit_x;
pos_y = exit_y;
update(0.016);
print("level3", LEVEL, len(enemies), foes, exit_active, notice);

pos_x = spawn_x(2);
pos_y = spawn_y(2);
for k in 0..len(enemies) {
    damage_enemy(k, 1000, 0, 0);
}
pos_x = exit_x;
pos_y = exit_y;
update(0.016);
print("victory", game_state, LEVEL);

// Death, restart and a fresh game.
new_game();
has_shotgun = true;
ammo = 40;
weapon = 1;
hp = 5;
hurt_player(10);
print("dead", hp, game_state, hurt_t > 0);
restart_level();
print("restart", hp, ammo, has_shotgun, weapon, game_state, len(enemies), foes, notice);
game_state = 2;
new_game();
print("new game", hp, ammo, has_shotgun, weapon, game_state, LEVEL, foes);
"#;

    let dir = std::env::temp_dir();
    let path = dir.join(format!("kyu_doom_test_{}.kyu", std::process::id()));
    std::fs::write(
        &path,
        format!("{prefix}\n// ---- test driver ----\n{driver}"),
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_kyu"))
        .arg(&path)
        .output()
        .expect("failed to run kyu");
    let _ = std::fs::remove_file(&path);

    let stdout = String::from_utf8_lossy(&output.stdout).replace("\r\n", "\n");
    let stderr = String::from_utf8_lossy(&output.stderr).replace("\r\n", "\n");
    assert_eq!(
        output.status.code(),
        Some(0),
        "doom driver failed, stderr:\n{stderr}\nstdout:\n{stdout}"
    );

    let expected = "\
tables 12288 3 3 2 2048 8 320
start 0 6 6 4 false 100 16 false 0 1.5 1.5
render differs true true
pixels true true
collision true 1.5 2
pistol true true 6 true true
killed 1 0 5 false
shotgun 9 0.85 1 true true
empty 0 0.35 OUT OF SHELLS - PRESS 1
shotgun pickup true 1 22 3 GOT THE SHOTGUN! PRESS 2
shells pickup 30 2
medkit pickup 65 1
full hp medkit 100 1
imp 1 88 true 0
zombie melee 92 true
brute volley 3 100
closed exit stays 0 6
cleared 0 true ALL FOES DOWN - REACH THE GREEN PORTAL
level2 1 8 8 65 26.5 1.5 false LEVEL 2 - TECH LAB 13.5 16.5
l2 exit closed 1 8
level3 2 10 10 false LEVEL 3 - HELLGATE
victory 2 2
dead 0 1 true
restart 100 40 true 1 0 6 6 LEVEL RESTARTED
new game 100 16 false 0 0 0 6
";
    assert_eq!(stdout, expected, "stderr:\n{stderr}");
}
