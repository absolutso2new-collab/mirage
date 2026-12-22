# Отчёт по Этапу 27: VoIP-звонки по спецификации `tgcalls` v2 (AES-256-CTR + Gzip + SDP-адаптер)

## 1. Цель этапа
Устранить несовместимость 1-на-1 звонков Mirage с официальными клиентами Telegram (Desktop / iOS / Android) и между экземплярами Mirage на текущем стеке (`tg-daemon` на Rust + `RTCPeerConnection` в Tauri WebView2), приведя шифрование `phone.sendSignalingData`, параметры `PhoneCallProtocol`, очередь сигналинга и JSON-обмен к точной спецификации `TelegramMessenger/tgcalls` v2 (`InstanceV2Impl` 7.0.0 / 8.0.0 / 9.0.0).

## 2. Выполненные изменения
- **Зависимости (`Cargo.toml`, `crates/tg-daemon/Cargo.toml`):** добавлены крейты `aes = "0.8"`, `ctr = "0.9"`, `flate2 = "1"`.
- **Криптография и фрейминг сигналинга (`crates/tg-daemon/src/calls.rs`):**
  - Заменён `AES-256-IGE` (с 4-байтной длиной и паддингом) на официальный потоковый **AES-256-CTR** (`ctr::Ctr128BE<aes::Aes256>`) с 16-байтным IV (`derive_signaling_aes_ctr_key_iv`, совпадает с `tgcalls/CryptoHelper.cpp::PrepareAesKeyIv`).
  - Реализован точный формат `msg_key (16 B) || AES-256-CTR(seq_u32_be (4 B) || gzip(payload))` с ролевыми оффсетами `tx_x = 128/136` и `rx_x = 136/128`, константной сверкой `msg_key` (`ct_eq_16`), 64-пакетным скользящим окном защиты от повторов (`register_rx_seq`) и распаковкой Gzip (`0x1f 0x8b`, лимит 2 MiB) при сохранении совместимости с несжатым JSON.
  - Добавлены unit-тесты `test_step27_signaling_aes_ctr_gzip_roundtrip` и `test_step27_signaling_plain_json_rx_compat`.
- **MTProto-протокол и очередь сигналинга (`crates/tg-daemon/src/mtproto.rs`):**
  - `build_call_protocol()` переведён на `min_layer: 65, max_layer: 92, library_versions: ["9.0.0", "8.0.0", "7.0.0"]`.
  - В `Update::PhoneCallSignalingData` добавлена буферизация в `pending_rx_signaling` до вычисления `shared_key` и сброс очереди (`flush_pending_call_signaling`) сразу после `PhoneCallUpdated(active)`.
  - Запрещена пересылка нерасшифрованных байт при ошибке расшифровки и отправка открытого JSON в `SendCallSignaling` до готовности `shared_key`.
- **WebRTC / `tgcalls` v2 SDP-адаптер (`apps/tg-ui/src/calls/webrtcCallEngine.ts`, `apps/tg-ui/src/App.tsx`):**
  - Реализован парсер локального SDP Chromium (`parseLocalSdpForTgcalls`) для извлечения реальных `ice-ufrag`, `ice-pwd`, `fingerprints`, `a=ssrc`, `a=ssrc-group`, `payloadTypes` (`rtpmap`/`fmtp`/`rtcp-fb`) и `rtpExtensions` — удалены хардкодные `ssrc: 1001/1002`.
  - JSON-сообщения приведены к точной схеме `tgcalls/v2/Signaling.cpp`: `InitialSetup` (с `renomination: false`, без поля `sdp`), `NegotiateChannels` (строковые `exchangeId` и `ssrc`, `"type": "audio"|"video"`), `Candidates` (`candidates: [{ sdpString }]`), `MediaState` (`muted`, `lowBattery`, `videoState`, `videoRotation`, `screencastState`).
  - Устранён glare при двойном `setRemoteDescription`: `tryApplyRemoteDescription()` дожидается пары `InitialSetup` + `NegotiateChannels`, синтезирует один валидный удалённый SDP (`synthesizeRemoteSdpFromTgcalls`) с корректной DTLS-ролью `setup` и совпадением `a=mid:`.
  - В `App.tsx` добавлена синхронная актуализация `activeCallRef.current` до `connectPeer()` и логирование ошибок `sendCallSignaling` / WebRTC.

## 3. Результаты верификации
- `cargo clippy --workspace --all-targets -- -D warnings`: **0 warnings**.
- `cargo test --workspace`: **72 passed; 0 failed** (`tg-audio`: 4, `tg-core`: 13, `tg-daemon`: 32, `tg-storage`: 23).
- `tsc --noEmit && vite build` (`apps/tg-ui`): **0 errors** (147 modules).
- `python tools/verify_step27.py`: **13/13 PASS — `STEP 27 VERIFICATION: PASS`**.
- `python tools/build_release.py`: собран портативный релиз в `dist_release\Mirage\` (`tg-daemon.exe`: `21.35 MB`, `Mirage.exe`: `15.62 MB`).

## 4. Ограничения и следующий шаг (Этап 2 на перспективу)
- Текущий стек (WebView2 `RTCPeerConnection`) работает по P2P и через серверы `PhoneConnection::Webrtc` (STUN/TURN). Классические UDP-рефлекторы Telegram (`PhoneConnection::Connection` с 16-байтным `peer_tag`, используемые при строгом запрете P2P без WebRTC TURN) браузерный WebRTC не поддерживает — для 100% покрытия в будущем потребуется перенос медиа-транспорта в `tg-daemon` на Pure-Rust `str0m` + `opus` + `cpal`.

## 5. Фиксация
- Обновлён `PROJECT_STATE.md`, перегенерирован `docs/PROJECT_SNAPSHOT.md` (`python tools/snapshot.py`), выполнен чистый коммит `step 27: ...`.
