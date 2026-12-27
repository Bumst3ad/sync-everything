# Sync Everything

Нативное приложение на Rust (`egui`/`eframe`) + CLI для синхронизации чувствительности мыши между 3D-шутерами (**CS2**) и 2D-играми / рабочим столом (**League of Legends**, **Windows Desktop**).

## Зачем это нужно

В 2D (Windows, LoL) ползунок скорости имеет грубые ступеньки (`0.25×`, `0.375×`, `0.5×`, `0.75×`, `0.875×`, `1.0×`), поэтому выставить точный эквивалент сенсы из CS2 (например, **287.5 eDPI** при `800 DPI × 1.3` на 1080p) обычным меню невозможно.

`sync-everything` решает это тремя режимами:

1. **Везде одинаково (Global RawAccel):** выставляет точный дробный `Sens multiplier` в RawAccel для Windows и LoL (`MouseSpeed = 50`, Windows `6/11`) и компенсирует сенсу в конфиге CS2 (`orig_sens / mult`).
2. **Авто-профили по играм (Watcher):** фоновый поток отслеживает активное окно (`League of Legends.exe`, `cs2.exe`, рабочий стол) и вызывает `writer.exe` от RawAccel с нужным профилем.
3. **Без RawAccel (ручной):** рассчитывает ближайший шаг ползунка LoL/Windows с процентом ошибки и оптимальный аппаратный DPI (кратно 50) + новую сенсу в CS2.

## Структура workspace

- `crates/sync-core` — чистое математическое ядро (Monitor Distance MDV/MDH, 4:3 stretched, компенсация CS2, таблицы WPS/LoL, пресеты Valorant/Dota 2).
- `crates/sync-platform` — поиск и безопасное обновление конфигов (`.sync-everything.bak` бэкапы), работа с RawAccel JSON / `writer.exe`, watcher активного окна Windows.
- `crates/sync-cli` — консольный инструмент (`calc`, `apply`, `watch`, `restore`).
- `crates/sync-gui` — нативный интерфейс на `eframe`/`egui`.

## Быстрый старт

```bash
# Расчёт с пошаговой математикой
cargo run -p sync-cli -- calc --dpi 800 --cs2-sens 1.3 --width 1920 --height 1080 --breakdown

# Предпросмотр изменений без записи файлов
cargo run -p sync-cli -- apply --dry-run

# Запуск GUI
cargo run -p sync-gui

# Тесты
cargo test --workspace
```

## Настройка на Windows

1. В Windows выставьте скорость указателя **6/11** и выключите **«Повышенную точность установки указателя»**.
2. Для максимальной точности установите [RawAccel](https://github.com/RawAccelOfficial/rawaccel) (подписанный kernel-драйвер, совместим с Vanguard / FACEIT / VAC).
3. Укажите путь к папке с `writer.exe` (или нажмите **«Найти»** в приложении).
4. **Совет для LoL:** при низкой точной сенсе (~288–335 eDPI) удобно включить `Mouse Button Drag Scroll` на среднюю кнопку мыши (как в Dota 2) — тогда двигать камеру можно прямо из центра экрана.
