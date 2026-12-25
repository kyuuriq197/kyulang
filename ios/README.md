# kyu DOOM для iOS

Нативный iOS-порт: `kyu` (байткод-VM на Rust) собирается в статическую
библиотеку `libkyulang.a`, а приложение на Swift/UIKit запускает
`examples/doom.kyu` и рисует кадры через `CALayer` + `CADisplayLink`.
Управление — экранные кнопки, которые передают в VM коды клавиш `kyu`.

```
Rust-ядро (src/mobile.rs, staticlib)
        │  kyu_app_copy_frame  ──►  RGBA-кадр 320×200
        │  kyu_app_key         ◄──  нажатия кнопок
        ▼
Swift (ios/KyuDoom)
  KyuEngine.swift          обёртка C ABI
  GameViewController.swift CADisplayLink → слой, жизненный цикл
  TouchControlsView.swift  кнопки: d-pad, RUN, FIRE, поворот, 1/2, R
```

## Что нужно

- **Mac с macOS и Xcode 15+** (SDK iOS). На Windows/Linux собрать и подписать
  iOS-приложение нельзя: Apple не поставляет iOS SDK и подпись для других ОС.
  Rust-ядро при этом можно проверить и на Windows:
  `cargo check --lib --no-default-features --features mobile --target aarch64-apple-ios`.
- Rust через [rustup](https://rustup.rs) и цели для iOS:

```bash
rustup target add aarch64-apple-ios aarch64-apple-ios-sim x86_64-apple-ios
```

## Быстрый старт

1. Открой проект в Xcode:

   ```bash
   open ios/KyuDoom.xcodeproj
   ```

2. Выбери симулятор (например, iPhone 15 / iPhone SE) и нажми **Run (⌘R)**.
   Xcode сам запустит build phase **Build Rust core** → `ios/build_rust.sh`,
   которая соберёт `libkyulang.a` под нужную платформу в `ios/Libs/<platform>/`
   и слинкует его с приложением. `examples/doom.kyu` копируется в бандл как
   ресурс — отдельно ничего класть не нужно.

3. **На реальный iPhone:** в Xcode выбери target `KyuDoom` → вкладка
   *Signing & Capabilities* → выбери свою команду (Apple ID, бесплатный
   personal team тоже подходит, приложение живёт 7 дней; платный — год) и
   при необходимости поменяй Bundle Identifier (`com.example.kyudoom`).
   Подключи iPhone по кабелю, выбери его в качестве destination и нажми Run.
   На телефоне при первом запуске нужно разрешить приложению запуск в
   *Настройки → Основные → VPN и управление устройством*.

Сборка из терминала (без открытия Xcode):

```bash
# симулятор:
xcodebuild -project ios/KyuDoom.xcodeproj -scheme KyuDoom \
  -configuration Debug -destination 'platform=iOS Simulator,name=iPhone 15' build

# устройство (нужен DEVELOPMENT_TEAM, проще выбрать его в Xcode):
open ios/KyuDoom.xcodeproj
```

Только Rust-ядро (без Xcode):

```bash
bash ios/build_rust.sh                                   # симулятор (arm64 + x86_64)
PLATFORM_NAME=iphoneos bash ios/build_rust.sh            # устройство (arm64)
```

## Сборка в GitHub Actions

Быстрые проверки — workflow **CI** (`.github/workflows/ci.yml`) на каждом
push/PR. Он идёт на `ubuntu-latest`, запускается за секунды и не зависит от
медленных macOS-раннеров:

- `python3 ios/check_project.py` — связи Xcode-проекта;
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`;
- `cargo test` (десктоп) и `cargo test --no-default-features --features mobile`;
- `cargo check` Rust-ядра под `aarch64-apple-ios`, `aarch64-apple-ios-sim`,
  `x86_64-apple-ios`;
- `swiftc -parse` для всех Swift-файлов (синтаксис, без iOS SDK).

Полная сборка `.app` в Xcode — workflow **iOS** (`.github/workflows/ios.yml`)
на `macos-15-intel`, запускается на push, PR и вручную:

- job **`core-tests`**:
  1. **Check Xcode availability** — `xcodebuild -version`;
  2. **Validate Xcode project wiring** — `python3 ios/check_project.py`;
  3. **Run Core tests** — `rustup target add ...`, `cargo test` (десктоп) и
     `cargo test --no-default-features --features mobile`;
  4. **Build iOS Simulator app** — `xcodebuild -sdk iphonesimulator
     -destination 'generic/platform=iOS Simulator' CODE_SIGNING_ALLOWED=NO`;
     Rust-ядро собирается build phase через `build_rust.sh`.
- job **`unsigned-ipa`** (после `core-tests`, на push/ручном запуске):
  **Build unsigned iOS device app** (`xcodebuild -configuration Release
  -sdk iphoneos`, без подписи), **Package unsigned IPA** и артефакт
  `kyudoom-unsigned-ipa` (`KyuDoom-unsigned.ipa`, хранится 7 дней).

macOS-раннеры GitHub иногда стоят в очереди по 10+ минут — в это время
результат `CI` на Linux уже готов.

Проверить связи проекта локально (работает на любой ОС с Python 3):

```bash
python3 ios/check_project.py
```

## Управление

Телефон держи горизонтально (портрет заблокирован в `Info.plist`).

| Кнопка на экране | Клавиша kyu | Действие |
|---|---|---|
| `▲` / `▼` | `W` / `S` | идти вперёд / назад |
| `◀` / `▶` (слева) | `A` / `D` | стрейф влево / вправо |
| `RUN` | `Shift` | бег |
| `↺` / `↻` (справа) | `Q` / `E` | поворот влево / вправо |
| `FIRE` | `Space` | стрелять |
| `1` / `2` | `1` / `2` | пистолет / дробовик |
| `R` | `R` | перезапустить уровень (после смерти/победы — с начала) |

Кнопки полупрозрачные, поддерживают мультитач (можно одновременно бежать,
поворачивать и стрелять). При уходе приложения в фон VM останавливается, при
возврате — запускается заново.

## Как это устроено

- **`src/mobile.rs`** (фича `mobile`): «виртуальное окно» вместо `minifb`.
  VM работает в фоновом потоке. `window(...)` с `scale > 0` включает мобильный
  режим, `present()` публикует RGBA-кадр, сбрасывает флаг `key_pressed` и
  ждёт следующий кадр с учётом `set_fps`; при `kyu_app_stop` возвращает
  `false`, и игровой цикл `kyu` штатно завершается.
- **C ABI** (`ios/KyuDoom/kyu_mobile.h`): `kyu_app_new/start/stop/free`,
  `kyu_app_copy_frame`, `kyu_app_key`, `kyu_app_status`, `kyu_app_last_error`,
  `kyu_app_title`. Кадр — RGBA 320×200 (4 байта на пиксель, alpha 255).
- **`GameViewController`** крутит `CADisplayLink`: каждый тик забирает новый
  кадр через `KyuEngine.pollFrame()` и кладёт `CGImage` в `CALayer` с
  `magnificationFilter = .nearest` (пиксели остаются чёткими, слой
  масштабируется с сохранением пропорций 16:10). Ошибки компиляции/выполнения
  скрипта показываются текстом поверх экрана.
- **`TouchControlsView`** — обычные `UIButton` с несколькими касаниями;
  касание → `kyu_app_key(app, code, 1)`, отпускание → `0`.

## Изменение игры

- Исходник игры — общий `examples/doom.kyu`; после правок достаточно
  пересобрать приложение в Xcode (ресурс копируется заново).
- Своя игра: положи `.kyu` в `ios/KyuDoom/` (или добавь ссылку в
  `project.pbxproj` → Build Phases → Copy Bundle Resources) и поменяй
  `url(forResource: "doom", withExtension: "kyu")` в `GameViewController.swift`.
- Десктопная сборка (`cargo test`, `cargo run --release -- examples/doom.kyu`)
  не затронута: `minifb` подключается только с feature `desktop` (по умолчанию).

## Проверено без Mac

- `cargo test --no-default-features --features mobile` — 6 тестов мобильного
  моста, включая запуск настоящего `doom.kyu` через C ABI с подачей `W`/`Space`
  и проверкой кадров.
- `cargo check --lib --no-default-features --features mobile` для
  `aarch64-apple-ios`, `aarch64-apple-ios-sim`, `x86_64-apple-ios`.
- `cargo build --lib --release --no-default-features --features mobile --target ...`
  для всех трёх целей — статические библиотеки собираются, в `libkyulang.a`
  для устройства присутствуют все символы `kyu_app_*`.
- `python3 ios/check_project.py` — статическая проверка связей Xcode-проекта.
- Синтаксис Swift-файлов проверяется в CI через `swiftc -parse` (Linux).
- Полная сборка Swift-кода и Xcode-проекта — в workflow **iOS**
  (`.github/workflows/ios.yml`, раннер `macos-15-intel`); результат — в логе
  job'ов `core-tests` / `unsigned-ipa` и в артефакте `kyudoom-unsigned-ipa`.
