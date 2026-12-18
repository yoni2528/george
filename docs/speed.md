# George on macOS – speed measurements

Run `node scripts/timings.mjs --speed` for an aggregate report of instrumented computer requests only. Add `--days 1` or `--build YYYY-MM-DDTHH:MM` to narrow it down. Build timestamps are UTC. The report omits tool details. The underlying timings file still includes short tool descriptions, so keep it private.

## What changed

- The live screen loop captures a frame in memory on supported Macs. It samples a grid to decide when to capture again. It encodes just the retained frame. Unsupported systems and capture failures use the existing file path. A grid match influences timing only. The model still receives the picture and must check the result.
- Opening a URL can finish the foreground wait when the requested URL appears in the same browser. Opening the app already in front can finish when it has a focused window. Other cases retain the 1.2 second limit.
- After supported live navigation, choose **Save navigation shortcut**, review the destinations, and give it a name. Type or say **shortcut morning** or **קיצור בוקר** with the exact saved name. Use **Forget shortcut** on the original message to remove it. Deleting that chat removes the shortcut too. Screen control must be on. Runs are limited to five destinations from the native allowlist. A changed page reached through clicks can teach a direct destination, e.g. the Shopify orders list. A shortcut never replays clicks, typing, scripts or arbitrary URLs. Verification checks the foreground app and window or the URL. It does not check that page content has loaded. A failed check stops the run without retrying the action.
- During an active hands-free conversation, an early transcript for a known app, YouTube by name or a scroll command can shorten the first silence to 640 ms. Continued speech before that boundary cancels the shortcut for the whole utterance. Longer pauses can still split a sentence. Confirmations, dictation and other requests retain the existing timing.

### Speed 2

- In low-effort Claude desktop sessions, six seconds with no initial text allows one fresh attempt on a new screenshot. This only applies to the first picture, before any action and without user takeover. A subsequent picture has a 12-second first-text limit. A partial answer has a 20-second inactivity limit. Time spent executing a command or waiting for approval does not consume that inactivity budget. An interrupted stream is discarded.
- Model waits at the end of a batch use screen settling instead. Delays before another action are preserved. Recognized explicit wait requests retain the earlier policy. The amount of delay omitted is a requested duration. Measure the actual change with end-to-end timings.
- The speed report shows screen-control delays, pauses between commands, silence timeouts and retries, plus counts of hands-free pause decisions. A resumed utterance retains its full pause. No transcript is added to these metrics.

## Local checks

From the project root run `node scripts/test-speed.mjs` and `pnpm build`. From `src-tauri` run `cargo test --lib`. For an opt-in measurement run the following tests individually. The first two use the current screen locally, require Screen Recording access and use temporary JPEGs for the old path. Close sensitive windows first. The last test only measures a supported app already in front and skips otherwise. None of the three sends a picture to a model.

```sh
cargo test --lib benchmark_capture -- --ignored --nocapture
cargo test --lib benchmark_settling -- --ignored --nocapture
cargo test --lib benchmark_shortcut_present -- --ignored --nocapture
```

## Development measurements on 18 December 2026

| Component | Runs per path | Old p50 / p90 (ms) | New p50 / p90 (ms) |
| --- | ---: | ---: | ---: |
| Screenshot to JPEG at 1512 × 982 | 31 | 111.08 / 130.28 | 41.83 / 47.41 |
| Reply end to next JPEG after ordinary change | 11 | 234 / 250 | 78 / 93 |
| Reply end to next JPEG after navigation | 11 | 920 / 1026 | 190 / 711 |

These are overlapping measurements. Do not add the savings. The last two use a synthetic different previous frame and real subsequent captures, without clicking or navigating. The navigation tail depends on motion on the current desktop. A synthetic audio test produced 860 ms of silence normally, 640 ms for an eligible command, and 860 ms after resuming speech at 600 ms. It excludes transcription and microphone overhead.

## Comparing actual requests

Launch the same build with `GEORGE_LEGACY_SCREEN=1` and `GEORGE_LEGACY_EAR=1` to use the older live capture and pause policies. Leave the variables unset for the new policies. Compare the same tasks, model, input mode and initial app state. Keep successful, stopped and errored attempts visible. For hands-free requests compare `afterSpeech`, estimated from the last voiced audio frame. The older `total` starts at the pause event. `whisper` is the local transcription call and overlaps the silence. Opening waits are included in tool time. A zero model round count for a shortcut measures the execution path only.

Compare time to the same verified destination and check accuracy, accidental triggers and retries separately. The component results do not establish a tenfold end-to-end improvement.

## Personal memory

Desktop settings now include **Memory** (זיכרון). “Show my memory” opens that page. “Remember that when I say studio, I mean my office” saves a meaning immediately. An empty cue in the editor creates a general preference. A saved edit is protected from automatic replacement. Turn memory off to pause collection and retrieval while keeping the list editable. An existing conversation may still contain old context.

The app checks short patterns in the user's own text after successful local or desktop requests. It recognizes preferences, explicit definitions, some response styles and names used to open apps. No extra model call runs. Every four eligible turns, after 15 seconds of inactivity, or on opening the panel, the pending observations are merged. A new meaning needs three consistent matches. A conflict resets its count. The first run checks recent single-app navigation results for an initial vocabulary. Clearing the list keeps an empty file so it is not seeded again. A newly repeated phrase may be learned again.

On macOS the private file is `~/Library/Application Support/George/memory.json`. Avoid putting secrets there. The active desktop model gets up to four matching terms and five general preferences. Saved facts cannot invoke tools directly. This path excludes remote and phone requests, recordings and named shortcuts. Changes to memory do not rewrite chat history or provider sessions.

Run `node scripts/test-memory.mjs` for offline storage and recall checks. The Rust library tests also verify replacement, permissions and clearing in a temporary directory.
