# Tone

[Репозиторий](https://github.com/genwww88/tone) · [Releases](https://github.com/genwww88/tone/releases)

Файловый менеджер для Linux на Rust (egui/eframe). Одно окно, тёмный интерфейс; фон и цвета берутся из текущих обоев рабочего стола. Без WebView, браузера, Python и сети.

![Tone — список файлов](docs/main.png)

## Возможности

- Левая панель `Places` в духе Dolphin: `Home`, `Desktop`, `Documents`, `Downloads`, `Pictures`, `Music`, `Videos`, `Root`. Скрывается и показывается в `Settings`, кнопкой панели в шапке или клавишей `F9`.
- Таблица файлов: `Name`, `Type`, `Size`, `Modified`; папки всегда выше файлов; сортировка по клику на заголовок.
- Размер папок считается рекурсивно в фоне. Если часть вложенных папок недоступна, размер показывается со знаком `≥`.
- Тип файла определяется по MIME (`shared-mime-info` / `xdg-mime`): `Folder`, `JSON document`, `Message catalog`, `STL 3D model` и т. п.
- `Properties` (контекстное меню или `Alt+Enter`):
  - `General`: путь, MIME, даты, владелец, группа, права; содержимое папки (`Calculated · размер (байты)`, число файлов, папок, ссылок и прочих объектов);
  - `Permissions`: чтение/запись/исполнение для владельца, группы и остальных, применение через `chmod`;
  - `Disk Usage` открывает встроенное окно с распределением места по элементам папки (размеры считаются в фоне);
  - `Change Icon...` открывает встроенное окно выбора файла и задаёт свою иконку из PNG, JPEG, WebP, ICO, BMP или GIF; `Reset` возвращает стандартную.
- Операции: открытие, новая папка, новый файл, переименование, копирование, вырезание, вставка, перемещение в корзину freedesktop (`~/.local/share/Trash`), перетаскивание файлов из других окон (копирование в текущую папку).
- Встроенное окно выбора файла в духе Dolphin: `Places` и `Devices` слева, переходы и хлебные крошки, таблица `Name / Size / Date`, поле `Name`, фильтр `File type`, `Open` / `Cancel`. Используется для `Change Icon...`. Через `xdg-desktop-portal` это же окно работает для других приложений в режимах: открыть один или несколько файлов, выбрать папку, сохранить файл (с подтверждением перезаписи) и сохранить несколько файлов в папку (с уникальными именами при совпадении).
- Поиск по текущей папке, показ скрытых файлов, переход по пути, назад/вперёд/наверх, быстрые места.
- `Tone`: следование цвету обоев, ручные пресеты (`Sand`, `Olive`, `Sea`, `Indigo`, `Rose`, `Graphite`) и обновление тона по кнопке.
- `Settings`: включение и выключение горячих клавиш; показ или скрытие левой панели `Places`.

## Цвет и обои

При запуске приложение сразу проверяет обои и затем повторяет проверку каждые ~1,5 секунды: из картинки извлекается тон (оттенок для фона, акцент для папок и элементов управления). При смене обоев тема и фон обновляются автоматически.

Поддерживаются: `TON_WALLPAPER`, Quickshell / illogical-impulse (`~/.config/illogical-impulse/config.json`, `~/.local/state/quickshell/user/generated/wallpaper/path.txt`), waypaper, hyprpaper (`hyprctl hyprpaper listactive`), KDE Plasma, `swaybg`/`swww`/`mpvpaper` в конфигах Hyprland, Sway, feh, Nitrogen, GNOME/Cinnamon/MATE (`gsettings`). Файлы без расширения (например, `~/Downloads/jpg`) поддерживаются; для JXL и видео используется `ffmpeg`.

Если обои не найдены, остаётся ручной тон. Кэш (`~/.cache/ton/wallpaper.json`, `wallpaper-backdrop.rgba`, `wallpaper-thumb.rgba`) хранит тон, превью и размытый фон: при повторном запуске фон и палитра применяются с первого кадра, без тёмной заставки на время декодирования обоев.

## Запуск и установка

```bash
cd tone
./run.sh              # собрать при необходимости и запустить
./run.sh --build      # только cargo build --release
./install.sh          # ~/.local/bin/ton, пункт меню «Tone», иконки
./set-default.sh      # сделать Tone файловым менеджером и окном выбора файла по умолчанию
./unset-default.sh    # вернуть прежние файловый менеджер и FileChooser
./uninstall.sh        # удалить бинарник, ярлык и иконки (настройки остаются)
```

`set-default.sh`:
- назначает `ton.desktop` обработчиком `inode/directory` (файловый менеджер по умолчанию);
- регистрирует Tone как бэкенд `xdg-desktop-portal` для `org.freedesktop.impl.portal.FileChooser` (в `hyprland-portals.conf`, с резервной копией `.ton-backup`) и запускает `ton-portal.service`;
- после этого другие приложения, использующие портал (GTK/Qt/Electron/zenity и т. п.), показывают встроенное окно выбора файла Tone: `OpenFile` (включая `multiple` и `directory`), `SaveFile` и `SaveFiles`, а также `filters`, `current_filter`, `current_folder`, `current_name`, `current_file`, `accept_label` и `choices`;
- для Qt-приложений с темой KDE (например, Telegram при `QT_QPA_PLATFORMTHEME=kde`) включает `PLASMA_INTEGRATION_USE_PORTAL=1`: без неё KDE-тема открывает собственный файловый диалог в обход портала. Переменная прописывается в `~/.config/environment.d/60-ton-portal.conf` (начнёт действовать после перезахода в сессию) и в текущее окружение systemd; уже запущенные приложения нужно перезапустить;
- режимы командной строки: `ton --pick-file` — автономное окно выбора файла (путь печатается в stdout), `ton --portal-service` — D-Bus-бэкенд портала.

Если Qt-приложение (Telegram) всё ещё открывает свой диалог, проверьте, что оно запущено с `PLASMA_INTEGRATION_USE_PORTAL=1`: например, полностью закройте Telegram и запустите `PLASMA_INTEGRATION_USE_PORTAL=1 Telegram --` (или перезайдите в сессию, чтобы переменная из `environment.d` подхватилась лаунчером).

Можно передать папку или файл аргументом: `ton ~/Downloads` (откроется папка с этим файлом). Переменные окружения: `TON_START_DIR`, `TON_WALLPAPER`, `TON_NO_OPEN=1` (не запускать системные приложения).

Настройки: `~/.config/ton/prefs.json` (синхронизация, ручной тон, скрытые файлы, сортировка, `shortcuts_enabled`, `places_enabled`). Свои иконки: `~/.config/ton/icons.json`.

## Горячие клавиши

Работают, когда включены в `Settings`; `Esc` в диалогах закрывает окно всегда.

| Действие | Клавиши |
|---|---|
| Назад / вперёд | `Alt+←` / `Alt+→` |
| Наверх | `Alt+↑` или `Backspace` |
| Перейти по пути | `Ctrl+L` |
| Обновить | `F5` |
| Панель Places | `F9` |
| Поиск | `Ctrl+F` или `/` |
| Новая папка / новый файл | `Ctrl+Shift+N` / `Ctrl+Alt+N` |
| Переименовать | `F2` |
| Свойства | `Alt+Enter` |
| Копировать / вырезать / вставить | `Ctrl+C` / `Ctrl+X` / `Ctrl+V` |
| В корзину | `Delete` |
| Выделить всё | `Ctrl+A` |
| Скрытые файлы | `Ctrl+H` |
| Открыть | `Enter` |
| В начало / в конец списка | `Home` / `End` |
| Снять выделение / закрыть | `Esc` |
| Выход | `Ctrl+Q` |

Мышь: клик — выбор, `Ctrl`/`Shift` — несколько, двойной клик — открыть, правый клик — меню.

## Сборка и тесты

```bash
cargo test
cargo build --release
```

Зависимости: Rust (edition 2021), Linux с OpenGL/X11 или Wayland (`libGL`, `libX11`/`libwayland-client`). Необязательные системные утилиты: `xdg-mime` (типы файлов без расширения), `ffmpeg` (JXL и видео-обои).

Шрифты Manrope и JetBrains Mono (SIL OFL 1.1) встроены в бинарник.

## Ограничения

- В папке показываются первые 6000 элементов; если лимит достигнут, внизу списка появляется соответствующая строка.
- Своя иконка — только растровая; SVG не декодируется.
- Размеры папок и `Contents` считаются по метаданным, без чтения файлов и без перехода по ссылкам; при ошибках доступа размер помечается `≥`.

## Лицензия

MIT (см. [LICENSE](LICENSE)). Шрифты Manrope и JetBrains Mono распространяются по SIL Open Font License 1.1.

## Скриншоты

Главный экран — наверху страницы.

Окно выбора файла (в `Change Icon...`):

![Окно выбора файла](docs/picker.png)

Автономное окно выбора файла для других приложений (через `xdg-desktop-portal`):

![Open File](docs/open_file.png)

| Properties | Disk Usage |
|---|---|
| ![Properties](docs/properties.png) | ![Disk Usage](docs/disk_usage.png) |

| Tone | Settings |
|---|---|
| ![Tone](docs/tone.png) | ![Settings](docs/settings.png) |
