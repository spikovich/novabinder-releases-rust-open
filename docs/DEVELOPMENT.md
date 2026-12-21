# Nova Rust — сборка и разработка

Переносимая сборка для Windows x64. Код приложения написан на Rust. Зависимости зафиксированы в Cargo.lock. Встроенный браузер работает через системный Microsoft Edge WebView2 Runtime.

## Сборка

На Windows с установленными Rust и C++ Build Tools, из корня репозитория

```powershell
cargo test --locked --release
cargo build --locked --release
```

Запускаемый файл будет в target/release/nova-rust.exe. Релизы собирает GitHub Actions на Windows с MSVC, Rust 1.85.1 (см. `.github/workflows/release.yml`). Загрузчик WebView2 при такой сборке встраивается в EXE, отдельная DLL не нужна. Каждый push проверяет `.github/workflows/ci.yml`: clippy и тесты на Windows и Linux.

Кросс-компиляция с Linux через MinGW тоже работает, но такой сборке нужен WebView2Loader.dll x64 рядом с EXE. Его можно взять из NuGet-пакета Microsoft.Web.WebView2. Команды для кросс-компиляции:

```bash
rustup target add x86_64-pc-windows-gnu
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc
cargo build --release --locked --target x86_64-pc-windows-gnu
```

Тесты модели работают на Linux. Для программной отрисовки экранов выполни в каталоге проекта `cargo run --release --locked --example inspect`. Будут созданы файлы page0.ppm … page14.ppm. Для запуска основного приложения нужна Windows.

Для проверки обнаружения уже запущенной GTA V оставь окно развёрнутым и выполни в PowerShell:

```powershell
$game = Get-Process -Name GTA5,GTA5_Enhanced -ErrorAction SilentlyContinue | Where-Object MainWindowHandle | Select-Object -First 1
$env:NOVA_TEST_GTA_HWND = $game.MainWindowHandle.ToString()
cargo test --locked --release --lib detect_running_gta -- --ignored --nocapture
```

Этот тест проверяет поиск процесса и окна без смены фокуса, снимков экрана и ввода. Для проверки самого оверлея используй раздел «Связь с игрой» и инструкцию в `START.txt`.

## Как расширять

| Модуль | Назначение |
|---|---|
| model.rs | Профиль, координаты, параметры и настройки. Неизвестные поля сохраняются в extra |
| storage.rs | Состояние, резервирование, NB1, архивы, импорт и загрузка текста |
| engine.rs | План операций, подстановки, команды, очередь и фильтр видимости |
| prompt.rs | Временные значения параметров команды, проверка и черновик без отправки |
| completion.rs | Поиск по префиксу команды, навигация, синтаксис и недостающая часть названия |
| bridge.rs | Сообщения между интерфейсом и нативным потоком, таймер, сочетания |
| desk.rs | 15 разделов egui, редакторы, поиск, управление профилями |
| kit.rs | Оформление окна настроек: шрифты, палитра, отступы и общие элементы. Страницы в desk.rs берут их отсюда |
| native.rs | Win32, проверка фокуса, захват небольших областей, OCR, оверлей и исполнение |
| native/form.rs | Подтверждение на игровой панели, цифровая клавиатура и вставка параметров |
| native/suggest.rs | Опрос клавиш при наборе названия команды в игровом чате и вывод подсказок |
| main.rs | Запуск eframe и WebView2 |
| extensions.rs | Разбор и добавление локальных пакетов действий без пересборки |
| assets | Каталог команд, правила, ссылки, образец пакета и значки icons.ttf |
| tests/port.rs | Регрессионные проверки |

Для нового текстового действия сделай копию assets/extra.nrp. В JSON задаются format со значением nova-rust-pack-1, name и buttons. Требуются уникальные id и title. Виды кнопок — reply, command, chat, punish, click и steps. Команды используют params с label, kind, key, ask и value. Перетащи пакет в окно и подтверди импорт. При конфликте ID пакет отклоняется целиком. Клавиши очищаются и автоматическая отправка обычных кнопок выключается при импорте. Явные шаги макроса всё равно исполняются при вызове, проверь их перед использованием.

Для нового действия с собственной логикой добавь вариант Op, генерацию в engine.rs и обработку в Task::run в native.rs, затем редактор в desk.rs и тесты. Не передавай в очередь план для другой активной игры. Для внешней интеграции используй отдельный тип сообщения в bridge.rs и обрабатывай результаты в потоке интерфейса. Не сохраняй секреты в открытых JSON.

Список ограничений находится в [STATUS.md](STATUS.md). Данные лежат в NovaData рядом с EXE, а если туда писать нельзя, то в %LOCALAPPDATA%\NovaRust\NovaData (см. `storage::home`). Не публикуй эту папку, в ней данные пользователя.
