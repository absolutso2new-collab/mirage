# Инженерная выжимка по официальным исходникам Telegram-iOS и tdesktop

Документ составлен по локальным shallow-срезам `references/Telegram-iOS/` и `references/tdesktop/` (`git clone --depth 1`, исключены из индекса git через `.gitignore`).

---

## 1. Подарки (StarGifts): скачивание, цвета Backdrop, узор Pattern и рендер

### Источники и TL-контракт (Layer 233)
- `starGift#313a9547`: обычный подарок с `sticker: Document`, стоимостью `stars: long`, `availability_total` / `availability_remains` и опциональным `background: StarGiftBackground`.
- `starGiftUnique#85f0a9cd`: коллекционный подарок с `title`, `slug`, `num`, `availability_issued`, `availability_total`, `resell_amount` и вектором `attributes: Vector<StarGiftAttribute>`:
  - `starGiftAttributeModel#565251e2` -> `name`, `document: Document` (центральный `.tgs`/Lottie или статичный стикер), `rarity`.
  - `starGiftAttributePattern#4e7085ea` -> `name`, `document: Document` (векторный/TGS стикер узора, который должен кэшироваться в `doc_meta` и скачиваться отдельно от `Model`), `rarity`.
  - `starGiftAttributeBackdrop#9f2504e4` -> `name`, `center_color: int`, `edge_color: int`, `pattern_color: int`, `text_color: int`, `rarity`.
  - `starGiftAttributeOriginalDetails#e0bff26c` -> `sender_id`, `recipient_id`, `date`, `message`.

### Диагностика сбоя `🎁` в Mirage и точное исправление
- Telegram `document.id` — это 64-битное целое (например, `5224509179334529299`), превышающее `Number.MAX_SAFE_INTEGER` (`9007199254740991`, 53 бита мантиссы IEEE-754 `double`).
- Сериализация `sticker_doc_id` в JSON как числа приводила к округлению в JavaScript (`5224509179334529299` -> `5224509179334529000`), из-за чего запрос `/api/documents/{id}` не находил документ в `doc_meta` (`404 Not Found`), и `StickerPlayer` откатывался на фоллбэк `🎁`.
- **Решение (в духе `Telegram-iOS` и `tdesktop`, где 64-bit ID не проходят через float64):**
  1. Бэкенд (`tg-core`) предоставляет точные строковые URL/ID (`sticker_url`, `pattern_url`, а также сериализацию/десериализацию 64-bit ID с поддержкой строк) — без потери младших бит в JS.
  2. `tg-daemon` (`mtproto.rs`) логирует сбои скачивания на уровне `tracing::warn!`, при получении `FILE_REFERENCE_EXPIRED` обновляет `doc_meta` (через `messages.getCustomEmojiDocuments` / повторный запрос `payments.getSavedStarGifts`) и кэширует также `Pattern.document`.
  3. Для подарков и `.tgs`-стикеров всегда запрашивается полный `.tgs` документ (`/api/documents/{id}`) с фоллбэком на `/thumb`, а `StickerPlayer` поддерживает также статичный режим (`still` / первый кадр SVG/Bitmap) для узора.

### Визуальная геометрия карточки (`Telegram-iOS` & `tdesktop`)
- **Сетка:** 3 колонки (`kGiftsPerRow = 3` в `info_peer_gifts_common.cpp`), радиус скругления в `tdesktop` `giftBoxGiftRadius: 12px` (`credits.style:198`), в `Telegram-iOS` `.glass` `cornerRadius = 16.0` (`GiftItemComponent.swift:542`), маленькая карточка в профиле `giftBoxGiftSmall: 108px`, полная `giftBoxGiftHeight: 164px`.
- **Радиальный фон Backdrop:**
  - В `tdesktop` (`info_peer_gifts_common.cpp:952` `paintUniqueBackgroundGradient` и `ui/top_background_gradient.cpp:76`):
    `QRadialGradient(center, width / 2)` от `backdrop.centerColor` (0%) к `backdrop.edgeColor` (100%).
  - В `Telegram-iOS` (`PeerInfoCoverComponent.swift:500`): радиальный градиент от `innerColor` (`0.5, avatarCenter.y / height`) к `outerColor`.
- **Узор `Pattern` поверх градиента:**
  - В `tdesktop` (`ui/top_background_gradient.cpp:134-282` — `PatternBgPoints()` и `PatternBgPointsSmall()`): набор нормализованных `(x, y)` координат с двумя масштабами (`kSmall = 0.45 / 0.7`, `kLarge = 0.55 / 0.85`) и двумя прозрачностями (`kFaded = 0.2`, `kOpaque = 0.3`), тонированных в `backdrop.patternColor`. Расширенный `rect` по ширине на `skip = inner.width() / 3` по бокам, с `clipRect(inner)`.
  - Точки в нормализованных координатах `(x, y)`:
    `(0.5, 0.066)`, `(0.177, 0.168)`, `(0.822, 0.168)`, `(0.37, 0.168)`, `(0.63, 0.168)`, `(0.277, 0.308)`, `(0.723, 0.308)`, `(0.13, 0.42)`, `(0.87, 0.42)`, `(0.27, 0.533)`, `(0.73, 0.533)`, `(0.2, 0.73)`, `(0.8, 0.73)`, `(0.302, 0.825)`, `(0.698, 0.825)`, `(0.5, 0.876)`, `(0.144, 0.936)`, `(0.856, 0.936)`.
  - В `Telegram-iOS` (`PeerInfoCoverComponent.swift:590-646`): 5 концентрических колец вокруг центра стикера (по 6 иконок в кольце со сдвигом на полшага через ряд), тонировка `patternColor` через маску.
- **Центральный стикер и оверлеи:**
  - В карточках профиля: `80px` в `tdesktop` (`giftBoxStickerSize: 80px`), `~70%` стороны в `iOS` (`GiftItemComponent`), анимируется по наведению/открытию (`GiftButtonPlayback::Hover` / `GiftViewScreen`).
  - Аватар отправителя (`userpic`): верхний левый угол, `20–24px` (`giftBoxUserpicSize: 24px`, `giftBoxUserpicSkip: 2px` в `tdesktop`; `20pt` на `(5, 5)` в `Telegram-iOS`).
  - Диагональная ленточка в правом верхнем углу: поворот `+45deg` (`ValidateRotatedBadge` в `info_peer_gifts_common.cpp:1667`), белый жирный шрифт `9–10px` в одну строку (`#1 764`, `#39 736`), градиент/заливка из `edgeColor` + полупрозрачный `patternColor`.

---

## 2. Позиция чтения в чате и мгновенный скролл вниз (`↓`)

### Память позиции скролла
- **`tdesktop`** (`history_view_chat_section.cpp:238-268`, `4289-4331`; `history_view_list_widget.cpp:2505-2537`):
  - При прокрутке и уходе из чата (`saveHistoryScrollState`) определяется якорное сообщение (`findScrollTopItem`), его ID (`listScrollTopItemId`) и пиксельный сдвиг (`listScrollTopShift`).
  - Если пользователь находится внизу ленты (`_scroll->scrollTop() >= _scroll->scrollTopMax() && loadedAtBottom()`), сохранённый якорь очищается (`forgetScrollState()`), и чат в следующий раз открывается в самом низу.
  - Если пользователь остановился в середине истории, `ChatMemento::setFromHistory` задаёт `aroundPosition(scrollTopState->item)` и `scrollTopState` — загружается окно вокруг якорного сообщения, а скролл выставляется синхронно по нему с сохранённым смещением.
- **`Telegram-iOS`** (`ChatController.swift:8480-8522`):
  - `saveInterfaceState(includeScrollState: true)` сохраняет `immediateScrollState()` (якорный `messageId` + относительный `offset`) в постоянное хранилище состояния чата (`ChatInterfaceState`), синхронно восстанавливается через `navigateToMessage` / `historyScrollState`.

### Кнопка «В самый низ» (`↓`)
- В `tdesktop` (`chat_helpers.style:1238` + `history_view_chat_section.cpp:3872-3884`, `3916`):
  - Порог показа кнопки — `historyToDownShownAfter: 480px` от нижнего края или наличие непрогруженного хвоста истории (`!loadedAtBottom()`).
  - Клик по `↓` вызывает `showAtPosition(Data::MaxMessagePosition)` (`scrollToEndOfHistory` в `Telegram-iOS`), то есть при чтении старого окна подгружается самый свежий хвост диалога, после чего лента безусловно перематывается до максимума (`scrollTop = scrollHeight`).
- Причина частичной прокрутки в Mirage: `scrollIntoView({ behavior: 'smooth' })` на нижнем анкоре прерывался при догрузке/перекомпоновке lazy-изображений и в режиме окна без свежего хвоста не подгружал последние сообщения. Исправление: явный сброс `loadingOlder` на время прыжка, подгрузка свежего хвоста чата при `hasMoreNewer`, мгновенный сброс `el.scrollTop = el.scrollHeight` и страховка через `requestAnimationFrame` при догрузке медиа.

---

## 3. UI-детали: Liquid Glass, группировка сообщений, разделители дат и репосты

- **Liquid Glass (`Telegram-iOS` `GlassBackgroundComponent.swift`, `GiftItemComponent`):**
  - Многослойное стекло: тёмно-углеродная основа (`backdrop-filter: blur(28px) saturate(175%)`), тонкий верхний блик `1px` (`rgba(255,255,255,0.14–0.20)`), скругления капсул `999px` и карточек `16px`. Никаких кислотно-синих оверлеев при OLED Carbon умолчанию.
- **Группировка баблов (`tdesktop` `chat.style:25,52,53,326,327` и `history_view_element.cpp`):**
  - Базовый большой радиус `bubbleRadiusLarge: 16px` (`--bubble-radius: 16–18px`), смежные углы одной группы (внутри `<= 10 мин` от одного отправителя) скругляются мягче (`6px`, `BubbleRadiusSmall`), интервал внутри серии `2px` (`msgMarginTopAttached` / малый вертикальный шаг), между разными авторами/сериями `8px` (`6–8px`).
  - Имя отправителя рисуется только у первого сообщения серии в группе, аватар собеседника — только у последнего сообщения серии (с выравниванием нижнего края).
- **Разделители дат:** центрированные стеклянные пилюли дат с `position: sticky` по верхнему краю ленты при прокрутке и чётким контрастом.
- **Медиа и репосты каналов:** репосты из каналов/групп сохраняют `fwd_from_name`, `fwd_from_chat_id`, `fwd_from_msg_id`, отображаются с кликабельной шапкой «Переслано из …» внутри бабла и аккуратными скруглениями фото/видео/кружков.
