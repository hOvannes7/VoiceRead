<div align="center">

<img src="docs/images/logo.png" width="112" height="112" alt="VoiceRead">

<h1>VoiceRead</h1>

<p><b>Локальная озвучка выделенного текста для Windows: выделил → нажал кнопку → услышал.</b><br>
Десктоп-помощник на Rust и ONNX Runtime с TTS-моделью GigaEdge от Salute Developers.</p>

<p>
<img src="https://img.shields.io/badge/Windows-10%20%7C%2011-0078D4?style=for-the-badge&logo=windows&logoColor=white" alt="Windows 10 | 11">
<img src="https://img.shields.io/badge/Rust-2021-000000?style=for-the-badge&logo=rust&logoColor=white" alt="Rust 2021">
<img src="https://img.shields.io/badge/version-0.3.0-2ea44f?style=for-the-badge" alt="Версия 0.3.0">
<img src="https://img.shields.io/badge/license-MIT-2ea44f?style=for-the-badge" alt="MIT">
</p>

<p>
<a href="#о-проекте">О проекте</a> ·
<a href="#возможности">Возможности</a> ·
<a href="#скриншоты">Скриншоты</a> ·
<a href="#дизайн-кнопки">Дизайн кнопки</a> ·
<a href="#установка">Установка</a> ·
<a href="#настройки">Настройки</a> ·
<a href="#сборка-из-исходников">Сборка</a>
</p>

<img src="docs/images/hero.jpg" width="900" alt="VoiceRead — локальная озвучка выделенного текста">

</div>

## О проекте

`VoiceRead` — небольшое приложение для Windows: висит синим значком в системном трее, при выделении текста рядом с курсором появляется круглая кнопка с динамиком, нажал — текст озвучен. Кнопка показывается **слева** от курсора, чтобы не накладываться на кнопку [VoiceType](https://github.com/hOvannes7/VoiceType). `VoiceRead` и `VoiceType` — программы одного семейства: VoiceType превращает голос в текст, а VoiceRead — выделенный текст в голос. Синтез полностью локальный: открытая TTS-модель **GigaEdge** из [salute-developers/giga-edge-sdk](https://github.com/salute-developers/giga-edge-sdk) (модуль `tts`, бэкенд `vits`) и веса [ai-sage/GigaEdge-Models](https://huggingface.co/ai-sage/GigaEdge-Models) (папка `tts/`, ~267 МБ). Инференс — ONNX Runtime 1.31.0 через крейт `ort` 2.0.0-rc.15. Ни сети, ни аккаунтов.

## Возможности

- **Кнопка рядом с курсором.** Выделил текст мышью или двойным кликом — слева от курсора появилась круглая кнопка с динамиком. Если слева места нет — покажется справа. Фокус у приложения кнопка не забирает.
- **Озвучка в один клик.** Нажал — идёт синтез (спиннер на кнопке), затем воспроизведение: кнопка разворачивается в капсулу со «стоп» и волной в такт речи. Клик во время синтеза или чтения — отмена/стоп. После окончания кнопка сама скрывается (или через заданное время).
- **Потоковое чтение.** Текст режется на предложения; первая фраза начинает звучать, пока синтезируются следующие, — не нужно ждать весь абзац.
- **Три голоса.** Женский (`voice_1`), мужской (`voice_2`) и «мужской 2» (`voice_3`) — переключаются на лету из настроек или меню трея.
- **Три дизайна кнопки:** «Классика», «Стекло», «Зелёный» — меняются в настройках, иконка в трее подстраивается.
- **Волна по реальной громкости речи.** RMS-огибающая окнами 30 мс с шагом 40 мс, до 14 столбиков, новый справа; на маленькой кнопке столбиков меньше.
- **Не портит буфер обмена.** Выделение читается через Ctrl+C, но старое содержимое буфера возвращается обратно — с проверкой поколения буфера и повторами при занятом буфере (метод из VoiceType). Если за это время ты скопировал что-то своё, буфер не затирается.
- **Умная нормализация текста.** Числа с падежами и согласованием («21 пациента» → «двадцать одного пациента»), даты и время, единицы, деньги и проценты, сокращения, телефоны, ссылки, латиница (`english.dict` + транслитерация), ударения, «ё», омографы, паузы. Вопросы читаются с восходящей интонацией.
- **Настройки на лету.** Голос, скорость речи 0,5–2,0×, живость голоса, разброс темпа, автоскрытие кнопки, стиль и сторона кнопки, размер, отступ от курсора, горячая клавиша — окно в духе VoiceType, всё применяется и сохраняется сразу.
- **Русский и английский интерфейс.** Язык переключается на лету во вкладке «Общее» — окно настроек, меню трея и подсказки сразу переводятся. Там же — автозапуск вместе с Windows и сведения о программе.
- **Трей и горячая клавиша.** Меню «Озвучить выделенное», «Настройки…», выбор голоса и стороны кнопки, «Выход»; глобальная клавиша `Ctrl+Alt+S` (переключается в настройках), однократный запуск.

## Скриншоты

<table width="100%" align="center">
  <tr>
    <td align="center" width="50%"><b>Озвучка</b></td>
    <td align="center" width="50%"><b>Кнопка</b></td>
  </tr>
  <tr>
    <td align="center" width="50%"><img src="docs/images/settings-voice.png" width="420" alt="Раздел «Озвучка»"></td>
    <td align="center" width="50%"><img src="docs/images/settings-button.png" width="420" alt="Раздел «Кнопка»"></td>
  </tr>
  <tr>
    <td align="center" width="50%">Голос, скорость, живость голоса, разброс темпа, автоскрытие</td>
    <td align="center" width="50%">Стиль, сторона, размер, отступ и горячая клавиша</td>
  </tr>
</table>

<table width="100%" align="center">
  <tr>
    <td align="center" width="50%"><b>Общее</b></td>
    <td align="center" width="50%"><b>English UI</b></td>
  </tr>
  <tr>
    <td align="center" width="50%"><img src="docs/images/settings-general.png" width="420" alt="Раздел «Общее»"></td>
    <td align="center" width="50%"><img src="docs/images/settings-general-en.png" width="420" alt="General settings in English"></td>
  </tr>
  <tr>
    <td align="center" width="50%">Язык интерфейса, запуск вместе с Windows, сведения о программе</td>
    <td align="center" width="50%">Язык переключается на лету</td>
  </tr>
</table>

## Дизайн кнопки

<p align="center">
  <img src="docs/images/button-styles.png" width="620" alt="Три дизайна кнопки: Классика, Стекло, Зелёный">
</p>

<p align="center">
  <img src="docs/images/button-wave.png" width="620" alt="Капсула со «стоп» и волной уровня громкости в трёх стилях">
</p>

- **Классика** — синий круг с динамиком; при синтезе и чтении — тёмная капсула с красной кнопкой «стоп» и белой волной громкости.
- **Стекло** — светлая матовая капсула, тёмный динамик и красная кнопка «стоп».
- **Зелёный** — зелёная палитра, белая капсула и зелёные волны-линии по уровню голоса.

Состояния: `Idle` — динамик, `Busy` — спиннер, `Playing` — капсула со «стоп» и волной, `Error` — янтарный «!». Размер кнопки масштабируется под DPI монитора.

## Что под капотом

- **Трей и кнопка**: `tray-icon` + слоистое окно Win32 (`WS_EX_LAYERED | WS_EX_NOACTIVATE`, `UpdateLayeredWindow`), отрисовка на `tiny-skia` в трёх стилях, волна по реальной громкости речи (`src/envelope.rs`, `src/render.rs`).
- **Выделение**: низкоуровневый хук мыши (`WH_MOUSE_LL`) ловит протяжку ≥5 px или двойной клик, затем имитируется Ctrl+C (`SendInput` с scan-кодами), проверяется смена номера буфера обмена, читается текст (`arboard`). Перед копированием буфер сохраняется (текст или картинка), после чтения возвращается, только если в нём всё ещё наш текст; при занятом буфере — повторные попытки.
- **Синтез**: `Tts::load` в фоновом потоке (~3 с), потоковый `synthesize_streaming()` по предложениям; воспроизведение — `rodio` (24 кГц mono, `StreamSource` через канал), остановка мгновенная.
- **Акустика** (`src/acoustic.rs`): `bert.onnx` (WordPiece + окна 511), `text_qf0.onnx`, метки просодии и вопросительная интонация (`question_rules.json`), `full_text.onnx`, `length_regulator.onnx`, потоковые `flow.onnx` + `decoder.onnx` (`num_frames=32`, `flow_overlap=23`, `decoder_overlap=13`), `pause_predictor.onnx`.
- **Нормализация и текст** (`src/normalize.rs`, `src/normalize/`, `src/lexicon.rs`, `src/agreement.rs`, `src/numerals.rs`, `src/latin.rs`, `src/morph_dict.rs`, `src/stress.rs`, `src/dict.rs`, `src/question_rules.rs`) — порт C++ нормализатора GigaEdge SDK: числа, падежи, даты, единицы, деньги, проценты, сокращения, латиница, ударения GEWD, «ё», омографы, паузы, `plain`/`marked`.

## Установка

**Что нужно:** Windows 10/11 x64, ~300 МБ на диске. Скачайте релиз со страницы [Releases](../../releases/latest) (или возьмите папку `release`) и распакуйте в любую папку, например `%LOCALAPPDATA%\Programs\VoiceRead`. Внутри:

```
VoiceRead\
├── VoiceRead.exe
├── models\          # модель GigaEdge TTS (~267 МБ)
├── onnxruntime\     # ONNX Runtime 1.31.0: onnxruntime.dll + onnxruntime_providers_shared.dll
├── LICENSE
└── README.txt
```

1. Запустите `VoiceRead.exe` — окна консоли нет. Через 1–4 секунды в трее (рядом с часами, возможно под стрелкой «^») появится синий значок с динамиком. Модель прогревается в фоне ~3 с, первая озвучка после этого мгновенная.
2. **Выделите текст** в любом приложении: протяните мышью или дважды кликните по слову.
3. Слева от курсора появится круглая кнопка с динамиком — **нажмите на неё**. Первая фраза начнёт звучать почти сразу.
4. Ещё раз клик по кнопке во время чтения — стоп. `Ctrl+Alt+S` делает то же самое без клика по кнопке; левый клик по значку в трее — тоже.
5. Правый клик по значку в трее — «Настройки…», выбор голоса, стороны кнопки, «Выход».

> EXE не подписан, поэтому SmartScreen может попросить подтверждение при первом запуске.

Если модели нет под рукой, её можно скачать отдельно (в папку `release\models` или в `models\` рядом с проектом):

```powershell
pip install -U huggingface_hub
hf download ai-sage/GigaEdge-Models --include "tts/*" --local-dir models
```

`onnxruntime.dll` и `onnxruntime_providers_shared.dll` — из [microsoft/onnxruntime v1.31.0](https://github.com/microsoft/onnxruntime/releases/download/v1.31.0/onnxruntime-win-x64-1.31.0.zip) (`lib\` → `onnxruntime\`), либо путь в `ORT_DYLIB_PATH`. Корень с моделью можно переопределить переменной `VOICEREAD_HOME`.

Где что лежит:

| Путь | Что это |
|---|---|
| `%LOCALAPPDATA%\VoiceRead\settings.txt` | настройки |
| `%LOCALAPPDATA%\VoiceRead\VoiceRead.log` | лог |
| `models\tts\model\` | модель GigaEdge TTS и таблицы |

## Настройки

Трей → «Настройки…» (или `VOICEREAD_OPEN_SETTINGS=1` — окно откроется сразу при старте). Окно в духе [VoiceType](https://github.com/hOvannes7/VoiceType): сайдбар, белые карточки, сегменты, слайдеры и плитки стилей с мини-превью; всё применяется на лету и сразу сохраняется.

| Раздел | Что настраивается |
|---|---|
| **Озвучка** | Голос (женский / мужской / мужской 2), скорость речи (0,5×–2,0×), живость голоса (тембр и интонация; 0–1, шаг 0,05), разброс темпа (неравномерность длительности; 0–1, шаг 0,05), автоскрытие кнопки (2 с / 5 с / 10 с / не скрывать). |
| **Кнопка** | Стиль (Классика / Стекло / Зелёный), сторона (Слева / Справа), размер кнопки (36–80 px), отступ от курсора (0–30 px), горячая клавиша (клик по полю переключает комбинацию: `Ctrl+Alt+S` → `Ctrl+Shift+S` → `Ctrl+Alt+Q` → `Ctrl+Shift+Q` → выкл.). |
| **Общее** | Язык интерфейса (Русский / English), запуск вместе с Windows (автозапуск: ключ `VoiceRead` в `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`), сведения о программе (версия, модель, чтение текста, файл настроек). |

Настройки хранятся в `%LOCALAPPDATA%\VoiceRead\settings.txt`. Если окно настроек не открывается — правьте файл:

| Поле | Назначение |
|---|---|
| `voice` | `0` — женский, `1` — мужской, `2` — мужской 2 |
| `speed` | скорость речи, 0.25–4 |
| `noise_scale` | живость голоса, 0–1 (по умолчанию 0.20) |
| `noise_scale_w` | разброс темпа, 0–1 (по умолчанию 0.00) |
| `style` | `classic` · `glass` · `green` |
| `side` | `left` · `right` — сторона кнопки от курсора |
| `auto_hide_sec` | автоскрытие кнопки, сек (0 — не скрывать) |
| `button_size` | диаметр кнопки, px (36–80) |
| `button_offset` | отступ от курсора, px (0–30) |
| `hotkey` | например `ctrl+alt+s`; пустая строка — выключено |
| `language` | `ru` · `en` — язык интерфейса |
| `autostart` | `true` · `false` — запускать вместе с Windows |

## Сборка из исходников

```
cargo build --release
```

Подходит тулчейн `x86_64-pc-windows-gnu` (редакция 2021): `ort` собран с `load-dynamic`, поэтому `onnxruntime.lib` не нужен — DLL подгружаются в рантайме. Иконка exe встраивается `build.rs` из `assets\voiceread.ico`.

- **Модель и runtime.** Модель ищется рядом с exe (`models\tts\model\models\voice.json`), поднимаясь от exe и рабочей папки вверх, либо через `VOICEREAD_HOME`; `onnxruntime.dll` — в `onnxruntime\` рядом, рядом с exe или через `ORT_DYLIB_PATH`. Для разработки положите `models\` и `onnxruntime\` в корень проекта (они в `.gitignore`) или используйте папку `release` рядом.
- **Тесты:** `cargo test --lib` — числительные и огибающая громкости; `cargo test --test normalizer` — 424 кейса нормализатора (нужны таблицы модели; ищутся в `models\` проекта, `VOICEREAD_HOME` или `VOICEREAD_TABLES`); `cargo test --test question_rules` — правила вопросительной интонации (`VOICEREAD_QRULES`); `cargo test --bin VoiceRead preview_dump` и `playing_dump` — PNG-превью окна настроек, стилей и волны в `%TEMP%`.
- **CLI-режимы для отладки:**

  ```powershell
  VoiceRead.exe say "Привет! Это локальная озвучка." --out hello.wav   # озвучить и сохранить WAV
  VoiceRead.exe say "Цифры: 21.12.2026, 92,35 рубля, 15%." --voice voice_2 --speed 1.3 --no_play
  VoiceRead.exe check --out check.wav                                  # проверить модель
  VoiceRead.exe speak-selection                                        # скопировать выделение и озвучить, выйти
  VoiceRead.exe listen --hotkey ctrl+alt+s                             # консольный вариант горячей клавиши
  ```

  Флаги: `--voice voice_1|voice_2|voice_3` (женский / мужской / мужской 2), `--speed 0.25..4`, `--gain-db -60..40`, `--noise-scale 0..1` (живость голоса), `--noise-scale-w 0..1` (разброс темпа), `--threads N`.

## Структура проекта

```
src/
  main.rs            — точка входа: без аргументов GUI, с аргументами CLI (clap)
  gui.rs             — трей-приложение: события, настройки, хоткей, потоки синтеза/проигрывания/захвата
  overlay.rs         — слоистое окно кнопки (Win32), сторона/стиль/размер, позиция слева от курсора
  render.rs          — отрисовка кнопки (стили Classic/Glass/Green), превью и значка трея (tiny-skia)
  settings.rs        — Settings и Side: хранение в %LOCALAPPDATA%\VoiceRead\settings.txt
  settings_window.rs — окно настроек в духе VoiceType: состояние и мышь
  settings_window/draw.rs — его рисование (tiny-skia + GDI-текст)
  i18n.rs            — строки интерфейса на русском и английском, переключение языка
  tray.rs            — иконка в трее и меню
  win.rs             — Win32-хелперы: DPI, монитор, хоткей, хук мыши, Ctrl+C, буфер
  lib.rs             — Tts, нарезка длинных предложений, WAV (VOICEREAD_DEBUG=1 печатает текст в модель)
  acoustic.rs        — ONNX Runtime и акустический пайплайн (+ метки вопроса)
  stress.rs          — ударения/ё/омографы/паузы, plain/marked
  stress/            — таблица омографов и модель ударений stress.onnx
  dict.rs            — бинарный словарь GEWD
  playback.rs        — вывод звука (rodio), StreamSource для потокового чтения
  envelope.rs        — огибающая громкости для волны на кнопке
  numerals.rs        — числительные (количественные, порядковые, дроби)
  agreement.rs       — согласование числительных с существительными
  lexicon.rs         — словарь нормализатора (nouns/units/abbreviations/words/government)
  morph_dict.rs      — чтение morph.dict (часть речи, род, число, падеж)
  normalize.rs       — нормализатор: токенизация, куски, сборка предложений
  normalize/         — его части: numbers, dates, words, helpers
  latin.rs           — латиница: english.dict, транслитерация, побуквенное чтение
  question_rules.rs  — правила вопросительной интонации
tests/
  normalizer.rs      — 424 кейса C++ нормализатора
  question_rules.rs  — правила вопросительной интонации
assets/              — voiceread.ico: иконка приложения (16–256 px), встраивается в exe
docs/images/         — скриншоты и картинки для README
.github/workflows/   — CI: сборка и тесты на windows-latest
build.rs             — иконка exe (assets/voiceread.ico)
```

## Лицензии

- Код `VoiceRead` — MIT (см. [LICENSE](LICENSE)).
- `ai-sage/GigaEdge-Models` (`tts/`): основные веса и файлы SDK — MIT; внутри: `bert.onnx` — Apache-2.0 (ruBert-base), `stress.*`/`homographs.onnx` — MIT (RUAccent / Silero Stress), `yo.dict`/`morph.dict` — CC BY-SA 4.0, `english.dict` — CMUdict BSD + Wikidata CC0. Построчный список и тексты — `models/tts/model/NOTICE` и `models/tts/model/licenses/` в релизе.
- Третий голос (`voice_3`) — из [drakulavich/gigaedge-tts-ru](https://github.com/drakulavich/gigaedge-tts-ru) (та же модель с добавленной строкой таблицы дикторов `1.3 * row1 − 0.3 * row0` в четырёх графах, `n_speakers: 3`; лицензия MIT и др.).
- `onnxruntime.dll` — MIT (Microsoft).

<div align="center">

---

<sub><b>VoiceRead</b> — локальная озвучка выделенного текста на <a href="https://www.rust-lang.org/">Rust</a>, <a href="https://onnxruntime.ai/">ONNX Runtime</a> и модели <a href="https://github.com/salute-developers/giga-edge-sdk">GigaEdge</a></sub>

<sub>Распространяется по лицензии <a href="LICENSE">MIT</a></sub>

</div>
