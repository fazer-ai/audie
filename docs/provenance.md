# Provenance

Every file ported from another project, with the commit it was read at. The licenses are in `NOTICE`. A port adds its lines here in the same change.

| File here | From | Commit | Authors to credit |
| --- | --- | --- | --- |
| `desktop/ui/components/ModelPicker.tsx` | fazer-ai/meetings `src/client/components/ComboBox.tsx` (the search inside the list and the row that takes what was typed), written again as a combobox with a listbox | 7e48231f | none besides fazer.ai |
| `desktop/crates/timeline/src/chunk.rs` | fazer-ai/audie `src-tauri/src/timeline/mod.rs` | 926af69 | FAZER.AI LTDA |
| `desktop/crates/timeline/src/reading.rs` | fazer-ai/audie `src-tauri/src/timeline/mod.rs` | 926af69 | FAZER.AI LTDA |
| `desktop/crates/timeline/src/history.rs` | fazer-ai/audie `src-tauri/src/timeline/mod.rs` | 926af69 | FAZER.AI LTDA |
| `desktop/crates/timeline/src/plan.rs` | fazer-ai/audie `src-tauri/src/timeline/mod.rs` | 926af69 | FAZER.AI LTDA |
| `desktop/crates/timeline/src/engine.rs` | fazer-ai/audie `src-tauri/src/model_families/mod.rs` (`EngineWord`) | 926af69 | FAZER.AI LTDA |
| `desktop/crates/timeline/src/align.rs` | fazer-ai/audie `src-tauri/src/timeline/align.rs` | 926af69 | FAZER.AI LTDA |
| `desktop/crates/timeline/src/offset_map/` | fazer-ai/audie `src-tauri/src/timeline/offset_map.rs` | 926af69 | FAZER.AI LTDA |
| `desktop/crates/timeline/src/utf16.rs` | fazer-ai/audie `src-tauri/src/timeline/utf16.rs` | 926af69 | FAZER.AI LTDA |
| `desktop/crates/session/src/take.rs`, `dictation.rs`, `keys.rs`, `session.rs`, `event.rs`, `effect.rs` | Handy `src-tauri/src/transcription_coordinator.rs`, redesigned: the hold, grace, lock and remembered press rules are Handy's | cbde284 | CJ Pais, Matt Van Horn, Evgeny Khudoba, Mike Evdokimov, johnpyp |
| `desktop/crates/session/src/keys.rs` (repeat filter), `reading.rs` (read toggles, pause only with sound) | audie `src-tauri/src/action_coordinator.rs`, `src-tauri/src/managers/tts.rs` (behaviour only) | 926af69 | Rishi Khare, fazer.ai |
| `desktop/crates/session/tests/session/activation.rs`, `busy.rs`, `repeat.rs`, part of `lifecycle.rs` | the 37 tests of Handy `transcription_coordinator.rs`, through the public API | cbde284 | same as the first row |
| `desktop/crates/dictation/src/vad/mod.rs` | Handy `src-tauri/src/audio_toolkit/vad/mod.rs` | cbde284 | CJ Pais |
| `desktop/crates/dictation/src/vad/gate.rs` | Handy `src-tauri/src/audio_toolkit/vad/smoothed.rs`, `vad/mod.rs` | cbde284 | CJ Pais |
| `desktop/crates/dictation/src/chunking/mod.rs`, `segments.rs`, `plan.rs`, `tests.rs` | Handy `src-tauri/src/audio_toolkit/chunking.rs`, which says it is ported from pi-voice `chunking.ts` | cbde284 | CJ Pais, Earendil Works contributors (pi-voice, MIT) |
| `desktop/crates/dictation/src/join.rs`, `script.rs` | Handy `src-tauri/src/audio_toolkit/chunking.rs` | cbde284 | CJ Pais |
| `desktop/crates/dictation/src/decode.rs` | Handy `src-tauri/src/managers/transcription/policy.rs` | cbde284 | CJ Pais |
| `desktop/crates/dictation/src/cleanup/fillers.rs`, `repeats.rs`, `words.rs`, `case.rs` | Handy `src-tauri/src/audio_toolkit/text.rs` | cbde284 | CJ Pais, Aktan Azat, Alexander Yastrebov, Max, Pierre, Prasad Chalasani, Stefano Verna |
| `desktop/crates/dictation/src/cleanup/mod.rs` | Handy `src-tauri/src/managers/transcription.rs` (`post_process_transcription_text`) | cbde284 | CJ Pais |
| `desktop/crates/text/src/markdown/` | fazer-ai/audie `src-tauri/src/text_normalization.rs`, which came from Parrot | 926af69 | Rishi Khare, adeejack7 (Parrot), FAZER.AI LTDA |
| `desktop/crates/text/src/markdown/fixtures/readme.md` | fazer-ai/audie `README.md` | 926af69 | Rishi Khare, Shreyas Shrestha (Parrot), FAZER.AI LTDA |
| `desktop/crates/text/src/pt_br/` | fazer-ai/audie `src-tauri/src/pt_br_normalizer.rs` | 926af69 | FAZER.AI LTDA |
| `desktop/crates/text/src/normalizer.rs` | fazer-ai/audie `src-tauri/src/normalizer.rs` | 926af69 | FAZER.AI LTDA |
| `desktop/crates/text/src/language/` | fazer-ai/audie `src-tauri/src/language.rs`, `src-tauri/src/language/corpus/` | 926af69 | FAZER.AI LTDA |
| `desktop/crates/text/src/pronunciation/` | fazer-ai/audie `src-tauri/src/pronunciation.rs` | 926af69 | FAZER.AI LTDA |
| `desktop/crates/text/src/speech/` | fazer-ai/audie `src-tauri/src/text_rules.rs`, `src-tauri/src/preprocess/pipeline.rs` (`PreparedChunk` and how a chunk is prepared) | 926af69 | FAZER.AI LTDA |
| `desktop/crates/text/src/chunker/` | fazer-ai/audie `src-tauri/src/managers/tts/chunker.rs`, chunk tests of `src-tauri/src/managers/tts.rs` | 926af69 | FAZER.AI LTDA |
| `desktop/crates/text/src/timing/` | fazer-ai/audie `src-tauri/src/timeline/builder.rs`, `estimate.rs`, `builder_tests.rs` | 926af69 | FAZER.AI LTDA |
| `desktop/crates/audio/src/output/` (`queue`, `feeder`, `heard`, `shared`, `worker`, `player`) | behaviour of fazer-ai/audie `src-tauri/src/managers/tts/output.rs`, `tts/overlay_feed.rs` and the player parts of `managers/tts.rs`, written again | 926af69 | none besides fazer.ai (blame of `output.rs` and `overlay_feed.rs`: all lines by Gabriel Jablonski) |
| `desktop/crates/audio/src/resample.rs` (the tests) | cases of fazer-ai/audie `src-tauri/src/managers/resample.rs` | 926af69 | none besides fazer.ai |
| `desktop/crates/audio/src/system/coreaudio.rs` | the shape of handy-recorder `src/backend/headset_macos.rs` (reading the transport type) | handy-recorder 0.1.2 | CJ Pais |
| `desktop/crates/history/src/import/history.rs` | fazer-ai/audie `src-tauri/src/managers/history.rs` (the old table, file names and folders, read-only reimplementation) | 926af69 | Rishi Khare, CJ Pais, FAZER.AI LTDA |
| `desktop/crates/history/src/import/settings.rs` | fazer-ai/audie `src-tauri/src/settings.rs` (field names, defaults and old names, reimplemented) | 926af69 | Rishi Khare, adeejack7, Shreyas Shrestha, FAZER.AI LTDA |
| `desktop/crates/history/src/timeline.rs` | fazer-ai/audie `src-tauri/src/managers/history.rs` (`read_timeline`, the version rule) | 926af69 | FAZER.AI LTDA |
| `desktop/crates/stt-ggml/src/detector.rs` | Handy `src-tauri/src/audio_toolkit/vad/silero.rs` | cbde284 | CJ Pais |
| `desktop/crates/stt-ggml/src/runtime.rs`, `transcriber.rs` | Handy `src-tauri/src/audio_toolkit/cpu_engine.rs`, `engine_supervisor/worker.rs` (`load`, `run_error`) | cbde284 | CJ Pais |
| `desktop/crates/stt-ggml/src/long.rs` | Handy `src-tauri/src/managers/transcription/chunked.rs`, `job.rs` | cbde284 | CJ Pais |
| `desktop/crates/tts-apple/src/{voices,speed,words,feed,delivery,system,synthesizer}.rs` | fazer-ai/audie `src-tauri/src/model_families/apple_system.rs` | 926af69 | none besides fazer.ai (all commits of the file are by Gabriel Jablonski) |
| `desktop/crates/tts-apple/tests/real_voices.rs` | fazer-ai/audie `src-tauri/tests/mac_voices.rs` | 926af69 | none besides fazer.ai |
| `desktop/crates/platform-macos/src/clipboard.rs` (the copy, `wait_for_copy`), `src/selection.rs`, part of `src/tests/clipboard.rs` | fazer-ai/audie `src-tauri/src/actions.rs` (`copy_by_change_count`, `copy_in_target`, `selection_for_shortcut`), rewritten | 926af69 | FAZER.AI LTDA, and Rishi Khare and adeejack7, since the file is from Parrot |
| `desktop/crates/platform-macos/src/focus.rs` (`selection`), `src/sys/ax.rs` | fazer-ai/audie `src-tauri/src/actions.rs` (`read_selected_text`), `src-tauri/src/in_place/macos/ax.rs` (`marker_selection`), rewritten over objc2 | 926af69 | FAZER.AI LTDA, same note for `actions.rs` |
| `desktop/crates/platform-macos/src/access.rs` (`steps_to_ask`), `src/sys/trust.rs` (`forget_answer`) | fazer-ai/audie `src-tauri/src/commands/accessibility.rs` | 926af69 | FAZER.AI LTDA |
| `desktop/crates/platform-macos/src/sys/layout.rs` | Handy `src-tauri/src/input.rs` (`resolve_command_v_keycode`) | cbde284 | CJ Pais |
| `desktop/crates/platform-macos/src/sys/pasteboard.rs` (the marks), idea of `Owed` in `src/clipboard.rs` | Handy `src-tauri/src/paste_tx/macos.rs`, behaviour only | cbde284 | CJ Pais |
| `desktop/crates/platform-macos/src/access.rs` (`level`), `src/sys/trust.rs` (the 27.3 options), `src/sys/keyboard.rs` (session tap) | Handy pull requests #2559 and #2747, not merged. Only the facts: which constants, which tap. The code is new | read on 2026-12-25 | CJ Pais, ykataria |
| `desktop/crates/inplace/src/controller/` | fazer-ai/audie `src-tauri/src/in_place/controller.rs` | 926af69 | FAZER.AI LTDA |
| `desktop/crates/inplace/src/surface.rs` | fazer-ai/audie `src-tauri/src/in_place/controller.rs` (`TextSurface`, `WindowState`, `SurfaceError`) | 926af69 | FAZER.AI LTDA |
| `desktop/crates/inplace/src/decide.rs` | fazer-ai/audie `src-tauri/src/in_place/decide.rs` | 926af69 | FAZER.AI LTDA |
| `desktop/crates/inplace/src/display_map.rs` | fazer-ai/audie `src-tauri/src/in_place/display_map.rs` | 926af69 | FAZER.AI LTDA |
| `desktop/crates/inplace/src/word_walk/` | fazer-ai/audie `src-tauri/src/in_place/word_walk.rs` | 926af69 | FAZER.AI LTDA |
| `desktop/crates/inplace/src/font_match.rs` | fazer-ai/audie `src-tauri/src/in_place/font_match.rs` | 926af69 | FAZER.AI LTDA |
| `desktop/crates/inplace/src/chromium/` | fazer-ai/audie `src-tauri/src/in_place/chromium.rs` | 926af69 | FAZER.AI LTDA |
| `desktop/crates/inplace/src/space.rs`, `plausible.rs`, `layout.rs`, `color.rs`, `ink.rs` | fazer-ai/audie `src-tauri/src/in_place/geometry.rs` | 926af69 | FAZER.AI LTDA |
| `desktop/crates/inplace/src/palette.rs`, `palette.json` | fazer-ai/audie `src-tauri/src/in_place/palette.rs`, `palette.json` | 926af69 | FAZER.AI LTDA |
| `desktop/crates/inplace/src/host/` | fazer-ai/audie `src-tauri/src/in_place/macos/mod.rs` (captures, worker loop, settle, messages), written again without Tauri | 926af69 | FAZER.AI LTDA |
| `desktop/crates/worker/src/process/{wire,worker,supervisor,child,program,stderr,host,system}.rs` | Handy `src-tauri/src/engine_supervisor/`, redesigned: the framed protocol, the threads on the pipes, taking stdout from native code, `_exit`, leaving when stdin closes are Handy's ideas | cbde284 | CJ Pais, alanshurafa |
| `desktop/crates/worker/src/speech/client.rs` | the same, `supervisor.rs`: the deadlines by device and the second try on the CPU | cbde284 | CJ Pais, alanshurafa |
| `desktop/crates/tts-onnx/src/phonemes/{mod,heard,units,symbols,groups}.rs` | fazer-ai/audie `kokoro/phonemizer.rs` | 926af69 | Rishi Khare, adeejack7, FAZER.AI LTDA. The symbol tables are misaki's (hexgrad, Apache-2.0) |
| `desktop/crates/tts-onnx/src/phonemes/vocab.rs` | fazer-ai/audie `kokoro/vocab.rs` | 926af69 | Rishi Khare |
| `desktop/crates/tts-onnx/src/phonemizer/process.rs` | fazer-ai/audie `kokoro/phonemizer.rs` (`EspeakConfig`, `espeak_command`) | 926af69 | Rishi Khare, adeejack7, FAZER.AI LTDA |
| `desktop/crates/tts-onnx/src/voices.rs` | fazer-ai/audie `kokoro/voices.rs`, `src-tauri/src/model_families/kokoro.rs` | 926af69 | Rishi Khare, adeejack7, FAZER.AI LTDA |
| `desktop/crates/tts-onnx/src/{network,rendering}.rs` | fazer-ai/audie `kokoro/model.rs` | 926af69 | Rishi Khare, FAZER.AI LTDA |
| `desktop/crates/tts-onnx/src/synthesizer.rs` | fazer-ai/audie `kokoro/{model,engine}.rs`, `src-tauri/src/model_families/kokoro.rs` | 926af69 | Rishi Khare, adeejack7, FAZER.AI LTDA |
| `desktop/crates/tts-onnx/src/language.rs` | fazer-ai/audie `kokoro/phonemizer.rs` (`voice_lang`), `src-tauri/src/managers/tts/by_language.rs` | 926af69 | Rishi Khare, FAZER.AI LTDA |
| `desktop/crates/stretch/src/stretch.rs` | fazer-ai/audie `kokoro/engine.rs`, and the idea of two passes from the uncommitted `managers/tts/tempo.rs` in audie-speed-wpm | 926af69 | Rishi Khare, FAZER.AI LTDA |
| `desktop/crates/tts-onnx/build.rs` | fazer-ai/audie `src-tauri/build.rs` (the reason), written again | 926af69 | FAZER.AI LTDA |
| `desktop/crates/model-store/src/jobs.rs`, `install.rs` | fazer-ai/audie `src-tauri/src/managers/download.rs` (one job per model until its worker exits, a cancel that cuts a wait, a stalled connection fails), redesigned | 926af69 | none besides fazer.ai (blame: 710 of 710 lines by Gabriel Jablonski) |
| `desktop/crates/model-store/src/http.rs`, `install.rs`, `tests/download.rs` | Handy `src-tauri/src/managers/model/download.rs` and its `tests.rs`, as the list of cases (Content-Range check, 416, answer larger than the file) | cbde284 | CJ Pais, alanshurafa |
| `desktop/crates/model-store/catalog/audie.json`, `kokoro` | fazer-ai/audie `src-tauri/src/managers/model.rs`, `builtin_models` | 926af69 | fazer.ai |
| `desktop/crates/model-store/catalog/audie.json`, `parakeet-ultra` | Handy `src-tauri/src/catalog/catalog.json` | cbde284 | Handy |
| `desktop/crates/model-store/catalog/audie.json`, `pp-ocrv5` | the models `PaddlePaddle/PP-OCRv5_mobile_det_onnx` (e6f4fa85) and `PaddlePaddle/latin_PP-OCRv5_mobile_rec_onnx` (89d3a50e) of Hugging Face, Apache-2.0, downloaded by the person and not in the package | read on 2026-12-31 | PaddlePaddle Authors |
| `desktop/crates/ocr-onnx/src/letters.txt` | the list of characters in `inference.yml` of `PaddlePaddle/latin_PP-OCRv5_mobile_rec_onnx`, Apache-2.0 | 89d3a50e | PaddlePaddle Authors |
| `desktop/crates/ocr-onnx/src/{lines,reader}.rs` | what goes in and out of the two networks, from the numbers in their `inference.yml` and the paper of DB. The code is new | 89d3a50e | PaddlePaddle Authors |
| `desktop/crates/overlay/src/content.rs` (three lines, the line being read is the second) | fazer-ai/audie `src/overlay/SpeakingOverlay.tsx` and `.css`, behaviour only | 926af69 | FAZER.AI LTDA, and Rishi Khare and adeejack7, since the file is from Parrot |
| `desktop/crates/overlay-macos/src/sys/panel.rs` (level, spaces, no focus) | fazer-ai/audie `src-tauri/src/overlay.rs`, `src-tauri/src/in_place/macos/panel.rs`, only which settings a panel needs | 926af69 | FAZER.AI LTDA, and Rishi Khare and adeejack7, since the file is from Parrot |
| `desktop/crates/inplace-macos/src/lib.rs`, `src/locate.rs`, `src/modes.rs`, `src/view.rs`, `src/sys/windows.rs`, `src/sys/apps.rs` | fazer-ai/audie `src-tauri/src/in_place/macos/mod.rs` and the start and capture parts of `src-tauri/src/in_place/mod.rs`, rewritten | 926af69 | FAZER.AI LTDA |
| `desktop/crates/inplace-macos/src/native.rs`, `src/host.rs`, `src/sys/ax/` | fazer-ai/audie `src-tauri/src/in_place/macos/ax.rs`, rewritten over objc2 | 926af69 | FAZER.AI LTDA |
| `desktop/crates/inplace-macos/src/web/` | fazer-ai/audie `src-tauri/src/in_place/macos/web.rs`, rewritten | 926af69 | FAZER.AI LTDA |
| `desktop/crates/inplace-macos/src/font_guess.rs`, `src/sys/typefaces.rs`, `src/sys/font.rs`, `src/tests/fonts.rs` | fazer-ai/audie `src-tauri/src/in_place/macos/font_guess.rs` | 926af69 | FAZER.AI LTDA |
| `desktop/crates/inplace-macos/src/marker.rs`, `src/panel.rs`, `src/sys/painter.rs`, `src/sys/layers.rs`, `src/sys/word_image.rs` | fazer-ai/audie `src-tauri/src/in_place/macos/panel.rs`, the drawing is new | 926af69 | FAZER.AI LTDA |
| `desktop/crates/platform-windows/src/formats.rs`, `src/sys/clipboard.rs`, `src/sys/memory.rs`, idea of `Owed` in `src/clipboard.rs` | Handy `src-tauri/src/paste_tx/windows.rs` (snapshot of formats, the marks), rewritten | cbde284 | CJ Pais |
| `desktop/crates/platform-windows/src/reach.rs`, `src/sys/process.rs` | Handy `src-tauri/src/utils.rs` (integrity levels), rewritten | cbde284 | CJ Pais |
| `desktop/crates/platform-windows/src/microphone.rs`, `src/sys/privacy.rs` | Handy `src-tauri/src/commands/audio.rs` (registry keys of the microphone privacy) | cbde284 | CJ Pais |
| `desktop/crates/platform-windows/src/bar/place.rs` | Handy `src-tauri/src/overlay.rs`, behaviour only | cbde284 | CJ Pais |
| `desktop/crates/platform-windows/src/clipboard.rs` (`wait_for_copy`), `src/selection.rs`, `src/keys.rs` | fazer-ai/audie `src-tauri/src/actions.rs` and `src-tauri/src/input.rs`, rewritten | 926af69 | FAZER.AI LTDA, and Rishi Khare and adeejack7, since the file is from Parrot |
| `desktop/crates/platform-windows/src/focus.rs`, `src/sys/uia.rs`, `src/sys/bar/` | our own probes of the survey realce-win-linux, rewritten | not in git | FAZER.AI LTDA |
| `desktop/packaging/windows/rename-from-reader.nsh` (unchanged) | fazer-ai/audie `src-tauri/windows/rename-from-reader.nsh` | 926af69 | FAZER.AI LTDA |
| `desktop/scripts/release/archive.ts` (idea of the single member check, rewritten) | fazer-ai/audie `scripts/release/verify-bundle.ts` | 8bf22c6 | FAZER.AI LTDA |
| `desktop/scripts/release/macos.ts` (table of libc++ symbols, minimum macOS) | fazer-ai/audie `scripts/release/verify-bundle.ts` | 926af69 | FAZER.AI LTDA |
| `desktop/scripts/release/minisign.ts`, `feed.ts` (behaviour, rewritten) | fazer-ai/audie `scripts/release/verify-updater.mjs`, `release-manifest.ts` | 926af69 | FAZER.AI LTDA |
| `desktop/scripts/release/appimage.ts` (behaviour, rewritten), `desktop/packaging/linux/appimage/tools.json` (three of the digests) | fazer-ai/audie `scripts/ci/tauri-linux.sh`, `scripts/ci/gpl/appimage.ts`, `scripts/ci/appimage-tools.json` | 926af69 | FAZER.AI LTDA |
| `desktop/packaging/linux/appimage/*-LICENSE.txt` | fazer-ai/audie `licenses/appimage`, which are the licenses of AppImageKit, linuxdeploy and linuxdeploy-plugin-gtk | 926af69 | their own authors, named in each |
| `desktop/packaging/espeak-ng/source.json` (list of the data files) | fazer-ai/audie `licenses/espeak-ng-data/SHA256SUMS` | 926af69 | FAZER.AI LTDA |
| `desktop/crates/platform-linux/src/selection.rs`, `src/sys/selections.rs` (the primary selection as the text to read, `text_of`) | fazer-ai/audie `src-tauri/src/actions.rs`, behaviour only | 926af69 | FAZER.AI LTDA, and Rishi Khare and adeejack7, since the file is from Parrot |
| `desktop/crates/platform-linux/src/clipboard.rs` (`selections_of`), `src/insertion.rs` (Shift+Insert with the text on both selections) | Handy `src-tauri/src/primary_selection.rs` and README, idea only | cbde284 | CJ Pais |
| `desktop/crates/inplace-linux/` (all of it) | new code. What is asked of AT-SPI, GNOME Shell and XWayland comes from our own prototypes (`realce-win-linux/linux-gnome`, `wayland-nativo`, `vscode-e-wayland`), written again in Rust | none | FAZER.AI LTDA |
| `desktop/crates/inplace-windows/src/align.rs`, `src/walk.rs`, `src/locate.rs`, `src/surface.rs`, `src/tone.rs`, `src/sys/uia.rs`, `src/sys/com.rs` | our own prototype `windows-texto/probe/src/main.rs`, rewritten | not in git | FAZER.AI LTDA |
| `desktop/crates/inplace-windows/src/stacking.rs`, `src/orders.rs`, `src/sheet.rs`, `src/face.rs`, `src/sys/panel.rs`, `src/sys/canvas.rs`, `src/sys/letters.rs`, `src/sys/windows.rs` | our own prototype `windows-painel/probe/src/` (`panel.rs`, `win.rs`, `main.rs`), rewritten | not in git | FAZER.AI LTDA |
| `desktop/crates/inplace-windows/src/lib.rs`, `src/highlight.rs`, `src/host.rs` | new, with the shape of `audie-inplace-macos` | | FAZER.AI LTDA |
| `desktop/crates/guide/src/trail.rs`, `page.rs`, `place.rs`, `sys/` | fazer-ai/fazer-ai-tools `lib/permissao.swift` (the sizes of the windows of the settings, the steps and the place beside them), written again in Rust, with the way of the whole Mac added | 8554a334 | none besides fazer.ai |
| `desktop/crates/assistant/src/faithful.rs`, `src/reading.txt`, `src/reading_pt.txt` | fazer-ai/audie `src-tauri/src/preprocess/pipeline.rs` and `src-tauri/src/preprocess/llm.rs`, rewritten | 926af69 | FAZER.AI LTDA |
