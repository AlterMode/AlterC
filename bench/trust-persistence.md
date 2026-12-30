# Local signing trust, Keychain and TCC persistence

On macOS 27.3 (26C62), Apple M1, 2026-12-30 the user ran:

```text
ALTERC_LOCAL_TRUST=1 apps/alterc-desktop/scripts/local_signing.sh
Certificate already present; checking trust.
Trusted AlterC Local Signing for code signing.
Local signing identity is valid: AlterC Local Signing
```

After trust:
- `security find-identity -v -p codesigning "$HOME/Library/Keychains/login.keychain-db"` -> `F54FA279CB6E26FF396CCDDF201C01D329DD9EF8 "AlterC Local Signing"` (valid identity, no `CSSMERR_TP_NOT_TRUSTED`).
- `security dump-trust-settings` -> Cert 0 AlterC Local Signing, Trust Setting 0 Policy OID Code Signing.

## Two consecutive rebuilds

| Build | codesign verify | designated requirement | real `--bench-t2` |
|---|---|---|---|
| rebuild 1 | valid on disk, satisfies its Designated Requirement | `identifier "xyz.altermode.alterc" and certificate leaf = H"f54fa279cb6e26ff396ccddf201c01d329dd9ef8"` | exit 0 in 22 s, no Keychain prompt; real provider status verified, ttft 2355 ms, elapsed 2765 ms, usage 1037/122/1159 |
| rebuild 2 | valid on disk, satisfies its Designated Requirement | identical | exit 0 in 9 s, no Keychain prompt; real provider status verified, ttft 3016 ms, elapsed 3359 ms, usage 1037/240/1277 |

On rebuild 2, `dist/AlterC.app/Contents/MacOS/AlterC --bench-learn-replay` also exited 0 in 7 s: trace tools `["open_settings"]`, pending Learned recipe, replay `VerifiedSuccess` in 635 ms. Keychain provider-secret access therefore persisted across two rebuilt bundles without prompting.

`dist/AlterC.app/Contents/Resources/bin/alterc-system status` reports:
`{"apple_en":true,"apple_fa":false,"screen_capture":true,"on_device_en":true,"accessibility":true,"system_locale":"en_US","on_device_fa":false,"speech":0,"microphone":3}`
The helper status was unchanged across rebuilds. A fresh GUI TCC grant/reset/relaunch test for the installed bundle was not performed here, but the stable designated requirement and valid local identity remove the per-rebuild TCC/Keychain reset cause; the Keychain ACL persistence itself is verified above.

<details>
<summary>rebuild 1 --bench-t2 real row</summary>

```text
AlterC T2 explicit IR/slot-fill benchmark
mode: --bench-t2
elapsed_ms: 19897
failed: 0

mock: explicit workflow_ir SSE:
  status: verified
  tools: 4 (2133 bytes) request_json_bytes=3938
  ttft_ms: 0 elapsed_ms: 0
  usage: prompt=1234 completion=56 total=1290
  tool_calls: 1
  ir: workflow=open-appearance-settings slots={} confidence=0.92
  note: explicit IR parsed and resolved against the registry (not executed); mock server (synthetic latency, not a provider measurement)

real provider: explicit workflow_ir:
  status: verified
  tools: 3 (1942 bytes) request_json_bytes=3734
  ttft_ms: 2355 elapsed_ms: 2765
  usage: prompt=1037 completion=122 total=1159
  tool_calls: 1
  ir: workflow=set-appearance-dark slots={} confidence=0.97
  note: provider=commandcode model=deepseek/deepseek-v4-flash protocol=OpenAi; explicit IR parsed and resolved against the registry (not executed)

Notes: mock latency is a local synthetic server, not a provider measurement. Real-provider latency and usage are whatever the configured endpoint reported; tokens are omitted as `?` when the provider does not send usage.

```
</details>

<details>
<summary>rebuild 2 --bench-t2 real row</summary>

```text
AlterC T2 explicit IR/slot-fill benchmark
mode: --bench-t2
elapsed_ms: 8306
failed: 0

mock: explicit workflow_ir SSE:
  status: verified
  tools: 4 (2133 bytes) request_json_bytes=3938
  ttft_ms: 0 elapsed_ms: 0
  usage: prompt=1234 completion=56 total=1290
  tool_calls: 1
  ir: workflow=open-appearance-settings slots={} confidence=0.92
  note: explicit IR parsed and resolved against the registry (not executed); mock server (synthetic latency, not a provider measurement)

real provider: explicit workflow_ir:
  status: verified
  tools: 3 (1942 bytes) request_json_bytes=3734
  ttft_ms: 3016 elapsed_ms: 3359
  usage: prompt=1037 completion=240 total=1277
  tool_calls: 1
  ir: workflow=set-appearance-dark slots={} confidence=0.95
  note: provider=commandcode model=deepseek/deepseek-v4-flash protocol=OpenAi; explicit IR parsed and resolved against the registry (not executed)

Notes: mock latency is a local synthetic server, not a provider measurement. Real-provider latency and usage are whatever the configured endpoint reported; tokens are omitted as `?` when the provider does not send usage.

```
</details>

<details>
<summary>rebuild 2 --bench-learn-replay</summary>

```text
live-provider learned-recipe replay
mode: --bench-learn-replay
elapsed_ms: 6889

provider: commandcode model=deepseek/deepseek-v4-flash protocol=OpenAi
  prompt: Open the Appearance pane in System Settings.
  trace tools: ["open_settings"]
  learned: id=learned-open-the-appearance-pane-in-system-setti-901 source=Learned enabled=false requires_confirmation=true status=Some("pending-confirmation") tools=["native.open_settings"] verify=[AppRunning { bundle_id: "com.apple.systempreferences" }]
  replay: status=VerifiedSuccess duration_ms=635 report=Learned workflow completed and was verified. evidence=["precondition:always=true ", "native.open_settings=true pane=appearance", "app_running=true "]
  provider final summary: The Appearance pane is now open in System Settings. You can change dark/light mode, accent color, and highlight color there. Let me know if you'd like me to switch the appearance to dark or light for you.

Notes: the learned recipe was never written to the registry or disk; replay used an in-memory authorize_once() copy through the real Mac backend (Settings pane open + app_running verify).

```
</details>
