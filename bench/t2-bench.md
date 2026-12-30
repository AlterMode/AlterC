# T2 explicit IR/slot-fill benchmark

Command: `dist/AlterC.app/Contents/MacOS/AlterC --bench-t2` on macOS 27.3 (26C62), Apple M1, 2026-12-30.

The mock row runs against a local SSE server (synthetic latency/usage, not a provider measurement). The real row uses the configured planner (commandcode / deepseek/deepseek-v4-flash, OpenAI protocol) and the Keychain secret through the signed bundle; it never executes the returned workflow. The real row's tool list is the settings intent subset without `list_recipes` (3 tools) so one planner turn resolves the explicit IR; after refining the `workflow_ir` description to forbid invented slots (`{}` for parameterless workflows), the model returned `set-appearance-dark slots={} confidence=0.98`, parsed and resolved against the registry (`verify:` none executed).

```text
AlterC T2 explicit IR/slot-fill benchmark
mode: --bench-t2
elapsed_ms: 10675
failed: 0

mock: explicit workflow_ir SSE:
  status: verified
  tools: 4 (2133 bytes) request_json_bytes=3938
  ttft_ms: 1 elapsed_ms: 1
  usage: prompt=1234 completion=56 total=1290
  tool_calls: 1
  ir: workflow=open-appearance-settings slots={} confidence=0.92
  note: explicit IR parsed and resolved against the registry (not executed); mock server (synthetic latency, not a provider measurement)

real provider: explicit workflow_ir:
  status: verified
  tools: 3 (1942 bytes) request_json_bytes=3734
  ttft_ms: 2702 elapsed_ms: 3367
  usage: prompt=1037 completion=106 total=1143
  tool_calls: 1
  ir: workflow=set-appearance-dark slots={} confidence=0.98
  note: provider=commandcode model=deepseek/deepseek-v4-flash protocol=OpenAi; explicit IR parsed and resolved against the registry (not executed)

Notes: mock latency is a local synthetic server, not a provider measurement. Real-provider latency and usage are whatever the configured endpoint reported; tokens are omitted as `?` when the provider does not send usage.

```
